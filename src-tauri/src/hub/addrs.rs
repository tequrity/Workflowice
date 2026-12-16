//! PC addresses for the QR code: home and office networks, tunnels (WireGuard, OpenVPN, Tailscale) and ones entered
//! manually. Virtual bridges of containers and virtual machines are skipped: the phone can't reach them, and every
//! extra address in the QR means extra seconds of waiting while the client tries them.

use crate::tr;
use std::net::{IpAddr, Ipv4Addr};

use crate::error::{AppError, AppResult};

/// How many addresses can be entered manually (together with automatic ones in the QR — at most 16, as the client
/// accepts).
pub const MAX_MANUAL: usize = 8;
const MAX_TOTAL: usize = 16;

fn starts(name: &str, prefixes: &[&str]) -> bool {
    let n = name.to_ascii_lowercase();
    prefixes.iter().any(|p| n.starts_with(p))
}

/// Tunnel: take the address even if it is not from a private range (the node filter checks that anyway).
pub fn is_tunnel(name: &str) -> bool {
    starts(
        name,
        &[
            "wg",
            "tun",
            "tailscale",
            "zt",
            "wireguard",
            "openvpn",
            "nordlynx",
        ],
    )
}

/// Container and virtual machine bridges (Docker, Podman, libvirt, LXC, VirtualBox, VMware, Hyper-V/WSL).
pub fn is_virtual(name: &str) -> bool {
    starts(
        name,
        &[
            "docker",
            "br-",
            "veth",
            "virbr",
            "lxc",
            "lxd",
            "podman",
            "cni",
            "flannel",
            "vboxnet",
            "vmnet",
            "vethernet",
            "vmware",
            "virtualbox",
        ],
    )
}

/// The address is fit for the QR: a private network or CGNAT (100.64/10 — Tailscale), not loopback and not link-local
/// (169.254 — no DHCP, the phone won't get there).
pub fn usable(ip: Ipv4Addr, iface: &str) -> bool {
    if ip.is_loopback() || ip.is_link_local() || ip.is_unspecified() || ip.is_multicast() {
        return false;
    }
    is_tunnel(iface) || workflowice_sync::private_peer(IpAddr::V4(ip))
}

/// Addresses of the PC's interfaces: regular networks first, then tunnels; no duplicates.
pub fn local() -> Vec<Ipv4Addr> {
    let Ok(list) = if_addrs::get_if_addrs() else {
        return Vec::new();
    };
    pick(
        list.into_iter()
            .filter(|i| !i.is_loopback())
            .filter_map(|i| match i.addr {
                if_addrs::IfAddr::V4(v4) => Some((i.name, v4.ip)),
                _ => None,
            }),
    )
}

pub fn pick(list: impl IntoIterator<Item = (String, Ipv4Addr)>) -> Vec<Ipv4Addr> {
    let (mut lan, mut tun) = (Vec::new(), Vec::new());
    for (name, ip) in list {
        if is_virtual(&name) || !usable(ip, &name) {
            continue;
        }
        let to = if is_tunnel(&name) { &mut tun } else { &mut lan };
        if !to.contains(&ip) {
            to.push(ip);
        }
    }
    lan.extend(tun);
    lan.dedup();
    lan
}

/// A manually entered address: an IP and, if the external port differs (router port forwarding, tunnel), its own port.
/// `None` means the node port, which the address follows even if it changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Manual {
    pub ip: IpAddr,
    pub port: Option<u16>,
}

impl std::fmt::Display for Manual {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.port {
            Some(p) => write!(f, "{}", std::net::SocketAddr::new(self.ip, p)),
            None => write!(f, "{}", self.ip),
        }
    }
}

impl Manual {
    /// As stored in `hub.db` and shown in the card. Records written by 0.44 hold only the IP.
    pub fn from_stored(s: &str) -> Option<Self> {
        if let Ok(ip) = s.parse::<IpAddr>() {
            return Some(Self { ip, port: None });
        }
        let sa: std::net::SocketAddr = s.parse().ok()?;
        (sa.port() != 0).then_some(Self {
            ip: sa.ip(),
            port: Some(sa.port()),
        })
    }
}

