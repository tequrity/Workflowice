//! Direct path between a device and its sync server over iroh: no VPN, no tunnel,
//! nothing to set up on the router. It is only a pipe: the app still speaks HTTPS to the node inside it, checks the
//! node's certificate against its own CA and encrypts records with the vault key, so the pipe adds a layer and never
//! replaces one.
//!
//! Who may use the pipe: the node accepts only device keys on its allow list (filled by an authenticated request over
//! the usual path), and a device talks only to the node key the server gave it. Anyone else is turned away right after
//! the handshake, before a byte of the sync reaches them. A key is checked again for every stream, and when a key
//! leaves the list its open connections are closed at once. A relay helps two devices behind NAT find each
//! other and carries the traffic if no direct path forms; it sees addresses and keys, never contents.
pub use iroh::EndpointId;
use iroh::{
    Endpoint, EndpointAddr, RelayMode, RelayUrl, SecretKey,
    endpoint::{AfterHandshakeOutcome, Connection, EndpointHooks, presets},
};
use std::{
    collections::{HashMap, HashSet},
    net::{IpAddr, Ipv4Addr, SocketAddr},
    sync::{Arc, RwLock},
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    net::{TcpListener, TcpSocket, TcpStream},
    sync::{Mutex, Notify, Semaphore},
};

/// The protocol name: a pipe for the sync HTTPS, version 1.
pub const ALPN: &[u8] = b"workflowice/sync-pipe/1";

/// Error text: this crate is a thin layer and its callers only log or show the reason.
pub type Result<T> = std::result::Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Which relay helps devices find each other.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Relay {
    /// None: only addresses reachable directly (a local network, a forwarded port).
    Off,
    /// The public relays of the iroh team.
    Public,
    /// An own relay; `ca` — the only root trusted for its certificate (DER), `None` — the system roots.
    Own { url: String, ca: Option<Vec<u8>> },
}

impl Relay {
    /// `off`, `public` or a relay URL (as kept in settings and in the node's environment).
    pub fn parse(s: &str) -> Result<Self> {
        match s.trim() {
            // `none`: the direct path without a relay (a local network or a forwarded port).
            "" | "off" | "none" => Ok(Self::Off),
            "public" => Ok(Self::Public),
            url => {
                url.parse::<RelayUrl>().map_err(err)?;
                if !url.starts_with("https://") {
                    return Err(format!("relay must be https: {url}"));
                }
                Ok(Self::Own {
                    url: url.to_string(),
                    ca: None,
                })
            }
        }
    }

    fn mode(&self) -> Result<RelayMode> {
        Ok(match self {
            Self::Off => RelayMode::Disabled,
            Self::Public => RelayMode::Default,
            Self::Own { url, .. } => {
                RelayMode::Custom(url.parse::<RelayUrl>().map_err(err)?.into())
            }
        })
    }
}

/// Keys allowed through. Shared: the node adds a device the moment it registers, without a restart, and drops the
/// open connections of a key that left the list.
#[derive(Debug, Clone, Default)]
pub struct Allow(Arc<AllowInner>);

#[derive(Debug, Default)]
struct AllowInner {
    keys: RwLock<HashSet<EndpointId>>,
    changed: Notify,
}

impl Allow {
    pub fn new(keys: impl IntoIterator<Item = EndpointId>) -> Self {
        let a = Self::default();
        a.set(keys);
        a
    }
    pub fn set(&self, keys: impl IntoIterator<Item = EndpointId>) {
        if let Ok(mut s) = self.0.keys.write() {
            *s = keys.into_iter().collect();
        }
        self.0.changed.notify_waiters();
    }
    pub fn contains(&self, id: &EndpointId) -> bool {
        self.0.keys.read().is_ok_and(|s| s.contains(id))
    }
}

/// Which end of the pipe an endpoint is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// The server: accepts devices from the allow list.
    Node,
    /// A device: only dials out. It offers no protocol, so nobody can open a connection to it, not even on its own
    /// network.
    Device,
}

/// At most this many connections being set up or served at once (strangers included): a flood costs a fixed amount.
const MAX_CONNECTIONS: usize = 64;
/// Connections of one device at once (it keeps one; a few more cover a reconnect).
const PER_DEVICE: usize = 4;
/// Streams of one connection at once (each one is a TCP connection to the server's port).
const STREAMS: u32 = 16;

