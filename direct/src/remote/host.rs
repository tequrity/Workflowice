//! The computer being controlled. Three doors, one after another: the source address (before any handshake work), the
//! key (right after the handshake), the limits. Only then does a stream reach the caller's [`Handler`].

use super::{
    frame::{Cut, FrameRx, FrameTx, Kind, MAX_ANSWER, UploadRx, parse_upload},
    pairing::{self, PairingOptions, PairingWindow},
    *,
};
use iroh::endpoint::{AfterHandshakeOutcome, Incoming, IncomingAddr};
use std::{
    collections::HashSet,
    future::Future,
    net::{Ipv4Addr, SocketAddrV4},
    sync::atomic::Ordering,
};
use tokio::{
    task::{JoinHandle, JoinSet},
    time::timeout,
};

/// Limits of the host. The defaults suit one person with a few devices.
#[derive(Debug, Clone)]
pub struct Limits {
    /// Connections of one device at once. One more takes the place of the oldest: a device that has changed its network
    /// leaves connections behind that look alive here until [`Self::idle`] has passed.
    pub per_device: usize,
    /// Streams of one connection at once.
    pub streams: u32,
    /// Handshakes at once from addresses no known device has used, and how many of them from one address. Known
    /// devices have a separate, equally small allowance, so strangers cannot take it.
    pub strangers: usize,
    pub strangers_per_address: usize,
    /// How long a handshake may take.
    pub handshake: Duration,
    /// How long a new stream may take to say what it is.
    pub first_frame: Duration,
    /// How long a frame may take from its first byte to its last, and an upload may be silent.
    pub frame: Duration,
    /// How long a reader may take nothing before it loses the stream.
    pub stall: Duration,
    /// A connection that has shown no sign of life for this long is closed.
    pub idle: Duration,
    /// The largest upload; a larger one is refused before the handler hears of it.
    pub upload: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            per_device: 4,
            streams: 16,
            strangers: 4,
            strangers_per_address: 2,
            handshake: Duration::from_secs(5),
            first_frame: Duration::from_secs(10),
            frame: Duration::from_secs(30),
            stall: Duration::from_secs(30),
            idle: Duration::from_secs(20),
            upload: 64 << 20,
        }
    }
}

pub struct HostConfig {
    /// The secret of this computer's remote key.
    pub secret: [u8; 32],
    /// The address to listen on, normally `0.0.0.0` (the default); the source of every connection is checked anyway.
    pub ip: Ipv4Addr,
    /// The UDP port; 0 — any free one.
    pub port: u16,
    /// Keys let in from the start.
    pub pins: Vec<EndpointId>,
    pub policy: AddrPolicy,
    pub limits: Limits,
}

impl HostConfig {
    pub fn new(secret: [u8; 32], port: u16, policy: AddrPolicy) -> Self {
        Self {
            secret,
            ip: Ipv4Addr::UNSPECIFIED,
            port,
            pins: Vec::new(),
            policy,
            limits: Limits::default(),
        }
    }
}

/// Who is on the other end of a stream.
#[derive(Clone, PartialEq, Eq)]
pub struct Peer {
    pub key: EndpointId,
    /// Unique for this run of the host: a reconnect gets a new one, so what was granted to a connection ends with it.
    pub conn: u64,
    /// The value both ends of this connection share and nobody else has: what the device signs to confirm that the
    /// person is present. The client reads the same from `Session::binding`.
    pub binding: [u8; 32],
    /// Where the connection came from when it was let in.
    pub addr: SocketAddr,
}

impl fmt::Debug for Peer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Peer({} #{})", self.key.fmt_short(), self.conn)
    }
}

