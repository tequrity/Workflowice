use super::*;
use crate::sync::test_dev::Dev;
use std::sync::atomic::{AtomicUsize, Ordering};

pub(super) struct Pc {
    pub dev: Dev,
    pub peers: Peers<Dev>,
    busy: Arc<StdMutex<HashSet<String>>>,
    changed: Arc<AtomicUsize>,
    pub discovery: u16,
}

fn free_udp_port() -> u16 {
    std::net::UdpSocket::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

pub(super) async fn pc(name: &str) -> Pc {
    let dev = Dev::new();
    let busy: Arc<StdMutex<HashSet<String>>> = Arc::default();
    let changed = Arc::new(AtomicUsize::new(0));
    let (b, ch) = (busy.clone(), changed.clone());
    let hooks = Hooks {
        busy: Arc::new(move || b.lock().unwrap().clone()),
        changed: Arc::new(move || {
            ch.fetch_add(1, Ordering::SeqCst);
        }),
        name: name.into(),
    };
    let discovery = free_udp_port();
    let peers = Peers::with_discovery_port(dev.clone(), hooks, discovery);
    peers.set_on(true).unwrap();
    assert!(peers.ensure().await.unwrap());
    Pc {
        dev,
        peers,
        busy,
        changed,
        discovery,
    }
}

pub(super) fn say(pc: &Pc, project: &str, text: &str) -> String {
    pc.dev.c(|c| {
        let id = conv::create(c, project).unwrap();
        conv::add(c, &id, &json!({"role": "user", "content": text})).unwrap();
        id
    })
}

pub(super) fn titles(pc: &Pc, project: &str) -> Vec<String> {
    let mut t: Vec<String> = pc
        .dev
        .c(|c| conv::conversations(c, project).unwrap())
        .into_iter()
        .map(|c| c.title)
        .collect();
    t.sort();
    t
}

/// `b` joins `a` with the code `a` shows.
pub(super) async fn join(a: &Pc, b: &Pc) {
    let code = a.peers.pair_start().await.unwrap();
    b.peers
        .pair_join(&code, Some(&format!("127.0.0.1:{}", a.discovery)))
        .await
        .unwrap();
}

pub(super) fn shared_group(a: &Pc, b: &Pc) -> bool {
    let theirs = b.peers.groups().unwrap();
    a.peers.groups().unwrap().iter().any(|g| theirs.contains(g))
}

async fn tick_both(a: &Pc, b: &Pc) {
    a.peers.tick().await;
    b.peers.tick().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn two_computers_joined_by_a_code_exchange_conversations_both_ways() {
    let (a, b) = (pc("desk").await, pc("laptop").await);
    say(&a, "github.com/me/app", "from the desk");
    say(&b, "github.com/me/app", "from the laptop");
    let code = a.peers.pair_start().await.unwrap();
    let name = b
        .peers
        .pair_join(
            &code.to_lowercase(),
            Some(&format!("127.0.0.1:{}", a.discovery)),
        )
        .await
        .unwrap();
    assert_eq!(name, "desk");
    // The code is single use and gone from the settings once used.
    assert!(a.peers.view().await.unwrap().code.is_none());
    tick_both(&a, &b).await;
    let want = ["from the desk", "from the laptop"];
    assert_eq!(titles(&a, "github.com/me/app"), want);
    assert_eq!(titles(&b, "github.com/me/app"), want);
    assert!(a.changed.load(Ordering::SeqCst) > 0 && b.changed.load(Ordering::SeqCst) > 0);
    // Both list each other; the joining one keeps the typed address.
    let va = a.peers.view().await.unwrap();
    let vb = b.peers.view().await.unwrap();
    assert_eq!(va.peers.len(), 1);
    assert_eq!(vb.peers[0].name, "desk");
    assert!(!vb.peers[0].addr.is_empty());
    assert!(vb.peers[0].last_sync.is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_conversation_with_a_turn_running_on_the_other_computer_is_shown_as_busy() {
    let (a, b) = (pc("desk").await, pc("laptop").await);
    let conv_id = say(&a, "p", "long task");
    let code = a.peers.pair_start().await.unwrap();
    b.peers
        .pair_join(&code, Some(&format!("127.0.0.1:{}", a.discovery)))
        .await
        .unwrap();
    a.busy.lock().unwrap().insert(conv_id.clone());
    b.peers.tick().await;
    assert!(b.peers.busy_elsewhere().contains(&conv_id));
    a.busy.lock().unwrap().clear();
    b.peers.tick().await;
    assert!(!b.peers.busy_elsewhere().contains(&conv_id));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_code_joins_nothing_and_a_stranger_gets_no_conversations() {
    let (a, b) = (pc("desk").await, pc("stranger").await);
    say(&a, "p", "private");
    a.peers.pair_start().await.unwrap();
    let addr = format!("127.0.0.1:{}", a.discovery);
    assert!(b.peers.pair_join("AAAAA-AAAAA", Some(&addr)).await.is_err());
    // Even knowing the desk's key and address, the stranger is turned away.
    let (secret, ..) = a.peers.keys().unwrap();
    let a_id = public_id(&secret);
    let talk = a
        .dev
        .c(|c| settings::get(c, PORT).unwrap())
        .unwrap()
        .as_u64()
        .unwrap() as u16;
    assert!(
        b.peers
            .round(&a_id, &[SocketAddr::from(([127, 0, 0, 1], talk))])
            .await
            .is_err()
    );
    assert!(titles(&b, "p").is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn computers_of_one_sync_vault_share_the_group_without_a_code() {
    let (a, b) = (Dev::new(), Dev::new());
    for d in [&a, &b] {
        d.c(|c| {
            crate::sync::outbox::set_meta(c, "vault", "v1").unwrap();
            crate::sync::outbox::set_meta(c, "vkey", &crate::sync::link::encode_b64(&[9u8; 32]))
                .unwrap();
        });
    }
    let hooks = || Hooks {
        busy: Arc::new(HashSet::new),
        changed: Arc::new(|| {}),
        name: "x".into(),
    };
    let pa = Peers::with_discovery_port(a, hooks(), free_udp_port());
    let pb = Peers::with_discovery_port(b, hooks(), free_udp_port());
    assert_eq!(pa.keys().unwrap().1, pb.keys().unwrap().1);
    let other = Peers::with_discovery_port(Dev::new(), hooks(), free_udp_port());
    assert_ne!(pa.keys().unwrap().1, other.keys().unwrap().1);
}

#[test]
fn a_beacon_opens_only_with_the_group_key() {
    let g = [1u8; 32];
    let hello = Hello::new("k".into(), 5, "n".into());
    let pkt = pack(BEACON, &g, &hello).unwrap();
    assert!(unpack::<Hello>(BEACON, &g, &pkt).is_some());
    assert!(unpack::<Hello>(BEACON, &[2u8; 32], &pkt).is_none());
    assert!(!String::from_utf8_lossy(&pkt).contains("\"n\""));
}

#[test]
fn a_typed_address_may_leave_out_the_port() {
    assert_eq!(
        parse_addr("10.0.0.5", 47621).unwrap(),
        "10.0.0.5:47621".parse::<SocketAddr>().unwrap()
    );
    assert_eq!(
        parse_addr(" 10.0.0.5:5000 ", 47621).unwrap(),
        "10.0.0.5:5000".parse::<SocketAddr>().unwrap()
    );
    assert!(parse_addr("not an address at all", 1).is_err());
    assert!(parse_addr("100.101.102.103", 5).is_ok(), "Tailscale");
    assert!(parse_addr("8.8.8.8:5000", 1).is_err(), "a public address");
}

/// Two real computers on one network (run by `tests/peers/lan.sh` in two containers): of one sync vault, they find each
/// other by their beacons alone, with no code and no typed address. Neither gives anything until it is allowed on both;
/// then they end up with each other's conversation. Once `a` forgets `b`, `b` gets nothing more.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs two machines on one network: tests/peers/lan.sh"]
async fn two_computers_of_one_vault_find_each_other_on_the_network_and_sync() {
    const PROJECT: &str = "github.com/me/app";
    let role = std::env::var("WF_PEER_ROLE").unwrap();
    let dev = Dev::new();
    dev.c(|c| {
        crate::sync::outbox::set_meta(c, "vault", "lan-test").unwrap();
        crate::sync::outbox::set_meta(c, "vkey", &crate::sync::link::encode_b64(&[5u8; 32]))
            .unwrap();
    });
    let hooks = Hooks {
        busy: Arc::new(HashSet::new),
        changed: Arc::new(|| {}),
        name: role.clone(),
    };
    let me = Pc {
        peers: Peers::new(dev.clone(), hooks),
        dev,
        busy: Arc::default(),
        changed: Arc::default(),
        discovery: DISCOVERY_PORT,
    };
    say(&me, PROJECT, &format!("from {role}"));
    me.peers.set_on(true).unwrap();
    let other = if role == "a" { "from b" } else { "from a" };
    let deadline = Instant::now() + Duration::from_secs(90);
    let asks = loop {
        me.peers.tick().await;
        let v = me.peers.view().await.unwrap();
        if let Some(r) = v.requests.first() {
            break r.clone();
        }
        assert!(Instant::now() < deadline, "{role}: no request appeared");
        tokio::time::sleep(Duration::from_secs(1)).await;
    };
    assert!(!asks.old && asks.name != role);
    // Nothing is given or taken while the person has not answered.
    for _ in 0..3 {
        me.peers.tick().await;
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    assert_eq!(titles(&me, PROJECT), [format!("from {role}")]);
    me.peers.allow(&asks.id).await.unwrap();
    while !titles(&me, PROJECT).iter().any(|t| t == other) {
        assert!(
            Instant::now() < deadline,
            "{role}: never got the other computer's conversation"
        );
        me.peers.tick().await;
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    // Keep answering a little longer, so the other side gets its round too.
    let rounds = if role == "a" { 6 } else { 16 };
    for _ in 0..rounds {
        me.peers.tick().await;
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    if role == "a" {
        me.peers.forget(&asks.id).await.unwrap();
        say(&me, PROJECT, "after forgetting b");
        for _ in 0..8 {
            me.peers.tick().await;
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    } else {
        assert_eq!(titles(&me, PROJECT), ["from a", "from b"]);
    }
    println!("PEER-OK {role}");
}
