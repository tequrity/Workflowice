//! A live computer for a phone in the Android emulator. Not run by plain `cargo test` (`#[ignore]`): start it with
//! `WF_REMOTE_LIVE=<folder>`. Real host, real network; the profile is temporary and the data made up.
//!
//! Controlled via files in the folder, like `hub/live.rs`: `cmd` holds "<number> <action> [argument]", the answer comes
//! in `done` as "<number> <JSON>". The emulator sees this computer at 10.0.2.2; with `WF_REMOTE_ALL` the QR holds all the
//! addresses of this computer instead, as in the app.
//! - `qr`, `code` — open a window; answers with the text of the QR, or with the address and the code;
//! - `request` — the words of the device that waits, or `null`;
//! - `view`, `control`, `refuse` — the person's answer to it;
//! - `revoke` — take access away from every device;
//! - `log` — what the devices did; `quit`.

use super::*;

const PHONE_SEES: Ipv4Addr = Ipv4Addr::new(10, 0, 2, 2);

async fn act(pc: &Pc, action: &str) -> Value {
    let answer = |level| {
        let waits = pc.host.state().unwrap().pairing.and_then(|p| p.request);
        let Some(r) = waits else {
            return "nobody waits".into();
        };
        pc.host.pair_answer(&r.id, level).unwrap();
        Value::Null
    };
    match action {
        "qr" | "code" => {
            pc.host.pair(action == "qr").await.unwrap();
            serde_json::to_value(pairing(pc)).unwrap()
        }
        "request" => {
            let p = pc.host.state().unwrap().pairing;
            serde_json::to_value(p.and_then(|p| p.request).map(|r| r.words)).unwrap()
        }
        "view" => answer(Some(Level::View)),
        "control" => answer(Some(Level::Control)),
        "refuse" => answer(None),
        "revoke" => {
            for d in pc.host.state().unwrap().devices {
                pc.host.revoke(d.id).unwrap();
            }
            Value::Null
        }
        "log" => pc.words().into(),
        _ => panic!("unknown action {action}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "live computer for a check in the Android emulator; run explicitly with WF_REMOTE_LIVE"]
async fn live_computer_for_the_android_emulator() {
    let dir = std::path::PathBuf::from(std::env::var("WF_REMOTE_LIVE").expect("WF_REMOTE_LIVE"));
    let pc = Pc::with(Config {
        ips: || match std::env::var_os("WF_REMOTE_ALL") {
            Some(_) => crate::hub::addrs::local(),
            None => vec![PHONE_SEES],
        },
        ..Config::default()
    });
    pc.host.switch(true).await.unwrap();
    std::fs::write(dir.join("ready"), "").unwrap();
    let mut last = String::new();
    loop {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let cmd = std::fs::read_to_string(dir.join("cmd")).unwrap_or_default();
        let Some((n, action)) = cmd.trim().split_once(' ') else {
            continue;
        };
        if n == last {
            continue;
        }
        last = n.into();
        if action == "quit" {
            return;
        }
        let answer = act(&pc, action).await;
        std::fs::write(dir.join("done.tmp"), format!("{n} {answer}")).unwrap();
        std::fs::rename(dir.join("done.tmp"), dir.join("done")).unwrap();
    }
}
