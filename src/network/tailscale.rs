//! Tailscale integration for worldwide, zero-cost connectivity.
//!
//! mvFile never ships its own relay, signalling server or cloud account. When
//! the user already runs Tailscale, the daemon turns every node into a routable
//! peer on a private overlay network, and mvFile simply uses that network:
//! the same pinned-TLS transfer protocol runs over `100.64.0.0/10` addresses.
//!
//! Discovery across a tailnet cannot use broadcast, so peers reported by the
//! local Tailscale daemon receive a unicast discovery probe instead. That keeps
//! one code path for certificate pinning on LAN and tailnet alike.

use std::io::Read;
use std::net::{IpAddr, SocketAddr, ToSocketAddrs};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::security::paths::is_tailnet_ip;

const STATUS_TIMEOUT: Duration = Duration::from_millis(2500);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TailnetPeer {
    /// Short host name, used for display.
    pub hostname: String,
    /// MagicDNS name without the trailing dot, if the tailnet has MagicDNS.
    pub dns_name: String,
    pub ips: Vec<IpAddr>,
    pub online: bool,
    pub os: String,
}

impl TailnetPeer {
    /// Best available label: MagicDNS name, short host name, then literal address.
    pub fn display_name(&self) -> String {
        if !self.dns_name.is_empty() {
            self.dns_name.clone()
        } else if !self.hostname.is_empty() {
            self.hostname.clone()
        } else {
            self.ips
                .first()
                .map(ToString::to_string)
                .unwrap_or_else(|| "tailnet peer".to_string())
        }
    }

    pub fn primary_ip(&self) -> Option<IpAddr> {
        self.ips
            .iter()
            .copied()
            .find(|ip| ip.is_ipv4())
            .or_else(|| self.ips.first().copied())
    }
}

#[derive(Debug, Clone, Default)]
pub struct TailscaleState {
    /// The `tailscale` CLI was found (or an interface was detected).
    pub installed: bool,
    /// A tailnet address is actually assigned to this machine.
    pub running: bool,
    pub backend: String,
    pub self_dns_name: String,
    pub self_ips: Vec<IpAddr>,
    pub peers: Vec<TailnetPeer>,
    pub error: Option<String>,
}

impl TailscaleState {
    pub fn is_active(&self) -> bool {
        self.running && !self.self_ips.is_empty()
    }

    /// One-line status used in the UI.
    pub fn summary(&self) -> String {
        if self.is_active() {
            let name = if self.self_dns_name.is_empty() {
                "tailnet".to_string()
            } else {
                self.self_dns_name.clone()
            };
            let online = self.peers.iter().filter(|peer| peer.online).count();
            let addr = self
                .self_ips
                .first()
                .map(ToString::to_string)
                .unwrap_or_default();
            format!("active · {name} · {addr} · {online} peers online")
        } else if let Some(error) = &self.error {
            format!("unavailable · {error}")
        } else if self.installed {
            "installed but not connected".to_string()
        } else {
            "not detected (LAN only)".to_string()
        }
    }

    /// Peers that are online and have a usable address.
    pub fn reachable_peers(&self) -> Vec<&TailnetPeer> {
        self.peers
            .iter()
            .filter(|peer| peer.online && peer.primary_ip().is_some())
            .collect()
    }
}

/// Detect Tailscale using the daemon's own status output, falling back to a
/// network-interface scan when the CLI is missing or refuses to answer.
pub fn detect() -> TailscaleState {
    let mut state = TailscaleState::default();
    match query_daemon() {
        Ok(Some(json)) => {
            state.installed = true;
            if let Err(err) = parse_status(&json, &mut state) {
                state.error = Some(err);
            }
        }
        Ok(None) => {}
        Err(err) => state.error = Some(err),
    }

    // The interface check is authoritative for "is this machine on a tailnet".
    let interface_ips: Vec<IpAddr> = local_tailnet_ips();
    if !interface_ips.is_empty() {
        state.installed = true;
        state.running = true;
        for ip in interface_ips {
            if !state.self_ips.contains(&ip) {
                state.self_ips.push(ip);
            }
        }
        if state.error.is_some() && state.peers.is_empty() {
            // Interface is up but the CLI is unusable (common when the daemon
            // socket is restricted). Keep the address, drop the scary error.
            state.error = Some("daemon status unavailable; using interface addresses".to_string());
        }
    }
    if !state.self_ips.is_empty() {
        state.running = true;
    }
    state
}

