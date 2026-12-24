//! The packet a computer announces itself with: sealed with the group key, so a stranger on the network learns neither
//! who is there nor the key, and signed by the computer itself, because the group key is shared.
//!
//! The signature covers the computer's own addresses. A recorded beacon sent again from elsewhere is dropped, and one
//! sent with a forged source address can only point at a place the computer really was. The time in it puts beacons in
//! order; it is not compared with this computer's clock, which may be wrong. Versions before 0.65 send no signature and
//! ignore ours.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use serde::{Deserialize, Serialize};
use workflowice_direct::{sign, signed};

use crate::crypto::{self, KEY_LEN};
use crate::error::AppResult;

pub const BEACON: &[u8; 4] = b"WFB1";
/// Addresses listed in a beacon at most.
const MAX_ADDRS: usize = 32;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Hello {
    pub id: String,
    pub port: u16,
    pub name: String,
    #[serde(default)]
    pub at: i64,
    #[serde(default)]
    pub ips: Vec<IpAddr>,
    /// Empty from versions before 0.65.
    #[serde(default)]
    pub sig: String,
}

/// How far a beacon can be believed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trust {
    /// Made by the holder of the key, and it came from one of its own addresses.
    Signed,
    /// From a version before 0.65: anyone with the group key could have made it.
    Unsigned,
    Forged,
}

impl Hello {
    pub fn new(id: String, port: u16, name: String) -> Self {
        Self {
            id,
            port,
            name,
            at: 0,
            ips: Vec::new(),
            sig: String::new(),
        }
    }

    pub fn signed(mut self, secret: &[u8; 32], at: i64, mut ips: Vec<IpAddr>) -> Self {
        ips.truncate(MAX_ADDRS);
        self.at = at;
        self.ips = ips;
        self.sig = sign(secret, &self.text());
        self
    }

    /// The name goes last: it is the only field that could contain a line break.
    fn text(&self) -> Vec<u8> {
        let ips: Vec<String> = self.ips.iter().map(IpAddr::to_string).collect();
        format!(
            "workflowice/peer-beacon/1\n{}\n{}\n{}\n{}\n{}",
            self.id,
            self.port,
            self.at,
            ips.join(","),
            self.name
        )
        .into_bytes()
    }

    pub fn trust(&self, from: IpAddr) -> Trust {
        if self.sig.is_empty() {
            return Trust::Unsigned;
        }
        // A packet from the network never has a loopback source.
        let own = from.is_loopback() || self.ips.contains(&from);
        if own && signed(&self.id, &self.text(), &self.sig) {
            Trust::Signed
        } else {
            Trust::Forged
        }
    }
}

pub fn pack(tag: &[u8; 4], key: &[u8; KEY_LEN], body: &impl Serialize) -> AppResult<Vec<u8>> {
    let plain = serde_json::to_vec(body)?;
    let mut out = tag.to_vec();
    out.extend(crypto::seal(key, &plain, tag)?);
    Ok(out)
}

pub fn unpack<T: for<'a> Deserialize<'a>>(
    tag: &[u8; 4],
    key: &[u8; KEY_LEN],
    data: &[u8],
) -> Option<T> {
    let rest = data.strip_prefix(tag.as_slice())?;
    let plain = crypto::open(key, rest, tag).ok()?;
    serde_json::from_slice(&plain).ok()
}

/// This computer's IPv4 networks: the address on each and its broadcast address (from the real netmask: a home /24 as
/// well as an office /16).
fn networks() -> Vec<(Ipv4Addr, Ipv4Addr)> {
    if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|i| match i.addr {
            if_addrs::IfAddr::V4(v4) if !v4.ip.is_loopback() && !v4.ip.is_link_local() => {
                let all = u32::from(v4.ip) | !u32::from(v4.netmask);
                Some((v4.ip, v4.broadcast.unwrap_or_else(|| Ipv4Addr::from(all))))
            }
            _ => None,
        })
        .collect()
}

/// The addresses a beacon of this computer can come from.
pub fn own_ips() -> Vec<IpAddr> {
    networks().into_iter().map(|(ip, _)| ip.into()).collect()
}

/// Where to announce: every local network and the limited broadcast.
pub fn broadcasts(port: u16) -> Vec<SocketAddr> {
    let mut out = vec![SocketAddr::from((Ipv4Addr::BROADCAST, port))];
    for (_, b) in networks() {
        let b = SocketAddr::from((b, port));
        if !out.contains(&b) {
            out.push(b);
        }
    }
    out
}
