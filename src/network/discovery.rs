//! UDP local-network discovery.
//!
//! Discovery is intentionally limited to private/local addresses. It only
//! advertises a device name, port and certificate fingerprint; it never carries
//! file data or pairing credentials.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::net::UdpSocket;

use crate::error::{Error, Result};
use crate::network::protocol::{DiscoveryReply, DISCOVERY_MAGIC, DISCOVERY_REPLY_MAGIC};
use crate::security::paths::is_local_ip;

const DEVICE_TTL: Duration = Duration::from_secs(15);
const SCAN_INTERVAL: Duration = Duration::from_secs(2);
const TAILNET_PROBE_INTERVAL: Duration = Duration::from_secs(5);
const TAILNET_REFRESH: Duration = Duration::from_secs(60);
const TAILNET_REPLY_WINDOW: Duration = Duration::from_millis(300);
const RECV_TIMEOUT: Duration = Duration::from_millis(400);
const MAX_PACKET: usize = 4096;

/// How a device was reached. LAN covers Wi-Fi, Ethernet and mobile hotspots;
/// Tailscale covers the private overlay network.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transport {
    Lan,
    Tailscale,
}

impl Transport {
    pub fn label(self) -> &'static str {
        match self {
            Transport::Lan => "LAN",
            Transport::Tailscale => "Tailscale",
        }
    }

    pub fn of(ip: IpAddr) -> Self {
        if crate::security::paths::is_tailnet_ip(ip) {
            Transport::Tailscale
        } else {
            Transport::Lan
        }
    }
}

#[derive(Debug, Clone)]
pub struct DiscoveredDevice {
    pub id: String,
    pub name: String,
    pub version: String,
    pub addr: SocketAddr,
    pub fingerprint: String,
    pub last_seen: Instant,
    pub transport: Transport,
}

impl DiscoveredDevice {
    pub fn display_name(&self) -> String {
        format!(
            "{}\n    {} · {}",
            self.name,
            self.addr,
            self.transport.label()
        )
    }

    pub fn one_line(&self) -> String {
        format!(
            "{} · {} · {}",
            self.name,
            self.addr.ip(),
            self.transport.label()
        )
    }
}

/// Thread-safe list of recently discovered peers.
#[derive(Debug)]
pub struct DiscoveryBoard {
    local_id: String,
    devices: Mutex<HashMap<String, DiscoveredDevice>>,
}

impl DiscoveryBoard {
    pub fn new(local_id: impl Into<String>) -> Self {
        Self {
            local_id: local_id.into(),
            devices: Mutex::new(HashMap::new()),
        }
    }

    pub fn local_id(&self) -> &str {
        &self.local_id
    }

    /// Fresh devices, sorted by display name.
    pub fn snapshot(&self) -> Vec<DiscoveredDevice> {
        let mut guard = lock(&self.devices);
        guard.retain(|_, d| d.last_seen.elapsed() < DEVICE_TTL && d.id != self.local_id);
        let mut list: Vec<_> = guard.values().cloned().collect();
        list.sort_by_cached_key(|device| device.name.to_lowercase());
        list
    }

    fn upsert(&self, device: DiscoveredDevice) {
        if device.id == self.local_id {
            return;
        }
        lock(&self.devices).insert(device.id.clone(), device);
    }

    fn prune(&self) {
        lock(&self.devices).retain(|_, d| d.last_seen.elapsed() < DEVICE_TTL);
    }
}

/// Answer UDP discovery broadcasts with this device's advertisement.
pub async fn run_responder(
    advertised: DiscoveryReply,
    port: u16,
    shutdown: Arc<AtomicBool>,
) -> Result<()> {
    let socket = UdpSocket::bind(("0.0.0.0", port))
        .await
        .map_err(|e| Error::network(format!("cannot listen for discovery on UDP {port}: {e}")))?;
    socket.set_broadcast(true)?;
    let payload = serde_json::to_vec(&advertised)?;
    tracing::info!(port, "discovery responder listening");
    let mut buffer = [0u8; MAX_PACKET];
    while !shutdown.load(Ordering::Relaxed) {
        let (len, from) =
            match tokio::time::timeout(Duration::from_millis(500), socket.recv_from(&mut buffer))
                .await
            {
                Ok(Ok(value)) => value,
                Ok(Err(err)) => {
                    tracing::warn!(error = %err, "discovery receive failed");
                    continue;
                }
                Err(_) => continue,
            };
        if !is_local_ip(from.ip()) {
            continue;
        }
        let message = String::from_utf8_lossy(&buffer[..len]);
        if message.trim() != DISCOVERY_MAGIC {
            continue;
        }
        if let Err(err) = socket.send_to(&payload, from).await {
            tracing::debug!(error = %err, "could not answer discovery probe");
        }
    }
    Ok(())
}