/// Addresses of this device on a Tailscale interface.
pub fn local_tailnet_ips() -> Vec<IpAddr> {
    let Ok(interfaces) = if_addrs::get_if_addrs() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for interface in interfaces {
        let ip = interface.addr.ip();
        if is_tailnet_ip(ip) && !out.contains(&ip) {
            out.push(ip);
        }
    }
    out
}

fn query_daemon() -> Result<Option<String>, String> {
    let Some(binary) = tailscale_binary() else {
        return Ok(None);
    };
    let mut command = Command::new(&binary);
    command
        .args(["status", "--json"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command
        .spawn()
        .map_err(|e| format!("cannot run {}: {e}", binary.display()))?;
    let deadline = Instant::now() + STATUS_TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(40));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("tailscale status timed out".to_string());
            }
            Err(err) => return Err(format!("tailscale status failed: {err}")),
        }
    }
    let mut output = String::new();
    if let Some(stdout) = child.stdout.take() {
        let _ = std::io::BufReader::new(stdout).read_to_string(&mut output);
    }
    if output.trim().is_empty() {
        return Ok(None);
    }
    Ok(Some(output))
}

/// Locate the Tailscale CLI without assuming a single installation layout.
///
/// `MVFILE_TAILSCALE_BIN` overrides the search. The pre-rename
/// `FILEDROP_TAILSCALE_BIN` is still honoured so existing scripts keep working.
pub fn tailscale_binary() -> Option<PathBuf> {
    for variable in ["MVFILE_TAILSCALE_BIN", "FILEDROP_TAILSCALE_BIN"] {
        if let Some(path) = std::env::var_os(variable) {
            let path = PathBuf::from(path);
            if path.is_file() {
                return Some(path);
            }
        }
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if cfg!(windows) {
        candidates.push(PathBuf::from(r"C:\Program Files\Tailscale\tailscale.exe"));
        candidates.push(PathBuf::from(
            r"C:\Program Files (x86)\Tailscale\tailscale.exe",
        ));
        candidates.push(PathBuf::from(
            r"C:\Program Files\Tailscale\IPN\tailscale.exe",
        ));
    } else if cfg!(target_os = "macos") {
        candidates.push(PathBuf::from(
            "/Applications/Tailscale.app/Contents/MacOS/Tailscale",
        ));
        candidates.push(PathBuf::from("/usr/local/bin/tailscale"));
    } else {
        candidates.push(PathBuf::from("/usr/bin/tailscale"));
        candidates.push(PathBuf::from("/usr/local/bin/tailscale"));
        candidates.push(PathBuf::from("/opt/bin/tailscale"));
        candidates.push(PathBuf::from("/snap/bin/tailscale"));
    }
    candidates.into_iter().find(|path| path.is_file())
}

/// Parse `tailscale status --json`. Unknown fields are ignored so a newer
/// daemon never breaks detection.
pub fn parse_status(json: &str, state: &mut TailscaleState) -> Result<(), String> {
    let value: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("cannot parse status: {e}"))?;
    if let Some(backend) = value.get("BackendState").and_then(|v| v.as_str()) {
        state.backend = backend.to_string();
        if backend != "Running" {
            state.error = Some(format!("tailnet is {backend}"));
        }
    }
    if let Some(this) = value.get("Self") {
        state.self_dns_name = this
            .get("DNSName")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .trim_end_matches('.')
            .to_string();
        if let Some(ips) = this.get("TailscaleIPs").and_then(|v| v.as_array()) {
            for ip in ips.iter().filter_map(|v| v.as_str()) {
                if let Ok(ip) = ip.parse::<IpAddr>() {
                    if !state.self_ips.contains(&ip) {
                        state.self_ips.push(ip);
                    }
                }
            }
        }
    }
    if let Some(peers) = value.get("Peer").and_then(|v| v.as_object()) {
        state.peers.clear();
        for peer in peers.values() {
            let mut ips = Vec::new();
            if let Some(list) = peer.get("TailscaleIPs").and_then(|v| v.as_array()) {
                for ip in list.iter().filter_map(|v| v.as_str()) {
                    if let Ok(ip) = ip.parse::<IpAddr>() {
                        ips.push(ip);
                    }
                }
            }
            if ips.is_empty() {
                continue;
            }
            state.peers.push(TailnetPeer {
                hostname: peer
                    .get("HostName")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string(),
                dns_name: peer
                    .get("DNSName")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .trim_end_matches('.')
                    .to_string(),
                ips,
                online: peer
                    .get("Online")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
                os: peer
                    .get("OS")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string(),
            });
        }
        state
            .peers
            .sort_by_key(|peer| peer.display_name().to_lowercase());
    }
    state.installed = true;
    state.running = !state.self_ips.is_empty() || state.backend == "Running";
    Ok(())
}

