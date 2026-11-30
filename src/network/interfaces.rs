//! Which local addresses FileDrop may listen on and advertise.
//!
//! A machine can have several IPv4 addresses at once — Wi-Fi, Ethernet,
//! VirtualBox host-only, Docker bridges, VPN tunnels. Windows tends to
//! enumerate virtual adapters first, so "first private address wins" is not
//! good enough: it can bind the receiver to an adapter no phone can reach.
//!
//! Selection is therefore ranked:
//!   1. interfaces that carry a default route (a real network with a gateway),
//!   2. interfaces whose name does not look like a virtual adapter,
//!   3. everything else, used only when nothing better exists.
//!
//! VirtualBox host-only networks, Docker bridges and hypervisor switches are
//! recognised by name and by their well-known subnets, but a matching subnet
//! that does have a gateway is treated as a real network (someone can genuinely
//! run a LAN on 192.168.56.0/24).

use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr};

use crate::error::{Error, Result};
use crate::security::paths::is_local_ip;

/// One usable IPv4 address with the facts needed to rank it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalInterface {
    pub name: String,
    pub ip: Ipv4Addr,
    /// The interface carries an IPv4 default route.
    pub has_gateway: bool,
}

impl LocalInterface {
    pub fn new(name: impl Into<String>, ip: Ipv4Addr, has_gateway: bool) -> Self {
        Self {
            name: name.into(),
            ip,
            has_gateway,
        }
    }

    pub fn is_virtual(&self) -> bool {
        is_virtual_interface(&self.name, self.ip, self.has_gateway)
    }
}

/// Addresses that should be bound and advertised, best first.
///
/// When a real LAN interface exists, virtual adapters are dropped entirely:
/// advertising a host-only address makes a phone dial into a network that only
/// exists inside this machine.
pub fn usable_lan() -> Vec<LocalInterface> {
    let raw = enumerate();
    rank(raw)
}

/// Just the addresses, best first.
pub fn lan_ipv4() -> Vec<Ipv4Addr> {
    usable_lan().into_iter().map(|iface| iface.ip).collect()
}

/// The address the receiver should treat as its primary LAN address.
///
/// A configured interface name bypasses ranking: the user asked for that
/// adapter, so it is used if it has a private IPv4 address.
pub fn select_bind_ip(interface: Option<&str>) -> Result<IpAddr> {
    let all = enumerate();
    if let Some(name) = interface {
        let wanted = name.trim();
        if let Some(found) = all
            .iter()
            .find(|iface| iface.name.eq_ignore_ascii_case(wanted))
        {
            return Ok(IpAddr::V4(found.ip));
        }
        let available = all
            .iter()
            .map(|iface| format!("{}={}", iface.name, iface.ip))
            .collect::<Vec<_>>()
            .join(", ");
        let available = if available.is_empty() {
            "none".to_string()
        } else {
            available
        };
        return Err(Error::config(format!(
            "interface '{name}' does not exist or has no private IPv4 address (available: {available})"
        )));
    }
    if let Some(best) = rank(all).first() {
        return Ok(IpAddr::V4(best.ip));
    }
    Ok(IpAddr::V4(Ipv4Addr::LOCALHOST))
}

/// Collect every private IPv4 address with its interface name and whether that
/// interface owns the default route.
fn enumerate() -> Vec<LocalInterface> {
    let gateways = gateway_ips();
    let Ok(interfaces) = if_addrs::get_if_addrs() else {
        return Vec::new();
    };
    let mut seen = HashSet::new();
    let mut list = Vec::new();
    for iface in interfaces {
        let if_addrs::IfAddr::V4(v4) = iface.addr else {
            continue;
        };
        if v4.ip.is_loopback() || v4.ip.is_link_local() || !is_local_ip(IpAddr::V4(v4.ip)) {
            continue;
        }
        if crate::security::paths::is_tailnet_ip(IpAddr::V4(v4.ip)) {
            continue;
        }
        if !seen.insert(v4.ip) {
            continue;
        }
        list.push(LocalInterface::new(
            iface.name,
            v4.ip,
            gateways.contains(&v4.ip),
        ));
    }
    list
}

