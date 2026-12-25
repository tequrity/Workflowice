//! Who is let in, how that ends, and what a stranger on the network can and cannot change.

use super::tests::*;
use super::*;

const LOOPBACK: IpAddr = IpAddr::V4(std::net::Ipv4Addr::LOCALHOST);

fn from(ip: [u8; 4]) -> SocketAddr {
    SocketAddr::from((ip, 9))
}

/// The beacon this computer would send now.
fn beacon_of(pc: &Pc, secret: &[u8; 32], port: u16, at: i64, ip: [u8; 4]) -> Vec<u8> {
    let hello = Hello::new(public_id(secret), port, "laptop".into());
    let hello = hello.signed(secret, at, vec![IpAddr::from(ip)]);
    pack(BEACON, &pc.peers.keys().unwrap().1, &hello).unwrap()
}

fn unsigned(pc: &Pc, id: &str, name: &str) -> Vec<u8> {
    let hello = Hello::new(id.into(), 1, name.into());
    pack(BEACON, &pc.peers.keys().unwrap().1, &hello).unwrap()
}

fn seen(pc: &Pc, id: &str) -> Option<SocketAddr> {
    pc.peers.0.seen.lock().unwrap().get(id).map(|s| s.addr)
}

/// Where the computer answers its peers.
async fn talk_addr(pc: &Pc) -> SocketAddr {
    let port = pc.peers.0.node.lock().await.as_ref().unwrap().port;
    SocketAddr::new(LOOPBACK, port)
}

async fn view(pc: &Pc) -> View {
    pc.peers.view().await.unwrap()
}

