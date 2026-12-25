//! A device that changes its network while connected; run by `tests/peers/roam.sh` in namespaces of its own.
use std::{net::SocketAddr, sync::Arc, time::Duration};

use tokio::time::{Instant, sleep};
use workflowice_direct::remote::{
    client::{Client, moved},
    host::{Handler, Host, HostConfig},
    *,
};

struct Quiet;
impl Handler for Quiet {
    async fn request(&self, _: Peer, r: Vec<u8>) -> Vec<u8> {
        r
    }
    async fn events(&self, _: Peer, _: Vec<u8>, _: FrameTx) {}
    async fn terminal(&self, _: Peer, _: Vec<u8>, _: FrameRx, _: FrameTx) {}
    async fn upload(&self, _: Peer, _: Vec<u8>, _: UploadRx) -> Vec<u8> {
        vec![]
    }
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let policy: AddrPolicy = Arc::new(|_| true);
    let (hs, cs) = ([7u8; 32], [9u8; 32]);
    let id = |s: &[u8; 32]| key(&workflowice_direct::public_id(s)).unwrap();
    if args[1] == "host" {
        let mut c = HostConfig::new(hs, 40000, policy);
        c.pins = vec![id(&cs)];
        let _h = Host::start(c, Quiet).await.unwrap();
        println!("up");
        sleep(Duration::from_secs(60)).await;
        return;
    }
    let addrs: Vec<SocketAddr> = args[2..].iter().map(|a| a.parse().unwrap()).collect();
    let client = Client::bind(&cs, policy).await.unwrap();
    let link = client.link(id(&hs), &addrs);
    let mut session = link.session().await.unwrap();
    println!("ready");
    // As the app does (`roam` in `src-tauri/src/remote/client/mod.rs`): look for another way, then wake the link.
    let mut ways = client.ways();
    let mut line = String::new();
    while std::io::stdin().read_line(&mut line).unwrap() > 0 {
        let start = Instant::now();
        while !moved(&ways, &client.ways()) {
            assert!(
                start.elapsed() < Duration::from_secs(3),
                "the change wasn't noticed"
            );
            sleep(Duration::from_millis(20)).await;
        }
        ways = client.ways();
        client.network_changed().await;
        session = link.wake().await.expect("connected again");
        assert!(session.ping(Duration::from_secs(1)).await.is_ok());
        println!("ok after {} ms", start.elapsed().as_millis());
    }
    session.close();
}
