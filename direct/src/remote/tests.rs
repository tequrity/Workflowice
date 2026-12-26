use super::{
    client::moved,
    pairing::{ATTEMPTS, Hello, Reply, Role, Secret, Transcript, commitment},
    *,
};
use crate::new_secret;
use iroh::{EndpointAddr, endpoint::AfterHandshakeOutcome};
use std::{
    net::{Ipv4Addr, UdpSocket},
    sync::atomic::{AtomicU64, AtomicUsize, Ordering},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    time::{Instant, sleep, timeout},
};

const SOON: Duration = Duration::from_secs(5);

fn anyone() -> AddrPolicy {
    Arc::new(|_| true)
}

/// What the test handler saw.
#[derive(Default)]
struct Seen {
    requests: AtomicUsize,
    uploads: AtomicUsize,
    /// Bytes the events handler managed to push.
    pushed: AtomicU64,
    push_failed: AtomicUsize,
    /// Frames of terminal input.
    typed: AtomicUsize,
    connected: AtomicUsize,
    disconnected: AtomicUsize,
    upload_error: Mutex<Option<Error>>,
    peer: Mutex<Option<Peer>>,
}

struct Echo(Arc<Seen>);

impl Handler for Echo {
    async fn request(&self, peer: Peer, request: Vec<u8>) -> Vec<u8> {
        self.0.requests.fetch_add(1, Ordering::SeqCst);
        *lock(&self.0.peer) = Some(peer);
        if request == b"huge" {
            return vec![0; frame::MAX_ANSWER + 1];
        }
        [b"re:".as_slice(), &request].concat()
    }
    /// Pushes as much as the other side takes.
    async fn events(&self, _: Peer, _: Vec<u8>, mut out: FrameTx) {
        let piece = vec![7u8; frame::MAX_EVENT];
        while out.send(&piece).await.is_ok() {
            self.0
                .pushed
                .fetch_add(piece.len() as u64, Ordering::SeqCst);
        }
        self.0.push_failed.fetch_add(1, Ordering::SeqCst);
    }
    async fn terminal(&self, _: Peer, open: Vec<u8>, mut input: FrameRx, mut out: FrameTx) {
        if out.send(&open).await.is_err() {
            return;
        }
        while let Ok(Some(f)) = input.next().await {
            self.0.typed.fetch_add(1, Ordering::SeqCst);
            if out.send(&f).await.is_err() {
                return;
            }
        }
    }
    async fn upload(&self, _: Peer, open: Vec<u8>, mut body: UploadRx) -> Vec<u8> {
        self.0.uploads.fetch_add(1, Ordering::SeqCst);
        let mut n = 0u64;
        loop {
            match body.next().await {
                Ok(Some(p)) => n += p.len() as u64,
                Ok(None) => return format!("{}:{n}", String::from_utf8_lossy(&open)).into(),
                Err(e) => {
                    *lock(&self.0.upload_error) = Some(e);
                    return b"failed".to_vec();
                }
            }
        }
    }
    fn connected(&self, _: &Peer) {
        self.0.connected.fetch_add(1, Ordering::SeqCst);
    }
    fn disconnected(&self, _: &Peer) {
        self.0.disconnected.fetch_add(1, Ordering::SeqCst);
    }
}

fn id_of(secret: &[u8; 32]) -> EndpointId {
    SecretKey::from_bytes(secret).public()
}

fn at(port: u16) -> SocketAddr {
    SocketAddr::from(([127, 0, 0, 1], port))
}

async fn host_with(
    pins: &[EndpointId],
    policy: AddrPolicy,
    tune: impl FnOnce(&mut Limits),
) -> (Host, Arc<Seen>) {
    let mut c = HostConfig::new(new_secret(), 0, policy);
    c.pins = pins.to_vec();
    tune(&mut c.limits);
    let seen = Arc::new(Seen::default());
    let host = Host::start(c, Echo(seen.clone())).await.unwrap();
    (host, seen)
}

/// A host that knows one device, and that device.
async fn pair_of() -> (Host, Arc<Seen>, Client, Link) {
    pair_tuned(|_| {}).await
}

async fn pair_tuned(tune: impl FnOnce(&mut Limits)) -> (Host, Arc<Seen>, Client, Link) {
    let secret = new_secret();
    let (host, seen) = host_with(&[id_of(&secret)], anyone(), tune).await;
    let client = Client::bind(&secret, anyone()).await.unwrap();
    let link = client.link(host.id(), &[at(host.port())]);
    (host, seen, client, link)
}

#[derive(Debug)]
struct NoHooks;
impl EndpointHooks for NoHooks {
    async fn after_handshake<'a>(&'a self, _: &'a Connection) -> AfterHandshakeOutcome {
        AfterHandshakeOutcome::accept()
    }
}

/// An endpoint that follows none of our rules.
async fn raw(secret: &[u8; 32]) -> Endpoint {
    raw_at(secret, [127, 0, 0, 1]).await
}

async fn raw_at(secret: &[u8; 32], ip: [u8; 4]) -> Endpoint {
    let any = SocketAddr::from((ip, 0));
    endpoint(secret, any, 16, Duration::from_secs(20), NoHooks)
        .await
        .unwrap()
}

async fn raw_connect(ep: &Endpoint, host: &Host, alpn: &[u8]) -> Result<Connection> {
    let to = EndpointAddr::new(host.id()).with_ip_addr(at(host.port()));
    timeout(SOON, ep.connect(to, alpn))
        .await
        .map_err(|_| Error::Timeout)?
        .map_err(system)
}

async fn until(what: &str, f: impl Fn() -> bool) {
    let start = Instant::now();
    while !f() {
        assert!(start.elapsed() < SOON, "did not happen: {what}");
        sleep(Duration::from_millis(5)).await;
    }
}

