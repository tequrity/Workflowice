//! Remote Flow between two real machines that see each other over two networks, like Wi-Fi and a VPN: two containers,
//! started by `tests/peers/lan.sh`. Not run by plain `cargo test`. The machines pass notes in a shared folder (`/x`),
//! as the person does who walks from one to the other.

use super::*;

const ROUNDS: usize = 15;

fn put(name: &str, text: &str) {
    std::fs::write(format!("/x/{name}.tmp"), text).unwrap();
    std::fs::rename(format!("/x/{name}.tmp"), format!("/x/{name}")).unwrap();
}

async fn get(name: &str) -> String {
    let path = format!("/x/{name}");
    eventually(name, || std::path::Path::new(&path).exists()).await;
    std::fs::read_to_string(path).unwrap()
}

/// `a` is controlled by `b`, which gets in at once every time, works, and is cut off when it is revoked.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs two machines on two networks: tests/peers/lan.sh"]
async fn a_computer_works_with_another_one_over_two_networks() {
    let role = std::env::var("WF_PEER_ROLE").unwrap();
    if role == "a" {
        controlled().await
    } else {
        controls().await
    }
    println!("PEER-OK {role}");
}

async fn controlled() {
    let pc = Pc::with(Config::default());
    let folder = pc.b.projects().join("від-друга.txt");
    pc.host.switch(true).await.unwrap();
    pc.host.pair(false).await.unwrap();
    let p = pairing(&pc);
    assert!(crate::hub::addrs::local().len() >= 2, "two networks");
    put("address", &p.address.unwrap());
    put("code", &p.code.unwrap());
    eventually("a request", || pairing(&pc).request.is_some()).await;
    let r = pairing(&pc).request.unwrap();
    assert_eq!(get("words").await, r.words.join(" "));
    pc.host.pair_answer(&r.id, Some(Level::Control)).unwrap();
    get("worked").await;
    assert_eq!(std::fs::read(folder).unwrap(), b"hello");
    let d = pc.host.state().unwrap().devices[0].id;
    pc.host.revoke(d).unwrap();
    put("revoked", "");
    get("refused").await;
}

async fn controls() {
    let me = caller_at(Kind::Computer, Ipv4Addr::UNSPECIFIED);
    let c = &me.client;
    let (address, code) = (get("address").await, get("code").await);
    let offer = c.pair_code(&address, &code, "b", None).await.unwrap();
    put("words", &offer.words.join(" "));
    let id = c.pair_confirm().await.unwrap().id;
    // A new connection every time: with two ways to the computer some used to fail for seconds.
    for n in 0..ROUNDS {
        c.cut(&id);
        let start = Instant::now();
        let r = c.call(&id, Op::Channels {}).await;
        assert!(r.is_ok(), "round {n}: {r:?}");
        assert!(
            start.elapsed() < Duration::from_secs(2),
            "round {n}: {:?}",
            start.elapsed()
        );
    }
    let create = Op::CreateChannel {
        name: "Від друга".into(),
        agent: None,
        folder: String::new(),
    };
    let Ok(Answer::Channel { channel }) = c.call(&id, create).await else {
        panic!("no channel")
    };
    let start = Op::Start {
        channel: channel.uid.clone(),
        cols: 90,
        rows: 25,
        from: wire::From::Continue {},
        restart: false,
    };
    c.call(&id, start).await.unwrap();
    let got = Arc::new(Mutex::new(Vec::<u8>::new()));
    let g = got.clone();
    let sink = Box::new(move |b: Vec<u8>| {
        g.lock().unwrap().extend(&b[1..]);
        true
    });
    let t = c.attach(&id, &channel.uid, None, sink).await.unwrap();
    eventually("a screen", || !got.lock().unwrap().is_empty()).await;
    let line = "printf hello > від-друга.txt; echo a$((40+2))b\r";
    c.input(t, line.as_bytes(), true).await.unwrap();
    eventually("the answer", || has(&got.lock().unwrap(), "a42b")).await;
    put("worked", "");
    get("revoked").await;
    let e = c.call(&id, Op::Channels {}).await.unwrap_err();
    assert_eq!(e.code(), "remote_no_access");
    assert!(c.input(t, b"echo no\r", true).await.is_err());
    put("refused", "");
}