/// Drop virtual adapters when a real one exists, then sort by usefulness.
fn rank(mut list: Vec<LocalInterface>) -> Vec<LocalInterface> {
    list.sort_by(|a, b| score(b).cmp(&score(a)).then_with(|| a.ip.cmp(&b.ip)));
    let has_real = list.iter().any(|iface| !iface.is_virtual());
    if has_real {
        list.retain(|iface| !iface.is_virtual());
    }
    list
}

fn score(iface: &LocalInterface) -> i32 {
    let mut score = 0;
    if iface.has_gateway {
        score += 1_000;
    }
    if !iface.is_virtual() {
        score += 500;
    }
    let name = iface.name.to_ascii_lowercase();
    if ["wi-fi", "wifi", "wlan", "wireless"]
        .iter()
        .any(|hint| name.contains(hint))
    {
        score += 100;
    } else if ["ethernet", "eth", "en"]
        .iter()
        .any(|hint| name.contains(hint))
    {
        score += 50;
    }
    score
}

/// True for adapter names and subnets that belong to a virtual network rather
/// than to the LAN this machine shares with other devices.
pub fn is_virtual_interface(name: &str, ip: Ipv4Addr, has_gateway: bool) -> bool {
    let lower = name.to_ascii_lowercase();
    const VIRTUAL_NAMES: [&str; 16] = [
        "vbox",
        "virtualbox",
        "vmware",
        "vmnet",
        "vethernet",
        "hyper-v",
        "docker",
        "br-",
        "veth",
        "virbr",
        "tap",
        "tun",
        "npcap",
        "loopback",
        "hamachi",
        "zerotier",
    ];
    if VIRTUAL_NAMES.iter().any(|hint| lower.contains(hint)) {
        return true;
    }
    if has_gateway {
        // A gateway means traffic actually leaves this machine through it.
        return false;
    }
    virtual_subnet(ip)
}

/// Host-only / bridge subnets that are on-link but have no gateway: VirtualBox,
/// Docker, libvirt, hypervisor default switches and the QEMU NAT network.
fn virtual_subnet(ip: Ipv4Addr) -> bool {
    let octets = ip.octets();
    if octets[0] == 169 && octets[1] == 254 {
        return true;
    }
    if octets[0] == 192 && octets[1] == 168 {
        let third = octets[2];
        if third == 56 || third == 99 || third == 122 {
            return true;
        }
    }
    if octets[0] == 10 && octets[1] == 0 && octets[2] == 2 {
        return true;
    }
    octets[0] == 172 && (17..=31).contains(&octets[1])
}

/// IPv4 addresses of interfaces that own a default route.
fn gateway_ips() -> HashSet<Ipv4Addr> {
    platform_gateway_ips()
}

#[cfg(target_os = "linux")]
fn platform_gateway_ips() -> HashSet<Ipv4Addr> {
    let Ok(table) = std::fs::read_to_string("/proc/net/route") else {
        return HashSet::new();
    };
    let names = parse_proc_net_route(&table);
    let Ok(interfaces) = if_addrs::get_if_addrs() else {
        return HashSet::new();
    };
    interfaces
        .into_iter()
        .filter_map(|iface| match iface.addr {
            if_addrs::IfAddr::V4(v4) if names.contains(&iface.name) => Some(v4.ip),
            _ => None,
        })
        .collect()
}

#[cfg(windows)]
fn platform_gateway_ips() -> HashSet<Ipv4Addr> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let output = std::process::Command::new("route")
        .args(["print", "-4"])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    match output {
        Ok(output) if output.status.success() => {
            parse_route_print(&String::from_utf8_lossy(&output.stdout))
        }
        _ => HashSet::new(),
    }
}

