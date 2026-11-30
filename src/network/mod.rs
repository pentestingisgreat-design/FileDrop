//! Local network transport: discovery, TLS, client and server.

pub mod client;
pub mod discovery;
pub mod interfaces;
pub mod protocol;
pub mod server;
pub mod tailscale;
pub mod tls;

use std::net::IpAddr;

use crate::error::Result;
pub use client::TransferClient;
pub use discovery::{DiscoveredDevice, DiscoveryBoard, Transport};
pub use interfaces::select_bind_ip;
pub use protocol::{DiscoveryReply, PROTOCOL_VERSION};
pub use server::{start_server, start_server_multi, ReceiverState, RunningServer};
pub use tailscale::{TailnetPeer, TailscaleState};
pub use tls::{load_or_create_identity, pinned_client_config, server_config, TlsIdentity};

/// Every address the transfer server should listen on.
///
/// All usable LAN addresses are bound, best first, so a machine with both Wi-Fi
/// and Ethernet (or a leftover virtual adapter) accepts connections through the
/// interface the other device can actually reach. Tailscale addresses are added
/// when enabled, and loopback is always included last so transfers between two
/// processes on the same machine work.
///
/// The first entry is the primary address shown in the UI.
pub fn bind_ips(interface: Option<&str>, include_tailscale: bool) -> Result<Vec<IpAddr>> {
    let lan: Vec<IpAddr> = if interface.is_some() {
        vec![select_bind_ip(interface)?]
    } else {
        interfaces::lan_ipv4().into_iter().map(IpAddr::V4).collect()
    };
    let mut ips = lan;
    if include_tailscale {
        for ip in tailscale::local_tailnet_ips() {
            if !ips.contains(&ip) {
                ips.push(ip);
            }
        }
    }
    let loopback = IpAddr::V4(std::net::Ipv4Addr::LOCALHOST);
    if !ips.contains(&loopback) {
        ips.push(loopback);
    }
    Ok(ips)
}

/// True when the selected address is loopback (offline / local only).
pub fn is_loopback(ip: IpAddr) -> bool {
    ip.is_loopback()
}