// --- sessions ------------------------------------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn a_known_device_uses_every_kind_of_stream() {
    let (host, seen, client, link) = pair_of().await;
    let s = link.session().await.unwrap();
    assert_eq!(s.request(b"hi", SOON).await.unwrap(), b"re:hi");

    let (mut tx, mut rx) = s.terminal(b"channel 1").await.unwrap();
    assert_eq!(rx.next().await.unwrap().unwrap(), b"channel 1");
    for i in 0..50u8 {
        tx.send(&[i; 100]).await.unwrap();
        assert_eq!(rx.next().await.unwrap().unwrap(), [i; 100]);
    }
    tx.finish();
    assert_eq!(rx.next().await, Ok(None), "a clean end");

    let mut events = s.events(b"all").await.unwrap();
    assert_eq!(
        events.next().await.unwrap().unwrap().len(),
        frame::MAX_EVENT
    );
    drop(events);

    let file = vec![3u8; 1_000_000];
    let r = s
        .upload(b"a.png", file.len() as u64, file.as_slice(), SOON)
        .await;
    assert_eq!(r.unwrap(), b"a.png:1000000");
    let r = s.upload(b"empty", 0, [].as_slice(), SOON).await;
    assert_eq!(r.unwrap(), b"empty:0");

    let peer = lock(&seen.peer).clone().unwrap();
    assert_eq!(peer.key, client.id());
    assert_eq!(&peer.binding, s.binding(), "both ends compute the same");
    assert_eq!(host.connected(), [peer]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stranger_is_refused_and_the_handler_never_hears_of_it() {
    let (host, seen, _client, _link) = pair_of().await;
    let stranger = Client::bind(&new_secret(), anyone()).await.unwrap();
    let r = stranger.link(host.id(), &[at(host.port())]).session().await;
    assert_eq!(r.err(), Some(Error::Refused));
    assert_eq!(seen.connected.load(Ordering::SeqCst), 0);
    // Added while running, it gets in; no restart.
    host.add(stranger.id());
    let link = stranger.link(host.id(), &[at(host.port())]);
    assert!(link.session().await.is_ok());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_forbidden_source_address_is_ignored() {
    let secret = new_secret();
    // 127.0.0.2 plays the public address.
    let policy: AddrPolicy = Arc::new(|ip| ip != IpAddr::from([127, 0, 0, 2]));
    let (host, seen) = host_with(&[id_of(&secret)], policy, |_| {}).await;
    let to = [at(host.port())];

    let public = Client::bind_at(&secret, Ipv4Addr::new(127, 0, 0, 2), anyone())
        .await
        .unwrap();
    let r = public.link(host.id(), &to).session().await;
    assert!(matches!(r.err(), Some(Error::Unreachable(_))));
    assert_eq!(seen.connected.load(Ordering::SeqCst), 0);
    drop(public);

    let local = Client::bind_at(&secret, Ipv4Addr::new(127, 0, 0, 3), anyone())
        .await
        .unwrap();
    assert!(local.link(host.id(), &to).session().await.is_ok());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_client_never_calls_a_forbidden_address() {
    let (host, _seen, _c, _l) = pair_of().await;
    let client = Client::bind(&new_secret(), Arc::new(|_| false))
        .await
        .unwrap();
    let start = Instant::now();
    let r = client.link(host.id(), &[at(host.port())]).session().await;
    assert!(matches!(r.err(), Some(Error::Unreachable(_))));
    assert!(
        start.elapsed() < Duration::from_millis(500),
        "not even tried"
    );
}

/// The address this machine has on its network, if any. Sends nothing.
fn lan_ip() -> Option<IpAddr> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?;
    let ip = s.local_addr().ok()?.ip();
    (!ip.is_loopback() && !ip.is_unspecified()).then_some(ip)
}

/// Two ways to the host, like Wi-Fi and a VPN: the host sees the device under two addresses. If the host asks both for a
/// proof of the address (QUIC Retry), both demands reach the device together. Returns the addresses to call.
async fn two_ways(host: SocketAddr) -> [SocketAddr; 2] {
    let bind = || async { tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap() };
    let near = [bind().await, bind().await];
    let far = [bind().await, bind().await];
    let entries = [0, 1].map(|i: usize| near[i].local_addr().unwrap());
    tokio::spawn(async move {
        let mut buf = [[0; 2048]; 4];
        let [b0, b1, b2, b3] = &mut buf;
        let mut device = None;
        let mut demands = Vec::new();
        loop {
            let (way, packet) = tokio::select! {
                Ok((n, from)) = near[0].recv_from(b0) => {
                    device = Some(from);
                    let _ = far[0].send_to(&b0[..n], host).await;
                    continue;
                }
                Ok((n, from)) = near[1].recv_from(b1) => {
                    device = Some(from);
                    let _ = far[1].send_to(&b1[..n], host).await;
                    continue;
                }
                Ok((n, _)) = far[0].recv_from(b2) => (0, b2[..n].to_vec()),
                Ok((n, _)) = far[1].recv_from(b3) => (1, b3[..n].to_vec()),
            };
            let Some(device) = device else { continue };
            let is_retry = packet[0] & 0xF0 == 0xF0;
            demands.push((way, packet));
            if is_retry && demands.len() < 2 {
                continue;
            }
            for (way, packet) in demands.drain(..) {
                let _ = near[way].send_to(&packet, device).await;
            }
        }
    });
    entries
}

/// The first packets of a device go to every address it knows, so they arrive from several addresses of the device. A
/// proof of one of them must not be demanded from the others.
#[tokio::test(flavor = "multi_thread")]
async fn a_device_with_two_ways_to_the_host_gets_in_at_once() {
    for n in 0..5 {
        let secret = new_secret();
        let (host, _seen) = host_with(&[id_of(&secret)], anyone(), |_| {}).await;
        let ways = two_ways(at(host.port())).await;
        let client = Client::bind(&secret, anyone()).await.unwrap();
        let start = Instant::now();
        let r = client.link(host.id(), &ways).session().await;
        let took = start.elapsed();
        assert!(r.is_ok(), "attempt {n}: {:?} after {took:?}", r.err());
        assert!(took < Duration::from_secs(1), "attempt {n} took {took:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_path_from_a_forbidden_address_ends_the_connection() {
    if lan_ip().is_none() {
        eprintln!("skipped: this machine has no network address besides loopback");
        return;
    }
    // Only loopback is allowed. iroh soon adds a path through the network address of this same machine. On a busy
    // computer it sometimes doesn't: then there is nothing to forbid, and another connection is made.
    for _ in 0..10 {
        let secret = new_secret();
        let (host, seen) = host_with(
            &[id_of(&secret)],
            Arc::new(|ip: IpAddr| ip.is_loopback()),
            |_| {},
        )
        .await;
        let client = Client::bind(&secret, anyone()).await.unwrap();
        let link = client.link(host.id(), &[at(host.port())]);
        // The path may appear before the first answer or a moment after it.
        let _session = link.session().await;
        let cut = async {
            while seen.disconnected.load(Ordering::SeqCst) == 0 {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        if timeout(Duration::from_secs(3), cut).await.is_ok() {
            return;
        }
    }
    panic!("never: let in and then disconnected");
}

mod paths {
    use crate::remote::{Paths, UNKNOWN_PATH, watch_paths};
    use futures_util::stream;
    use std::{
        future::pending,
        sync::atomic::{AtomicUsize, Ordering},
        time::Duration,
    };
    use tokio::time::timeout;

    const LONG: Duration = Duration::from_secs(3600);

    #[tokio::test(start_paused = true)]
    async fn an_allowed_address_goes_on_and_a_forbidden_one_ends_at_once() {
        let quiet = || stream::pending::<()>();
        let allowed = watch_paths(|| Paths::Allowed, quiet(), pending::<()>());
        assert!(timeout(LONG, allowed).await.is_err());
        let forbidden = watch_paths(|| Paths::Forbidden, quiet(), pending::<()>());
        assert!(timeout(Duration::ZERO, forbidden).await.is_ok());
    }

    #[tokio::test(start_paused = true)]
    async fn a_connection_whose_address_stays_unknown_ends_but_changing_networks_does_not_end_it() {
        let lost = watch_paths(|| Paths::Unknown, stream::pending::<()>(), pending::<()>());
        assert!(
            timeout(UNKNOWN_PATH - Duration::from_secs(1), lost)
                .await
                .is_err()
        );
        // Events that change nothing don't start the wait anew.
        let ticks = stream::unfold((), |()| async {
            tokio::time::sleep(Duration::from_secs(1)).await;
            Some(((), ()))
        });
        let lost = watch_paths(|| Paths::Unknown, ticks, pending::<()>());
        assert!(
            timeout(UNKNOWN_PATH + Duration::from_secs(2), lost)
                .await
                .is_ok()
        );
        // The old address is gone, and the new one comes a moment later.
        let looks = AtomicUsize::new(0);
        let look = || match looks.fetch_add(1, Ordering::SeqCst) {
            0 => Paths::Unknown,
            _ => Paths::Allowed,
        };
        let moved = futures_util::StreamExt::chain(stream::iter([()]), stream::pending());
        assert!(
            timeout(LONG, watch_paths(look, moved, pending::<()>()))
                .await
                .is_err()
        );
    }

    #[tokio::test(start_paused = true)]
    async fn without_news_about_paths_only_a_closing_connection_is_left_alone() {
        let blind = watch_paths(|| Paths::Allowed, stream::empty::<()>(), pending::<()>());
        assert!(timeout(LONG, blind).await.is_ok());
        let closing = watch_paths(|| Paths::Allowed, stream::empty::<()>(), async {});
        assert!(timeout(LONG, closing).await.is_err());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn removing_a_device_cuts_its_open_terminal_at_once() {
    let (host, seen, client, link) = pair_of().await;
    let s = link.session().await.unwrap();
    let (mut tx, mut rx) = s.terminal(b"t").await.unwrap();
    rx.next().await.unwrap();
    // A steady flow of input, much of it already on the host when the key is removed.
    let typing = tokio::spawn(async move { while tx.send(&[1; 64]).await.is_ok() {} });
    let reading = tokio::spawn(async move { while let Ok(Some(_)) = rx.next().await {} });
    until("input flows", || seen.typed.load(Ordering::SeqCst) > 100).await;

    assert_eq!(host.remove(&client.id()), 1);
    let at_removal = seen.typed.load(Ordering::SeqCst);
    timeout(Duration::from_secs(1), async {
        let _ = typing.await;
        let _ = reading.await;
        assert_eq!(s.closed().await, Error::Refused);
    })
    .await
    .expect("cut at once");
    until("the handler is told", || {
        seen.disconnected.load(Ordering::SeqCst) == 1
    })
    .await;
    // One frame may have been on its way out of the queue at that very moment.
    assert!(seen.typed.load(Ordering::SeqCst) <= at_removal + 1);
    assert!(host.connected().is_empty());
    assert_eq!(link.session().await.err(), Some(Error::Refused));
}

#[tokio::test(flavor = "multi_thread")]
async fn replacing_the_list_disconnects_only_those_who_left() {
    let (a, b) = (new_secret(), new_secret());
    let (host, _seen) = host_with(&[id_of(&a), id_of(&b)], anyone(), |_| {}).await;
    let (ca, cb) = (
        Client::bind(&a, anyone()).await.unwrap(),
        Client::bind(&b, anyone()).await.unwrap(),
    );
    let to = [at(host.port())];
    let sa = ca.link(host.id(), &to).session().await.unwrap();
    let sb = cb.link(host.id(), &to).session().await.unwrap();
    assert_eq!(host.set([id_of(&a)]), 1);
    assert_eq!(sb.closed().await, Error::Refused);
    assert_eq!(sa.request(b"x", SOON).await.unwrap(), b"re:x");
}

#[tokio::test(flavor = "multi_thread")]
async fn close_all_ends_every_session_and_a_reconnect_is_a_new_one() {
    let (host, _seen, _client, link) = pair_of().await;
    let old = link.session().await.unwrap();
    let mut events = old.events(b"").await.unwrap();
    assert_eq!(host.close_all(), 1);
    timeout(SOON, async {
        while let Ok(Some(_)) = events.next().await {}
    })
    .await
    .expect("the stream ends");
    old.closed().await;
    assert!(old.request(b"x", SOON).await.is_err(), "never redirected");

    let new = link.session().await.unwrap();
    assert_ne!(
        old.binding(),
        new.binding(),
        "a confirmation does not carry over"
    );
    assert_eq!(new.request(b"x", SOON).await.unwrap(), b"re:x");
}

#[tokio::test(flavor = "multi_thread")]
async fn dropping_the_host_disconnects_and_frees_the_port() {
    let (host, _seen, _client, link) = pair_of().await;
    let s = link.session().await.unwrap();
    let port = host.port();
    host.shutdown().await;
    timeout(SOON, s.closed()).await.expect("told at once");
    let free = || UdpSocket::bind(("0.0.0.0", port)).is_ok();
    until("the port is free", free).await;

    // The same without a goodbye.
    let (host, _seen, _client, link) = pair_of().await;
    let s = link.session().await.unwrap();
    let port = host.port();
    drop(host);
    timeout(SOON, s.closed()).await.expect("told at once");
    let free = || UdpSocket::bind(("0.0.0.0", port)).is_ok();
    until("the port is free", free).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn one_connection_too_many_takes_the_place_of_the_oldest() {
    let secret = new_secret();
    let (host, _seen) = host_with(&[id_of(&secret)], anyone(), |l| l.per_device = 2).await;
    let mut clients = Vec::new();
    let mut open = Vec::new();
    for _ in 0..3 {
        let c = Client::bind(&secret, anyone()).await.unwrap();
        let l = c.link(host.id(), &[at(host.port())]);
        open.push(l.session().await.unwrap());
        clients.push((c, l));
    }
    let end = timeout(SOON, open[0].closed()).await.expect("told at once");
    assert_eq!(end, Error::Closed, "not a refusal: it may try again");
    assert!(open[1].ping(SOON).await.is_ok() && open[2].ping(SOON).await.is_ok());
    assert_eq!(host.connected().len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_connection_has_a_limited_number_of_streams() {
    let (_host, _seen, _client, link) = pair_tuned(|l| l.streams = 2).await;
    let s = link.session().await.unwrap();
    let mut open = Vec::new();
    for _ in 0..2 {
        let mut t = s.terminal(b"t").await.unwrap();
        t.1.next().await.unwrap();
        open.push(t);
    }
    let r = s.request(b"x", Duration::from_millis(400)).await;
    assert_eq!(r, Err(Error::Timeout));
    open.pop();
    assert_eq!(s.request(b"x", SOON).await.unwrap(), b"re:x");
}

#[test]
fn seats_are_limited_in_total_and_per_key_and_given_back() {
    let s = Seats::new(3, 2);
    let a = s.take(1).unwrap();
    let _b = s.take(1).unwrap();
    assert!(s.take(1).is_none(), "two for one key");
    let _c = s.take(2).unwrap();
    assert!(s.take(3).is_none(), "three in all");
    drop(a);
    assert!(s.take(3).is_some());
}

#[test]
fn a_forged_address_does_not_use_up_the_seats_of_its_owner() {
    let s = Seats::new(8, 4);
    let forged: Vec<_> = (0..10).map_while(|_| s.take_unproven(1)).collect();
    assert_eq!(forged.len(), 4);
    let real: Vec<_> = (0..10).map_while(|_| s.take(1)).collect();
    assert_eq!(real.len(), 4, "the owner has a proof");
}

#[test]
fn addresses_without_a_proof_never_take_more_than_half_of_the_seats() {
    let s = Seats::new(4, 2);
    let _a = s.take_unproven(1).unwrap();
    let _b = s.take_unproven(2).unwrap();
    assert!(s.take_unproven(3).is_none());
    let _c = s.take(3).unwrap();
    let _d = s.take(4).expect("the rest is for those with a proof");
    assert!(s.take(5).is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_crowd_of_strangers_does_not_keep_a_known_device_out() {
    let (host, _seen, _client, link) = pair_tuned(|l| l.strangers = 2).await;
    link.session().await.unwrap();
    let to = EndpointAddr::new(host.id()).with_ip_addr(at(host.port()));
    let crowd: Vec<_> = (0..12)
        .map(|_| {
            let to = to.clone();
            tokio::spawn(async move {
                let ep = raw_at(&new_secret(), [127, 0, 0, 9]).await;
                for _ in 0..5 {
                    let _ = timeout(SOON, ep.connect(to.clone(), SESSION_ALPN)).await;
                }
            })
        })
        .collect();
    for _ in 0..5 {
        link.disconnect();
        link.session().await.expect("still let in");
    }
    for c in crowd {
        c.abort();
    }
    assert_eq!(
        host.connected()
            .iter()
            .filter(|p| p.key != link.own_id())
            .count(),
        0
    );
}

// --- frames --------------------------------------------------------------------------------------------------------

/// Sends raw bytes on a fresh stream of a known device, ends the stream, and returns whether an answer came.
async fn raw_stream(conn: &Connection, bytes: &[u8]) -> bool {
    let (mut tx, mut rx) = conn.open_bi().await.unwrap();
    let _ = tx.write_all(bytes).await;
    let _ = tx.finish();
    let r = timeout(SOON, rx.read_to_end(1 << 21)).await.expect("ended");
    r.is_ok_and(|b| !b.is_empty())
}

#[tokio::test(flavor = "multi_thread")]
async fn bad_frames_end_their_stream_and_nothing_else() {
    let secret = new_secret();
    let (host, seen) = host_with(&[id_of(&secret)], anyone(), |l| {
        l.upload = 1000;
        l.first_frame = Duration::from_millis(300);
    })
    .await;
    let ep = raw(&secret).await;
    let conn = raw_connect(&ep, &host, SESSION_ALPN).await.unwrap();
    let huge = [&[1u8][..], &u32::MAX.to_be_bytes()].concat();
    assert!(!raw_stream(&conn, &huge).await, "a length over the limit");
    let over = [&[1u8][..], &(frame::MAX_REQUEST as u32 + 1).to_be_bytes()].concat();
    assert!(!raw_stream(&conn, &over).await, "one byte over the limit");
    assert!(
        !raw_stream(&conn, &[1, 0, 0, 0, 100, 1, 2, 3]).await,
        "cut off"
    );
    assert!(
        !raw_stream(&conn, &[1, 0, 0]).await,
        "cut off in the length"
    );
    assert!(
        !raw_stream(&conn, &[9, 0, 0, 0, 0]).await,
        "an unknown kind"
    );
    assert!(!raw_stream(&conn, &[]).await, "nothing");
    assert!(!raw_stream(&conn, &[4, 0, 0, 0, 2, 0, 0]).await, "no size");
    let big = [&[4u8, 0, 0, 0, 8][..], &1001u64.to_be_bytes()].concat();
    assert!(!raw_stream(&conn, &big).await, "an upload over the cap");
    assert_eq!(seen.requests.load(Ordering::SeqCst), 0);
    assert_eq!(seen.uploads.load(Ordering::SeqCst), 0);

    // More than declared, less than declared, an empty piece.
    let head = [&[4u8, 0, 0, 0, 8][..], &3u64.to_be_bytes()].concat();
    for (tail, error) in [
        (&[0u8, 0, 0, 4, 1, 2, 3, 4][..], Error::TooLarge),
        (&[0, 0, 0, 1, 1], Error::Truncated),
        (&[0, 0, 0, 2, 1], Error::Truncated),
        (
            &[0, 0, 0, 0],
            Error::Protocol("an empty piece of an upload"),
        ),
    ] {
        raw_stream(&conn, &[&head, tail].concat()).await;
        assert_eq!(lock(&seen.upload_error).take(), Some(error));
    }

    // A stream that never says what it wants.
    let (mut tx, mut rx) = conn.open_bi().await.unwrap();
    tx.write_all(&[1, 0]).await.unwrap();
    assert!(timeout(SOON, rx.read_to_end(10)).await.unwrap().is_err());

    assert!(
        raw_stream(&conn, &[1, 0, 0, 0, 1, b'x']).await,
        "still alive"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn too_long_answers_and_requests_are_not_sent() {
    let (_host, seen, _client, link) = pair_of().await;
    let s = link.session().await.unwrap();
    assert!(s.request(b"huge", SOON).await.is_err());
    let long = vec![0; frame::MAX_REQUEST + 1];
    assert_eq!(s.request(&long, SOON).await, Err(Error::TooLarge));
    assert_eq!(seen.requests.load(Ordering::SeqCst), 1);
    let (mut tx, _rx) = s.terminal(b"").await.unwrap();
    let r = tx.send(&vec![0; frame::MAX_TERMINAL + 1]).await;
    assert_eq!(r, Err(Error::TooLarge));
    tx.send(b"fits").await.expect("the stream is still good");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_slow_reader_holds_the_sender_back_and_loses_only_its_stream() {
    let (_host, seen, _client, link) = pair_tuned(|l| l.stall = Duration::from_secs(1)).await;
    let s = link.session().await.unwrap();
    let unread = s.events(b"").await.unwrap();
    sleep(Duration::from_millis(500)).await;
    let pushed = seen.pushed.load(Ordering::SeqCst);
    assert!(pushed > 0);
    assert!(
        pushed <= u64::from(STREAM_WINDOW),
        "{pushed} bytes accepted"
    );
    // The others are not affected.
    assert_eq!(s.request(b"x", SOON).await.unwrap(), b"re:x");
    until("the stalled stream is given up", || {
        seen.push_failed.load(Ordering::SeqCst) == 1
    })
    .await;
    assert_eq!(seen.pushed.load(Ordering::SeqCst), pushed);
    drop(unread);
    assert_eq!(s.request(b"x", SOON).await.unwrap(), b"re:x");
}

// --- the client ----------------------------------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn an_unreachable_host_does_not_delay_another() {
    let (_host, _seen, client, link) = pair_of().await;
    // A bound socket that never answers.
    let silent = UdpSocket::bind("127.0.0.1:0").unwrap();
    let dead = client.link(id_of(&new_secret()), &[silent.local_addr().unwrap()]);
    let waiting = tokio::spawn({
        let dead = dead.clone();
        async move { dead.session().await.err() }
    });
    sleep(Duration::from_millis(50)).await;
    let start = Instant::now();
    for _ in 0..20 {
        let s = link.session().await.unwrap();
        s.request(b"x", SOON).await.unwrap();
    }
    assert!(start.elapsed() < Duration::from_secs(1));
    assert!(!waiting.is_finished());
    assert_eq!(dead.probe().await, Err(Error::Timeout));
    assert!(link.probe().await.unwrap() < Duration::from_secs(1));
    assert!(matches!(
        waiting.await.unwrap(),
        Some(Error::Unreachable(_))
    ));
}

#[tokio::test(flavor = "multi_thread")]
async fn one_good_address_among_several_is_enough() {
    let (host, _seen, client, _link) = pair_of().await;
    let silent = UdpSocket::bind("127.0.0.1:0").unwrap();
    let addrs = [silent.local_addr().unwrap(), at(host.port())];
    let start = Instant::now();
    client.link(host.id(), &addrs).session().await.unwrap();
    assert!(start.elapsed() < Duration::from_secs(2));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_forgotten_host_is_disconnected_and_its_link_is_dead() {
    let (host, _seen, client, link) = pair_of().await;
    let s = link.session().await.unwrap();
    client.forget(&host.id());
    assert!(!s.is_open());
    assert_eq!(link.session().await.err(), Some(Error::Closed));
}

/// A host with the given key and port.
async fn host_at(secret: [u8; 32], port: u16, pin: EndpointId) -> Host {
    let mut c = HostConfig::new(secret, port, anyone());
    c.pins = vec![pin];
    Host::start(c, Echo(Arc::default())).await.unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn waking_up_replaces_a_pending_attempt_at_once() {
    let (host_secret, secret) = (new_secret(), new_secret());
    let client = Client::bind(&secret, anyone()).await.unwrap();
    let first = host_at(host_secret, 0, client.id()).await;
    let port = first.port();
    let link = client.link(first.id(), &[at(port)]);
    let old = link.session().await.unwrap();
    first.shutdown().await;
    old.closed().await;

    // The host is gone; an attempt is under way. It repeats its first packet after about 1 s, then 3 s.
    let pending = tokio::spawn({
        let link = link.clone();
        async move { link.session().await }
    });
    sleep(Duration::from_millis(1300)).await;
    assert!(!pending.is_finished());
    let _back = host_at(host_secret, port, client.id()).await;

    let start = Instant::now();
    let woken = link.wake().await.unwrap();
    assert!(
        start.elapsed() < Duration::from_millis(700),
        "took {:?}",
        start.elapsed()
    );
    // Whoever was waiting for the old attempt gets the new session, not an error.
    assert_eq!(pending.await.unwrap().unwrap().binding(), woken.binding());
}

#[tokio::test(flavor = "multi_thread")]
async fn waking_up_drops_a_connection_that_no_longer_answers() {
    let (host_secret, secret) = (new_secret(), new_secret());
    let client = Client::bind(&secret, anyone()).await.unwrap();
    let me = client.id();
    // This host lives on a thread of its own, which then stops: frozen, with nobody told about it.
    let (port_tx, port_rx) = tokio::sync::oneshot::channel();
    let (freeze, frozen) = std::sync::mpsc::channel::<()>();
    let (done, finished) = std::sync::mpsc::channel::<()>();
    let thread = std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let host = host_at(host_secret, 0, me).await;
            port_tx.send(host.port()).unwrap();
            while frozen.try_recv().is_err() {
                sleep(Duration::from_millis(5)).await;
            }
            let _ = finished.recv();
        });
    });
    let host_id = id_of(&host_secret);
    let link = client.link(host_id, &[at(port_rx.await.unwrap())]);
    let old = link.session().await.unwrap();
    assert_eq!(
        link.wake().await.unwrap().binding(),
        old.binding(),
        "a live connection is kept"
    );
    freeze.send(()).unwrap();
    sleep(Duration::from_millis(50)).await;

    let again = host_at(host_secret, 0, me).await;
    client.link(host_id, &[at(again.port())]);
    let start = Instant::now();
    let new = link.wake().await.unwrap();
    assert!(
        start.elapsed() < Duration::from_millis(1700),
        "took {:?}",
        start.elapsed()
    );
    assert_ne!(new.binding(), old.binding());
    assert!(!old.is_open());
    drop(done);
    thread.join().unwrap();
}

// --- pairing -------------------------------------------------------------------------------------------------------

async fn pairing_host() -> Host {
    host_with(&[], anyone(), |_| {}).await.0
}

fn options(mode: Mode) -> PairingOptions {
    PairingOptions::new(mode, b"Desk".to_vec())
}

/// The invitation as the client would use it here: over loopback.
fn local(i: &Invitation, port: u16) -> Invitation {
    match i.clone() {
        Invitation::Qr { host, secret, .. } => Invitation::Qr {
            host,
            secret,
            addrs: vec![at(port)],
        },
        Invitation::Code { code, addr } => Invitation::Code {
            addr: at(addr.port()),
            code,
        },
    }
}

async fn phone() -> Client {
    Client::bind(&new_secret(), anyone()).await.unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn both_ways_to_pair_end_with_the_same_words_and_a_working_session() {
    for mode in [Mode::Qr, Mode::Code] {
        let host = pairing_host().await;
        let mut window = host.open_pairing(options(mode)).await.unwrap();
        // The picture carries the same as the value.
        if let Some(text) = window.invitation().qr_text() {
            assert_eq!(Invitation::parse_qr(&text).unwrap(), *window.invitation());
        }
        let invitation = local(window.invitation(), host.port());
        let phone = phone().await;
        let (offer, request) = tokio::join!(phone.pair(&invitation, b"Phone"), window.wait());
        let (offer, request) = (offer.unwrap(), request.unwrap());
        assert_eq!(offer.words(), request.words());
        assert_eq!((offer.host(), request.key()), (host.id(), phone.id()));
        assert_eq!(
            (offer.info(), request.info()),
            (&b"Desk"[..], &b"Phone"[..])
        );
        // Nothing is trusted yet.
        assert!(!host.is_pinned(&phone.id()));
        let link = phone.link(host.id(), &[at(host.port())]);
        assert_eq!(link.session().await.err(), Some(Error::Refused));

        let on_host = async {
            let ok = request.approve().await.unwrap();
            host.add(ok.key);
            ok.done(b"control").await.unwrap();
        };
        let (paired, ()) = tokio::join!(offer.confirm(), on_host);
        let paired = paired.unwrap();
        assert_eq!(
            (paired.host, &paired.grant[..]),
            (host.id(), &b"control"[..])
        );
        let s = link.session().await.unwrap();
        assert_eq!(s.request(b"x", SOON).await.unwrap(), b"re:x");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn neither_side_goes_on_without_the_other() {
    let host = pairing_host().await;
    let phone = phone().await;
    for host_says_no in [true, false] {
        let mut window = host.open_pairing(options(Mode::Qr)).await.unwrap();
        let invitation = local(window.invitation(), host.port());
        let (offer, request) = tokio::join!(phone.pair(&invitation, b""), window.wait());
        let (offer, request) = (offer.unwrap(), request.unwrap());
        if host_says_no {
            let phone_side = tokio::spawn(offer.confirm());
            sleep(Duration::from_millis(100)).await;
            assert!(
                !phone_side.is_finished(),
                "waits for the person at the host"
            );
            request.refuse();
            assert_eq!(phone_side.await.unwrap(), Err(Error::Declined));
        } else {
            let host_side = tokio::spawn(request.approve());
            sleep(Duration::from_millis(100)).await;
            assert!(
                !host_side.is_finished(),
                "waits for the person at the phone"
            );
            offer.refuse();
            assert_eq!(host_side.await.unwrap().err(), Some(Error::Declined));
        }
    }
    assert!(!host.is_pinned(&phone.id()));
}

#[tokio::test(flavor = "multi_thread")]
async fn without_a_window_nobody_can_pair() {
    let host = pairing_host().await;
    let ep = raw(&new_secret()).await;
    assert!(raw_connect(&ep, &host, PAIR_ALPN).await.is_err());
    let window = host.open_pairing(options(Mode::Qr)).await.unwrap();
    let invitation = local(window.invitation(), host.port());
    drop(window);
    assert!(phone().await.pair(&invitation, b"").await.is_err());
}

fn wrong(code: &Code) -> Code {
    let first = code.to_string();
    let other = if first.starts_with('0') { "1" } else { "0" };
    Code::parse(&format!("{other}{}", &first[1..])).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_code_is_refused_and_the_right_one_still_works() {
    let host = pairing_host().await;
    let mut window = host.open_pairing(options(Mode::Code)).await.unwrap();
    let Invitation::Code { code, addr } = *window.invitation() else {
        unreachable!()
    };
    let addr = at(addr.port());
    let phone = phone().await;
    for _ in 0..ATTEMPTS - 1 {
        let bad = Invitation::Code {
            addr,
            code: wrong(&code),
        };
        assert_eq!(phone.pair(&bad, b"").await.err(), Some(Error::WrongCode));
    }
    let good = Invitation::Code { addr, code };
    let (offer, request) = tokio::join!(phone.pair(&good, b""), window.wait());
    assert_eq!(offer.unwrap().words(), request.unwrap().words());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_code_works_when_the_tcp_port_of_that_number_is_taken() {
    let host = pairing_host().await;
    // Held by this test, or by somebody else already: either way the host cannot have it.
    let _taken = std::net::TcpListener::bind(("0.0.0.0", host.port()));
    let mut window = host.open_pairing(options(Mode::Code)).await.unwrap();
    let Invitation::Code { addr, .. } = window.invitation() else {
        unreachable!()
    };
    assert_ne!(addr.port(), host.port());
    let invitation = local(window.invitation(), host.port());
    let phone = phone().await;
    let (offer, request) = tokio::join!(phone.pair(&invitation, b""), window.wait());
    assert_eq!(offer.unwrap().words(), request.unwrap().words());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_sixth_attempt_fails_even_with_the_right_code() {
    let host = pairing_host().await;
    let mut window = host.open_pairing(options(Mode::Code)).await.unwrap();
    let Invitation::Code { code, addr } = *window.invitation() else {
        unreachable!()
    };
    let addr = at(addr.port());
    let phone = phone().await;
    for _ in 0..ATTEMPTS {
        let bad = Invitation::Code {
            addr,
            code: wrong(&code),
        };
        assert_eq!(phone.pair(&bad, b"").await.err(), Some(Error::WrongCode));
    }
    assert_eq!(window.wait().await.err(), Some(Error::TooManyAttempts));
    let good = Invitation::Code { addr, code };
    assert!(phone.pair(&good, b"").await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_expired_window_lets_nobody_in() {
    let host = pairing_host().await;
    let mut o = options(Mode::Qr);
    o.window = Duration::from_millis(200);
    let mut window = host.open_pairing(o).await.unwrap();
    assert_eq!(window.wait().await.err(), Some(Error::Expired));
    let invitation = local(window.invitation(), host.port());
    assert!(phone().await.pair(&invitation, b"").await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_invitation_works_once() {
    let host = pairing_host().await;
    let mut window = host.open_pairing(options(Mode::Code)).await.unwrap();
    let invitation = local(window.invitation(), host.port());
    let first = phone().await;
    let (offer, request) = tokio::join!(first.pair(&invitation, b""), window.wait());
    let (_offer, request) = (offer.unwrap(), request.unwrap());
    // While the first one is still being decided, and after.
    assert!(phone().await.pair(&invitation, b"").await.is_err());
    drop(request);
    assert!(phone().await.pair(&invitation, b"").await.is_err());
}

/// The client's part of pairing by hand: what an attacker who knows the secret would do.
struct Knock {
    conn: Connection,
    tx: FrameTx,
    rx: FrameRx,
    commit: [u8; 32],
    reply: Reply,
}

async fn knock(ep: &Endpoint, host: &Host, secret: &Secret, nonce: &[u8; 32]) -> Knock {
    let conn = raw_connect(ep, host, PAIR_ALPN).await.unwrap();
    let b = binding(
        &conn,
        b"workflowice/remote-pair/1 binding",
        &host.id(),
        &ep.id(),
    )
    .unwrap();
    let commit = commitment(&host.id(), &ep.id(), nonce);
    let (send, recv) = conn.open_bi().await.unwrap();
    let mut tx = FrameTx::new(send, 1024, SOON, Default::default());
    let mut rx = FrameRx::new(recv, 1024, SOON, Default::default());
    let hello = Hello {
        commit,
        proof: secret.prove(Role::Client, &b, &commit, &[0; 32]),
        info: b"middle".to_vec(),
    };
    tx.send(&hello.encode()).await.unwrap();
    let reply = Reply::parse(&rx.next().await.unwrap().unwrap()).unwrap();
    Knock {
        conn,
        tx,
        rx,
        commit,
        reply,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_changed_commitment_ends_pairing_and_spends_the_window() {
    let host = pairing_host().await;
    let mut window = host.open_pairing(options(Mode::Qr)).await.unwrap();
    let Invitation::Qr { secret, .. } = window.invitation().clone() else {
        unreachable!()
    };
    let ep = raw(&new_secret()).await;
    let mut k = knock(&ep, &host, &Secret::Qr(secret), &[1; 32]).await;
    // Having seen the host's number, the attacker would like another one of its own.
    k.tx.send(&[2; 32]).await.unwrap();
    assert!(matches!(
        window.wait().await.err(),
        Some(Error::Protocol(_))
    ));
    // The end of the stream or an error, depending on what arrives first, but never another message.
    assert!(!matches!(k.rx.next().await, Ok(Some(_))));
    let invitation = local(window.invitation(), host.port());
    assert!(phone().await.pair(&invitation, b"").await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn backing_out_after_seeing_the_hosts_number_spends_the_window() {
    let host = pairing_host().await;
    let mut window = host.open_pairing(options(Mode::Qr)).await.unwrap();
    let Invitation::Qr { secret, .. } = window.invitation().clone() else {
        unreachable!()
    };
    let ep = raw(&new_secret()).await;
    let k = knock(&ep, &host, &Secret::Qr(secret), &[1; 32]).await;
    k.conn.close(0u32.into(), b"");
    assert!(window.wait().await.is_err());
    assert!(raw_connect(&ep, &host, PAIR_ALPN).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_middleman_who_knows_the_code_cannot_make_the_words_match() {
    let host = pairing_host().await;
    let mut window = host.open_pairing(options(Mode::Code)).await.unwrap();
    let Invitation::Code { code, .. } = *window.invitation() else {
        unreachable!()
    };
    let secret = Secret::Code(code);

    // The attacker answers the phone at its own address, with its own key.
    let fake = raw(&new_secret()).await;
    fake.set_alpns(vec![PAIR_ALPN.to_vec()]);
    let fake_addr = fake.bound_sockets()[0];
    let tcp = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let fake_door = tcp.local_addr().unwrap();
    let phone = phone().await;
    let phone_id = phone.id();
    let calling = tokio::spawn(async move {
        let to = Invitation::Code {
            addr: fake_door,
            code,
        };
        phone.pair(&to, b"Phone").await.map(|o| (phone, o))
    });
    let (mut asked, _) = tcp.accept().await.unwrap();
    asked.read_exact(&mut [0; 8]).await.unwrap();
    let answer = [
        b"WFPAIR1!".as_slice(),
        fake.id().as_bytes(),
        &fake_addr.port().to_be_bytes(),
    ]
    .concat();
    asked.write_all(&answer).await.unwrap();

    let conn = fake.accept().await.unwrap().await.unwrap();
    let b = binding(
        &conn,
        b"workflowice/remote-pair/1 binding",
        &fake.id(),
        &phone_id,
    )
    .unwrap();
    let (send, recv) = conn.accept_bi().await.unwrap();
    let mut tx = FrameTx::new(send, 1024, SOON, Default::default());
    let mut rx = FrameRx::new(recv, 1024, SOON, Default::default());
    let hello = Hello::parse(&rx.next().await.unwrap().unwrap()).unwrap();
    // It calls the real host and passes the host's number on to the phone.
    let mut k = knock(&fake, &host, &secret, &[9; 32]).await;
    let reply = Reply {
        nonce: k.reply.nonce,
        proof: secret.prove(Role::Host, &b, &hello.commit, &k.reply.nonce),
        info: vec![],
    };
    tx.send(&reply.encode()).await.unwrap();
    k.tx.send(&[9; 32]).await.unwrap();

    let (_phone, offer) = calling.await.unwrap().unwrap();
    let request = window.wait().await.unwrap();
    assert_ne!(offer.words(), request.words());
    assert_eq!(request.key(), fake.id(), "the host sees the attacker's key");
    // Even the attacker's best knowledge of the host's side gives the host's words, not the phone's.
    let host_side = Transcript {
        host: host.id(),
        client: fake.id(),
        commit: k.commit,
        client_nonce: [9; 32],
        host_nonce: k.reply.nonce,
    };
    assert_eq!(host_side.words(), request.words());
}

#[test]
fn the_words_depend_on_every_part_of_the_transcript() {
    let (a, b) = (id_of(&[1; 32]), id_of(&[2; 32]));
    let t = |host, client, commit, client_nonce, host_nonce| {
        Transcript {
            host,
            client,
            commit: [commit; 32],
            client_nonce: [client_nonce; 32],
            host_nonce: [host_nonce; 32],
        }
        .words()
    };
    let words = t(a, b, 3, 4, 5);
    // Fixed forever: both sides, whatever their version, must show the same.
    assert_eq!(words.to_string(), "high rifle rare paper");
    for other in [
        t(b, a, 3, 4, 5),
        t(a, b, 0, 4, 5),
        t(a, b, 3, 0, 5),
        t(a, b, 3, 4, 0),
    ] {
        assert_ne!(words, other);
    }
}

#[test]
fn the_word_list_is_complete_and_easy_to_tell_apart() {
    let all: Vec<&str> = include_str!("words.txt").lines().collect();
    assert_eq!(all.len(), 2048);
    let starts: std::collections::HashSet<&str> =
        all.iter().map(|w| &w[..w.len().min(4)]).collect();
    assert_eq!(starts.len(), 2048);
    assert!(
        all.iter()
            .all(|w| (3..=8).contains(&w.len()) && w.bytes().all(|b| b.is_ascii_lowercase()))
    );
    let sum = ring::digest::digest(&ring::digest::SHA256, include_str!("words.txt").as_bytes());
    assert_eq!(
        data_encoding::HEXLOWER.encode(sum.as_ref()),
        "2f5eed53a4727b4bf8880d8f3f199efc90e58503646d9ff8eff3a2ed3b24dbda"
    );
}

#[test]
fn a_typed_code_forgives_how_it_was_typed() {
    let code = Code::parse("01AB-CD9Z").unwrap();
    assert_eq!(code.to_string(), "01AB-CD9Z");
    assert_eq!(Code::parse(" oiab cd9z ").unwrap(), code);
    for bad in ["", "01AB-CD9", "01AB-CD9ZZ", "01AB-CD9U", "01AB-CD9й"] {
        assert!(Code::parse(bad).is_err(), "{bad}");
    }
    assert!(!format!("{code:?}").contains("01AB"), "not in logs");
}

/// The parsers get noise, and valid messages with a few bytes changed. The same as the fuzz targets, for a machine
/// without cargo-fuzz.
#[test]
fn parsers_survive_random_bytes() {
    let mut x = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = move || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    let qr = Invitation::Qr {
        host: id_of(&[1; 32]),
        addrs: vec![at(1), "[fd00::1]:2".parse().unwrap()],
        secret: [5; 16],
    }
    .qr_text()
    .unwrap();
    for round in 0..200_000u32 {
        let len = (next() % 200) as usize;
        let mut b: Vec<u8> = (0..len).map(|_| next() as u8).collect();
        if round % 4 == 0 {
            b = qr.clone().into_bytes();
            let at = (next() % b.len() as u64) as usize;
            b[at] = next() as u8;
        } else if round % 4 == 1 && b.len() > 4 {
            b[..3].fill(0);
        }
        parse_everything(&b);
    }
}

/// What must hold for any input.
fn parse_everything(b: &[u8]) {
    if let Ok(Some(f)) = frame::decode(b, 64) {
        assert!(f.len() <= 64);
        assert_eq!(frame::encode(f, 64).unwrap(), b[..4 + f.len()]);
    }
    let _ = frame::parse_upload(b);
    let _ = b.first().map(|k| Kind::parse(*k));
    if let Ok(h) = Hello::parse(b) {
        assert_eq!(h.encode(), b);
    }
    if let Ok(r) = Reply::parse(b) {
        assert_eq!(r.encode(), b);
    }
    if let Ok(s) = std::str::from_utf8(b) {
        if let Ok(i) = Invitation::parse_qr(s) {
            assert_eq!(i.qr_text().unwrap(), s.trim());
        }
        if let Ok(c) = Code::parse(s) {
            assert_eq!(Code::parse(&c.to_string()).unwrap(), c);
        }
    }
}

#[tokio::test]
async fn a_change_of_the_way_to_a_host_is_noticed() {
    let client = Client::bind(&new_secret(), anyone()).await.unwrap();
    client.link(id_of(&new_secret()), &[at(40000)]);
    let ways = client.ways();
    assert_eq!(ways[&at(40000)], Some([127, 0, 0, 1].into()));
    assert!(!moved(&ways, &client.ways()));
    let other = |ip| HashMap::from([(at(40000), ip)]);
    assert!(moved(&ways, &other(Some([10, 0, 0, 2].into()))));
    assert!(moved(&ways, &other(None)), "the way is gone");
    assert!(moved(&other(None), &ways), "and is back");
    // A computer that has just been added isn't a move.
    client.link(id_of(&new_secret()), &[at(40001)]);
    assert!(!moved(&ways, &client.ways()));
}