/// What a device signs to show it holds the key it registers: binds the key to that device.
pub fn proof_text(device: &str, key: &str) -> Vec<u8> {
    format!("workflowice/direct-key/1\n{device}\n{key}").into_bytes()
}

/// The device's signature over [`proof_text`], as hex.
pub fn prove(secret: &[u8; 32], device: &str) -> String {
    sign(secret, &proof_text(device, &public_id(secret)))
}

/// Whether `sig` (hex) was made by the secret of `key` for this device.
pub fn proof_ok(key: &str, device: &str, sig: &str) -> bool {
    key_id(key).is_ok_and(|id| signed(key, &proof_text(device, &id.to_string()), sig))
}

/// A signature over `text`, as hex. The text must start with a label of its own, so that a signature made for one
/// purpose never fits another.
pub fn sign(secret: &[u8; 32], text: &[u8]) -> String {
    let sig = SecretKey::from_bytes(secret).sign(text);
    sig.to_bytes().iter().map(|b| format!("{b:02x}")).collect()
}

/// Whether `sig` (hex) was made over `text` by the secret of `key`.
pub fn signed(key: &str, text: &[u8], sig: &str) -> bool {
    let Ok(id) = key_id(key) else { return false };
    let bytes: Vec<u8> = (0..sig.len())
        .step_by(2)
        .filter_map(|i| {
            sig.get(i..i + 2)
                .and_then(|h| u8::from_str_radix(h, 16).ok())
        })
        .collect();
    let Ok(arr) = <[u8; 64]>::try_from(bytes.as_slice()) else {
        return false;
    };
    sig.len() == 128 && id.verify(text, &iroh::Signature::from_bytes(&arr)).is_ok()
}

#[derive(Debug)]
struct Gate(Allow);

impl EndpointHooks for Gate {
    async fn after_handshake<'a>(&'a self, conn: &'a Connection) -> AfterHandshakeOutcome {
        if self.0.contains(&conn.remote_id()) {
            AfterHandshakeOutcome::accept()
        } else {
            // Debug only: strangers must not be able to fill the log.
            log::debug!("direct: refused key {}", conn.remote_id().fmt_short());
            // No reason text: a stranger learns nothing about why.
            AfterHandshakeOutcome::Reject {
                error_code: 0u32.into(),
                reason: Vec::new(),
            }
        }
    }
}

/// A key from its text form (as in a connection string or an allow list).
pub fn key_id(s: &str) -> Result<EndpointId> {
    s.trim().parse().map_err(err)
}

/// The public key of a device secret, as text.
pub fn public_id(secret: &[u8; 32]) -> String {
    SecretKey::from_bytes(secret).public().to_string()
}

/// A new random device secret.
pub fn new_secret() -> [u8; 32] {
    SecretKey::generate().to_bytes()
}

/// An endpoint with this side's secret. No public address lookup: a device learns the node's key and addresses from
/// the server over the usual path, and the relay helps them meet. `allow` — the keys this side talks to (a device:
/// only its node). `port` — 0 for any free one.
pub async fn bind(
    secret: &[u8; 32],
    relay: &Relay,
    allow: Allow,
    port: u16,
    side: Side,
) -> Result<Endpoint> {
    let streams = if side == Side::Node { STREAMS } else { 0 };
    let transport = iroh::endpoint::QuicTransportConfig::builder()
        .max_concurrent_bidi_streams(streams.into())
        .max_concurrent_uni_streams(0u32.into())
        .build();
    let mut b = Endpoint::builder(presets::Minimal)
        .secret_key(SecretKey::from_bytes(secret))
        .relay_mode(relay.mode()?)
        .clear_address_lookup()
        .transport_config(transport)
        .hooks(Gate(allow));
    if side == Side::Node {
        b = b.alpns(vec![ALPN.to_vec()]);
    }
    if let Relay::Own { ca: Some(der), .. } = relay {
        b = b.ca_tls_config(iroh::tls::CaTlsConfig::custom_roots([der.clone().into()]));
    }
    let ep = b
        .clear_ip_transports()
        .bind_addr(SocketAddr::from(([0, 0, 0, 0], port)))
        .map_err(err)?
        .bind()
        .await
        .map_err(err)?;
    if *relay != Relay::Off {
        // Learn the public address first: hole punching starts from the addresses known when connecting.
        if tokio::time::timeout(Duration::from_secs(10), ep.online())
            .await
            .is_err()
        {
            log::warn!("direct: the relay did not answer within 10 s, going on without it for now");
        }
    }
    Ok(ep)
}