#[cfg(target_os = "macos")]
fn platform_gateway_ips() -> HashSet<Ipv4Addr> {
    let Ok(output) = std::process::Command::new("route")
        .args(["-n", "get", "default"])
        .output()
    else {
        return HashSet::new();
    };
    let Some(name) = parse_route_get_default(&String::from_utf8_lossy(&output.stdout)) else {
        return HashSet::new();
    };
    let Ok(interfaces) = if_addrs::get_if_addrs() else {
        return HashSet::new();
    };
    interfaces
        .into_iter()
        .filter_map(|iface| match iface.addr {
            if_addrs::IfAddr::V4(v4) if iface.name == name => Some(v4.ip),
            _ => None,
        })
        .collect()
}

#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
fn platform_gateway_ips() -> HashSet<Ipv4Addr> {
    HashSet::new()
}

/// Parse `/proc/net/route`, returning interfaces with a default route.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn parse_proc_net_route(table: &str) -> HashSet<String> {
    let mut names = HashSet::new();
    for line in table.lines().skip(1) {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 3 {
            continue;
        }
        if fields[1] == "00000000" && fields[2] != "00000000" {
            names.insert(fields[0].to_string());
        }
    }
    names
}

/// Parse `route print -4`, returning the interface address of every IPv4
/// default route. Active routes look like:
///
/// ```text
/// Network Destination        Netmask          Gateway       Interface  Metric
///           0.0.0.0          0.0.0.0     192.168.10.1     192.168.10.11     55
/// ```
#[cfg_attr(not(windows), allow(dead_code))]
pub fn parse_route_print(output: &str) -> HashSet<Ipv4Addr> {
    let mut ips = HashSet::new();
    for line in output.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 4 {
            continue;
        }
        if fields[0] != "0.0.0.0" || fields[1] != "0.0.0.0" {
            continue;
        }
        if fields[2] == "0.0.0.0" {
            continue;
        }
        if let Ok(ip) = fields[3].parse::<Ipv4Addr>() {
            ips.insert(ip);
        }
    }
    ips
}

