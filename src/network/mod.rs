//! Local network transport: discovery, TLS, client and server.

pub mod client;
pub mod discovery;
pub mod protocol;
pub mod server;
pub mod tailscale;
pub mod tls;

use std::net::{IpAddr, Ipv4Addr};

use crate::error::{Error, Result};
pub use client::TransferClient;
pub use discovery::{DiscoveredDevice, DiscoveryBoard, Transport};
pub use protocol::{DiscoveryReply, PROTOCOL_VERSION};
pub use server::{start_server, start_server_multi, ReceiverState, RunningServer};
pub use tailscale::{TailnetPeer, TailscaleState};
pub use tls::{load_or_create_identity, pinned_client_config, server_config, TlsIdentity};

/// Pick the address the transfer server should bind to.
///
/// When an interface name is configured it must exist and have a private IPv4
/// address. Otherwise the first non-loopback private IPv4 interface is used,
/// falling back to loopback so the application still starts on an offline
/// machine.
pub fn select_bind_ip(interface: Option<&str>) -> Result<IpAddr> {
    let interfaces = if_addrs::get_if_addrs()
        .map_err(|e| Error::network(format!("cannot enumerate network interfaces: {e}")))?;
    if let Some(name) = interface {
        for iface in &interfaces {
            if iface.name != name {
                continue;
            }
            if let if_addrs::IfAddr::V4(v4) = &iface.addr {
                if v4.ip.is_loopback() {
                    continue;
                }
                if crate::security::paths::is_local_ip(IpAddr::V4(v4.ip)) {
                    return Ok(IpAddr::V4(v4.ip));
                }
            }
        }
        return Err(Error::config(format!(
            "interface '{name}' does not exist or has no private IPv4 address"
        )));
    }
    for iface in &interfaces {
        if let if_addrs::IfAddr::V4(v4) = &iface.addr {
            if !v4.ip.is_loopback()
                && v4.ip.is_private()
                && crate::security::paths::is_local_ip(IpAddr::V4(v4.ip))
            {
                return Ok(IpAddr::V4(v4.ip));
            }
        }
    }
    Ok(IpAddr::V4(Ipv4Addr::LOCALHOST))
}

/// Every address the transfer server should listen on.
///
/// The first entry is the LAN address used for discovery advertisements. When
/// Tailscale is active its address is added, so a sender on the tailnet reaches
/// the same device, same sessions and same pairing code without any extra
/// configuration. Additional addresses are best effort.
pub fn bind_ips(interface: Option<&str>, include_tailscale: bool) -> Result<Vec<IpAddr>> {
    let primary = select_bind_ip(interface)?;
    let mut ips = vec![primary];
    if include_tailscale {
        for ip in tailscale::local_tailnet_ips() {
            if !ips.contains(&ip) {
                ips.push(ip);
            }
        }
    }
    Ok(ips)
}

/// True when the selected address is loopback (offline / local only).
pub fn is_loopback(ip: IpAddr) -> bool {
    ip.is_loopback()
}
