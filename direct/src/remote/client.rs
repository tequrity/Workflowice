//! The device in the person's hands. Every host has its own connection and its own lock: one that is switched off never
//! delays another.
//!
//! A [`Session`] is one connection and never becomes another by itself. When it breaks, calls on it fail and the caller
//! asks the [`Link`] for a new one: a request is never sent twice behind the caller's back, and a confirmation signed
//! for one connection is not mistaken for one that counts on the next.

use super::{
    frame::{Cut, FrameRx, FrameTx, Kind, MAX_CHUNK, encode},
    host::SESSION_LABEL,
    *,
};
use iroh::{EndpointAddr, endpoint::AfterHandshakeOutcome};
use std::{
    future::Future,
    net::{Ipv4Addr, SocketAddrV4},
    sync::atomic::{AtomicBool, Ordering},
};
use tokio::{
    sync::watch,
    time::{Instant, timeout},
};

/// How long connecting to a host may take, all its addresses together.
pub const CONNECT: Duration = Duration::from_secs(5);
/// How long a probe waits.
pub const PROBE: Duration = Duration::from_secs(3);
/// How long the old connection has to answer after the app is back on screen.
pub const WAKE: Duration = Duration::from_secs(1);
/// How long opening a stream may take (the host allows a limited number at once).
const OPEN: Duration = Duration::from_secs(10);
const FRAME: Duration = Duration::from_secs(60);
const STALL: Duration = Duration::from_secs(30);
const IDLE: Duration = Duration::from_secs(20);

#[derive(Debug)]
struct Outgoing;

impl EndpointHooks for Outgoing {
    async fn after_handshake<'a>(&'a self, conn: &'a Connection) -> AfterHandshakeOutcome {
        // This side only calls. It offers no protocol, so an incoming connection fails earlier; this is a second lock.
        if conn.side().is_client() {
            AfterHandshakeOutcome::accept()
        } else {
            AfterHandshakeOutcome::Reject {
                error_code: close::REFUSED.into(),
                reason: Vec::new(),
            }
        }
    }
}

/// The calling side: one UDP socket, any number of hosts.
pub struct Client {
    ep: Endpoint,
    policy: AddrPolicy,
    links: Mutex<HashMap<EndpointId, Link>>,
}

impl Client {
    pub async fn bind(secret: &[u8; 32], policy: AddrPolicy) -> Result<Self> {
        Self::bind_at(secret, Ipv4Addr::UNSPECIFIED, policy).await
    }

    /// The same on one address of this device.
    pub async fn bind_at(secret: &[u8; 32], ip: Ipv4Addr, policy: AddrPolicy) -> Result<Self> {
        let bind = SocketAddrV4::new(ip, 0).into();
        Ok(Self {
            ep: endpoint(secret, bind, 0, IDLE, Outgoing).await?,
            policy,
            links: Mutex::default(),
        })
    }

    pub fn id(&self) -> EndpointId {
        self.ep.id()
    }

    pub(super) fn allowed(&self, ip: IpAddr) -> bool {
        (self.policy)(ip.to_canonical())
    }

    /// The link to a host at `addrs`; the same one for the same key, with the addresses replaced. Does not connect.
    /// Addresses the policy does not allow are never called.
    pub fn link(&self, host: EndpointId, addrs: &[SocketAddr]) -> Link {
        let addrs: Vec<SocketAddr> = addrs
            .iter()
            .filter(|a| self.allowed(a.ip()))
            .copied()
            .collect();
        let mut links = lock(&self.links);
        let link = links.entry(host).or_insert_with(|| Link {
            ep: self.ep.clone(),
            slot: Arc::new(Slot {
                host,
                addrs: Mutex::default(),
                dialing: tokio::sync::Mutex::new(()),
                current: Mutex::new(None),
                forgotten: AtomicBool::new(false),
                wakes: watch::Sender::new(0),
            }),
        });
        *lock(&link.slot.addrs) = addrs;
        link.clone()
    }