/// Copy both ways until either side is done.
async fn pipe(a: impl AsyncRead + AsyncWrite + Unpin, b: impl AsyncRead + AsyncWrite + Unpin) {
    let (mut a, mut b) = (a, b);
    let _ = tokio::io::copy_bidirectional(&mut a, &mut b).await;
}

/// A QUIC stream pair as one duplex stream.
struct Duplex(iroh::endpoint::SendStream, iroh::endpoint::RecvStream);

impl AsyncRead for Duplex {
    fn poll_read(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.1).poll_read(cx, buf)
    }
}

impl AsyncWrite for Duplex {
    fn poll_write(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &[u8],
    ) -> std::task::Poll<std::io::Result<usize>> {
        std::pin::Pin::new(&mut self.0)
            .poll_write(cx, buf)
            .map_err(std::io::Error::other)
    }
    fn poll_flush(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.0)
            .poll_flush(cx)
            .map_err(std::io::Error::other)
    }
    fn poll_shutdown(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.0)
            .poll_shutdown(cx)
            .map_err(std::io::Error::other)
    }
}

/// Node side: every stream of an allowed device becomes a TCP connection to `target` (`host:port` of the server's own
/// HTTPS port, or of the proxy in front of it). Runs until the endpoint is closed.
pub async fn serve(ep: Endpoint, allow: Allow, target: String) {
    let slots = Arc::new(Semaphore::new(MAX_CONNECTIONS));
    let per_device: Arc<std::sync::Mutex<HashMap<EndpointId, usize>>> = Arc::default();
    while let Some(incoming) = ep.accept().await {
        // An address that has not proved it receives our packets gets a retry first: no handshake work for spoofed
        // floods.
        if !incoming.remote_addr_validated() {
            let _ = incoming.retry();
            continue;
        }
        let Ok(slot) = slots.clone().try_acquire_owned() else {
            incoming.refuse();
            continue;
        };
        let (allow, target, per_device) = (allow.clone(), target.clone(), per_device.clone());
        tokio::spawn(async move {
            let _slot = slot;
            let Ok(conn) = incoming.await else { return };
            let id = conn.remote_id();
            let Some(_seat) = Seat::take(&per_device, id) else {
                conn.close(0u32.into(), b"");
                return;
            };
            log::info!("direct: device {} connected", id.fmt_short());
            loop {
                // Armed before the check, so a change between the check and the wait is not missed.
                let changed = allow.0.changed.notified();
                tokio::pin!(changed);
                changed.as_mut().enable();
                if !allow.contains(&id) {
                    log::info!(
                        "direct: device {} is no longer allowed, disconnected",
                        id.fmt_short()
                    );
                    conn.close(0u32.into(), b"");
                    break;
                }
                tokio::select! {
                    s = conn.accept_bi() => {
                        let Ok((send, recv)) = s else { break };
                        if !allow.contains(&id) {
                            continue;
                        }
                        let target = target.clone();
                        tokio::spawn(async move {
                            match connect_as(&target, &id).await {
                                Ok(tcp) => pipe(Duplex(send, recv), tcp).await,
                                Err(e) => log::warn!("direct: the server's own port {target} did not answer: {e}"),
                            }
                        });
                    }
                    _ = &mut changed => {}
                }
            }
        });
    }
}

/// One of a device's few connection seats, given back when the connection ends.
struct Seat {
    map: Arc<std::sync::Mutex<HashMap<EndpointId, usize>>>,
    id: EndpointId,
}

impl Seat {
    fn take(
        map: &Arc<std::sync::Mutex<HashMap<EndpointId, usize>>>,
        id: EndpointId,
    ) -> Option<Self> {
        let mut m = map.lock().ok()?;
        let n = m.entry(id).or_default();
        if *n >= PER_DEVICE {
            return None;
        }
        *n += 1;
        Some(Self {
            map: map.clone(),
            id,
        })
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        if let Ok(mut m) = self.map.lock()
            && let Some(n) = m.get_mut(&self.id)
        {
            *n -= 1;
            if *n == 0 {
                m.remove(&self.id);
            }
        }
    }
}