/// What the caller does with the streams of admitted devices. The transport has checked the key and nothing more:
/// levels and step-up confirmation are the handler's job on every call.
///
/// When a device is removed or its connection breaks, a running future is dropped at its next `await`. Work that must
/// not stop halfway belongs in a task of its own.
pub trait Handler: Send + Sync + 'static {
    /// One request, one answer of at most `MAX_ANSWER` bytes (a longer one resets the stream).
    fn request(&self, peer: Peer, request: Vec<u8>) -> impl Future<Output = Vec<u8>> + Send;
    /// Push frames to `out` until done or until sending fails.
    fn events(&self, peer: Peer, open: Vec<u8>, out: FrameTx) -> impl Future<Output = ()> + Send;
    fn terminal(
        &self,
        peer: Peer,
        open: Vec<u8>,
        input: FrameRx,
        out: FrameTx,
    ) -> impl Future<Output = ()> + Send;
    /// Read `body` to `Ok(None)`, then answer.
    fn upload(
        &self,
        peer: Peer,
        open: Vec<u8>,
        body: UploadRx,
    ) -> impl Future<Output = Vec<u8>> + Send;
    fn connected(&self, _peer: &Peer) {}
    fn disconnected(&self, _peer: &Peer) {}
}

struct Live {
    peer: Peer,
    conn: Connection,
    cut: Cut,
}

/// Everything that decides who is inside, under one lock: a key cannot be removed between the check and the entry.
struct Registry {
    open: bool,
    pins: HashSet<EndpointId>,
    live: HashMap<u64, Live>,
    /// Connections that are pairing right now.
    pairing: HashMap<u64, Connection>,
    /// Where each known device was last seen: its next handshake does not queue with strangers.
    seen: HashMap<EndpointId, IpAddr>,
    next: u64,
}

pub(super) struct Shared {
    registry: Mutex<Registry>,
    pub(super) window: Mutex<Option<pairing::Window>>,
    pub(super) id: EndpointId,
    policy: AddrPolicy,
    pub(super) limits: Limits,
    strangers: Seats<IpAddr>,
    known: Seats<IpAddr>,
    pub(super) pair_seats: Seats<IpAddr>,
}

impl Shared {
    fn pinned(&self, key: &EndpointId) -> bool {
        let r = lock(&self.registry);
        r.open && r.pins.contains(key)
    }

    pub(super) fn allowed(&self, ip: IpAddr) -> bool {
        (self.policy)(ip)
    }

    fn handshake_seat(&self, ip: IpAddr, proven: bool) -> Option<Seat<IpAddr>> {
        let take = |s: &Seats<IpAddr>| {
            if proven {
                s.take(ip)
            } else {
                s.take_unproven(ip)
            }
        };
        let known = lock(&self.registry).seen.values().any(|s| *s == ip);
        // A stranger behind the same address may fill the seats of known devices; then the common ones are left.
        known
            .then(|| take(&self.known))
            .flatten()
            .or_else(|| take(&self.strangers))
    }

    fn admit(&self, conn: &Connection, addr: SocketAddr) -> Option<(Peer, Cut)> {
        let key = conn.remote_id();
        let binding = binding(conn, SESSION_LABEL, &self.id, &key).ok()?;
        let mut r = lock(&self.registry);
        if !r.open || !r.pins.contains(&key) {
            return None;
        }
        let mut mine: Vec<u64> = r
            .live
            .iter()
            .filter(|(_, l)| l.peer.key == key)
            .map(|(n, _)| *n)
            .collect();
        mine.sort_unstable();
        let spare = (mine.len() + 1).saturating_sub(self.limits.per_device);
        for n in mine.into_iter().take(spare) {
            if let Some(l) = r.live.remove(&n) {
                l.cut.store(true, Ordering::Release);
                // Not a refusal: the device may come back.
                l.conn.close(close::BYE.into(), b"");
            }
        }
        r.next += 1;
        let peer = Peer {
            key,
            conn: r.next,
            binding,
            addr,
        };
        let cut = Cut::default();
        r.seen.insert(key, addr.ip().to_canonical());
        r.live.insert(
            peer.conn,
            Live {
                peer: peer.clone(),
                conn: conn.clone(),
                cut: cut.clone(),
            },
        );
        Some((peer, cut))
    }

    fn leave(&self, conn: u64) {
        lock(&self.registry).live.remove(&conn);
    }