    /// Drop a host: its connection closes and its links stop working.
    pub fn forget(&self, host: &EndpointId) {
        if let Some(l) = lock(&self.links).remove(host) {
            l.slot.forgotten.store(true, Ordering::Release);
            l.disconnect();
        }
    }

    /// Close every connection (the profile is locked, the app went to the background). Links stay usable.
    pub fn disconnect_all(&self) {
        for l in lock(&self.links).values() {
            l.disconnect();
        }
    }

    /// For every address of every host: which address of this device packets to it would leave from now, `None` if there
    /// is no way there. Sends nothing. When an answer changes, the device has moved to another network, or a VPN was
    /// turned on or off; Android tells an app's sockets nothing about that.
    pub fn ways(&self) -> HashMap<SocketAddr, Option<IpAddr>> {
        let links: Vec<Link> = lock(&self.links).values().cloned().collect();
        links
            .iter()
            .flat_map(|l| lock(&l.slot.addrs).clone())
            .map(|a| (a, way_to(a)))
            .collect()
    }

    /// The device moved to another network: look at the interfaces again instead of waiting for a timeout.
    pub async fn network_changed(&self) {
        self.ep.network_change().await;
    }

    pub(super) async fn dial(
        &self,
        host: EndpointId,
        addrs: &[SocketAddr],
        alpn: &[u8],
    ) -> Result<Connection> {
        let addrs: Vec<SocketAddr> = addrs
            .iter()
            .filter(|a| self.allowed(a.ip()))
            .copied()
            .collect();
        dial(&self.ep, host, &addrs, alpn).await
    }

    pub async fn close(self) {
        self.disconnect_all();
        self.ep.close().await;
    }
}

fn way_to(to: SocketAddr) -> Option<IpAddr> {
    let any: IpAddr = match to {
        SocketAddr::V4(_) => Ipv4Addr::UNSPECIFIED.into(),
        SocketAddr::V6(_) => std::net::Ipv6Addr::UNSPECIFIED.into(),
    };
    let s = std::net::UdpSocket::bind((any, 0)).ok()?;
    // For UDP this only chooses the way.
    s.connect(to).ok()?;
    s.local_addr().ok().map(|a| a.ip())
}

/// Whether the way to an address both know has changed.
pub fn moved(
    before: &HashMap<SocketAddr, Option<IpAddr>>,
    now: &HashMap<SocketAddr, Option<IpAddr>>,
) -> bool {
    now.iter()
        .any(|(a, way)| before.get(a).is_some_and(|b| b != way))
}

impl Drop for Client {
    fn drop(&mut self) {
        for l in lock(&self.links).values() {
            l.slot.forgotten.store(true, Ordering::Release);
            l.disconnect();
        }
    }
}

async fn dial(
    ep: &Endpoint,
    host: EndpointId,
    addrs: &[SocketAddr],
    alpn: &[u8],
) -> Result<Connection> {
    if addrs.is_empty() {
        return Err(Error::Unreachable("no allowed address".into()));
    }
    let mut to = EndpointAddr::new(host);
    for a in addrs {
        to = to.with_ip_addr(*a);
    }
    // All addresses are tried at once; the key of whoever answers is checked by the handshake.
    timeout(CONNECT, ep.connect(to, alpn))
        .await
        .map_err(|_| Error::Unreachable("no answer".into()))?
        .map_err(|e| Error::Unreachable(e.to_string()))
}

struct Slot {
    host: EndpointId,
    addrs: Mutex<Vec<SocketAddr>>,
    /// Held while connecting, so that several callers share one attempt. Never held by anything that must be quick.
    dialing: tokio::sync::Mutex<()>,
    current: Mutex<Option<Session>>,
    forgotten: AtomicBool,
    /// Raised by [`Link::wake`]: an attempt that began before it starts over.
    wakes: watch::Sender<u64>,
}

/// The way to one host. Cheap to clone.
#[derive(Clone)]
pub struct Link {
    ep: Endpoint,
    slot: Arc<Slot>,
}

impl Link {
    pub fn host(&self) -> EndpointId {
        self.slot.host
    }

