//! Built-in node with real HTTPS on a random port: the PC syncs with itself via loopback, a phone connects with the
//! pairing string. Profiles are in-memory databases (as in `sync/engine_tests.rs`), `hub.db` is in a temporary profile
//! folder under SQLCipher.

use std::net::Ipv4Addr;

use rusqlite::Connection;

use super::*;
use crate::crypto::random_key;
use crate::notes::db::DbStore;
use crate::notes::{NOTE, NotesStore};
use crate::store::{attachments, messages};
use crate::sync::engine::{connect, load};
use crate::sync::link::{Invite, encode_b64, invite_string, parse_pair};
use crate::sync::test_dev::Dev;

const DAY: &str = "2026-12-05";

fn now() -> i64 {
    crate::store::now_ms()
}

/// A node that "sees" only 127.0.0.1 on the network — in tests this is the address for the phone.
fn hub() -> Hub {
    Hub::with_auto(Box::new(|| vec![Ipv4Addr::LOCALHOST]))
}

/// Nobody listens on the port. Not checked at one instant: on a busy computer something may hold it a moment longer.
async fn released(port: u16) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while let Err(e) = std::net::TcpListener::bind(("0.0.0.0", port)) {
        assert!(std::time::Instant::now() < deadline, "port released: {e}");
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}

async fn serving_pc(h: &Hub) -> Dev {
    let pc = Dev::new();
    h.enable(&pc, pc.dir(), None, Some("ПК")).await.unwrap();
    pc
}

async fn phone_of(h: &Hub, pc: &Dev, name: &str) -> Dev {
    let (text, svg) = h.pair(pc, pc.dir()).await.unwrap();
    assert!(svg.contains("<svg"));
    let phone = Dev::new();
    assert!(connect(&phone, &text, name, None, now()).await.unwrap());
    phone
}

fn count(d: &Dev, sql: &str) -> i64 {
    d.c(|c| c.query_row(sql, [], |r| r.get(0)).unwrap())
}

fn add_note(d: &Dev, title: &str, body: &str) -> String {
    d.c(|c| {
        DbStore::new(c)
            .create(None, NOTE, title, body, now())
            .unwrap()
            .id
    })
}

fn note_body(d: &Dev, id: &str) -> String {
    d.c(|c| DbStore::new(c).get(id).unwrap().body)
}

/// The PC itself as a client: one sync round may fail while the node has just restarted.
async fn try_sync(d: &Dev) -> AppResult<engine::Round> {
    let conf = d.conf();
    engine::round(d, &conf, true, true).await
}

#[tokio::test(flavor = "multi_thread")]
async fn the_pc_syncs_with_itself_and_a_phone_joins_by_the_pair_string() {
    let h = hub();
    let pc = serving_pc(&h).await;
    let st = h.status(&pc, pc.dir()).await.unwrap();
    assert!(st.enabled && st.running, "{st:?}");
    assert_eq!(st.mode, Mode::Hub);
    let port = st.port.unwrap();
    assert!(st.name.as_deref().unwrap().ends_with(".wf-direct"));
    assert_eq!(st.addresses, vec![format!("127.0.0.1:{port}")]);
    // The PC itself is a client of its node via loopback with the pinned root.
    let conf = pc.conf();
    assert_eq!(conf.server.a, vec![format!("127.0.0.1:{port}")]);
    assert_eq!(conf.server.h, st.name.clone().unwrap());

    let m = pc.c(|c| messages::add_text(c, DAY, "з ПК", &[], now()).unwrap().id);
    let note = add_note(&pc, "План", "з ПК");
    let big: Vec<u8> = (0..(engine::CHUNK + 777))
        .map(|i| (i % 253) as u8)
        .collect();
    let att = pc
        .with(|c, files, k| {
            let id = files.put(k, &big)?;
            attachments::insert(
                c,
                attachments::NewAttachment {
                    id: &id,
                    day: DAY,
                    name: "big.bin",
                    mime: "application/octet-stream",
                    size: big.len() as i64,
                    kind: "file",
                    url: None,
                },
            )?;
            Ok(id)
        })
        .unwrap();
    assert!(pc.sync().await.pushed >= 3);
    pc.sync().await; // the file follows once the node knows the attachment record

    let (text, _) = h.pair(&pc, pc.dir()).await.unwrap();
    let p = parse_pair(&text).unwrap();
    assert_eq!(p.t.as_deref(), Some("pc"), "the QR says the source is a PC");
    assert_eq!(p.server.a, vec![format!("127.0.0.1:{port}")]);
    let phone = Dev::new();
    assert!(
        connect(&phone, &text, "Телефон", None, now())
            .await
            .unwrap()
    );
    assert_eq!(
        phone.c(|c| engine::source(c).unwrap()).as_deref(),
        Some("pc")
    );
    let r = phone.sync().await;
    assert!(
        r.tables.contains("messages") && r.tables.contains("notes"),
        "{r:?}"
    );
    assert_eq!(note_body(&phone, &note), "з ПК");
    assert_eq!(phone.with(|_, f, k| f.get(k, &att)).unwrap(), big);

    // Edits on both sides.
    phone.c(|c| {
        DbStore::new(c)
            .save(&note, "План", "з телефона", now() + 5)
            .unwrap()
    });
    let mid: String = pc.c(|c| {
        c.query_row("SELECT uid FROM messages WHERE id = ?1", [m], |r| r.get(0))
            .unwrap()
    });
    phone.c(|c| messages::add_text(c, DAY, "з телефона", &[], now()).unwrap());
    phone.sync().await;
    let r = pc.sync().await;
    assert!(
        r.tables.contains("notes") && r.tables.contains("messages"),
        "{r:?}"
    );
    assert_eq!(note_body(&pc, &note), "з телефона");
    assert_eq!(count(&pc, "SELECT count(*) FROM messages"), 2);
    assert!(!mid.is_empty());

    let devices = engine::devices(&pc).await.unwrap().1;
    assert_eq!(devices.len(), 2, "PC and phone");
}