    /// Close the live connections `which` picks. When this returns, their handlers get no further frame.
    fn close(&self, which: impl Fn(&EndpointId) -> bool) -> usize {
        let gone: Vec<Live> = lock(&self.registry)
            .live
            .extract_if(|_, l| which(&l.peer.key))
            .map(|(_, l)| l)
            .collect();
        for l in &gone {
            l.cut.store(true, Ordering::Release);
            l.conn.close(close::REFUSED.into(), b"");
        }
        gone.len()
    }

    fn close_pairing_connections(&self) {
        let gone: Vec<Connection> = lock(&self.registry)
            .pairing
            .drain()
            .map(|(_, c)| c)
            .collect();
        for c in gone {
            c.close(close::REFUSED.into(), b"");
        }
    }

    fn shut(&self) {
        lock(&self.registry).open = false;
        self.close(|_| true);
        pairing::close_window(self, None, Error::Closed);
        self.close_pairing_connections();
    }
}

pub(super) const SESSION_LABEL: &[u8] = b"workflowice/remote-flow/1 binding";

/// Turns strangers away right after the handshake. With no reason text: a stranger learns nothing about why.
struct Gate(Arc<Shared>);

impl fmt::Debug for Gate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Gate")
    }
}

impl EndpointHooks for Gate {
    async fn after_handshake<'a>(&'a self, conn: &'a Connection) -> AfterHandshakeOutcome {
        let key = conn.remote_id();
        let ok = match conn.alpn() {
            SESSION_ALPN => self.0.pinned(&key),
            PAIR_ALPN => pairing::window_open(&self.0),
            _ => false,
        };
        if ok {
            return AfterHandshakeOutcome::accept();
        }
        // Debug only: strangers must not be able to fill the log.
        log::debug!("remote: refused key {}", key.fmt_short());
        AfterHandshakeOutcome::Reject {
            error_code: close::REFUSED.into(),
            reason: Vec::new(),
        }
    }
}

/// A listening host. Dropping it closes every connection and frees the port.
pub struct Host {
    ep: Endpoint,
    shared: Arc<Shared>,
    task: JoinHandle<()>,
    addr: SocketAddr,
}

impl Host {
    pub async fn start(config: HostConfig, handler: impl Handler) -> Result<Self> {
        let limits = config.limits;
        let shared = Arc::new(Shared {
            registry: Mutex::new(Registry {
                open: true,
                pins: config.pins.into_iter().collect(),
                live: HashMap::new(),
                pairing: HashMap::new(),
                seen: HashMap::new(),
                next: 0,
            }),
            window: Mutex::new(None),
            id: SecretKey::from_bytes(&config.secret).public(),
            policy: config.policy,
            strangers: Seats::new(limits.strangers, limits.strangers_per_address),
            known: Seats::new(8, 4),
            pair_seats: Seats::new(3, 2),
            limits,
        });
        let ep = endpoint(
            &config.secret,
            SocketAddrV4::new(config.ip, config.port).into(),
            shared.limits.streams,
            shared.limits.idle,
            Gate(shared.clone()),
        )
        .await?;
        ep.set_alpns(vec![SESSION_ALPN.to_vec()]);
        let port = ep
            .bound_sockets()
            .first()
            .map(SocketAddr::port)
            .ok_or_else(|| system("no socket"))?;
        let task = tokio::spawn(accept(ep.clone(), shared.clone(), Arc::new(handler)));
        Ok(Self {
            ep,
            shared,
            task,
            addr: SocketAddr::new(config.ip.into(), port),
        })
    }

    pub fn id(&self) -> EndpointId {
        self.shared.id
    }

    /// The UDP port it listens on.
    pub fn port(&self) -> u16 {
        self.addr.port()
    }

    /// The addresses of this computer a device can be told to use: only those the policy allows.
    pub fn addrs(&self) -> Vec<SocketAddr> {
        if !self.addr.ip().is_unspecified() {
            return vec![self.addr];
        }
        let addr = self.ep.addr();
        addr.ip_addrs()
            .filter(|a| (self.shared.policy)(a.ip().to_canonical()))
            .copied()
            .collect()
    }