    /// The key of this device.
    pub fn own_id(&self) -> EndpointId {
        self.ep.id()
    }

    /// The live session, if there is one. Does not connect.
    pub fn current(&self) -> Option<Session> {
        lock(&self.slot.current)
            .clone()
            .filter(|s| s.conn.close_reason().is_none())
    }

    /// The live session or a new one. Returns only after the host has really let this device in.
    pub async fn session(&self) -> Result<Session> {
        if let Some(s) = self.current() {
            return Ok(s);
        }
        let _dialing = self.slot.dialing.lock().await;
        if let Some(s) = self.current() {
            return Ok(s);
        }
        loop {
            // Subscribed before the attempt: only a wake that comes during it starts it over.
            let mut woken = self.slot.wakes.subscribe();
            tokio::select! {
                biased;
                r = self.connect() => return r,
                _ = woken.changed() => {}
            }
        }
    }

    async fn connect(&self) -> Result<Session> {
        if self.slot.forgotten.load(Ordering::Acquire) {
            return Err(Error::Closed);
        }
        let addrs = lock(&self.slot.addrs).clone();
        let conn = dial(&self.ep, self.slot.host, &addrs, SESSION_ALPN).await?;
        let binding = binding(&conn, SESSION_LABEL, &self.slot.host, &self.ep.id())?;
        let session = Session { conn, binding };
        // The client's half of the handshake ends before the host has looked at the key: one round trip tells.
        if let Err(e) = session.ping(CONNECT).await {
            session.close();
            return Err(e);
        }
        *lock(&self.slot.current) = Some(session.clone());
        if self.slot.forgotten.load(Ordering::Acquire) {
            self.disconnect();
            return Err(Error::Closed);
        }
        Ok(session)
    }

    /// The app is back on screen. A phone freezes a hidden app: its connection may be long dead without either side
    /// having said so, and an attempt that was under way waits out a timeout that no longer means anything. So the old
    /// connection gets [`WAKE`] to answer, a pending attempt starts over at once (whoever waits for it in
    /// [`Link::session`] gets the result of the new one), and the live session is returned. Compare its
    /// [`Session::binding`] with the one before: if it differs, streams and confirmations have to be made again.
    pub async fn wake(&self) -> Result<Session> {
        if let Some(s) = self.current() {
            if s.ping(WAKE).await.is_ok() {
                return Ok(s);
            }
            self.drop_session(&s);
        }
        self.slot.wakes.send_modify(|n| *n += 1);
        self.session().await
    }

    /// Close `old` and forget it, unless a newer session has taken its place.
    fn drop_session(&self, old: &Session) {
        old.close();
        let mut current = lock(&self.slot.current);
        if current.as_ref().is_some_and(|c| c.binding == old.binding) {
            *current = None;
        }
    }

    /// Whether the host is there and lets this device in, and how long a round trip takes. A connection that no longer
    /// answers is closed, so the next [`Link::session`] makes a fresh one.
    pub async fn probe(&self) -> Result<Duration> {
        timeout(PROBE, self.session())
            .await
            .map_err(|_| Error::Timeout)??
            .check(self)
            .await
    }

    pub fn disconnect(&self) {
        if let Some(s) = lock(&self.slot.current).take() {
            s.close();
        }
    }
}

/// Where the bytes of an upload come from: at most `max` at a time, an empty piece at the end.
pub trait UploadBody: Send {
    fn piece(&mut self, max: usize) -> impl Future<Output = std::io::Result<Vec<u8>>> + Send;
}

impl UploadBody for &[u8] {
    async fn piece(&mut self, max: usize) -> std::io::Result<Vec<u8>> {
        let (now, later) = self.split_at(self.len().min(max));
        *self = later;
        Ok(now.to_vec())
    }
}

/// One connection to one host.
#[derive(Clone)]
pub struct Session {
    conn: Connection,
    binding: [u8; 32],
}

impl Session {
    /// The value the host sees as `Peer::binding`: what this device signs to confirm that the person is present.
    pub fn binding(&self) -> &[u8; 32] {
        &self.binding
    }