#[tokio::test(flavor = "multi_thread")]
async fn after_a_restart_the_node_keeps_its_port_devices_and_data() {
    let h = hub();
    let pc = serving_pc(&h).await;
    let phone = phone_of(&h, &pc, "Телефон").await;
    let note = add_note(&pc, "До", "перезапуску");
    pc.sync().await;
    let port = h.port().await.unwrap();

    // Profile closed — the node is stopped, the port is free.
    assert!(h.tick::<Dev>(None).await);
    assert_eq!(h.port().await, None);
    released(port).await;

    // Profile opened again — same port, the phone works without a new QR.
    assert!(h.tick(Some((&pc, pc.dir()))).await);
    assert_eq!(h.port().await, Some(port));
    phone.sync().await;
    assert_eq!(note_body(&phone, &note), "перезапуску");
    let st = h.status(&pc, pc.dir()).await.unwrap();
    assert_eq!(st.port_changed, None);
    assert_eq!(st.error, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_busy_port_moves_the_node_updates_the_pc_and_asks_to_rescan() {
    let h = hub();
    let pc = serving_pc(&h).await;
    let phone = phone_of(&h, &pc, "Телефон").await;
    let old = h.port().await.unwrap();
    h.stop().await;
    // Another test running now may have taken it already: then it is just as busy.
    let _other = std::net::TcpListener::bind(("0.0.0.0", old)).ok();

    assert!(h.tick(Some((&pc, pc.dir()))).await);
    let new = h.port().await.expect("node is running");
    assert_ne!(new, old);
    let st = h.status(&pc, pc.dir()).await.unwrap();
    assert_eq!(st.port_changed, Some(PortChange { from: old, to: new }));
    assert_eq!(st.addresses, vec![format!("127.0.0.1:{new}")]);
    assert_eq!(
        pc.conf().server.a,
        vec![format!("127.0.0.1:{new}")],
        "the PC's own Conf"
    );
    add_note(&pc, "Після", "зміни порту");
    try_sync(&pc).await.expect("the PC syncs on the new port");
    assert!(
        try_sync(&phone).await.is_err(),
        "the phone uses the old port — a new QR is needed"
    );
    // A new QR clears the notice.
    h.pair(&pc, pc.dir()).await.unwrap();
    assert_eq!(h.status(&pc, pc.dir()).await.unwrap().port_changed, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_port_set_by_hand_does_not_jump_when_busy() {
    // Below the range the system hands out by itself (32768 and up on Linux, 49152 on Windows): otherwise another test
    // running at the same time could get this very port in the moment between "busy" and "free".
    let start = 20000 + (std::process::id() % 10000) as u16;
    let busy = (start..start + 200)
        .find_map(|p| std::net::TcpListener::bind(("0.0.0.0", p)).ok())
        .unwrap();
    let port = busy.local_addr().unwrap().port();
    let h = hub();
    let pc = Dev::new();
    let e = h.enable(&pc, pc.dir(), Some(port), None).await.unwrap_err();
    assert!(e.to_string().contains(&port.to_string()), "{e}");
    assert_eq!(h.port().await, None);
    drop(busy);
    h.enable(&pc, pc.dir(), Some(port), None).await.unwrap();
    assert_eq!(h.port().await, Some(port));
    let st = h.status(&pc, pc.dir()).await.unwrap();
    assert!(st.port_manual && st.port == Some(port));
}

#[tokio::test(flavor = "multi_thread")]
async fn another_node_on_the_same_address_is_refused() {
    let h = hub();
    let pc = serving_pc(&h).await;
    let phone = phone_of(&h, &pc, "Телефон").await;
    let port = h.port().await.unwrap();
    h.stop().await;
    // Another PC (with its own root) took the same address and port.
    let h2 = hub();
    let other = Dev::new();
    h2.enable(&other, other.dir(), Some(port), None)
        .await
        .unwrap();
    let e = try_sync(&phone).await.unwrap_err();
    assert!(e.to_string().contains("сертифікат"), "{e}");
}

#[tokio::test(flavor = "multi_thread")]
async fn after_reissue_old_strings_stop_working_and_other_devices_are_revoked() {
    let h = hub();
    let pc = serving_pc(&h).await;
    let phone = phone_of(&h, &pc, "Телефон").await;
    let (old_qr, _) = h.pair(&pc, pc.dir()).await.unwrap();
    let before = h.status(&pc, pc.dir()).await.unwrap();

    h.reissue(&pc, pc.dir()).await.unwrap();
    let after = h.status(&pc, pc.dir()).await.unwrap();
    assert_ne!(after.name, before.name);
    assert_ne!(after.fingerprint, before.fingerprint);
    assert_eq!(after.port, before.port, "same port");
    try_sync(&pc).await.expect("the PC itself stayed connected");

    let e = connect(&Dev::new(), &old_qr, "Ноутбук", None, now())
        .await
        .unwrap_err();
    assert!(e.to_string().contains("сертифікат"), "{e}");
    assert!(
        try_sync(&phone).await.is_err(),
        "the old phone — only with a new QR"
    );
    let devices = engine::devices(&pc).await.unwrap().1;
    assert!(
        devices.iter().all(|d| d.id == pc.conf().me || d.revoked),
        "{devices:?}"
    );
    // The new QR works, and the phone returns to the same store with the same data.
    let note = add_note(&pc, "Після", "перевипуску");
    pc.sync().await;
    let (qr, _) = h.pair(&pc, pc.dir()).await.unwrap();
    connect(&phone, &qr, "Телефон", None, now()).await.unwrap();
    phone.sync().await;
    assert_eq!(note_body(&phone, &note), "перевипуску");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_node_has_no_invite_claim() {
    let h = hub();
    let pc = serving_pc(&h).await;
    let conf = pc.conf();
    let invite = invite_string(&Invite {
        server: conf.server.clone(),
        c: "будь-який-код".into(),
        f: None,
    });
    let e = connect(&Dev::new(), &invite, "Чужий", None, now())
        .await
        .unwrap_err();
    assert!(e.is(crate::i18n::Msg::ServerNotFound), "{e}");
}

#[tokio::test(flavor = "multi_thread")]
async fn hub_db_is_unreadable_without_the_profile_key() {
    let h = hub();
    let pc = serving_pc(&h).await;
    h.stop().await;
    let path = hub_path(pc.dir());
    assert!(path.exists());
    let plain = Connection::open(&path).unwrap();
    assert!(
        plain
            .query_row("SELECT count(*) FROM sqlite_master", [], |r| r
                .get::<_, i64>(0))
            .is_err()
    );
    // The profile data key itself doesn't open it either: the key must be the one derived with the «hub» label.
    let data_key = pc.with(|_, _, k| Ok(k.clone())).unwrap();
    assert!(matches!(
        db::open(&path, &data_key),
        Err(AppError::WrongSecret)
    ));
    assert!(matches!(
        db::open(&path, &random_key()),
        Err(AppError::WrongSecret)
    ));
    let c = db::open(&path, &db::key_from(&data_key)).unwrap();
    assert_eq!(
        c.query_row("SELECT count(*) FROM devices", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
    assert!(db::get(&c, "key").unwrap().is_some() || db::get_bytes(&c, "key").unwrap().is_some());
    assert_ne!(db::key_from(&data_key)[..], data_key[..]);
}

/// A profile connected to a server by a version before 0.44: `sync_meta` has no `source`.
fn server_connected(d: &Dev) {
    d.c(|c| {
        let server = Server {
            h: "sync.example.test".into(),
            a: vec!["192.168.1.10:8443".into()],
            ca: encode_b64(&[7u8; 300]),
        };
        outbox::set_meta(c, "server", &serde_json::to_string(&server).unwrap()).unwrap();
        outbox::set_meta(c, "token", "t").unwrap();
        outbox::set_meta(c, "vault", "v").unwrap();
        outbox::set_meta(c, "sdev", "d").unwrap();
        outbox::enable(c, now()).unwrap();
    });
}

#[tokio::test(flavor = "multi_thread")]
async fn a_profile_connected_to_a_server_stays_on_it_and_cannot_serve() {
    let h = hub();
    let d = Dev::new();
    server_connected(&d);
    assert_eq!(d.c(|c| mode(c).unwrap()), Mode::Server, "update from 0.43");
    let e = h.enable(&d, d.dir(), None, None).await.unwrap_err();
    assert!(e.to_string().contains("Вимкнути"), "{e}");
    assert!(
        !h.tick(Some((&d, d.dir()))).await,
        "the watcher does not start the node"
    );
    assert_eq!(h.port().await, None);
    assert!(!db::dir_of(d.dir()).exists(), "no node database created");
    let conf = d.conf();
    assert_eq!(
        conf.server.h, "sync.example.test",
        "the server connection is untouched"
    );
    let st = h.status(&d, d.dir()).await.unwrap();
    assert_eq!(
        (st.mode, st.enabled, st.running),
        (Mode::Server, false, false)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_serving_pc_cannot_connect_to_another_source() {
    let h = hub();
    let pc = serving_pc(&h).await;
    let other = hub();
    let pc2 = serving_pc(&other).await;
    let (qr, _) = other.pair(&pc2, pc2.dir()).await.unwrap();
    let e = connect(&pc, &qr, "ПК", None, now()).await.unwrap_err();
    assert!(e.to_string().contains("вимкніть роздачу"), "{e}");
    assert_eq!(pc.c(|c| mode(c).unwrap()), Mode::Hub);
}

#[tokio::test(flavor = "multi_thread")]
async fn disabling_without_wipe_and_enabling_again_keeps_the_vault_and_devices() {
    let h = hub();
    let pc = serving_pc(&h).await;
    let phone = phone_of(&h, &pc, "Телефон").await;
    let vault = pc.conf().vault;
    h.disable(&pc, pc.dir(), false).await.unwrap();
    assert_eq!(pc.c(|c| mode(c).unwrap()), Mode::Off);
    assert!(pc.c(|c| load(c).unwrap()).is_none());
    assert!(
        !h.tick(Some((&pc, pc.dir()))).await,
        "disabled — does not start"
    );

    h.enable(&pc, pc.dir(), None, None).await.unwrap();
    assert_eq!(pc.conf().vault, vault, "same store");
    let note = add_note(&pc, "Знову", "увімкнено");
    pc.sync().await;
    phone.sync().await;
    assert_eq!(
        note_body(&phone, &note),
        "увімкнено",
        "phone without a new QR"
    );
    let devices = engine::devices(&pc).await.unwrap().1;
    assert_eq!(
        devices.iter().filter(|d| !d.revoked).count(),
        2,
        "{devices:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn switching_to_a_new_vault_merges_by_uid_without_duplicates() {
    let h = hub();
    let pc = serving_pc(&h).await;
    let phone = phone_of(&h, &pc, "Телефон").await;
    let note = add_note(&pc, "Спільна", "однакова на обох");
    pc.sync().await;
    phone.sync().await;
    let old_vault = pc.conf().vault;

    // Wipe the node database and enable again — a new store; the phone connects with a new QR.
    h.disable(&pc, pc.dir(), true).await.unwrap();
    assert!(!db::dir_of(pc.dir()).exists());
    h.enable(&pc, pc.dir(), None, None).await.unwrap();
    assert_ne!(pc.conf().vault, old_vault);
    assert_eq!(pc.conf().cursor, 0, "cursor from zero");
    assert!(
        pc.c(|c| outbox::pending_count(c).unwrap()) > 0,
        "everything local is queued"
    );
    pc.sync().await;
    let (qr, _) = h.pair(&pc, pc.dir()).await.unwrap();
    connect(&phone, &qr, "Телефон", None, now()).await.unwrap();
    phone.sync().await;
    pc.sync().await;
    for d in [&pc, &phone] {
        assert_eq!(count(d, "SELECT count(*) FROM notes"), 1, "no duplicates");
        assert_eq!(
            count(d, "SELECT count(*) FROM note_versions"),
            0,
            "identical text is not a conflict"
        );
        assert_eq!(note_body(d, &note), "однакова на обох");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_connected_device_picks_up_new_addresses_of_the_pc() {
    let h = hub();
    let pc = serving_pc(&h).await;
    let phone = phone_of(&h, &pc, "Телефон").await;
    let port = h.port().await.unwrap();
    // The user entered a tunnel address; the node listens on all addresses, so 127.0.0.2 on Linux reaches it too.
    h.set_addresses(&pc, pc.dir(), &["127.0.0.2".into()])
        .await
        .unwrap();
    assert!(
        engine::refresh_addresses(&phone, &phone.conf())
            .await
            .unwrap()
    );
    assert_eq!(
        phone.conf().server.a,
        vec![format!("127.0.0.2:{port}"), format!("127.0.0.1:{port}")]
    );
    assert!(
        !engine::refresh_addresses(&phone, &phone.conf())
            .await
            .unwrap(),
        "no changes"
    );
    // The PC itself doesn't refresh addresses: it goes through loopback.
    assert!(!engine::refresh_addresses(&pc, &pc.conf()).await.unwrap());
}

#[tokio::test(flavor = "multi_thread")]
async fn without_any_address_there_is_no_qr_with_a_clear_reason() {
    let h = Hub::with_auto(Box::new(Vec::new));
    let pc = serving_pc(&h).await;
    let e = h.pair(&pc, pc.dir()).await.unwrap_err();
    assert!(e.to_string().contains("вручну"), "{e}");
}

// ---------- phone app served by the PC ----------

fn fake_apk_file(pc: &Dev, version: &str, code: u32) -> std::path::PathBuf {
    let p = pc.dir().join(format!("Workflowice_{version}_arm64.apk"));
    std::fs::write(
        &p,
        apk::fake_apk(apk::APP_ID, version, code, false, Some("arm64-v8a")),
    )
    .unwrap();
    p
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_connected_to_the_pc_gets_the_app_update_from_it() {
    let h = hub();
    let pc = serving_pc(&h).await;
    let phone = phone_of(&h, &pc, "Телефон").await;
    // Nothing published — the phone offers nothing, status without an app.
    assert_eq!(
        engine::android_update(&phone, "0.44.0").await.unwrap(),
        None
    );
    assert_eq!(h.status(&pc, pc.dir()).await.unwrap().app, None);

    let src = fake_apk_file(&pc, "0.45.1", 45_001);
    let app = h.publish_app(&pc, pc.dir(), &src).await.unwrap();
    assert_eq!(
        app,
        HubApp {
            version: "0.45.1".into(),
            version_code: 45_001,
            size: std::fs::metadata(&src).unwrap().len()
        }
    );
    assert_eq!(h.status(&pc, pc.dir()).await.unwrap().app, Some(app));

    // Over the node's real HTTPS the phone sees the newer version, downloads it and verifies SHA-256.
    let rel = engine::android_update(&phone, "0.44.0")
        .await
        .unwrap()
        .unwrap();
    assert_eq!((rel.version.as_str(), rel.code), ("0.45.1", 45_001));
    assert_eq!(
        engine::android_update(&phone, "0.45.1").await.unwrap(),
        None
    );
    let out = tempfile::tempdir().unwrap();
    let got = engine::download_android(&phone, &rel, out.path(), |_, _| {})
        .await
        .unwrap();
    assert_eq!(std::fs::read(got).unwrap(), std::fs::read(&src).unwrap());

    // "Remove" — and the phone offers nothing anymore.
    h.remove_app(pc.dir()).await.unwrap();
    assert_eq!(h.status(&pc, pc.dir()).await.unwrap().app, None);
    assert_eq!(
        engine::android_update(&phone, "0.44.0").await.unwrap(),
        None
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_apk_of_another_app_is_not_published() {
    let h = hub();
    let pc = serving_pc(&h).await;
    let p = pc.dir().join("other.apk");
    std::fs::write(
        &p,
        apk::fake_apk("com.example.other", "9.0.0", 9_000_000, false, None),
    )
    .unwrap();
    assert!(matches!(
        h.publish_app(&pc, pc.dir(), &p).await,
        Err(AppError::Invalid(_))
    ));
    assert_eq!(h.status(&pc, pc.dir()).await.unwrap().app, None);
    assert!(!app_dir(pc.dir()).join(workflowice_sync::apps::APK).exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn without_serving_there_is_nothing_to_publish_the_app_to() {
    let h = hub();
    let pc = Dev::new();
    let src = fake_apk_file(&pc, "0.45.1", 45_001);
    assert!(matches!(
        h.publish_app(&pc, pc.dir(), &src).await,
        Err(AppError::Invalid(_))
    ));
    assert!(!app_dir(pc.dir()).exists());
}

// ---------- address with another port, QR rescan, "why the PC is unreachable" ----------

/// Port forwarding, as in a router or tunnel: `127.0.0.1:<new>` → node.
async fn forward_to(port: u16) -> u16 {
    let l = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let outer = l.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut a, _)) = l.accept().await {
            tokio::spawn(async move {
                if let Ok(mut b) = tokio::net::TcpStream::connect(("127.0.0.1", port)).await {
                    let _ = tokio::io::copy_bidirectional(&mut a, &mut b).await;
                }
            });
        }
    });
    outer
}

fn closed_port() -> u16 {
    let l = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    l.local_addr().unwrap().port()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_manual_address_may_have_its_own_port_and_the_phone_reaches_the_pc_through_it() {
    let h = hub();
    let pc = serving_pc(&h).await;
    let phone = phone_of(&h, &pc, "Телефон").await;
    let port = h.port().await.unwrap();
    let outer = forward_to(port).await;
    h.set_addresses(&pc, pc.dir(), &[format!("127.0.0.2:{outer}")])
        .await
        .unwrap();
    let st = h.status(&pc, pc.dir()).await.unwrap();
    // Addresses with the node port go first: 0.44 phones use the port of the first address.
    assert_eq!(
        st.addresses,
        vec![format!("127.0.0.1:{port}"), format!("127.0.0.2:{outer}")]
    );
    assert_eq!(st.manual_addresses, vec![format!("127.0.0.2:{outer}")]);
    assert!(
        engine::refresh_addresses(&phone, &phone.conf())
            .await
            .unwrap()
    );
    assert_eq!(phone.conf().server.a, st.addresses);
    // The direct address disappeared (another network) — only the forwarded path with another port is left.
    let mut s = phone.conf().server.clone();
    s.a = vec![
        format!("127.0.0.1:{}", closed_port()),
        format!("127.0.0.1:{outer}"),
    ];
    engine::set_server(&phone, &phone.conf(), &s).unwrap();
    let note = add_note(&pc, "Через", "тунель");
    pc.sync().await;
    phone.sync().await;
    assert_eq!(note_body(&phone, &note), "тунель");
    assert!(
        h.set_addresses(&pc, pc.dir(), &["10.8.0.2:0".into()])
            .await
            .is_err()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn rescanning_the_qr_of_the_same_pc_updates_addresses_without_a_new_device() {
    let h = hub();
    let pc = serving_pc(&h).await;
    let phone = phone_of(&h, &pc, "Телефон").await;
    let old = h.port().await.unwrap();
    h.stop().await;
    let _other = std::net::TcpListener::bind(("0.0.0.0", old)).unwrap();
    assert!(h.tick(Some((&pc, pc.dir()))).await);
    assert!(try_sync(&phone).await.is_err(), "old port");
    let devices = engine::devices(&pc).await.unwrap().1.len();

    let (qr, _) = h.pair(&pc, pc.dir()).await.unwrap();
    assert_eq!(
        engine::rescan(&phone, &qr, "Телефон", now()).await.unwrap(),
        engine::Rescan::Addresses
    );
    try_sync(&phone).await.expect("the phone is back online");
    assert_eq!(
        engine::devices(&pc).await.unwrap().1.len(),
        devices,
        "no new device"
    );
    // The same QR still works for a new device: the code is not spent.
    connect(&Dev::new(), &qr, "Ноутбук", None, now())
        .await
        .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn rescanning_a_qr_after_reissue_reconnects_the_phone_fully() {
    let h = hub();
    let pc = serving_pc(&h).await;
    let phone = phone_of(&h, &pc, "Телефон").await;
    h.reissue(&pc, pc.dir()).await.unwrap();
    let (qr, _) = h.pair(&pc, pc.dir()).await.unwrap();
    assert_eq!(
        engine::rescan(&phone, &qr, "Телефон", now()).await.unwrap(),
        engine::Rescan::Reconnected
    );
    try_sync(&phone).await.unwrap();
    // A QR of a completely different store on a connected phone — rejected, not a silent reconnect.
    let h2 = hub();
    let other = serving_pc(&h2).await;
    let (foreign, _) = h2.pair(&other, other.dir()).await.unwrap();
    let e = engine::rescan(&phone, &foreign, "Телефон", now())
        .await
        .unwrap_err();
    assert!(e.to_string().contains("інш"), "{e}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_diagnosis_tells_why_the_pc_is_unreachable() {
    use crate::sync::net::Probe;
    let t = std::time::Duration::from_millis(800);
    let h = hub();
    let pc = serving_pc(&h).await;
    let phone = phone_of(&h, &pc, "Телефон").await;
    let port = h.port().await.unwrap();
    let one = |v: Vec<engine::Checked>| {
        assert_eq!(v.len(), 1, "{v:?}");
        v[0].result.clone()
    };
    assert_eq!(one(engine::diagnose(&phone, t).await.unwrap()), Probe::Ok);

    // The app is closed or serving disabled: the PC is on the network, but nobody listens on the port.
    h.stop().await;
    released(port).await;
    assert_eq!(
        one(engine::diagnose(&phone, t).await.unwrap()),
        Probe::Refused
    );

    // A foreign node at the same address (or the PC reissued its certificate).
    let h2 = hub();
    let other = Dev::new();
    h2.enable(&other, other.dir(), Some(port), None)
        .await
        .unwrap();
    assert_eq!(one(engine::diagnose(&phone, t).await.unwrap()), Probe::Cert);
    h2.stop().await;

    // The phone was revoked.
    h.enable(&pc, pc.dir(), Some(port), None).await.unwrap();
    let me = phone.conf().me;
    engine::revoke(&pc, &me).await.unwrap();
    assert_eq!(
        one(engine::diagnose(&phone, t).await.unwrap()),
        Probe::Denied
    );

    // An address where nobody answers (PC off or the phone on another network).
    let mut s = phone.conf().server.clone();
    s.a = vec![format!("192.0.2.1:{port}")];
    engine::set_server(&phone, &phone.conf(), &s).unwrap();
    let r = one(engine::diagnose(&phone, t).await.unwrap());
    assert!(matches!(r, Probe::Timeout | Probe::Unreachable), "{r:?}");
}

/// The node refuses a stranger without reading the body: the device must still see the refusal, not a broken connection.
#[tokio::test(flavor = "multi_thread")]
async fn a_revoked_device_sending_a_large_batch_learns_it_is_not_linked() {
    let h = hub();
    let pc = serving_pc(&h).await;
    let n = engine::net_of(&pc.conf()).unwrap();
    let big = vec![7u8; 20 * 1024 * 1024];
    let refused = n.with_token("revoked").push(big.clone()).await;
    assert_eq!(refused, Err(crate::sync::net::NetError::Denied));
    assert!(n.push(big).await.is_ok(), "a linked one sends it whole");
}

// ---------- updating the PC app through the sync source ----------

/// Test signing key as the Tauri updater sees it: base64 of the text minisign key.
fn test_signer() -> (String, minisign::SecretKey) {
    let kp = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
    let pk = kp.pk.to_box().unwrap().to_string();
    (data_encoding::BASE64.encode(pk.as_bytes()), kp.sk)
}

/// A signature as `desktop publish` makes it: the version is in the signed comment.
fn sign(sk: &minisign::SecretKey, bytes: &[u8], version: &str) -> String {
    sign_with(
        sk,
        bytes,
        &format!("timestamp:1\tfile:f\tversion:{version}"),
        "signature from tauri secret key",
    )
}

fn sign_with(sk: &minisign::SecretKey, bytes: &[u8], trusted: &str, untrusted: &str) -> String {
    let data = std::io::Cursor::new(bytes);
    let sig = minisign::sign(None, sk, data, Some(trusted), Some(untrusted)).unwrap();
    data_encoding::BASE64.encode(sig.to_string().as_bytes())
}

fn publish_desktop(pc: &Dev, kind: &str, version: &str, bytes: &[u8], signature: &str) {
    let dir = app_dir(pc.dir());
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(format!("desktop-{kind}.pkg")), bytes).unwrap();
    std::fs::write(
        dir.join(format!("desktop-{kind}.json")),
        serde_json::json!({ "version": version, "file": "f", "size": bytes.len(), "sha256": "ab", "signature": signature })
            .to_string(),
    )
    .unwrap();
}

/// An app with the shipped updater settings, but the test's key.
fn mock_app(pubkey: &str) -> tauri::App<tauri::test::MockRuntime> {
    let conf: serde_json::Value =
        serde_json::from_str(include_str!("../../tauri.conf.json")).unwrap();
    let mut updater = conf["plugins"]["updater"].clone();
    updater["pubkey"] = pubkey.into();
    let mut ctx = tauri::test::mock_context(tauri::test::noop_assets());
    ctx.config_mut().plugins.0.insert("updater".into(), updater);
    tauri::test::mock_builder()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .build(ctx)
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_signed_desktop_update_downloads_through_the_pinned_channel_and_a_forged_one_is_refused()
{
    const KIND: &str = "linux-x86_64-appimage";
    let (pubkey, sk) = test_signer();
    let h = hub();
    let pc = serving_pc(&h).await;
    let laptop = phone_of(&h, &pc, "Ноутбук").await;
    let app = mock_app(&pubkey);

    // Nothing published, then an older version: no update.
    assert!(
        engine::desktop_update(&laptop, KIND, "0.46.0")
            .await
            .unwrap()
            .is_none()
    );
    publish_desktop(&pc, KIND, "0.45.0", b"OLD", &sign(&sk, b"OLD", "0.45.0"));
    assert!(
        engine::desktop_update(&laptop, KIND, "0.46.0")
            .await
            .unwrap()
            .is_none()
    );

    // Newer, signed with the real key: the updater takes it via the same path and accepts the signature.
    publish_desktop(
        &pc,
        KIND,
        "99.0.0",
        b"NEW-APPIMAGE",
        &sign(&sk, b"NEW-APPIMAGE", "99.0.0"),
    );
    let (rel, conf) = engine::desktop_update(&laptop, KIND, "0.46.0")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(rel.version, "99.0.0");
    let up = crate::desktop_update::updater(app.handle(), &conf, KIND)
        .unwrap()
        .check()
        .await
        .unwrap()
        .expect("update available");
    assert_eq!(up.version, "99.0.0");
    let bytes = up.download(|_, _| {}, || {}).await.unwrap();
    assert_eq!(bytes, b"NEW-APPIMAGE");

    // A server behind a gateway put a foreign file address in the manifest (the container's internal address) — the
    // package is fetched from the server the profile is connected to, via the same pinned path.
    let up = crate::desktop_update::updater(app.handle(), &conf, KIND)
        .unwrap()
        .check()
        .await
        .unwrap()
        .unwrap();
    let mut seen = 0;
    let got = engine::net_of(&conf)
        .unwrap()
        .desktop_package(KIND, |done, _| seen = done)
        .await
        .unwrap();
    up.verify(&got).unwrap();
    assert_eq!(seen, b"NEW-APPIMAGE".len() as u64);

    // The package was tampered with (signature of other bytes or by a foreign key) — the download is rejected.
    let sig = sign(&sk, b"NEW-APPIMAGE", "99.0.1");
    publish_desktop(&pc, KIND, "99.0.1", b"EVIL", &sig);
    let up = crate::desktop_update::updater(app.handle(), &conf, KIND)
        .unwrap()
        .check()
        .await
        .unwrap()
        .unwrap();
    let e = up.download(|_, _| {}, || {}).await.unwrap_err();
    let e = crate::desktop_update::update_err(e).to_string();
    assert!(e.contains("Підпис"), "{e}");
    let (_, foreign) = test_signer();
    publish_desktop(
        &pc,
        KIND,
        "99.0.2",
        b"EVIL",
        &sign(&foreign, b"EVIL", "99.0.2"),
    );
    let up = crate::desktop_update::updater(app.handle(), &conf, KIND)
        .unwrap()
        .check()
        .await
        .unwrap()
        .unwrap();
    assert!(up.download(|_, _| {}, || {}).await.is_err(), "foreign key");

    // Without a connection to this source the package is not served: another device with a foreign token is refused.
    let mut stranger = conf.clone();
    stranger.token = "чужий".into();
    assert!(
        engine::desktop_update(&laptop, KIND, "0.46.0")
            .await
            .is_ok()
    );
    let e = crate::desktop_update::updater(app.handle(), &stranger, KIND)
        .unwrap()
        .check()
        .await;
    assert!(e.is_err(), "no update manifest without a device token");
}

/// A compromised server hands out an old, validly signed package as a new version. Only the signed comment counts:
/// whatever it writes into the unsigned parts of the signature must not help.
#[tokio::test(flavor = "multi_thread")]
async fn an_old_signed_package_announced_as_a_newer_version_is_refused() {
    const KIND: &str = "linux-x86_64-appimage";
    const NEW: &str = "99.0.0";
    let (pubkey, sk) = test_signer();
    let h = hub();
    let pc = serving_pc(&h).await;
    let laptop = phone_of(&h, &pc, "Laptop").await;
    let app = mock_app(&pubkey);

    let text = |sig: &str| {
        String::from_utf8(data_encoding::BASE64.decode(sig.as_bytes()).unwrap()).unwrap()
    };
    let b64 = |s: String| data_encoding::BASE64.encode(s.as_bytes());
    // The first line of a signature file is not signed: anything can be written there.
    let forged_first_line = |sig: &str| {
        let t = text(sig);
        let rest = t.split_once('\n').unwrap().1;
        b64(format!("trusted comment: version:{NEW}\n{rest}"))
    };
    let old = sign(&sk, b"OLD", "0.45.0");
    let no_version = sign_with(&sk, b"OLD", "timestamp:1\tfile:f", "signature");
    let edited_signed_comment = b64(text(&old).replace("version:0.45.0", "version:99.0.0"));
    for (case, sig) in [
        ("signed for 0.45.0", old.clone()),
        (
            "signed for 0.45.0, first line forged",
            forged_first_line(&old),
        ),
        ("signed without a version", no_version.clone()),
        (
            "signed without a version, first line forged",
            forged_first_line(&no_version),
        ),
        ("signed comment edited", edited_signed_comment),
    ] {
        publish_desktop(&pc, KIND, NEW, b"OLD", &sig);
        let (_, conf) = engine::desktop_update(&laptop, KIND, "0.46.0")
            .await
            .unwrap()
            .unwrap();
        let up = crate::desktop_update::updater(app.handle(), &conf, KIND)
            .unwrap()
            .check()
            .await
            .unwrap()
            .unwrap();
        let e = up.download(|_, _| {}, || {}).await.expect_err(case);
        let e = crate::desktop_update::update_err(e);
        assert!(
            matches!(e, crate::error::AppError::Conflict(_)),
            "{case}: {e}"
        );
    }
}

/// A profile copy removes `hub.db` by the same names (`sync::install` exists on the phone too, where this
/// module doesn't).
#[test]
fn copy_check_removes_the_same_hub_db_file() {
    assert_eq!(crate::sync::install::HUB_DIR, super::db::DIR);
    assert_eq!(crate::sync::install::HUB_FILE, super::db::FILE);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_fifty_megabyte_attachment_goes_through_the_pc_hub_chunk_by_chunk() {
    let h = hub();
    let pc = serving_pc(&h).await;
    let phone = phone_of(&h, &pc, "Телефон").await;
    let big: Vec<u8> = (0..50 * 1024 * 1024).map(|i| (i % 249) as u8).collect();
    let id = pc
        .with(|c, files, k| {
            let id = files.put(k, &big)?;
            attachments::insert(
                c,
                attachments::NewAttachment {
                    id: &id,
                    day: DAY,
                    name: "великий.bin",
                    mime: "application/octet-stream",
                    size: big.len() as i64,
                    kind: "file",
                    url: None,
                },
            )?;
            Ok(id)
        })
        .unwrap();
    pc.sync().await;
    pc.sync().await;
    let parts = engine::net_of(&pc.conf())
        .unwrap()
        .parts(&id)
        .await
        .unwrap();
    assert_eq!(parts.len(), 13, "50 MB — 13 chunks of 4 MB in hub.db");
    assert_eq!(phone.sync().await.files_left, 0);
    assert!(
        !crate::files::tests::was_read_whole(&id),
        "the attachment was not read whole"
    );
    assert!(
        phone.with(|_, files, k| files.get(k, &id)).unwrap() == big,
        "the attachment is intact"
    );
}

/// The same signature rules for the GitHub source: `latest.json` as `desktop github-release` writes it.
#[tokio::test(flavor = "multi_thread")]
async fn a_github_update_is_installed_only_with_our_signature() {
    const KIND: &str = "linux-x86_64-deb";
    let (pubkey, sk) = test_signer();
    let app = mock_app(&pubkey);
    let manifest = |bytes: &[u8]| {
        let m = serde_json::json!({ "version": "99.0.0", "platforms": { KIND: {
            "url": "https://github.com/tequrity/Workflowice/releases/download/v99.0.0/a.deb",
            "signature": sign(&sk, bytes, "99.0.0"),
        } } });
        Some(m.to_string().into_bytes())
    };
    let g = crate::github_update::tests::serve(vec![
        manifest(b"NEW"),
        Some(b"NEW".to_vec()),
        manifest(b"NEW"),
        Some(b"EVIL".to_vec()),
    ]);
    for genuine in [true, false] {
        let mut up = crate::desktop_update::github_updater(app.handle(), &g, KIND)
            .unwrap()
            .check()
            .await
            .unwrap()
            .expect("update available");
        // The file comes from the local server instead of github.com.
        up.download_url = g.endpoint().parse().unwrap();
        let got = up.download(|_, _| {}, || {}).await;
        assert_eq!(got.is_ok(), genuine);
    }
}