    /// Let a key in from now on.
    pub fn add(&self, key: EndpointId) {
        lock(&self.shared.registry).pins.insert(key);
    }

    /// Take a key off the list and close its connections. When this returns, no handler gets another frame from it.
    /// Returns how many connections were closed.
    pub fn remove(&self, key: &EndpointId) -> usize {
        {
            let mut r = lock(&self.shared.registry);
            r.pins.remove(key);
            r.seen.remove(key);
        }
        self.shared.close(|k| k == key)
    }

    /// Replace the whole list; the connections of keys that are no longer on it are closed as in [`Host::remove`].
    pub fn set(&self, keys: impl IntoIterator<Item = EndpointId>) -> usize {
        let keys: HashSet<EndpointId> = keys.into_iter().collect();
        {
            let mut r = lock(&self.shared.registry);
            r.seen.retain(|k, _| keys.contains(k));
            r.pins.clone_from(&keys);
        }
        self.shared.close(|k| !keys.contains(k))
    }

    pub fn is_pinned(&self, key: &EndpointId) -> bool {
        lock(&self.shared.registry).pins.contains(key)
    }

    /// Close every connection, pairing included. Known devices stay known and may connect again.
    pub fn close_all(&self) -> usize {
        self.shared.close_pairing_connections();
        self.shared.close(|_| true)
    }

    /// Who is connected right now.
    pub fn connected(&self) -> Vec<Peer> {
        let r = lock(&self.shared.registry);
        r.live.values().map(|l| l.peer.clone()).collect()
    }

    /// Open a pairing window. A window that was open before is closed.
    pub async fn open_pairing(&self, options: PairingOptions) -> Result<PairingWindow> {
        pairing::open(&self.ep, &self.shared, self.addr, self.addrs(), options).await
    }

    /// Stop listening and close everything, telling the other sides.
    pub async fn shutdown(self) {
        self.shared.shut();
        self.task.abort();
        self.ep.close().await;
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.shared.shut();
        self.task.abort();
        // Everything is closed already; this lets the goodbye reach the devices before the socket goes away.
        if let Ok(rt) = tokio::runtime::Handle::try_current() {
            let ep = self.ep.clone();
            rt.spawn(async move { ep.close().await });
        }
    }
}

async fn accept<H: Handler>(ep: Endpoint, shared: Arc<Shared>, handler: Arc<H>) {
    while let Some(incoming) = ep.accept().await {
        // No handshake and no refusal for an address that has no business here.
        let IncomingAddr::Ip(from) = incoming.remote_addr() else {
            incoming.ignore();
            continue;
        };
        let ip = from.ip().to_canonical();
        if !shared.allowed(ip) {
            incoming.ignore();
            continue;
        }
        let proven = incoming.remote_addr_validated();
        let Some(seat) = shared.handshake_seat(ip, proven) else {
            if proven {
                incoming.refuse();
            } else {
                // Too many at once: from now on addresses prove first that they receive our packets.
                let _ = incoming.retry();
            }
            continue;
        };
        tokio::spawn(connection(
            incoming,
            from,
            seat,
            shared.clone(),
            handler.clone(),
        ));
    }
}

async fn connection<H: Handler>(
    incoming: Incoming,
    from: SocketAddr,
    seat: Seat<IpAddr>,
    shared: Arc<Shared>,
    handler: Arc<H>,
) {
    // Waits for the whole handshake: early (0-RTT) data, which could be a replay, never opens a connection.
    let Ok(Ok(conn)) = timeout(shared.limits.handshake, incoming.into_future()).await else {
        return;
    };
    drop(seat);
    match conn.alpn() {
        SESSION_ALPN => session(conn, from, shared, handler).await,
        PAIR_ALPN => {
            let n = {
                let mut r = lock(&shared.registry);
                if !r.open {
                    return;
                }
                r.next += 1;
                let n = r.next;
                r.pairing.insert(n, conn.clone());
                n
            };
            tokio::select! {
                () = pairing::serve(&shared, &conn, from.ip().to_canonical()) => {}
                () = forbidden_path(&conn, &shared.policy) => conn.close(close::REFUSED.into(), b""),
            }
            lock(&shared.registry).pairing.remove(&n);
        }
        _ => conn.close(close::REFUSED.into(), b""),
    }
}

