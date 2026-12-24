//! Sync against a real server (`server/`): HTTPS with its own CA, database devices, network latency as
//! over a remote link. The server is built from the `server/` folder (or a prebuilt one is taken from `WFS_BIN`).

use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::*;
use crate::notes::db::DbStore;
use crate::notes::{NOTE, NotesStore};
use crate::store::{attachments, messages, tasks};
use crate::sync::link::{Invite, encode_b64, invite_string};
use crate::sync::test_dev::Dev;

const DAY: &str = "2026-12-05";

// ---------- server ----------

fn server_bin() -> PathBuf {
    static BIN: OnceLock<PathBuf> = OnceLock::new();
    BIN.get_or_init(|| {
        if let Ok(p) = std::env::var("WFS_BIN") {
            return PathBuf::from(p);
        }
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../server");
        let ok = Command::new("cargo")
            .args(["build", "-q"])
            .current_dir(&dir)
            .status()
            .expect("cargo")
            .success();
        assert!(ok, "the sync server failed to build");
        dir.join("target/debug/workflowice-sync")
    })
    .clone()
}

fn openssl(args: &[&str], dir: &Path) {
    let out = Command::new("openssl")
        .args(args)
        .current_dir(dir)
        .output()
        .expect("openssl");
    assert!(
        out.status.success(),
        "openssl {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Root and certificate of the server for `sync.test`.
fn make_ca(dir: &Path) {
    openssl(
        &[
            "ecparam",
            "-name",
            "prime256v1",
            "-genkey",
            "-noout",
            "-out",
            "root.key",
        ],
        dir,
    );
    openssl(
        &[
            "req",
            "-x509",
            "-new",
            "-key",
            "root.key",
            "-sha256",
            "-days",
            "30",
            "-subj",
            "/CN=Test Root",
            "-addext",
            "basicConstraints=critical,CA:TRUE",
            "-addext",
            "keyUsage=critical,keyCertSign",
            "-out",
            "root.crt",
        ],
        dir,
    );
    openssl(
        &[
            "x509", "-in", "root.crt", "-outform", "DER", "-out", "root.der",
        ],
        dir,
    );
    openssl(
        &[
            "ecparam",
            "-name",
            "prime256v1",
            "-genkey",
            "-noout",
            "-out",
            "server.key",
        ],
        dir,
    );
    openssl(
        &[
            "req",
            "-new",
            "-key",
            "server.key",
            "-subj",
            "/CN=sync.test",
            "-out",
            "server.csr",
        ],
        dir,
    );
    std::fs::write(dir.join("ext"), "basicConstraints=critical,CA:FALSE\nkeyUsage=critical,digitalSignature\nextendedKeyUsage=serverAuth\nsubjectAltName=DNS:sync.test\n").unwrap();
    openssl(
        &[
            "x509",
            "-req",
            "-in",
            "server.csr",
            "-CA",
            "root.crt",
            "-CAkey",
            "root.key",
            "-CAcreateserial",
            "-days",
            "30",
            "-sha256",
            "-extfile",
            "ext",
            "-out",
            "server.crt",
        ],
        dir,
    );
}

struct Srv {
    child: Child,
    dir: tempfile::TempDir,
    addr: std::net::SocketAddr,
    /// The address devices see (through a "tunnel" with latency, if set).
    public: std::net::SocketAddr,
    /// The direct path (iroh) is on, without a relay.
    direct: bool,
}

impl Drop for Srv {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

impl Srv {
    /// The server is gone (off the network).
    fn stop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    fn spawn(dir: &Path, addr: std::net::SocketAddr, direct: bool) -> Child {
        Command::new(server_bin())
            .env("WFS_DIRECT", if direct { "none" } else { "off" })
            .env("WFS_DATA", dir.join("data"))
            .env("WFS_LISTEN", addr.to_string())
            .env("WFS_TLS_CERT", dir.join("server.crt"))
            .env("WFS_TLS_KEY", dir.join("server.key"))
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap()
    }

    async fn wait_up(addr: std::net::SocketAddr) {
        let t = Instant::now();
        while std::net::TcpStream::connect(addr).is_err() {
            assert!(
                t.elapsed() < Duration::from_secs(20),
                "the server didn't come up"
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// Start the same server again (same data folder and address).
    async fn restart(&mut self) {
        self.stop();
        self.child = Self::spawn(self.dir.path(), self.addr, self.direct);
        Self::wait_up(self.addr).await;
    }

    async fn start(latency: Duration) -> Self {
        Self::start_with(latency, false).await
    }

    async fn start_with(latency: Duration, direct: bool) -> Self {
        let dir = tempfile::tempdir().unwrap();
        make_ca(dir.path());
        std::fs::create_dir_all(dir.path().join("data")).unwrap();
        let addr: std::net::SocketAddr = format!("127.0.0.1:{}", free_port()).parse().unwrap();
        let child = Self::spawn(dir.path(), addr, direct);
        Self::wait_up(addr).await;
        let public = if latency.is_zero() {
            addr
        } else {
            tunnel(addr, latency).await
        };
        Srv {
            child,
            dir,
            addr,
            public,
            direct,
        }
    }

    fn admin(&self, args: &[&str]) -> String {
        let out = Command::new(server_bin())
            .args(args)
            .env("WFS_DATA", self.dir.path().join("data"))
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    }

    fn server(&self) -> Server {
        Server {
            h: "sync.test".into(),
            a: vec![self.public.to_string()],
            ca: encode_b64(&std::fs::read(self.dir.path().join("root.der")).unwrap()),
        }
    }

    fn invite(&self, join: Option<&str>) -> String {
        let code = match join {
            Some(v) => self.admin(&["invite", "--join", v]),
            None => self.admin(&["invite"]),
        };
        invite_string(&Invite {
            server: self.server(),
            c: code,
            f: None,
        })
    }

    /// Short string for the terminal QR: a fingerprint `fp` instead of the root; the server serves the root itself.
    fn short_invite(&self, fp: &[u8]) -> String {
        let mut server = self.server();
        server.ca.clear();
        invite_string(&Invite {
            server,
            c: self.admin(&["invite"]),
            f: Some(encode_b64(fp)),
        })
    }

    fn root_der(&self) -> Vec<u8> {
        std::fs::read(self.dir.path().join("root.der")).unwrap()
    }

    /// Like `server invite`: publish the root so the server serves it.
    fn publish_root(&self) {
        let app = self.dir.path().join("data/app");
        std::fs::create_dir_all(&app).unwrap();
        std::fs::write(app.join("ca.der"), self.root_der()).unwrap();
    }
}

/// "Tunnel": a TCP proxy that delays every byte by `d` in both directions (like a VPN to a server in another city).
async fn tunnel(to: std::net::SocketAddr, d: Duration) -> std::net::SocketAddr {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((a, _)) = l.accept().await {
            let Ok(b) = tokio::net::TcpStream::connect(to).await else {
                continue;
            };
            let (ar, aw) = a.into_split();
            let (br, bw) = b.into_split();
            tokio::spawn(delayed(ar, bw, d));
            tokio::spawn(delayed(br, aw, d));
        }
    });
    addr
}

async fn delayed(
    mut r: tokio::net::tcp::OwnedReadHalf,
    mut w: tokio::net::tcp::OwnedWriteHalf,
    d: Duration,
) {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<(Instant, Vec<u8>)>();
    tokio::spawn(async move {
        let mut buf = vec![0u8; 64 * 1024];
        while let Ok(n) = r.read(&mut buf).await {
            if n == 0 || tx.send((Instant::now() + d, buf[..n].to_vec())).is_err() {
                break;
            }
        }
    });
    while let Some((at, bytes)) = rx.recv().await {
        tokio::time::sleep_until(at.into()).await;
        if w.write_all(&bytes).await.is_err() {
            break;
        }
    }
    let _ = w.shutdown().await;
}

// ---------- scenarios ----------

fn now() -> i64 {
    crate::store::now_ms()
}

async fn pc_and_phone(srv: &Srv) -> (Dev, Dev) {
    let pc = Dev::new();
    assert!(
        connect(&pc, &srv.invite(None), "ПК", None, now())
            .await
            .unwrap(),
        "the first device creates the vault"
    );
    pc.sync().await;
    let (qr, svg) = pair(&pc).await.unwrap();
    assert!(svg.contains("<svg"));
    let phone = Dev::new();
    assert!(connect(&phone, &qr, "Телефон", None, now()).await.unwrap());
    (pc, phone)
}

#[tokio::test(flavor = "multi_thread")]
async fn chat_and_timer_go_from_pc_to_phone_and_back_through_the_server() {
    let srv = Srv::start(Duration::ZERO).await;
    let pc = Dev::new();
    connect(&pc, &srv.invite(None), "ПК", None, now())
        .await
        .unwrap();
    let m = pc.c(|c| {
        messages::add_text(c, DAY, "pie for a guest", &[], now())
            .unwrap()
            .id
    });
    let t = pc.c(|c| tasks::start_for_message(c, m, now()).unwrap());
    let r = pc.sync().await;
    assert!(
        r.pushed >= 2,
        "the message and task went to the server: {r:?}"
    );

    let (qr, _) = pair(&pc).await.unwrap();
    let phone = Dev::new();
    connect(&phone, &qr, "Телефон", None, now()).await.unwrap();
    let r = phone.sync().await;
    assert!(
        r.tables.contains("messages") && r.tables.contains("tasks"),
        "{r:?}"
    );
    let uid: String = pc.c(|c| {
        c.query_row("SELECT uid FROM tasks WHERE id = ?1", [t.id], |r| r.get(0))
            .unwrap()
    });
    let pt = phone.c(|c| {
        c.query_row("SELECT id FROM tasks WHERE uid = ?1", [&uid], |r| {
            r.get::<_, i64>(0)
        })
        .unwrap()
    });
    assert!(
        phone.c(|c| tasks::get(c, pt).unwrap().state == "running"),
        "the timer runs on the phone too"
    );

    phone.c(|c| tasks::pause(c, pt, now()).unwrap());
    phone.sync().await;
    let r = pc.sync().await;
    assert!(r.tables.contains("tasks"));
    assert!(
        !pc.c(|c| tasks::get(c, t.id).unwrap().state == "running"),
        "stopped on the phone — stopped on the PC too"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn notes_and_attachments_in_several_chunks_arrive_and_deletion_follows() {
    let srv = Srv::start(Duration::ZERO).await;
    let (pc, phone) = pc_and_phone(&srv).await;
    let note = pc.c(|c| {
        DbStore::new(c)
            .create(None, NOTE, "План", "текст нотатки", now())
            .unwrap()
    });
    let big: Vec<u8> = (0..(CHUNK * 2 + 123))
        .map(|i| (i * 7 % 251) as u8)
        .collect();
    let id = pc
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
    // In the first round the PC sends the row, and the file as soon as the row is known to the server.
    pc.sync().await;
    pc.sync().await;
    let r = phone.sync().await;
    assert_eq!(r.files_left, 0);
    assert_eq!(
        phone.c(|c| DbStore::new(c).get(&note.id).unwrap().body),
        "текст нотатки"
    );
    assert_eq!(
        phone.with(|_, files, k| files.get(k, &id)).unwrap(),
        big,
        "the attachment is intact"
    );

    pc.c(|c| attachments::delete(c, &id).unwrap());
    let r = pc.sync().await;
    assert!(r.pushed >= 1, "{r:?}");
    let r = phone.sync().await;
    assert_eq!(
        phone.c(|c| c
            .query_row("SELECT count(*) FROM attachments", [], |r| r
                .get::<_, i64>(0))
            .unwrap()),
        0,
        "{r:?}"
    );
    assert!(
        !phone.with(|_, files, _| Ok(files.exists(&id))).unwrap(),
        "deleted on the PC — removed on the phone too"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_without_prefetch_fetches_an_attachment_only_when_it_is_opened() {
    let mut srv = Srv::start(Duration::ZERO).await;
    let (pc, phone) = pc_and_phone(&srv).await;
    let photo: Vec<u8> = (0..(CHUNK + 77)).map(|i| (i * 13 % 251) as u8).collect();
    let id = pc
        .with(|c, files, k| {
            let id = files.put(k, &photo)?;
            attachments::insert(
                c,
                attachments::NewAttachment {
                    id: &id,
                    day: DAY,
                    name: "фото.jpg",
                    mime: "image/jpeg",
                    size: photo.len() as i64,
                    kind: "image",
                    url: None,
                },
            )?;
            Ok(id)
        })
        .unwrap();
    pc.sync().await;
    pc.sync().await;
    // Phone: a round without fetching remote files — the record exists, the file doesn't yet, and it isn't counted as
    // "not ready".
    let r = round(&phone, &phone.conf(), true, false).await.unwrap();
    assert_eq!(r.files_left, 0);
    assert_eq!(
        phone.c(|c| c
            .query_row("SELECT count(*) FROM attachments", [], |r| r
                .get::<_, i64>(0))
            .unwrap()),
        1
    );
    assert!(
        !phone.with(|_, files, _| Ok(files.exists(&id))).unwrap(),
        "the file isn't downloaded without opening it"
    );
    // The user opened the attachment — it arrives.
    assert!(ensure_file(&phone, &id).await.unwrap());
    assert_eq!(phone.with(|_, files, k| files.get(k, &id)).unwrap(), photo);
    // Reopening — without network: the file is already here.
    srv.stop();
    assert!(ensure_file(&phone, &id).await.unwrap());
    // An unknown attachment gives "none", not a failure.
    assert!(!ensure_file(&phone, "nope").await.unwrap());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_phone_sees_a_newer_app_on_the_server_and_takes_it_only_whole() {
    use sha2::Digest;
    let srv = Srv::start(Duration::ZERO).await;
    let (_pc, phone) = pc_and_phone(&srv).await;
    assert_eq!(
        android_update(&phone, "0.43.0").await.unwrap(),
        None,
        "nothing published"
    );

    let apk: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
    let dir = srv.dir.path().join("data/app");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("android.apk"), &apk).unwrap();
    let sum = data_encoding::HEXLOWER.encode(&sha2::Sha256::digest(&apk));
    let meta = |sha: &str| {
        format!(
            r#"{{"version":"0.44.0","code":44000,"size":{},"sha256":"{sha}"}}"#,
            apk.len()
        )
    };
    std::fs::write(dir.join("android.json"), meta(&sum)).unwrap();

    let rel = android_update(&phone, "0.43.0")
        .await
        .unwrap()
        .expect("a newer one exists");
    assert_eq!(rel.version, "0.44.0");
    assert_eq!(
        android_update(&phone, "0.44.0").await.unwrap(),
        None,
        "the same version isn't offered"
    );
    assert_eq!(
        android_update(&phone, "1.0.0").await.unwrap(),
        None,
        "an older one isn't offered"
    );

    let out = tempfile::tempdir().unwrap();
    let path = download_android(&phone, &rel, out.path(), |_, _| {})
        .await
        .unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), apk);
    assert!(path.ends_with("Workflowice_0.44.0_arm64.apk"));

    // The file on the server doesn't match the descriptor (a new version is being uploaded) — nothing is written.
    std::fs::write(dir.join("android.json"), meta(&"0".repeat(64))).unwrap();
    let rel = android_update(&phone, "0.43.0").await.unwrap().unwrap();
    let out2 = tempfile::tempdir().unwrap();
    assert!(
        download_android(&phone, &rel, out2.path(), |_, _| {})
            .await
            .is_err()
    );
    assert_eq!(std::fs::read_dir(out2.path()).unwrap().count(), 0);

    // Without sync nothing happens and there is no error.
    assert_eq!(android_update(&Dev::new(), "0.1.0").await.unwrap(), None);
}

#[test]
fn version_codes_follow_the_android_build() {
    assert_eq!(version_code("0.43.0"), 43_000);
    assert_eq!(version_code("1.2.3"), 1_002_003);
    assert!(version_code("0.43.10") < version_code("0.44.0"));
}

#[tokio::test(flavor = "multi_thread")]
async fn joining_by_a_server_invite_needs_the_recovery_key_and_rejects_a_wrong_one() {
    let srv = Srv::start(Duration::ZERO).await;
    let pc = Dev::new();
    connect(&pc, &srv.invite(None), "ПК", None, now())
        .await
        .unwrap();
    pc.c(|c| messages::add_text(c, DAY, "старе", &[], now()).unwrap());
    pc.sync().await;
    let key = recovery(&pc).unwrap();
    let vault = pc.conf().vault;

    let laptop = Dev::new();
    assert!(
        !connect(&laptop, &srv.invite(Some(&vault)), "Ноутбук", None, now())
            .await
            .unwrap(),
        "without the key — not ready yet"
    );
    assert!(
        round(&laptop, &laptop.conf(), true, true).await.is_err(),
        "nothing can be decrypted without the key"
    );
    let wrong = seal::recovery_string(&[1u8; 32]);
    assert!(
        set_recovery(&laptop, &wrong)
            .await
            .unwrap_err()
            .to_string()
            .contains("не підходить")
    );
    set_recovery(&laptop, &key).await.unwrap();
    let r = laptop.sync().await;
    assert!(r.tables.contains("messages"), "{r:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_with_a_foreign_certificate_is_refused() {
    let srv = Srv::start(Duration::ZERO).await;
    let other = tempfile::tempdir().unwrap();
    make_ca(other.path());
    let mut s = srv.server();
    s.ca = encode_b64(&std::fs::read(other.path().join("root.der")).unwrap());
    let link = invite_string(&Invite {
        server: s,
        c: srv.admin(&["invite"]),
        f: None,
    });
    let e = connect(&Dev::new(), &link, "ПК", None, now())
        .await
        .unwrap_err()
        .to_string();
    assert!(e.contains("інший сертифікат"), "{e}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_revoked_device_is_told_to_reconnect_and_wiping_forgets_the_vault() {
    let srv = Srv::start(Duration::ZERO).await;
    let (pc, phone) = pc_and_phone(&srv).await;
    phone.sync().await;
    let me = phone.conf().me;
    revoke(&pc, &me).await.unwrap();
    let e = round(&phone, &phone.conf(), true, true)
        .await
        .unwrap_err()
        .to_string();
    assert!(e.contains("відкликано"), "{e}");

    disconnect(&pc, true).await.unwrap();
    assert!(pc.with(|c, _, _| load(c)).unwrap().is_none());
    assert_eq!(
        pc.c(|c| outbox::meta(c, "vkey").unwrap()),
        None,
        "the wiped vault's key doesn't remain"
    );
    let _ = srv.addr;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_used_invite_cannot_be_used_twice() {
    let srv = Srv::start(Duration::ZERO).await;
    let link = srv.invite(None);
    connect(&Dev::new(), &link, "ПК", None, now())
        .await
        .unwrap();
    let e = connect(&Dev::new(), &link, "Чужий", None, now())
        .await
        .unwrap_err()
        .to_string();
    assert!(e.contains("вже використано"), "{e}");
}

/// Speed: a large profile through a "tunnel" with 40 ms one-way latency. Compressed batches must fit the limit even on
/// a debug build.
#[tokio::test(flavor = "multi_thread")]
async fn five_thousand_notes_cross_a_slow_tunnel_within_the_time_limit() {
    let srv = Srv::start(Duration::from_millis(40)).await;
    let pc = Dev::new();
    connect(&pc, &srv.invite(None), "ПК", None, now())
        .await
        .unwrap();
    pc.c(|c| {
        let st = DbStore::new(c);
        let body = "Рядок нотатки з подробицями роботи, посиланнями й думками. ".repeat(30);
        c.execute_batch("BEGIN").unwrap();
        for i in 0..5000 {
            st.create(
                None,
                NOTE,
                &format!("Нотатка {i}"),
                &format!("{i} {body}"),
                now(),
            )
            .unwrap();
        }
        c.execute_batch("COMMIT").unwrap();
    });
    let t = Instant::now();
    let r = pc.sync().await;
    let push = t.elapsed();
    assert!(r.pushed >= 5000);
    let (qr, _) = pair(&pc).await.unwrap();
    let phone = Dev::new();
    connect(&phone, &qr, "Телефон", None, now()).await.unwrap();
    let t = Instant::now();
    phone.sync().await;
    let pull = t.elapsed();
    let n: i64 = phone.c(|c| {
        c.query_row("SELECT count(*) FROM notes", [], |r| r.get(0))
            .unwrap()
    });
    assert!(n >= 5000, "{n}");
    eprintln!("5000 notes (~9 MB of text) through a 40 ms tunnel: push {push:?}, pull {pull:?}");
    assert!(
        push < Duration::from_secs(60) && pull < Duration::from_secs(60),
        "push {push:?}, pull {pull:?}"
    );
}

fn sha256(b: &[u8]) -> Vec<u8> {
    use sha2::Digest;
    sha2::Sha256::digest(b).to_vec()
}

/// Short QR from the terminal: it has only the root fingerprint. A root matching the fingerprint links; a different one
/// (substituted in transit) is refused and nothing is saved; a server that doesn't serve the root gives a clear hint.
#[tokio::test(flavor = "multi_thread")]
async fn a_short_qr_with_only_the_root_fingerprint_connects_and_a_substituted_root_is_refused() {
    let srv = Srv::start(Duration::ZERO).await;
    let phone = Dev::new();
    let e = connect(
        &phone,
        &srv.short_invite(&sha256(&srv.root_der())),
        "Телефон",
        None,
        now(),
    )
    .await
    .unwrap_err()
    .to_string();
    assert!(e.contains("server update"), "server without a root: {e}");

    srv.publish_root();
    let e = connect(
        &phone,
        &srv.short_invite(&sha256(b"other root")),
        "Телефон",
        None,
        now(),
    )
    .await
    .unwrap_err()
    .to_string();
    assert!(e.contains("не збігається"), "foreign fingerprint: {e}");
    assert!(
        phone
            .with(|c, _, _| crate::sync::engine::load(c))
            .unwrap()
            .is_none(),
        "nothing saved"
    );

    assert!(
        connect(
            &phone,
            &srv.short_invite(&sha256(&srv.root_der())),
            "Телефон",
            None,
            now()
        )
        .await
        .unwrap()
    );
    phone.sync().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn after_the_server_is_restored_from_a_backup_devices_reread_and_resend_what_it_lost() {
    let mut srv = Srv::start(Duration::ZERO).await;
    let (pc, phone) = pc_and_phone(&srv).await;
    let say = |d: &Dev, body: &str| d.c(|c| messages::add_text(c, DAY, body, &[], now()).unwrap());
    let bodies = |d: &Dev| -> Vec<String> {
        d.c(|c| {
            c.prepare("SELECT body FROM messages ORDER BY body")
                .unwrap()
                .query_map([], |r| r.get(0))
                .unwrap()
                .map(|x| x.unwrap())
                .collect()
        })
    };
    say(&pc, "А до бекапу");
    pc.sync().await;
    phone.sync().await;
    // Backup of the server database (like server backup).
    let data = srv.dir.path().join("data");
    let backup = srv.dir.path().join("backup");
    srv.stop();
    crate::fsutil::copy_dir(&data, &backup).unwrap();
    srv.restart().await;
    say(&pc, "Б після бекапу");
    pc.sync().await;
    phone.sync().await;
    // Restoring the backup (B on the server is lost, batch numbers will repeat) and a new epoch, as server restore
    // does.
    srv.stop();
    std::fs::remove_dir_all(&data).unwrap();
    crate::fsutil::copy_dir(&backup, &data).unwrap();
    srv.admin(&["new-epoch"]);
    srv.restart().await;
    say(&phone, "В після відновлення");
    phone.sync().await;
    for _ in 0..3 {
        pc.sync().await;
        phone.sync().await;
    }
    assert_eq!(
        bodies(&pc),
        vec!["А до бекапу", "Б після бекапу", "В після відновлення"],
        "the PC got the new data from the phone"
    );
    // A new device also sees what the server lost in the restore: the PC sent it again.
    let (qr, _) = pair(&pc).await.unwrap();
    let laptop = Dev::new();
    connect(&laptop, &qr, "Ноутбук", None, now()).await.unwrap();
    laptop.sync().await;
    assert_eq!(bodies(&laptop), bodies(&pc));
}

// ---------- streamed attachments ----------

/// An attachment with this content on the device (file and record).
fn attach(d: &Dev, bytes: &[u8]) -> String {
    d.with(|c, files, k| {
        let id = files.put(k, bytes)?;
        attachments::insert(
            c,
            attachments::NewAttachment {
                id: &id,
                day: DAY,
                name: "великий.bin",
                mime: "application/octet-stream",
                size: bytes.len() as i64,
                kind: "file",
                url: None,
            },
        )?;
        Ok(id)
    })
    .unwrap()
}

fn pattern(n: usize) -> Vec<u8> {
    (0..n).map(|i| (i * 7 % 251) as u8).collect()
}

/// What's in the device's attachments folder (temporary files too).
fn files_on_disk(d: &Dev) -> Vec<String> {
    let dir = d.with(|_, files, _| Ok(files.dir().to_path_buf())).unwrap();
    std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_fifty_megabyte_attachment_goes_through_the_server_chunk_by_chunk() {
    let srv = Srv::start(Duration::ZERO).await;
    let (pc, phone) = pc_and_phone(&srv).await;
    let big = pattern(50 * 1024 * 1024);
    let id = attach(&pc, &big);
    pc.sync().await;
    pc.sync().await;
    let parts = net_of(&pc.conf()).unwrap().parts(&id).await.unwrap();
    assert_eq!(
        parts,
        (0..13).collect::<Vec<u32>>(),
        "50 MB — 13 chunks of 4 MB"
    );
    let r = phone.sync().await;
    assert_eq!(r.files_left, 0);
    assert!(
        !crate::files::tests::was_read_whole(&id),
        "neither the PC nor the phone held the whole attachment in memory"
    );
    assert_eq!(
        files_on_disk(&phone),
        vec![format!("{id}.bin")],
        "no temporary files"
    );
    assert!(
        phone.with(|_, files, k| files.get(k, &id)).unwrap() == big,
        "the attachment is intact"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_attachment_saved_before_0_52_still_syncs() {
    let srv = Srv::start(Duration::ZERO).await;
    let (pc, phone) = pc_and_phone(&srv).await;
    let old = pattern(CHUNK + 999);
    let id = attach(&pc, &old);
    // Format 1: the whole file as one ciphertext with a label that has the former product name.
    pc.with(|_, files, k| {
        let sealed = crate::crypto::seal(k, &old, format!("timetracker/file/{id}").as_bytes())?;
        std::fs::write(files.dir().join(format!("{id}.bin")), sealed)?;
        Ok(())
    })
    .unwrap();
    pc.sync().await;
    pc.sync().await;
    assert_eq!(phone.sync().await.files_left, 0);
    assert!(
        phone.with(|_, files, k| files.get(k, &id)).unwrap() == old,
        "the old attachment is intact"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_half_uploaded_attachment_is_not_taken_and_the_upload_resumes() {
    let srv = Srv::start(Duration::ZERO).await;
    let (pc, phone) = pc_and_phone(&srv).await;
    let big = pattern(3 * CHUNK + 5);
    // The record reached the server before the file.
    let id = pc
        .with(|c, _, _| {
            let id = uuid::Uuid::new_v4().to_string();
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
    // The file appeared, but the transfer broke off after two chunks of four.
    pc.with(|_, files, k| files.put_as(k, &id, &big)).unwrap();
    let conf = pc.conf();
    let n = net_of(&conf).unwrap();
    let key = conf.key.clone().unwrap();
    for idx in 0..2u32 {
        let s = idx as usize * CHUNK;
        let sealed = seal::seal_chunk(&key, &conf.vault, &id, idx, &big[s..s + CHUNK]).unwrap();
        n.put_chunk(&id, idx, sealed).await.unwrap();
    }
    let r = phone.sync().await;
    assert_eq!(r.files_left, 1, "an incomplete attachment isn't fetched");
    assert!(
        files_on_disk(&phone).is_empty(),
        "{:?}",
        files_on_disk(&phone)
    );
    pc.sync().await;
    assert_eq!(n.parts(&id).await.unwrap(), vec![0, 1, 2, 3]);
    assert_eq!(phone.sync().await.files_left, 0);
    assert!(
        phone.with(|_, files, k| files.get(k, &id)).unwrap() == big,
        "the attachment is intact"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_download_broken_in_the_middle_leaves_no_partial_file() {
    let srv = Srv::start(Duration::ZERO).await;
    let (pc, phone) = pc_and_phone(&srv).await;
    let big = pattern(3 * CHUNK + 5);
    let id = attach(&pc, &big);
    pc.sync().await;
    pc.sync().await;
    // The third chunk is replaced with the second: the first two are written, the third won't open.
    let conf = pc.conf();
    let key = conf.key.clone().unwrap();
    let wrong = seal::seal_chunk(&key, &conf.vault, &id, 1, &big[CHUNK..2 * CHUNK]).unwrap();
    net_of(&conf)
        .unwrap()
        .put_chunk(&id, 2, wrong)
        .await
        .unwrap();
    let pconf = phone.conf();
    assert!(round(&phone, &pconf, true, true).await.is_err());
    assert!(!phone.with(|_, files, _| Ok(files.exists(&id))).unwrap());
    assert!(
        files_on_disk(&phone).is_empty(),
        "{:?}",
        files_on_disk(&phone)
    );
}

#[test]
fn an_unlinked_phone_is_called_a_phone_and_a_computer_by_its_host_name() {
    use super::default_device_name;
    use crate::i18n::{Lang, Msg, t};
    let name = |m| t(crate::i18n::current(), m);
    assert_eq!(default_device_name(true, None), name(Msg::DefaultPhoneName));
    assert_eq!(
        default_device_name(true, Some("localhost")),
        name(Msg::DefaultPhoneName)
    );
    assert_eq!(default_device_name(false, Some(" bakery \n")), "bakery");
    assert_eq!(
        default_device_name(false, Some("\n")),
        name(Msg::DefaultPcName)
    );
    assert_eq!(t(Lang::En, Msg::DefaultPhoneName), "Phone");
    assert_eq!(t(Lang::Uk, Msg::DefaultPhoneName), "Телефон");
}

#[tokio::test(flavor = "multi_thread")]
async fn with_the_usual_address_gone_the_phone_syncs_through_the_direct_path() {
    let srv = Srv::start_with(Duration::ZERO, true).await;
    let (pc, phone) = pc_and_phone(&srv).await;
    phone.c(|c| crate::sync_direct::set_on(c, true).unwrap());
    let conf = phone.conf();
    let n = net(&conf).unwrap();
    crate::sync_direct::ensure(&phone, &conf, &n).await;
    assert!(
        crate::sync_direct::address(&conf.vault).is_some(),
        "the pipe is up"
    );

    // The usual address leads nowhere now, like a home server seen from a mobile network.
    let dead = Server {
        a: vec!["127.0.0.1:9".into()],
        ..conf.server.clone()
    };
    set_server(&phone, &conf, &dead).unwrap();
    pc.c(|c| messages::add_text(c, DAY, "sent from home", &[], now()).unwrap());
    pc.sync().await;
    let r = phone.sync().await;
    assert!(r.tables.contains("messages"), "{r:?}");
    let v = crate::sync_direct::view(&phone).await.unwrap();
    assert_eq!(v.state, crate::sync_direct::State::Direct);
    assert!(
        !v.addresses.is_empty(),
        "the page learns where the node is, to ask Android 17 for local network access"
    );
    // Disconnecting closes the pipe at once and forgets the device key.
    phone.c(|c| super::super::outbox::forget_conn(c, false).unwrap());
    assert!(crate::sync_direct::address(&conf.vault).is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_without_the_direct_path_is_reported_and_sync_goes_on_as_usual() {
    let srv = Srv::start(Duration::ZERO).await;
    let (_pc, phone) = pc_and_phone(&srv).await;
    phone.c(|c| crate::sync_direct::set_on(c, true).unwrap());
    let conf = phone.conf();
    crate::sync_direct::ensure(&phone, &conf, &net(&conf).unwrap()).await;
    assert!(crate::sync_direct::address(&conf.vault).is_none());
    let v = crate::sync_direct::view(&phone).await.unwrap();
    assert_eq!(v.state, crate::sync_direct::State::Unsupported);
    phone.sync().await;
}
