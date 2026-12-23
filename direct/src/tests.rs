use super::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// A TCP echo server standing in for the node's HTTPS port.
async fn echo() -> SocketAddr {
    let l = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let a = l.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut s, _)) = l.accept().await {
            tokio::spawn(async move {
                let (mut r, mut w) = s.split();
                let _ = tokio::io::copy(&mut r, &mut w).await;
            });
        }
    });
    a
}

struct Pair {
    node: Endpoint,
    node_allow: Allow,
    device_secret: [u8; 32],
    device_id: EndpointId,
}

async fn node() -> Pair {
    let device_secret = new_secret();
    let device_id = key_id(&public_id(&device_secret)).unwrap();
    let node_allow = Allow::new([device_id]);
    let node = bind(
        &new_secret(),
        &Relay::Off,
        node_allow.clone(),
        0,
        Side::Node,
    )
    .await
    .unwrap();
    tokio::spawn(serve(
        node.clone(),
        node_allow.clone(),
        echo().await.to_string(),
    ));
    Pair {
        node,
        node_allow,
        device_secret,
        device_id,
    }
}

fn local(ep: &Endpoint) -> SocketAddr {
    let port = ep.bound_sockets().first().unwrap().port();
    SocketAddr::from(([127, 0, 0, 1], port))
}

async fn device(p: &Pair, secret: &[u8; 32]) -> Forwarder {
    let node_id = p.node.id();
    let ep = bind(secret, &Relay::Off, Allow::new([node_id]), 0, Side::Device)
        .await
        .unwrap();
    let addr = node_addr(&node_id.to_string(), &Relay::Off, &[local(&p.node)]).unwrap();
    Forwarder::start(ep, addr).await.unwrap()
}

async fn round_trip(f: &Forwarder, text: &[u8]) -> std::io::Result<Vec<u8>> {
    let mut s = TcpStream::connect(f.local).await?;
    s.write_all(text).await?;
    s.shutdown().await?;
    let mut back = Vec::new();
    tokio::time::timeout(Duration::from_secs(10), s.read_to_end(&mut back)).await??;
    Ok(back)
}

#[tokio::test(flavor = "multi_thread")]
async fn an_allowed_device_reaches_the_node_port_through_the_pipe() {
    let p = node().await;
    let f = device(&p, &p.device_secret).await;
    assert_eq!(
        round_trip(&f, b"GET /v1/health").await.unwrap(),
        b"GET /v1/health"
    );
    assert_eq!(f.path().await, Path::Direct);
}