/// Resolve a user-supplied tailnet peer (`100.x.y.z`, `host`, `host:port`,
/// MagicDNS name) into socket addresses for the discovery port.
///
/// DNS resolution uses the operating system resolver, so MagicDNS names work
/// whenever the Tailscale daemon has configured them. No account credentials or
/// administrative API are involved.
pub fn resolve_peer(input: &str, default_port: u16) -> Result<Vec<SocketAddr>, String> {
    let input = input.trim();
    if input.is_empty() {
        return Err("empty peer address".to_string());
    }
    if let Ok(ip) = input.parse::<IpAddr>() {
        return Ok(vec![SocketAddr::new(ip, default_port)]);
    }
    if let Ok(addr) = input.parse::<SocketAddr>() {
        return Ok(vec![addr]);
    }
    // Bare host or host:port that is not an IP literal.
    let with_port = if input
        .rsplit_once(':')
        .is_some_and(|(_, p)| p.parse::<u16>().is_ok())
    {
        input.to_string()
    } else {
        format!("{input}:{default_port}")
    };
    let addrs: Vec<SocketAddr> = with_port
        .to_socket_addrs()
        .map_err(|e| format!("cannot resolve {input}: {e}"))?
        .collect();
    if addrs.is_empty() {
        return Err(format!("{input} did not resolve to an address"));
    }
    Ok(addrs)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{
        "BackendState": "Running",
        "Self": {
            "HostName": "arch-laptop",
            "DNSName": "arch-laptop.tail0ffee.ts.net.",
            "TailscaleIPs": ["100.86.217.106", "fd7a:115c:a1e0::be4c:d96b"]
        },
        "Peer": {
            "nodekey:aaa": {
                "HostName": "desktop",
                "DNSName": "desktop.tail0ffee.ts.net.",
                "OS": "windows",
                "TailscaleIPs": ["100.101.7.9"],
                "Online": true
            },
            "nodekey:bbb": {
                "HostName": "phone",
                "DNSName": "phone.tail0ffee.ts.net.",
                "OS": "android",
                "TailscaleIPs": ["100.64.3.4", "fd7a:115c:a1e0::1"],
                "Online": false
            }
        }
    }"#;

    #[test]
    fn parses_self_and_peers() {
        let mut state = TailscaleState::default();
        parse_status(SAMPLE, &mut state).unwrap();
        assert!(state.running);
        assert_eq!(state.self_dns_name, "arch-laptop.tail0ffee.ts.net");
        assert_eq!(state.self_ips.len(), 2);
        assert_eq!(state.peers.len(), 2);
        let reachable = state.reachable_peers();
        assert_eq!(reachable.len(), 1);
        assert_eq!(reachable[0].hostname, "desktop");
        assert_eq!(
            reachable[0].primary_ip().unwrap().to_string(),
            "100.101.7.9"
        );
        assert!(state.summary().contains("active"));
    }

    #[test]
    fn stopped_backend_is_reported() {
        let mut state = TailscaleState::default();
        let json =
            r#"{"BackendState":"Stopped","Self":{"DNSName":"a.b.ts.net.","TailscaleIPs":[]}}"#;
        parse_status(json, &mut state).unwrap();
        assert!(!state.is_active());
        assert!(state.error.as_deref().unwrap().contains("Stopped"));
    }

    #[test]
    fn malformed_status_is_an_error_not_a_panic() {
        let mut state = TailscaleState::default();
        assert!(parse_status("{not json", &mut state).is_err());
    }

    #[test]
    fn resolves_literal_and_named_peers() {
        let literal = resolve_peer("100.101.7.9", 45999).unwrap();
        assert_eq!(literal[0].to_string(), "100.101.7.9:45999");
        let with_port = resolve_peer("100.101.7.9:1234", 45999).unwrap();
        assert_eq!(with_port[0].port(), 1234);
        assert_eq!(resolve_peer("", 45999).unwrap_err(), "empty peer address");
    }

    #[test]
    fn summary_distinguishes_states() {
        let mut state = TailscaleState::default();
        assert_eq!(state.summary(), "not detected (LAN only)");
        state.installed = true;
        assert_eq!(state.summary(), "installed but not connected");
    }
}