/// Continuously broadcast discovery probes and collect replies.
pub async fn run_scanner(
    board: Arc<DiscoveryBoard>,
    port: u16,
    shutdown: Arc<AtomicBool>,
) -> Result<()> {
    let socket = UdpSocket::bind(("0.0.0.0", 0)).await?;
    socket.set_broadcast(true)?;
    let targets = broadcast_targets(port);
    let mut buffer = [0u8; MAX_PACKET];
    let mut last_probe: Option<Instant> = None;
    while !shutdown.load(Ordering::Relaxed) {
        if last_probe.is_none_or(|t| t.elapsed() >= SCAN_INTERVAL) {
            for target in &targets {
                let _ = socket.send_to(DISCOVERY_MAGIC.as_bytes(), target).await;
            }
            last_probe = Some(Instant::now());
        }
        match tokio::time::timeout(RECV_TIMEOUT, socket.recv_from(&mut buffer)).await {
            Ok(Ok((len, from))) => {
                if !is_local_ip(from.ip()) {
                    continue;
                }
                if let Some(device) = parse_reply(&buffer[..len], from.ip()) {
                    board.upsert(device);
                }
            }
            Ok(Err(err)) => {
                tracing::debug!(error = %err, "discovery socket error");
            }
            Err(_) => {}
        }
        board.prune();
    }
    Ok(())
}

/// Validate and convert a discovery reply into a device entry.
pub fn parse_reply(bytes: &[u8], from: IpAddr) -> Option<DiscoveredDevice> {
    let reply = serde_json::from_slice::<DiscoveryReply>(bytes).ok()?;
    if reply.magic != DISCOVERY_REPLY_MAGIC
        || reply.id.is_empty()
        || reply.port == 0
        || reply.fingerprint.len() != 64
        || !reply.fingerprint.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return None;
    }
    Some(DiscoveredDevice {
        id: reply.id,
        name: sanitize_name(&reply.name),
        version: reply.version,
        addr: SocketAddr::new(from, reply.port),
        fingerprint: reply.fingerprint.to_ascii_lowercase(),
        last_seen: Instant::now(),
        transport: Transport::of(from),
    })
}

/// Discover FileDrop devices over a tailnet.
///
/// Broadcast does not cross Tailscale, so every online peer reported by the
/// local daemon (plus any manually configured peer) receives a unicast probe on
/// the discovery port and answers with its advertisement. That reply carries the
/// certificate fingerprint, so the normal pinned-TLS flow works unchanged.
pub async fn run_tailnet_prober(
    board: Arc<DiscoveryBoard>,
    discovery_port: u16,
    manual_peers: Vec<String>,
    shutdown: Arc<AtomicBool>,
) -> Result<()> {
    let socket = UdpSocket::bind(("0.0.0.0", 0)).await?;
    let mut buffer = [0u8; MAX_PACKET];
    let mut targets: Vec<SocketAddr> = Vec::new();
    let mut last_refresh: Option<Instant> = None;
    while !shutdown.load(Ordering::Relaxed) {
        if last_refresh.is_none_or(|t| t.elapsed() >= TAILNET_REFRESH) {
            targets.clear();
            let state = crate::network::tailscale::detect();
            for peer in state.reachable_peers() {
                if let Some(ip) = peer.primary_ip() {
                    targets.push(SocketAddr::new(ip, discovery_port));
                }
            }
            for entry in &manual_peers {
                match crate::network::tailscale::resolve_peer(entry, discovery_port) {
                    Ok(addrs) => targets.extend(addrs),
                    Err(err) => {
                        tracing::warn!(peer = %entry, error = %err, "manual tailnet peer unusable")
                    }
                }
            }
            targets.dedup();
            last_refresh = Some(Instant::now());
        }
        for target in &targets {
            let _ = socket.send_to(DISCOVERY_MAGIC.as_bytes(), target).await;
        }
        let deadline = Instant::now() + TAILNET_REPLY_WINDOW;
        while Instant::now() < deadline {
            let remaining = deadline.saturating_duration_since(Instant::now());
            match tokio::time::timeout(remaining, socket.recv_from(&mut buffer)).await {
                Ok(Ok((len, from))) => {
                    if let Some(device) = parse_reply(&buffer[..len], from.ip()) {
                        board.upsert(device);
                    }
                }
                _ => break,
            }
        }
        board.prune();
        tokio::time::sleep(TAILNET_PROBE_INTERVAL).await;
    }
    Ok(())
}