#[tokio::test(flavor = "multi_thread")]
async fn several_requests_share_one_connection() {
    let p = node().await;
    let f = device(&p, &p.device_secret).await;
    for i in 0..5 {
        let t = format!("request {i}");
        assert_eq!(round_trip(&f, t.as_bytes()).await.unwrap(), t.as_bytes());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stranger_gets_nothing_through() {
    let p = node().await;
    let f = device(&p, &new_secret()).await;
    assert!(
        round_trip(&f, b"hello")
            .await
            .unwrap_or_default()
            .is_empty()
    );
    assert_eq!(f.path().await, Path::None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_device_added_later_gets_in_without_a_restart() {
    let p = node().await;
    let late = new_secret();
    let f = device(&p, &late).await;
    assert!(round_trip(&f, b"x").await.unwrap_or_default().is_empty());
    p.node_allow
        .set([p.device_id, key_id(&public_id(&late)).unwrap()]);
    assert_eq!(round_trip(&f, b"now").await.unwrap(), b"now");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_device_does_not_talk_to_a_node_with_another_key() {
    let p = node().await;
    // The device expects a different node key: the real node is not on its list.
    let ep = bind(
        &p.device_secret,
        &Relay::Off,
        Allow::new([key_id(&public_id(&new_secret())).unwrap()]),
        0,
        Side::Device,
    )
    .await
    .unwrap();
    let addr = node_addr(&p.node.id().to_string(), &Relay::Off, &[local(&p.node)]).unwrap();
    let f = Forwarder::start(ep, addr).await.unwrap();
    assert!(round_trip(&f, b"x").await.unwrap_or_default().is_empty());
}

#[test]
fn relay_settings_are_read_and_checked() {
    assert_eq!(Relay::parse("off").unwrap(), Relay::Off);
    assert_eq!(Relay::parse("").unwrap(), Relay::Off);
    assert_eq!(Relay::parse("none").unwrap(), Relay::Off);
    assert_eq!(Relay::parse("public").unwrap(), Relay::Public);
    assert!(matches!(
        Relay::parse("https://relay.example.lan").unwrap(),
        Relay::Own { .. }
    ));
    assert!(Relay::parse("http://relay.example.lan").is_err());
    assert!(Relay::parse("not a url").is_err());
}

#[test]
fn with_the_public_relays_a_node_address_lists_every_one() {
    let id = public_id(&new_secret());
    assert!(
        node_addr(&id, &Relay::Public, &[])
            .unwrap()
            .relay_urls()
            .count()
            > 1
    );
    assert_eq!(
        node_addr(&id, &Relay::Off, &[])
            .unwrap()
            .relay_urls()
            .count(),
        0
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_revoked_device_loses_its_open_connection_at_once() {
    let p = node().await;
    let f = device(&p, &p.device_secret).await;
    assert_eq!(round_trip(&f, b"before").await.unwrap(), b"before");
    p.node_allow.set([]);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(f.path().await, Path::None, "the node closed the connection");
    assert!(
        round_trip(&f, b"after")
            .await
            .unwrap_or_default()
            .is_empty()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn nobody_can_open_a_connection_to_a_device() {
    let p = node().await;
    let dev = bind(
        &p.device_secret,
        &Relay::Off,
        Allow::new([p.node.id()]),
        0,
        Side::Device,
    )
    .await
    .unwrap();
    // Even a key the device trusts (its own node) cannot dial in: the device offers no protocol.
    let addr = node_addr(&dev.id().to_string(), &Relay::Off, &[local(&dev)]).unwrap();
    let r = tokio::time::timeout(Duration::from_secs(10), p.node.connect(addr, ALPN)).await;
    assert!(!matches!(r, Ok(Ok(_))));
}

#[test]
fn a_key_is_registered_only_with_a_proof_from_its_own_secret_for_this_device() {
    let secret = new_secret();
    let key = public_id(&secret);
    let sig = prove(&secret, "dev-1");
    assert!(proof_ok(&key, "dev-1", &sig));
    assert!(!proof_ok(&key, "dev-2", &sig), "bound to the device");
    let other = public_id(&new_secret());
    assert!(!proof_ok(&other, "dev-1", &sig), "someone else's key");
    assert!(!proof_ok(&key, "dev-1", "00"));
    assert!(!proof_ok(&key, "dev-1", &format!("{sig}00")));
}

#[tokio::test(flavor = "multi_thread")]
async fn each_device_reaches_a_local_port_from_its_own_address() {
    let l = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let target = l.local_addr().unwrap().to_string();
    let a = key_id(&public_id(&new_secret())).unwrap();
    let b = key_id(&public_id(&new_secret())).unwrap();
    let _ca = connect_as(&target, &a).await.unwrap();
    let (_, from_a) = l.accept().await.unwrap();
    let _cb = connect_as(&target, &b).await.unwrap();
    let (_, from_b) = l.accept().await.unwrap();
    assert!(from_a.ip().is_loopback() && from_b.ip().is_loopback());
    assert_ne!(from_a.ip(), from_b.ip());
}

/// A peer that answers every request with "re:" and the request.
async fn talk_peer(allow: Allow) -> ([u8; 32], Endpoint) {
    let secret = new_secret();
    let ep = bind_talk(&secret, allow.clone(), 0).await.unwrap();
    tokio::spawn(serve_talk(
        ep.clone(),
        allow,
        |_, req: Vec<u8>| async move { [b"re:".as_slice(), &req].concat() },
    ));
    (secret, ep)
}

fn loopback(ep: &Endpoint) -> Vec<SocketAddr> {
    vec![SocketAddr::from(([127, 0, 0, 1], talk_port(ep)))]
}

#[tokio::test(flavor = "multi_thread")]
async fn two_own_computers_talk_directly_and_a_stranger_is_turned_away() {
    let (a_secret, a) = talk_peer(Allow::default()).await;
    let a_id = key_id(&public_id(&a_secret)).unwrap();
    let b_secret = new_secret();
    let b_id = key_id(&public_id(&b_secret)).unwrap();
    let b = bind_talk(&b_secret, Allow::new([a_id]), 0).await.unwrap();
    let talker = Talker::new(b);

    // A does not know B yet: refused right after the handshake.
    assert!(talker.ask(a_id, &loopback(&a), b"hello").await.is_err());

    // Once A allows B, a request gets its answer, also a large one.
    let a_allow = Allow::new([b_id]);
    let (_, a2) = talk_peer(a_allow).await;
    let a2_id = a2.id();
    let talker = Talker::new(bind_talk(&b_secret, Allow::new([a2_id]), 0).await.unwrap());
    assert_eq!(
        talker.ask(a2_id, &loopback(&a2), b"hello").await.unwrap(),
        b"re:hello"
    );
    let big = vec![7u8; 3 << 20];
    assert_eq!(
        talker.ask(a2_id, &loopback(&a2), &big).await.unwrap().len(),
        big.len() + 3
    );
    drop(a);
}