/// Parse the `interface:` line of `route -n get default` (macOS/BSD).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn parse_route_get_default(output: &str) -> Option<String> {
    output.lines().find_map(|line| {
        line.trim()
            .strip_prefix("interface:")
            .map(|name| name.trim().to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn iface(name: &str, ip: &str, has_gateway: bool) -> LocalInterface {
        LocalInterface::new(name, ip.parse().unwrap(), has_gateway)
    }

    /// The configuration reported from the Windows machine: Wi-Fi reaches the
    /// LAN, VirtualBox host-only does not.
    fn regression_set() -> Vec<LocalInterface> {
        vec![
            iface("Ethernet 2", "192.168.56.1", false),
            iface("WiFi", "192.168.10.11", true),
        ]
    }

    #[test]
    fn virtualbox_host_only_is_not_chosen() {
        let ranked = rank(regression_set());
        assert_eq!(ranked.len(), 1);
        assert_eq!(ranked[0].ip, "192.168.10.11".parse::<Ipv4Addr>().unwrap());
    }

    #[test]
    fn ranking_ignores_enumeration_order() {
        let mut reversed = regression_set();
        reversed.reverse();
        assert_eq!(rank(reversed)[0].ip.to_string(), "192.168.10.11");
    }

    #[test]
    fn gateway_wins_between_real_interfaces() {
        let ranked = rank(vec![
            iface("Ethernet", "192.168.1.20", false),
            iface("WiFi", "192.168.10.11", true),
        ]);
        assert_eq!(ranked[0].ip.to_string(), "192.168.10.11");
        assert_eq!(ranked.len(), 2);
    }

    #[test]
    fn virtual_adapter_is_kept_when_it_is_all_there_is() {
        let ranked = rank(vec![iface("Ethernet 2", "192.168.56.1", false)]);
        assert_eq!(ranked.len(), 1);
        assert_eq!(ranked[0].ip.to_string(), "192.168.56.1");
    }

    #[test]
    fn real_lan_on_a_virtualbox_subnet_is_not_discarded() {
        let ranked = rank(vec![iface("Ethernet", "192.168.56.20", true)]);
        assert_eq!(ranked.len(), 1);
        assert!(!ranked[0].is_virtual());
    }

    #[test]
    fn known_virtual_names_and_subnets_are_recognised() {
        for (name, ip, gateway) in [
            ("vEthernet (Default Switch)", "172.20.16.1", false),
            ("VirtualBox Host-Only Network", "192.168.56.1", false),
            ("docker0", "172.17.0.1", false),
            ("br-1c2d3e", "172.18.0.1", false),
            ("virbr0", "192.168.122.1", false),
            ("Ethernet 3", "10.0.2.15", false),
        ] {
            assert!(
                is_virtual_interface(name, ip.parse().unwrap(), gateway),
                "{name} / {ip} should be virtual"
            );
        }
        for (name, ip) in [("WiFi", "192.168.10.11"), ("Ethernet", "10.1.2.3")] {
            assert!(
                !is_virtual_interface(name, ip.parse().unwrap(), true),
                "{name} / {ip} should be real"
            );
        }
    }

    #[test]
    fn route_print_parser_finds_default_route_interface() {
        let output = "\
===========================================================================
Interface List
 19...00 50 56 c0 00 08 ......VirtualBox Host-Only Ethernet Adapter
  9...3c 58 0d 4a 11 22 ......Intel(R) Wi-Fi 6 AX201 160MHz
===========================================================================

IPv4 Route Table
===========================================================================
Active Routes:
Network Destination        Netmask          Gateway       Interface  Metric
          0.0.0.0          0.0.0.0     192.168.10.1     192.168.10.11     55
        127.0.0.0        255.0.0.0         On-link         127.0.0.1    331
     192.168.10.0    255.255.255.0         On-link      192.168.10.11    311
     192.168.56.0    255.255.255.0         On-link      192.168.56.1    281
===========================================================================
Persistent Routes:
  None
";
        let gateways = parse_route_print(output);
        assert_eq!(gateways.len(), 1);
        assert!(gateways.contains(&"192.168.10.11".parse::<Ipv4Addr>().unwrap()));
        assert!(!gateways.contains(&"192.168.56.1".parse::<Ipv4Addr>().unwrap()));
    }

    #[test]
    fn proc_net_route_parser_finds_default_route_interface() {
        let table = "\
Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT
wlp3s0\t00000000\t0101A8C0\t0003\t0\t0\t600\t00000000\t0\t0\t0
wlp3s0\t0001A8C0\t00000000\t0001\t0\t0\t600\t00FFFFFF\t0\t0\t0
docker0\t000011AC\t00000000\t0001\t0\t0\t0\t0000FFFF\t0\t0\t0
";
        let names = parse_proc_net_route(table);
        assert_eq!(names.len(), 1);
        assert!(names.contains("wlp3s0"));
    }

    #[test]
    fn route_get_default_parser_reads_interface_name() {
        let output = "\
   route to: default
destination: default
       mask: default
    gateway: 192.168.1.1
  interface: en0
      flags: <UP,GATEWAY,DONE,STATIC,PRCLONING,GLOBAL>
";
        assert_eq!(parse_route_get_default(output).as_deref(), Some("en0"));
        assert!(parse_route_get_default("no route here").is_none());
    }

    #[test]
    fn scoring_prefers_wifi_over_unknown_real_adapter() {
        let ranked = rank(vec![
            iface("Ethernet", "10.0.0.5", true),
            iface("Wi-Fi", "10.0.0.6", true),
        ]);
        assert_eq!(ranked[0].name, "Wi-Fi");
    }
}