async fn session<H: Handler>(
    conn: Connection,
    from: SocketAddr,
    shared: Arc<Shared>,
    handler: Arc<H>,
) {
    let Some((peer, cut)) = shared.admit(&conn, from) else {
        conn.close(close::REFUSED.into(), b"");
        return;
    };
    handler.connected(&peer);
    let forbidden = forbidden_path(&conn, &shared.policy);
    tokio::pin!(forbidden);
    // Dropped at the end of this function: every handler still running for this connection stops with it.
    let mut streams = JoinSet::new();
    loop {
        tokio::select! {
            () = &mut forbidden => {
                log::warn!("remote: {peer:?} is at an address that is not allowed or not known, disconnected");
                break;
            }
            s = conn.accept_bi() => {
                let Ok((send, recv)) = s else { break };
                let limits = &shared.limits;
                let tx = FrameTx::new(send, 0, limits.stall, cut.clone());
                let early = recv.is_0rtt();
                let rx = FrameRx::new(recv, 0, limits.frame, cut.clone());
                // Our own clients never send early data, so this is a replay or somebody else's program.
                if early {
                    break;
                }
                // QUIC counts streams that are open; a handler may outlive its stream, so tasks are counted too.
                if streams.len() >= limits.streams as usize {
                    tx.refuse(reset::BUSY);
                    continue;
                }
                streams.spawn(stream(tx, rx, peer.clone(), shared.clone(), handler.clone()));
            }
            Some(_) = streams.join_next() => {}
        }
    }
    cut.store(true, Ordering::Release);
    conn.close(close::REFUSED.into(), b"");
    shared.leave(peer.conn);
    streams.shutdown().await;
    handler.disconnected(&peer);
}

async fn stream<H: Handler>(
    mut tx: FrameTx,
    mut rx: FrameRx,
    peer: Peer,
    shared: Arc<Shared>,
    handler: Arc<H>,
) {
    let limits = &shared.limits;
    let first = timeout(limits.first_frame, async {
        let kind = rx.kind().await?;
        rx.set_max(kind.max_first());
        let first = rx.next().await?.ok_or(Error::Truncated)?;
        Ok::<_, Error>((kind, first))
    });
    let Ok(Ok((kind, first))) = first.await else {
        tx.refuse(reset::CUT);
        return;
    };
    rx.set_max(kind.max_in());
    tx.set_max(kind.max_out());
    match kind {
        Kind::Ping => {
            let _ = tx.send(&[]).await;
        }
        Kind::Request => {
            let answer = handler.request(peer, first).await;
            finish(tx, &answer).await;
        }
        Kind::Events => handler.events(peer, first, tx).await,
        Kind::Terminal => handler.terminal(peer, first, rx, tx).await,
        Kind::Upload => {
            let (size, open) = match parse_upload(&first) {
                Ok(p) if p.0 <= limits.upload => p,
                _ => {
                    rx.stop(reset::TOO_LARGE);
                    tx.refuse(reset::TOO_LARGE);
                    return;
                }
            };
            rx.gap = Some(limits.frame);
            let open = open.to_vec();
            let answer = handler.upload(peer, open, UploadRx::new(rx, size)).await;
            finish(tx, &answer).await;
        }
    }
}

async fn finish(mut tx: FrameTx, answer: &[u8]) {
    if answer.len() > MAX_ANSWER {
        log::error!(
            "remote: an answer of {} bytes is over the limit",
            answer.len()
        );
        tx.refuse(reset::TOO_LARGE);
    } else {
        let _ = tx.send(answer).await;
    }
}
