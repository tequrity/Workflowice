//! Remote Flow transport: a phone or another computer works with the agents of this one. Behind it stands a shell, so
//! it shares nothing with the sync pipe or peer talk: its own endpoint, its own list of keys, its own limits.
//!
//! - [`host`] — the computer being controlled: admission, limits, dispatch of streams to the caller's [`Handler`].
//! - [`client`] — the device in the person's hands: one independent connection per host.
//! - [`pairing`] — how two devices come to know each other's keys: an invitation and four words compared by a person.
//! - [`frame`] — the framing inside a stream.
//!
//! The payload is opaque bytes here: what an operation is and which level it needs is decided by the caller. The
//! protocol and the reasons behind it: `docs/dev/remote-session.md`.
use crate::{EndpointId, Result as TextResult};
use iroh::{
    Endpoint, RelayMode, SecretKey, TransportAddr,
    endpoint::{
        Connection, ConnectionError, EndpointHooks, PortmapperConfig, QuicTransportConfig, presets,
    },
};
use std::{
    collections::HashMap,
    fmt,
    hash::Hash,
    net::{IpAddr, SocketAddr},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};
use tokio::time::{Instant, timeout_at};

pub mod client;
pub mod frame;
pub mod host;
pub mod pairing;

pub use client::{Client, Link, Session, UploadBody};
pub use frame::{FrameRx, FrameTx, Kind, UploadRx};
pub use host::{Handler, Host, HostConfig, Limits, Peer};
pub use pairing::{
    Approved, Code, Invitation, Mode, PairOffer, PairRequest, Paired, PairingOptions,
    PairingWindow, Words,
};

/// The protocol name of a remote session, version 1.
pub const SESSION_ALPN: &[u8] = b"workflowice/remote-flow/1";
/// The protocol name of pairing, version 1. Offered only while a pairing window is open.
pub const PAIR_ALPN: &[u8] = b"workflowice/remote-pair/1";

/// Which addresses may take part at all. The caller passes `workflowice_sync::private_peer`: that crate depends on
/// this one, so it cannot be called from here. The address is given in its canonical form (an IPv4 address mapped into
/// IPv6 arrives as IPv4).
pub type AddrPolicy = Arc<dyn Fn(IpAddr) -> bool + Send + Sync>;

/// Why something did not work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// A frame, message or upload is larger than its kind allows.
    TooLarge,
    /// The other side stopped in the middle of a frame or an upload.
    Truncated,
    /// The other side sent nothing, or read nothing, for too long.
    Timeout,
    /// The connection or the stream is closed.
    Closed,
    /// The other side turned this device away.
    Refused,
    /// No address of the host answered.
    Unreachable(String),
    /// Bytes that do not follow the protocol.
    Protocol(&'static str),
    /// Pairing: the code or the secret did not match.
    WrongCode,
    /// Pairing: the person on the other side said no.
    Declined,
    /// Pairing: the window was open for too long.
    Expired,
    /// Pairing: too many wrong codes.
    TooManyAttempts,
    /// The system refused something (a port, a socket).
    System(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge => f.write_str("larger than allowed"),
            Self::Truncated => f.write_str("cut off in the middle"),
            Self::Timeout => f.write_str("the other side did not answer in time"),
            Self::Closed => f.write_str("the connection is closed"),
            Self::Refused => f.write_str("the other side refused the connection"),
            Self::Unreachable(e) => write!(f, "not reachable: {e}"),
            Self::Protocol(e) => write!(f, "unexpected data: {e}"),
            Self::WrongCode => f.write_str("the code does not match"),
            Self::Declined => f.write_str("declined on the other side"),
            Self::Expired => f.write_str("the pairing window has expired"),
            Self::TooManyAttempts => f.write_str("too many wrong codes"),
            Self::System(e) => f.write_str(e),
        }
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

/// Close codes of a connection. A stranger always gets `REFUSED` with no text, whatever the reason was.
pub(crate) mod close {
    pub const REFUSED: u32 = 0;
    pub const BYE: u32 = 1;
    pub const WRONG_CODE: u32 = 2;
    pub const DECLINED: u32 = 3;
}

/// Reset codes of a stream.
pub(crate) mod reset {
    pub const CUT: u32 = 1;
    pub const TOO_LARGE: u32 = 2;
    pub const STALLED: u32 = 3;
    pub const BUSY: u32 = 4;
}

impl From<ConnectionError> for Error {
    fn from(e: ConnectionError) -> Self {
        match e {
            ConnectionError::ApplicationClosed(a) => match a.error_code.into_inner() as u32 {
                close::REFUSED => Self::Refused,
                close::WRONG_CODE => Self::WrongCode,
                close::DECLINED => Self::Declined,
                _ => Self::Closed,
            },
            ConnectionError::TimedOut => Self::Timeout,
            _ => Self::Closed,
        }
    }
}

/// A lock that outlives a panic elsewhere: a revocation must never be skipped because some other task failed.
pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A value both ends of this very connection can compute and nobody else can: TLS exported keying material (RFC 5705)
/// over both keys. A signature over it proves presence on this connection and is useless on any other.
pub(crate) fn binding(
    conn: &Connection,
    label: &[u8],
    host: &EndpointId,
    client: &EndpointId,
) -> Result<[u8; 32]> {
    let mut out = [0u8; 32];
    let context = [host.as_bytes().as_slice(), client.as_bytes()].concat();
    conn.export_keying_material(&mut out, label, &context)
        .map_err(|_| Error::Closed)?;
    Ok(out)
}

/// Where the open paths of a connection lead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Paths {
    Allowed,
    /// At least one to an address that is not allowed (a relay never is).
    Forbidden,
    /// None are listed: the connection is changing networks, or iroh lost track of it.
    Unknown,
}