/// A manually entered address: IP or `IP:port`. A port equal to the node port is not stored separately
/// (the address follows the node); any other is the external port of a port forward or tunnel.
pub fn parse_manual(s: &str, port: u16) -> AppResult<Manual> {
    let s = s.trim();
    let bad = || AppError::Invalid(tr!(NotAnAddress, s = s, port = port));
    let m = match s.parse::<IpAddr>() {
        Ok(ip) => Manual { ip, port: None },
        Err(_) => {
            let sa: std::net::SocketAddr = s.parse().map_err(|_| bad())?;
            if sa.port() == 0 {
                return Err(bad());
            }
            Manual {
                ip: sa.ip(),
                port: (sa.port() != port).then_some(sa.port()),
            }
        }
    };
    if m.ip.is_unspecified() || m.ip.is_multicast() {
        return Err(bad());
    }
    Ok(m)
}

/// Address list for the QR and for `/v1/hub`, up to 16: first all with the node port (manual, then discovered), then
/// manual ones with another port. The order matters for 0.44 phones, which use the port of the first address.
pub fn for_qr(manual: &[Manual], auto: &[Ipv4Addr], port: u16) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let own = manual
        .iter()
        .filter(|m| m.port.is_none())
        .map(|m| std::net::SocketAddr::new(m.ip, port))
        .chain(
            auto.iter()
                .map(|a| std::net::SocketAddr::new(IpAddr::V4(*a), port)),
        );
    let other = manual
        .iter()
        .filter_map(|m| m.port.map(|p| std::net::SocketAddr::new(m.ip, p)));
    for sa in own.chain(other) {
        let s = sa.to_string();
        if !out.contains(&s) && out.len() < MAX_TOTAL {
            out.push(s);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> Ipv4Addr {
        s.parse().unwrap()
    }

    #[test]
    fn lan_first_then_tunnels_without_container_bridges_or_public_addresses() {
        let got = pick([
            ("docker0".to_string(), ip("172.17.0.1")),
            ("tailscale0".to_string(), ip("100.101.1.2")),
            ("wlp2s0".to_string(), ip("192.168.1.20")),
            ("br-1a2b".to_string(), ip("172.18.0.1")),
            ("enp3s0".to_string(), ip("8.8.4.4")),
            ("wg0".to_string(), ip("10.8.0.2")),
            ("eth0".to_string(), ip("169.254.3.3")),
            ("vEthernet (WSL)".to_string(), ip("172.29.0.1")),
            ("Ethernet".to_string(), ip("10.0.0.5")),
        ]);
        assert_eq!(
            got,
            vec![
                ip("192.168.1.20"),
                ip("10.0.0.5"),
                ip("100.101.1.2"),
                ip("10.8.0.2")
            ]
        );
    }

    fn m(s: &str) -> Manual {
        Manual::from_stored(s).unwrap()
    }

    #[test]
    fn a_manual_address_keeps_its_own_port_only_when_it_differs_from_the_node() {
        assert_eq!(parse_manual(" 10.8.0.2 ", 41000).unwrap(), m("10.8.0.2"));
        assert_eq!(
            parse_manual("10.8.0.2:41000", 41000).unwrap(),
            m("10.8.0.2")
        );
        assert_eq!(
            parse_manual("10.8.0.2:443", 41000).unwrap(),
            m("10.8.0.2:443")
        );
        assert_eq!(m("10.8.0.2:443").to_string(), "10.8.0.2:443");
        assert!(parse_manual("10.8.0.2:0", 41000).is_err());
        assert!(parse_manual("pc.example.test", 41000).is_err());
        assert!(parse_manual("0.0.0.0", 41000).is_err());
    }

    #[test]
    fn the_qr_list_puts_manual_first_and_has_no_repeats() {
        let list = for_qr(
            &[m("10.9.0.7:443"), m("10.8.0.2")],
            &[ip("192.168.1.20"), ip("10.8.0.2")],
            41000,
        );
        assert_eq!(
            list,
            vec!["10.8.0.2:41000", "192.168.1.20:41000", "10.9.0.7:443"],
            "other port goes last: 0.44 phones use the port of the first address"
        );
    }
}
