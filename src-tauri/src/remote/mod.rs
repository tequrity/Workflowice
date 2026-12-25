//! Remote Flow: working with the agents of one computer from a phone or from another computer. The transport is in
//! `workflowice_direct::remote`; here is what goes over it ([`wire`]), the computer that lets others in ([`host`]) and
//! the device that calls ([`client`]).
//!
//! "Control" is as good as a shell, so the host trusts nothing it is sent: every operation is checked there against its
//! own table of devices (`store::remote`), and the page of the app can grant nothing by itself — only answer a request
//! the host holds.

pub mod client;
pub mod client_commands;
pub mod confirm;
#[cfg(desktop)]
pub mod host;
#[cfg(desktop)]
pub mod host_commands;
pub mod pair;
pub mod presence;
pub mod wire;

use std::net::IpAddr;

/// Only home and office networks and VPNs. The same rule as `workflowice_sync::private_peer`, which doesn't exist on
/// Android; a test keeps them equal.
pub fn private(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(v4) => {
            let [a, b, ..] = v4.octets();
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                // CGNAT, where Tailscale lives.
                || (a == 100 && (64..128).contains(&b))
        }
        IpAddr::V6(v6) => {
            let first = v6.segments()[0];
            v6.is_loopback() || first & 0xfe00 == 0xfc00 || first & 0xffc0 == 0xfe80
        }
    }
}

#[cfg(all(test, desktop))]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_judged_as_the_sync_node_judges_them() {
        let mut ips: Vec<IpAddr> = [
            "::1",
            "::",
            "fc00::1",
            "fdff::1",
            "fe80::1",
            "febf::1",
            "fec0::1",
            "2001:db8::1",
            "ff02::1",
            "::ffff:192.168.1.2",
            "::ffff:8.8.8.8",
            "0.0.0.0",
            "255.255.255.255",
        ]
        .iter()
        .map(|s| s.parse().unwrap())
        .collect();
        for a in 0..=255u8 {
            for b in 0..=255u8 {
                ips.push([a, b, 1, 1].into());
            }
        }
        for ip in ips {
            assert_eq!(private(ip), workflowice_sync::private_peer(ip), "{ip}");
        }
        assert!(!private("8.8.8.8".parse().unwrap()));
    }
}