/// A local address for a device: 127.x.y.z from its key. When the server's port is on this machine, each device then
/// shows up with its own address, so the server's per-address limits stay per device and do not become one shared
/// bucket for all pipe traffic.
fn local_source(id: &EndpointId) -> Ipv4Addr {
    let b = id.as_bytes();
    Ipv4Addr::new(127, b[0], b[1], b[2].max(1))
}

async fn connect_as(target: &str, id: &EndpointId) -> std::io::Result<TcpStream> {
    if let Ok(t) = target.parse::<SocketAddr>()
        && t.ip().is_loopback()
        && t.is_ipv4()
    {
        let sock = TcpSocket::new_v4()?;
        if sock
            .bind(SocketAddr::new(IpAddr::V4(local_source(id)), 0))
            .is_ok()
        {
            return sock.connect(t).await;
        }
    }
    TcpStream::connect(target).await
}

/// How the device reaches its node right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Path {
    Direct,
    Relay,
    None,
}

/// Device side: a local port that leads to the node. The app points its HTTPS client at `local` (keeping the node's
/// name for the certificate check); each TCP connection becomes a stream over one shared connection to the node.
pub struct Forwarder {
    pub local: SocketAddr,
    conn: Arc<Mutex<Option<Connection>>>,
    task: tokio::task::JoinHandle<()>,
}

impl Forwarder {
    pub async fn start(ep: Endpoint, node: EndpointAddr) -> Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.map_err(err)?;
        let local = listener.local_addr().map_err(err)?;
        let conn: Arc<Mutex<Option<Connection>>> = Arc::default();
        let shared = conn.clone();
        let task = tokio::spawn(async move {
            while let Ok((tcp, from)) = listener.accept().await {
                // Only this device's own programs: the port is on 127.0.0.1, this is a second guard.
                if !from.ip().is_loopback() {
                    continue;
                }
                let (ep, node, shared) = (ep.clone(), node.clone(), shared.clone());
                tokio::spawn(async move {
                    match open(&ep, &node, &shared).await {
                        Ok((send, recv)) => pipe(Duplex(send, recv), tcp).await,
                        Err(e) => log::info!("direct: the node is not reachable: {e}"),
                    }
                });
            }
        });
        Ok(Self { local, conn, task })
    }

    /// Direct or through the relay; `None` before the first request or after the node went away.
    pub async fn path(&self) -> Path {
        let guard = self.conn.lock().await;
        let Some(c) = guard.as_ref().filter(|c| c.close_reason().is_none()) else {
            return Path::None;
        };
        let paths = c.paths();
        match paths.iter().find(|p| p.is_selected()) {
            Some(p) if p.is_relay() => Path::Relay,
            Some(_) => Path::Direct,
            None => Path::None,
        }
    }
}

impl Drop for Forwarder {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// A stream to the node over the shared connection, connecting again if it was closed.
async fn open(
    ep: &Endpoint,
    node: &EndpointAddr,
    shared: &Mutex<Option<Connection>>,
) -> Result<(iroh::endpoint::SendStream, iroh::endpoint::RecvStream)> {
    let mut guard = shared.lock().await;
    if let Some(c) = guard.as_ref().filter(|c| c.close_reason().is_none())
        && let Ok(s) = c.open_bi().await
    {
        return Ok(s);
    }
    let c = tokio::time::timeout(Duration::from_secs(20), ep.connect(node.clone(), ALPN))
        .await
        .map_err(|_| "connecting took longer than 20 s".to_string())?
        .map_err(err)?;
    let s = c.open_bi().await.map_err(err)?;
    *guard = Some(c);
    Ok(s)
}

/// The address of a node: its key, the relays it may be waiting at and direct addresses. There is no public address
/// lookup, so with the public relays all of them are listed: the node waits at the nearest one, and only that one
/// leads to it.
pub fn node_addr(id: &str, relay: &Relay, direct: &[SocketAddr]) -> Result<EndpointAddr> {
    let mut a = EndpointAddr::new(key_id(id)?);
    for url in relay.mode()?.relay_map().urls::<Vec<RelayUrl>>() {
        a = a.with_relay_url(url);
    }
    for d in direct {
        a = a.with_ip_addr(*d);
    }
    Ok(a)
}

pub mod remote;
pub mod talk;
pub use iroh::Endpoint as TalkEndpoint;
pub use talk::{MAX_MESSAGE, TALK_ALPN, Talker, bind_talk, local_addrs, serve_talk, talk_port};

#[cfg(test)]
mod tests;