fn paths(conn: &Connection, policy: &AddrPolicy) -> Paths {
    let list = conn.paths();
    if list.is_empty() {
        return Paths::Unknown;
    }
    let ok = list
        .iter()
        .all(|p| matches!(p.remote_addr(), TransportAddr::Ip(a) if policy(a.ip().to_canonical())));
    if ok { Paths::Allowed } else { Paths::Forbidden }
}

/// How long a live connection may go on without a known address. Longer than a silent connection lasts anyway, so a
/// device that is changing networks isn't cut off by this.
const UNKNOWN_PATH: Duration = Duration::from_secs(30);

/// Resolves when the connection gets a path from an address that is not allowed, or when its address can't be told any
/// more; never otherwise.
///
/// iroh reports every *new path* here. It does not report a peer that keeps its path and changes the address under it
/// (RFC 9000 §9 migration): see "Known gap" in `docs/dev/remote-session.md`.
pub(crate) async fn forbidden_path(conn: &Connection, policy: &AddrPolicy) {
    // Subscribed before the first look, so a path opened in between is not missed.
    let events = conn.path_events();
    watch_paths(|| paths(conn, policy), events, conn.closed()).await;
}

/// `events` only say when to look again: after a lag they would be incomplete, the list of paths never is.
async fn watch_paths<T>(
    look: impl Fn() -> Paths,
    events: impl futures_util::Stream<Item = T>,
    closed: impl Future,
) {
    use futures_util::StreamExt;
    let watch = async {
        tokio::pin!(events);
        let mut unknown_since = None;
        loop {
            let limit = match look() {
                Paths::Forbidden => return,
                Paths::Allowed => {
                    unknown_since = None;
                    None
                }
                Paths::Unknown => {
                    Some(*unknown_since.get_or_insert_with(Instant::now) + UNKNOWN_PATH)
                }
            };
            let next = async {
                match limit {
                    Some(t) => timeout_at(t, events.next()).await,
                    None => Ok(events.next().await),
                }
            };
            match next.await {
                Ok(Some(_)) => {}
                // Too long without an address.
                Err(_) => return,
                // Nobody will tell about new paths. Normal only for a connection that is just closing.
                Ok(None) => return tokio::time::sleep(UNKNOWN_PATH).await,
            }
        }
    };
    tokio::select! {
        biased;
        _ = closed => std::future::pending().await,
        () = watch => {}
    }
}