    pub fn is_open(&self) -> bool {
        self.conn.close_reason().is_none()
    }

    /// Resolves when the connection ends, with the reason.
    pub async fn closed(&self) -> Error {
        self.conn.closed().await.into()
    }

    /// End this connection and everything on it.
    pub fn close(&self) {
        self.conn.close(close::BYE.into(), b"");
    }

    async fn open(&self, kind: Kind, first: &[u8]) -> Result<(FrameTx, FrameRx)> {
        let first = encode(first, kind.max_first())?;
        let (send, recv) = timeout(OPEN, self.conn.open_bi())
            .await
            .map_err(|_| Error::Timeout)??;
        let mut tx = FrameTx::new(send, kind.max_in(), STALL, Cut::default());
        tx.raw(&[&[kind as u8], first.as_slice()].concat())
            .await
            .map_err(|e| self.why(e))?;
        Ok((
            tx,
            FrameRx::new(recv, kind.max_out(), FRAME, Cut::default()),
        ))
    }

    fn why(&self, e: Error) -> Error {
        match self.conn.close_reason() {
            Some(r) if e == Error::Closed => r.into(),
            _ => e,
        }
    }

    async fn answer(&self, rx: &mut FrameRx) -> Result<Vec<u8>> {
        rx.next()
            .await
            .map_err(|e| self.why(e))?
            .ok_or(Error::Truncated)
    }

    async fn check(&self, link: &Link) -> Result<Duration> {
        let r = self.ping(PROBE).await;
        if r.is_err() {
            link.drop_session(self);
        }
        r
    }

    /// One round trip answered by the host's transport.
    pub async fn ping(&self, limit: Duration) -> Result<Duration> {
        let start = Instant::now();
        timeout(limit, async {
            let (tx, mut rx) = self.open(Kind::Ping, &[]).await?;
            tx.finish();
            self.answer(&mut rx).await
        })
        .await
        .map_err(|_| Error::Timeout)??;
        Ok(start.elapsed())
    }

    /// Send a request and wait up to `limit` for the answer. After an error the host may or may not have done it.
    pub async fn request(&self, request: &[u8], limit: Duration) -> Result<Vec<u8>> {
        timeout(limit, async {
            let (tx, mut rx) = self.open(Kind::Request, request).await?;
            tx.finish();
            self.answer(&mut rx).await
        })
        .await
        .map_err(|_| Error::Timeout)?
    }

    /// Frames the host pushes. Dropping the receiver ends the stream.
    pub async fn events(&self, open: &[u8]) -> Result<FrameRx> {
        let (tx, rx) = self.open(Kind::Events, open).await?;
        tx.finish();
        Ok(rx)
    }

    /// Input and output of a terminal.
    pub async fn terminal(&self, open: &[u8]) -> Result<(FrameTx, FrameRx)> {
        self.open(Kind::Terminal, open).await
    }

    /// Send exactly `size` bytes of `body`, then wait up to `limit` for the answer.
    pub async fn upload(
        &self,
        open: &[u8],
        size: u64,
        mut body: impl UploadBody,
        limit: Duration,
    ) -> Result<Vec<u8>> {
        let first = [size.to_be_bytes().as_slice(), open].concat();
        let (mut tx, mut rx) = self.open(Kind::Upload, &first).await?;
        let mut left = size;
        while left > 0 {
            let max = usize::try_from(left).map_or(MAX_CHUNK, |l| l.min(MAX_CHUNK));
            let piece = body.piece(max).await.map_err(system)?;
            if piece.is_empty() {
                // Shorter than declared. The host sees an unfinished upload and discards it.
                return Err(Error::Truncated);
            }
            if tx.send(&piece).await.is_err() {
                // The host stopped reading: it has answered early or refused.
                break;
            }
            left -= piece.len() as u64;
        }
        tx.finish();
        timeout(limit, self.answer(&mut rx))
            .await
            .map_err(|_| Error::Timeout)?
    }
}