fn sanitize_name(name: &str) -> String {
    let cleaned: String = name.chars().filter(|c| !c.is_control()).take(64).collect();
    if cleaned.trim().is_empty() {
        "FileDrop device".to_string()
    } else {
        cleaned.trim().to_string()
    }
}

/// Broadcast addresses for the usable LAN interfaces, plus the limited
/// broadcast address as a fallback. Virtual adapters (VirtualBox host-only,
/// Docker bridges, hypervisor switches) are skipped: their broadcasts reach no
/// other device and only add noise.
pub fn broadcast_targets(port: u16) -> Vec<SocketAddr> {
    let usable = crate::network::interfaces::lan_ipv4();
    let mut targets = Vec::new();
    if let Ok(interfaces) = if_addrs::get_if_addrs() {
        for interface in interfaces {
            if let if_addrs::IfAddr::V4(v4) = interface.addr {
                if !usable.contains(&v4.ip) {
                    continue;
                }
                if let Some(broadcast) = v4.broadcast {
                    targets.push(SocketAddr::new(IpAddr::V4(broadcast), port));
                }
            }
        }
    }
    let limited = SocketAddr::new(IpAddr::V4(std::net::Ipv4Addr::BROADCAST), port);
    if !targets.contains(&limited) {
        targets.push(limited);
    }
    targets
}

pub fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn board_ignores_local_device_and_sorts() {
        let board = DiscoveryBoard::new("me");
        board.upsert(DiscoveredDevice {
            id: "me".into(),
            name: "Self".into(),
            version: "1".into(),
            addr: "127.0.0.1:1".parse().unwrap(),
            fingerprint: "a".repeat(64),
            last_seen: Instant::now(),
            transport: Transport::Lan,
        });
        board.upsert(DiscoveredDevice {
            id: "b".into(),
            name: "zebra".into(),
            version: "1".into(),
            addr: "192.168.1.5:1".parse().unwrap(),
            fingerprint: "b".repeat(64),
            last_seen: Instant::now(),
            transport: Transport::Lan,
        });
        board.upsert(DiscoveredDevice {
            id: "a".into(),
            name: "Apple".into(),
            version: "1".into(),
            addr: "192.168.1.6:1".parse().unwrap(),
            fingerprint: "c".repeat(64),
            last_seen: Instant::now(),
            transport: Transport::Lan,
        });
        let list = board.snapshot();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].name, "Apple");
        assert_eq!(list[1].name, "zebra");
    }

    #[test]
    fn replies_over_a_tailnet_address_are_labelled_as_tailscale() {
        let payload = br#"{"id":"dev-1","name":"desktop","port":45998,
            "fingerprint":"6a003cb8c95a2cda771348ec08245cb02f30bd73f19a6ab4ab0cc41cad220806"}"#;
        let lan = parse_reply(payload, "192.168.1.20".parse().unwrap()).unwrap();
        assert_eq!(lan.transport, Transport::Lan);
        let tailnet = parse_reply(payload, "100.101.7.9".parse().unwrap()).unwrap();
        assert_eq!(tailnet.transport, Transport::Tailscale);
        assert!(tailnet.one_line().contains("Tailscale"));
    }

    #[test]
    fn malformed_replies_are_ignored() {
        assert!(parse_reply(b"{}", "192.168.1.20".parse().unwrap()).is_none());
        let bad_pin = br#"{"id":"x","name":"y","port":1,"fingerprint":"zz"}"#;
        assert!(parse_reply(bad_pin, "192.168.1.20".parse().unwrap()).is_none());
    }

    #[test]
    fn names_are_sanitized() {
        assert_eq!(sanitize_name("  laptop\u{1b}[31m "), "laptop[31m");
        assert_eq!(sanitize_name("\u{7}"), "FileDrop device");
    }

    /// Android clients serialized without `encodeDefaults` omit `magic`,
    /// `version` and `requires_approval`. Such replies must still parse, or the
    /// phone never shows up in a scan.
    #[test]
    fn parses_reply_with_omitted_default_fields() {
        let payload = r#"{"id":"a53e8b13-f0ce-4091-b031-076fdfcbd17c",
            "name":"Android device (FileDrop)","port":45998,
            "fingerprint":"6a003cb8c95a2cda771348ec08245cb02f30bd73f19a6ab4ab0cc41cad220806"}"#;
        let reply: DiscoveryReply = serde_json::from_str(payload).unwrap();
        assert_eq!(reply.magic, DISCOVERY_REPLY_MAGIC);
        assert_eq!(reply.version, crate::network::protocol::PROTOCOL_VERSION);
        assert!(reply.requires_approval);
        assert_eq!(reply.port, 45998);
        assert_eq!(reply.fingerprint.len(), 64);
    }
}
