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
const RECV_TIMEOUT: Duration = Duration::from_millis(400);
const MAX_PACKET: usize = 4096;

#[derive(Debug, Clone)]
pub struct DiscoveredDevice {
    pub id: String,
    pub name: String,
    pub version: String,
    pub addr: SocketAddr,
    pub fingerprint: String,
    pub last_seen: Instant,
}

impl DiscoveredDevice {
    pub fn display_name(&self) -> String {
        format!("{} ({})", self.name, self.addr.ip())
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
                let Ok(reply) = serde_json::from_slice::<DiscoveryReply>(&buffer[..len]) else {
                    continue;
                };
                if reply.magic != DISCOVERY_REPLY_MAGIC
                    || reply.id.is_empty()
                    || reply.port == 0
                    || reply.fingerprint.len() != 64
                    || !reply.fingerprint.bytes().all(|b| b.is_ascii_hexdigit())
                {
                    continue;
                }
                board.upsert(DiscoveredDevice {
                    id: reply.id,
                    name: sanitize_name(&reply.name),
                    version: reply.version,
                    addr: SocketAddr::new(from.ip(), reply.port),
                    fingerprint: reply.fingerprint.to_ascii_lowercase(),
                    last_seen: Instant::now(),
                });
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

fn sanitize_name(name: &str) -> String {
    let cleaned: String = name.chars().filter(|c| !c.is_control()).take(64).collect();
    if cleaned.trim().is_empty() {
        "FileDrop device".to_string()
    } else {
        cleaned.trim().to_string()
    }
}

/// Broadcast addresses for every usable IPv4 interface, plus the limited
/// broadcast address as a fallback.
pub fn broadcast_targets(port: u16) -> Vec<SocketAddr> {
    let mut targets = Vec::new();
    if let Ok(interfaces) = if_addrs::get_if_addrs() {
        for interface in interfaces {
            if let if_addrs::IfAddr::V4(v4) = interface.addr {
                if v4.ip.is_loopback() {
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
        });
        board.upsert(DiscoveredDevice {
            id: "b".into(),
            name: "zebra".into(),
            version: "1".into(),
            addr: "192.168.1.5:1".parse().unwrap(),
            fingerprint: "b".repeat(64),
            last_seen: Instant::now(),
        });
        board.upsert(DiscoveredDevice {
            id: "a".into(),
            name: "Apple".into(),
            version: "1".into(),
            addr: "192.168.1.6:1".parse().unwrap(),
            fingerprint: "c".repeat(64),
            last_seen: Instant::now(),
        });
        let list = board.snapshot();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].name, "Apple");
        assert_eq!(list[1].name, "zebra");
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