const KEEP_ALIVE: Duration = Duration::from_secs(5);
/// Flow control. One stream may hold this much unread data, and the connection as much as all its streams together:
/// a stream nobody reads then never takes the window of the others.
const STREAM_WINDOW: u32 = 256 << 10;

/// A separate endpoint with nothing extra: no relay, no address lookup, no port mapping, no datagrams, and only as
/// many incoming streams as asked for.
pub(crate) async fn endpoint(
    secret: &[u8; 32],
    bind: SocketAddr,
    streams: u32,
    idle: Duration,
    hooks: impl EndpointHooks + 'static,
) -> Result<Endpoint> {
    let window = STREAM_WINDOW * streams.max(16);
    let transport = QuicTransportConfig::builder()
        .max_concurrent_bidi_streams(streams.into())
        .max_concurrent_uni_streams(0u32.into())
        .datagram_receive_buffer_size(None)
        .stream_receive_window(STREAM_WINDOW.into())
        .receive_window(window.into())
        .send_window(window.into())
        .keep_alive_interval(KEEP_ALIVE)
        .max_idle_timeout(Some(idle.try_into().map_err(system)?))
        .build();
    Endpoint::builder(presets::Minimal)
        .secret_key(SecretKey::from_bytes(secret))
        .relay_mode(RelayMode::Disabled)
        .clear_address_lookup()
        .portmapper_config(PortmapperConfig::Disabled)
        .transport_config(transport)
        .hooks(hooks)
        .clear_ip_transports()
        .bind_addr(bind)
        .map_err(system)?
        .bind()
        .await
        .map_err(system)
}

pub(crate) fn system(e: impl fmt::Display) -> Error {
    Error::System(e.to_string())
}

/// A key from its text form.
pub fn key(s: &str) -> TextResult<EndpointId> {
    crate::key_id(s)
}

/// A few seats shared by many: at most `total` at once and at most `each` for one key. A seat is given back on drop.
pub(crate) struct Seats<K: Eq + Hash + Copy> {
    taken: Arc<Mutex<Taken<K>>>,
    total: usize,
    each: usize,
}

/// By whether the key is proven: somebody who forges a key must not use up what belongs to its real owner.
type Taken<K> = HashMap<(K, bool), usize>;

pub(crate) struct Seat<K: Eq + Hash + Copy> {
    taken: Arc<Mutex<Taken<K>>>,
    key: (K, bool),
}

impl<K: Eq + Hash + Copy> Seats<K> {
    pub fn new(total: usize, each: usize) -> Self {
        Self {
            taken: Arc::default(),
            total,
            each,
        }
    }

    pub fn take(&self, key: K) -> Option<Seat<K>> {
        self.take_as((key, true))
    }

    /// A seat for an address that hasn't proved it receives our packets. Such ones get at most half of the seats and are
    /// counted apart, so forged addresses keep nobody out who has a proof, not even the owner of the address they forge.
    ///
    /// Asking everybody for the proof would be simpler, but it is good for one address only, and a device with two ways
    /// here (Wi-Fi and a VPN) sends its answer over both: the one that doesn't fit ends the attempt.
    pub fn take_unproven(&self, key: K) -> Option<Seat<K>> {
        self.take_as((key, false))
    }

    fn take_as(&self, key: (K, bool)) -> Option<Seat<K>> {
        let mut m = lock(&self.taken);
        let all: usize = m.values().sum();
        let unproven: usize = m.iter().filter(|(k, _)| !k.1).map(|(_, n)| n).sum();
        if all >= self.total
            || (!key.1 && unproven >= self.total / 2)
            || m.get(&key).copied().unwrap_or(0) >= self.each
        {
            return None;
        }
        *m.entry(key).or_default() += 1;
        Some(Seat {
            taken: self.taken.clone(),
            key,
        })
    }
}

impl<K: Eq + Hash + Copy> Drop for Seat<K> {
    fn drop(&mut self) {
        let mut m = lock(&self.taken);
        if let Some(n) = m.get_mut(&self.key) {
            *n -= 1;
            if *n == 0 {
                m.remove(&self.key);
            }
        }
    }
}

#[cfg(test)]
mod tests;