fn id_of(pc: &Pc) -> String {
    public_id(&pc.peers.keys().unwrap().0)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_key_with_the_group_key_is_not_let_in_by_itself() {
    let (a, b) = (pc("desk").await, pc("laptop").await);
    join(&a, &b).await;
    a.peers.forget(&id_of(&b)).await.unwrap();
    // The forgotten computer still holds the group key and comes back under a fresh key.
    let fresh = public_id(&new_secret());
    let pkt = unsigned(&b, &fresh, "lap\u{202e}top\n");
    a.peers.on_packet(&pkt, from([192, 168, 1, 9])).await;
    assert!(a.peers.allowed().unwrap().is_empty());
    let v = view(&a).await;
    assert!(v.peers.is_empty() && seen(&a, &fresh).is_none());
    // It only asks, and what it calls itself is shown as harmless text.
    assert_eq!(v.requests.len(), 1);
    assert_eq!(v.requests[0].name, "laptop");
    assert!(v.requests[0].old);
}

#[tokio::test(flavor = "multi_thread")]
async fn five_wrong_codes_close_the_window() {
    let a = pc("desk").await;
    a.peers.pair_start().await.unwrap();
    for i in 0..5 {
        let key = code_key(&format!("AAAAA-AAAA{i}")).unwrap();
        let hello = json!({"id": public_id(&new_secret()), "port": 1, "name": "x"});
        let pkt = pack(JOIN, &key, &hello).unwrap();
        assert!(a.peers.view().await.unwrap().code.is_some(), "{i}");
        assert!(
            a.peers
                .on_packet(&pkt, from([192, 168, 1, 9]))
                .await
                .is_none()
        );
    }
    let v = view(&a).await;
    assert!(v.code.is_none() && v.code_guessed);
    a.peers.pair_start().await.unwrap();
    assert!(!view(&a).await.code_guessed);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_vault_joined_later_brings_its_computers_together() {
    let (a, b) = (pc("desk").await, pc("laptop").await);
    // Both already have a group key of their own.
    assert!(!shared_group(&a, &b));
    for d in [&a.dev, &b.dev] {
        d.c(|c| {
            crate::sync::outbox::set_meta(c, "vault", "v1").unwrap();
            crate::sync::outbox::set_meta(c, "vkey", &crate::sync::link::encode_b64(&[9u8; 32]))
                .unwrap();
        });
    }
    assert!(shared_group(&a, &b), "one vault, but no group in common");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_typed_address_without_a_port_leads_to_the_port_of_that_computer() {
    let (a, b) = (pc("desk").await, pc("laptop").await);
    join(&a, &b).await;
    let a_id = id_of(&a);
    b.peers.set_addr(&a_id, "127.0.0.1").unwrap();
    b.peers.0.seen.lock().unwrap().clear();
    let known = b.peers.known().unwrap();
    assert_eq!(b.peers.addrs_of(&known[0]), [talk_addr(&a).await]);
    // A computer from before 0.65 whose port is not known yet: the person is told to add it.
    b.dev
        .c(|c| c.execute("UPDATE local_peers SET port = 0", []))
        .unwrap();
    assert!(b.peers.set_addr(&a_id, "127.0.0.1").is_err());
    let known = b.peers.known().unwrap();
    assert!(b.peers.addrs_of(&known[0]).is_empty());
    b.peers.set_addr(&a_id, "127.0.0.1:77").unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_code_can_be_used_with_the_address_shown_on_the_other_computer() {
    let (a, b) = (pc("desk").await, pc("laptop").await);
    // Both listen on one discovery port in life; here the joining one has to know the other's.
    let b_peers = Peers::with_discovery_port(b.dev.clone(), b.peers.0.hooks.clone(), a.discovery);
    b.peers.shutdown().await;
    let code = a.peers.pair_start().await.unwrap();
    let shown = talk_addr(&a).await.to_string();
    let name = b_peers.pair_join(&code, Some(&shown)).await.unwrap();
    assert_eq!(name, "desk");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_request_gets_nothing_until_it_is_allowed_on_both_computers() {
    let (a, b) = (pc("desk").await, pc("laptop").await);
    say(&a, "p", "private");
    let (a_id, b_id) = (id_of(&a), id_of(&b));
    let (a_at, b_at) = (talk_addr(&a).await, talk_addr(&b).await);
    let secrets = [a.peers.keys().unwrap().0, b.peers.keys().unwrap().0];
    a.peers
        .on_packet(
            &beacon_of(&a, &secrets[1], b_at.port(), 1, [127, 0, 0, 1]),
            b_at,
        )
        .await;
    b.peers
        .on_packet(
            &beacon_of(&b, &secrets[0], a_at.port(), 1, [127, 0, 0, 1]),
            a_at,
        )
        .await;
    b.peers.allow(&a_id).await.unwrap();
    assert!(b.peers.round(&a_id, &[a_at]).await.is_err());
    assert!(titles(&b, "p").is_empty());
    a.peers.allow(&b_id).await.unwrap();
    b.peers.round(&a_id, &[a_at]).await.unwrap();
    assert_eq!(titles(&b, "p"), ["private"]);
    assert!(view(&a).await.requests.is_empty());
    assert!(a.peers.allow(&b_id).await.is_err(), "answered already");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_computer_does_not_ask_again_but_a_code_lets_it_in() {
    let (a, b) = (pc("desk").await, pc("laptop").await);
    let pkt = unsigned(&a, &id_of(&b), "laptop");
    a.peers.on_packet(&pkt, from([127, 0, 0, 1])).await;
    a.peers.refuse(&id_of(&b)).unwrap();
    a.peers.on_packet(&pkt, from([127, 0, 0, 1])).await;
    assert!(view(&a).await.requests.is_empty());
    assert!(a.peers.allowed().unwrap().is_empty());
    join(&a, &b).await;
    assert_eq!(view(&a).await.peers.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn computers_known_before_the_update_stay_in_and_removed_ones_stay_out() {
    let a = pc("desk").await;
    let ids = [new_secret(), new_secret()].map(|s| public_id(&s));
    a.dev.c(|c| {
        for (id, blocked) in ids.iter().zip([0, 1]) {
            c.execute(
                "INSERT INTO local_peers(id, name, blocked) VALUES (?1, 'x', ?2)",
                rusqlite::params![id, blocked],
            )
            .unwrap();
        }
    });
    let known = a.peers.known().unwrap();
    assert_eq!(known.len(), 1);
    assert_eq!(known[0].id, ids[0]);
    a.peers
        .on_packet(&unsigned(&a, &ids[1], "x"), from([127, 0, 0, 1]))
        .await;
    assert!(view(&a).await.requests.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn forgetting_cuts_the_open_connection_and_refuses_data_at_once() {
    let (a, b) = (pc("desk").await, pc("laptop").await);
    join(&a, &b).await;
    let (a_id, b_id) = (id_of(&a), id_of(&b));
    b.peers.tick().await;
    a.peers.tick().await;
    say(&a, "p", "written later");
    a.peers.forget(&b_id).await.unwrap();
    // Even a request that was already past the connection check gets no data.
    let req = serde_json::to_vec(&Req::Inv {
        busy: vec![],
        revoked: vec![],
    });
    let answer = a.peers.answer(&b_id, &req.unwrap());
    assert!(matches!(
        serde_json::from_slice(&answer).unwrap(),
        Resp::Error
    ));
    let at = talk_addr(&a).await;
    assert!(b.peers.round(&a_id, &[at]).await.is_err());
    assert!(titles(&b, "p").is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_removal_on_one_computer_reaches_the_others_directly() {
    let (a, b, c) = (pc("desk").await, pc("laptop").await, pc("old-pc").await);
    join(&a, &b).await;
    join(&a, &c).await;
    join(&b, &c).await;
    let c_id = id_of(&c);
    assert_eq!(b.peers.allowed().unwrap().len(), 2);
    a.peers.forget(&c_id).await.unwrap();
    a.peers.tick().await;
    let v = view(&b).await;
    assert_eq!(v.peers.len(), 1);
    assert_eq!(v.peers[0].name, "desk");
    assert_eq!(v.removed.len(), 1);
    assert_eq!(
        (v.removed[0].name.as_str(), v.removed[0].by.as_str()),
        ("old-pc", "desk")
    );
    // The connection of the removed computer is closed without waiting for the next round.
    let deadline = Instant::now() + Duration::from_secs(2);
    let key = key_id(&c_id).unwrap();
    while b
        .peers
        .0
        .node
        .lock()
        .await
        .as_ref()
        .unwrap()
        .allow
        .contains(&key)
    {
        assert!(Instant::now() < deadline);
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_removed_computer_comes_back_by_a_code_with_a_new_key_whoever_shows_it() {
    let (a, b) = (pc("desk").await, pc("laptop").await);
    join(&a, &b).await;
    let old = id_of(&b);
    a.peers.forget(&old).await.unwrap();
    // B types the code: it learns that its key is dead and takes a new one.
    join(&a, &b).await;
    let new = id_of(&b);
    assert_ne!(new, old);
    let ids: Vec<String> = view(&a).await.peers.into_iter().map(|p| p.id).collect();
    assert_eq!(ids, std::slice::from_ref(&new));
    a.peers.tick().await;

    // B shows the code, not knowing that it was removed: A says to do it the other way round.
    a.peers.forget(&new).await.unwrap();
    let code = b.peers.pair_start().await.unwrap();
    let to = format!("127.0.0.1:{}", b.discovery);
    let e = a.peers.pair_join(&code, Some(&to)).await.unwrap_err();
    assert!(matches!(e, AppError::Conflict(_)));
    // Once it knows (from sync), it takes a new key by itself.
    b.dev
        .c(|c| revocations::publish(c, Kind::Peer, &new, "desk"))
        .unwrap();
    assert_eq!(view(&b).await.removed_here.as_deref(), Some("desk"));
    join(&b, &a).await;
    assert!(view(&b).await.removed_here.is_none());
    assert_eq!(view(&a).await.peers.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_removed_computer_on_an_older_version_is_not_let_in_and_the_person_is_told() {
    let a = pc("desk").await;
    let id = public_id(&new_secret());
    a.dev.c(|c| {
        book::add(c, &id, "laptop", 5, None).unwrap();
        book::remove(c, &id, "desk").unwrap();
    });
    let code = a.peers.pair_start().await.unwrap();
    let hello = json!({"id": id, "port": 5, "name": "laptop"});
    let pkt = pack(JOIN, &code_key(&code).unwrap(), &hello).unwrap();
    assert!(
        a.peers
            .on_packet(&pkt, from([127, 0, 0, 1]))
            .await
            .is_none()
    );
    let v = view(&a).await;
    assert!(v.peers.is_empty());
    assert_eq!(v.outdated.as_deref(), Some("laptop"));
    assert_eq!(v.code, Some(code), "the code still works");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_computer_that_only_knows_the_old_way_of_joining_is_joined() {
    let b = pc("laptop").await;
    let old = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let to = old.local_addr().unwrap().to_string();
    let (code, id) = ("ABCDE-FGHJK", public_id(&new_secret()));
    let answer = json!({"id": id, "port": 9, "name": "old-desk", "group": "07".repeat(32)});
    let host = tokio::spawn(async move {
        let key = code_key(code).unwrap();
        let mut buf = [0u8; 4096];
        loop {
            let (n, from) = old.recv_from(&mut buf).await.unwrap();
            // Exactly what 0.62-0.64 look at.
            if unpack::<Value>(b"WFJ1", &key, &buf[..n]).is_some() {
                let reply = pack(b"WFW1", &key, &answer).unwrap();
                old.send_to(&reply, from).await.unwrap();
            }
        }
    });
    assert_eq!(
        b.peers.pair_join(code, Some(&to)).await.unwrap(),
        "old-desk"
    );
    assert_eq!(b.peers.keys().unwrap().1, [7u8; 32]);
    host.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_replayed_or_forged_beacon_does_not_move_a_known_computer() {
    let (a, b) = (pc("desk").await, pc("laptop").await);
    join(&a, &b).await;
    let (secret, id) = (b.peers.keys().unwrap().0, id_of(&b));
    let home = [192, 168, 1, 7];
    let first = beacon_of(&a, &secret, 50, 1000, home);
    let second = beacon_of(&a, &secret, 60, 2000, home);
    a.peers.on_packet(&first, from(home)).await;
    a.peers.on_packet(&second, from(home)).await;
    let now = Some(SocketAddr::from((home, 60)));
    assert_eq!(seen(&a, &id), now);
    // An older one again, the same one from elsewhere, and one without a signature in its name.
    a.peers.on_packet(&first, from(home)).await;
    a.peers.on_packet(&second, from([192, 168, 1, 66])).await;
    a.peers
        .on_packet(&unsigned(&a, &id, "impostor"), from([192, 168, 1, 66]))
        .await;
    // Signed by another holder of the group key.
    let mut forged = Hello::new(id.clone(), 9, "impostor".into());
    forged = forged.signed(&new_secret(), 9000, vec![from([192, 168, 1, 66]).ip()]);
    let group = a.peers.keys().unwrap().1;
    let forged = pack(BEACON, &group, &forged).unwrap();
    a.peers.on_packet(&forged, from([192, 168, 1, 66])).await;
    assert_eq!(seen(&a, &id), now);
    assert_eq!(view(&a).await.peers[0].name, "laptop");
}

#[tokio::test(flavor = "multi_thread")]
async fn packets_from_public_addresses_are_ignored() {
    let (a, b) = (pc("desk").await, pc("laptop").await);
    let pkt = unsigned(&a, &id_of(&b), "x");
    a.peers.on_packet(&pkt, from([8, 8, 8, 8])).await;
    assert!(view(&a).await.requests.is_empty());
    a.peers.on_packet(&pkt, from([100, 100, 1, 1])).await;
    assert_eq!(view(&a).await.requests.len(), 1);
}

#[test]
fn requests_of_older_versions_are_understood_and_ours_by_them() {
    // What 0.62-0.64 send and expect; they skip fields they do not know.
    let old: Req = serde_json::from_value(json!({"t": "inv", "busy": ["a"]})).unwrap();
    assert!(matches!(old, Req::Inv { revoked, .. } if revoked.is_empty()));
    let old: Resp = serde_json::from_value(json!({"t": "inv", "inv": [], "busy": []})).unwrap();
    assert!(matches!(old, Resp::Inv { revoked, .. } if revoked.is_empty()));
}
