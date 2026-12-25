//! A live node for the "phone (Android emulator) ↔ PC" check (`./Workflowice.sh android test`, `hub` stage). Not run by
//! plain `cargo test` (`#[ignore]`); the script runs it explicitly with `WF_HUB_LIVE=<folder>`. Real core, real TLS and
//! a real node; the PC profile is temporary, the data is made up.
//!
//! Controlled via files in the folder: the check writes `cmd` ("<number> <action> [argument]"), the node replies in
//! `done` ("<number> ok|fail [text]"). Actions: `pair` — the pairing string; `pairbad` — the same string but with a
//! foreign root for the same name (the phone must not connect); `pcmsg <day> <text>` — a PC chat entry plus sync; `apk
//! <version> <build number>` — serve phones a fake APK of this version the same way as the "Choose APK…" button
//! (Android can't install it — the check verifies the phone sees the update from the PC, downloads and verifies it, and
//! treats it properly); `apkfile <path>` — serve a real APK as version 99.0.0, for the phone to install over itself
//! (without the usual checks: they reject a test build for the emulator); `has <text>` — whether an entry from the phone reached the PC profile (up to 40 s); `stop` /
//! `start` — stop and restart the node on the same port; `quit`. The emulator sees the PC at 10.0.2.2 — that address
//! goes into the QR.

use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::*;
use crate::store::messages;
use crate::sync::link::{encode_b64, pair_string, parse_pair};
use crate::sync::test_dev::Dev;

fn reply(dir: &Path, n: &str, ok: bool, text: &str) {
    let tmp = dir.join("done.tmp");
    std::fs::write(
        &tmp,
        format!("{n} {} {text}", if ok { "ok" } else { "fail" }),
    )
    .unwrap();
    std::fs::rename(&tmp, dir.join("done")).unwrap();
}

async fn sync_pc(pc: &Dev) {
    let conf = pc.conf();
    if let Err(e) = engine::round(pc, &conf, true, true).await {
        eprintln!("PC sync round: {e}");
    }
}

fn pc_has(pc: &Dev, text: &str) -> bool {
    pc.c(|c| {
        c.query_row(
            "SELECT count(*) FROM messages WHERE body LIKE '%' || ?1 || '%'",
            [text],
            |r| r.get::<_, i64>(0),
        )
        .unwrap()
            > 0
    })
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "live node for android test; run explicitly with WF_HUB_LIVE"]
async fn live_hub_for_the_android_emulator() {
    let dir = PathBuf::from(std::env::var("WF_HUB_LIVE").expect("WF_HUB_LIVE — control folder"));
    std::fs::create_dir_all(&dir).unwrap();
    let h = Hub::with_auto(Box::new(|| vec![Ipv4Addr::new(10, 0, 2, 2)]));
    let pc = Dev::new();
    h.enable(&pc, pc.dir(), None, Some("PC (live check)"))
        .await
        .unwrap();
    sync_pc(&pc).await;
    let port = h.port().await.unwrap();
    std::fs::write(dir.join("port"), port.to_string()).unwrap();
    eprintln!("node listening on port {port}");

    let mut last = String::new();
    loop {
        tokio::time::sleep(Duration::from_millis(200)).await;
        let Ok(cmd) = std::fs::read_to_string(dir.join("cmd")) else {
            continue;
        };
        let cmd = cmd.trim().to_string();
        if cmd.is_empty() || cmd == last {
            continue;
        }
        last = cmd.clone();
        let mut it = cmd.splitn(3, ' ');
        let (n, verb, arg) = (
            it.next().unwrap_or(""),
            it.next().unwrap_or(""),
            it.next().unwrap_or(""),
        );
        match verb {
            "pair" => match h.pair(&pc, pc.dir()).await {
                Ok((text, _)) => reply(&dir, n, true, &text),
                Err(e) => reply(&dir, n, false, &e.to_string()),
            },
            "pairbad" => {
                let (text, _) = h.pair(&pc, pc.dir()).await.unwrap();
                let mut p = parse_pair(&text).unwrap();
                // A foreign root issued for the same node name: pinning must reject the node certificate.
                p.server.ca = encode_b64(&tls::issue(&p.server.h).unwrap().root_der);
                reply(&dir, n, true, &pair_string(&p));
            }
            "apk" => {
                let (version, code) = arg.split_once(' ').unwrap_or((arg, "0"));
                let p = dir.join("fake.apk");
                std::fs::write(
                    &p,
                    apk::fake_apk(
                        apk::APP_ID,
                        version,
                        code.parse().unwrap_or(0),
                        false,
                        Some("arm64-v8a"),
                    ),
                )
                .unwrap();
                match h.publish_app(&pc, pc.dir(), &p).await {
                    Ok(a) => reply(&dir, n, true, &a.version),
                    Err(e) => reply(&dir, n, false, &e.to_string()),
                }
            }
            "apkfile" => {
                let to = app_dir(pc.dir());
                match workflowice_sync::apps::publish_android(
                    &to,
                    Path::new(arg),
                    "99.0.0",
                    99_000_000,
                ) {
                    Ok(_) => reply(&dir, n, true, ""),
                    Err(e) => reply(&dir, n, false, &e.to_string()),
                }
            }
            "pcmsg" => {
                let (day, text) = arg.split_once(' ').unwrap_or((arg, ""));
                pc.c(|c| messages::add_text(c, day, text, &[], crate::store::now_ms()).unwrap());
                sync_pc(&pc).await;
                reply(&dir, n, true, "");
            }
            "has" => {
                let mut found = false;
                for _ in 0..40 {
                    sync_pc(&pc).await;
                    if pc_has(&pc, arg) {
                        found = true;
                        break;
                    }
                    tokio::time::sleep(Duration::from_secs(1)).await;
                }
                reply(&dir, n, found, "");
            }
            "stop" => {
                h.stop().await;
                reply(&dir, n, h.port().await.is_none(), "");
            }
            "start" => {
                h.tick(Some((&pc, pc.dir()))).await;
                let again = h.port().await;
                reply(&dir, n, again == Some(port), &format!("{again:?}"));
            }
            "quit" => {
                reply(&dir, n, true, "");
                break;
            }
            other => reply(&dir, n, false, &format!("unknown action {other}")),
        }
    }
    h.stop().await;
}
