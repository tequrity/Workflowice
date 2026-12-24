//! Exchange with the sync server: linking, sending our changes, receiving remote ones,
//! attachments in chunks, the state snapshot. Knows nothing about Tauri — works with any [`Db`], so it's tested
//! against a real server.
//!
//! One round's order: send the queue in batches → fetch new data from the server and apply it → attachments →
//! snapshot (when the server log has grown). Each network action runs without locking the profile; database writes
//! happen in short steps so the UI doesn't wait.

use crate::tr;
use std::collections::BTreeSet;
use std::io::Write;

use rusqlite::{Connection, OptionalExtension, params};
use zeroize::Zeroizing;

use super::link::{self, PAIR_PREFIX, Pair, Server};
use super::net::{AppRelease, Device, Net, NetError, Probe};
use super::{Change, outbox, schema, seal};
use crate::crypto::{KEY_LEN, SecretKey, random_key};
use crate::error::{AppError, AppResult};
use crate::files::FileStore;

/// How many changes per batch to the server.
const PUSH_LIMIT: usize = 1000;
/// How many changes to apply per profile lock.
const APPLY_CHUNK: usize = 2000;
/// Attachment chunk size before encryption.
pub const CHUNK: usize = 4 * 1024 * 1024;
/// When the server log is larger than this, a device that has everything builds a snapshot and old batches are deleted.
/// In tests this happens every round, so the snapshot is always checked too.
const SNAPSHOT_AFTER: i64 = if cfg!(test) { 0 } else { 8 * 1024 * 1024 };
/// Clock differences smaller than this are treated as network noise.
const SKEW_NOISE_MS: i64 = 2000;

/// Access to the open profile. In the app — Tauri state, in tests — a plain database.
pub trait Db: Clone + Send + Sync + 'static {
    fn with<T>(
        &self,
        f: impl FnOnce(&Connection, &FileStore, &SecretKey) -> AppResult<T>,
    ) -> AppResult<T>;
}

/// Connection settings stored in the encrypted profile database (`sync_meta`).
#[derive(Clone)]
pub struct Conf {
    pub server: Server,
    pub token: String,
    pub vault: String,
    pub me: String,
    pub key: Option<Zeroizing<[u8; KEY_LEN]>>,
    pub cursor: i64,
}

fn get(c: &Connection, k: &str) -> AppResult<Option<String>> {
    outbox::meta(c, k)
}

pub fn load(c: &Connection) -> AppResult<Option<Conf>> {
    if !outbox::is_on(c)? {
        return Ok(None);
    }
    let (Some(server), Some(token), Some(vault)) =
        (get(c, "server")?, get(c, "token")?, get(c, "vault")?)
    else {
        return Ok(None);
    };
    let key = match get(c, "vkey")? {
        Some(k) => Some(Zeroizing::new(
            link::decode_b64(&k)?
                .try_into()
                .map_err(|_| AppError::Crypto(tr!(VaultKeyDamaged)))?,
        )),
        None => None,
    };
    Ok(Some(Conf {
        server: serde_json::from_str(&server)?,
        token,
        vault,
        me: get(c, "sdev")?.unwrap_or_default(),
        key,
        cursor: get(c, "cursor")?.and_then(|v| v.parse().ok()).unwrap_or(0),
    }))
}

/// The profile is still the same and linked to the same vault — otherwise a network action's result is discarded
/// (the user may have left the profile or disabled sync while the request was in flight).
fn same(c: &Connection, conf: &Conf) -> AppResult<()> {
    if outbox::is_on(c)?
        && get(c, "vault")?.as_deref() == Some(&conf.vault)
        && get(c, "token")?.as_deref() == Some(&conf.token)
    {
        Ok(())
    } else {
        Err(AppError::Conflict(tr!(SyncReconnected)))
    }
}

/// The client for the node. With the direct path up, its local port goes first: it works from anywhere, and the
/// usual addresses stay behind it.
pub fn net(conf: &Conf) -> AppResult<Net> {
    let mut server = conf.server.clone();
    if let Some(a) = super::net::front(&conf.vault) {
        server.a.insert(0, a.to_string());
    }
    Net::new(&server, Some(conf.token.clone()))
}

fn key_of(conf: &Conf) -> AppResult<&[u8; KEY_LEN]> {
    conf.key
        .as_deref()
        .ok_or_else(|| AppError::Invalid(tr!(RecoveryKeyRequired)))
}

/// Checks that the key opens the vault data (if there is any yet).
async fn verify_key(net: &Net, vault: &str, key: &[u8; KEY_LEN]) -> AppResult<()> {
    let p = net.pull(0).await?;
    let first = p
        .snapshot
        .map(|s| (s.1, "snapshot"))
        .or_else(|| p.blobs.into_iter().next().map(|b| (b.1, "batch")));
    if let Some((data, kind)) = first {
        seal::open_changes(key, vault, kind, &data).map_err(|e| match e {
            AppError::Conflict(m) => AppError::Conflict(m),
            _ => AppError::Invalid(tr!(RecoveryKeyMismatch)),
        })?;
    }
    Ok(())
}

/// The name suggested for a device that is not linked yet: "Phone" on Android (it has no host name an app can read), the
/// host name on a computer. A linked device keeps the name it was linked with.
pub fn default_device_name(android: bool, host: Option<&str>) -> String {
    if android {
        return tr!(DefaultPhoneName).to_string();
    }
    match host.map(str::trim).filter(|h| !h.is_empty()) {
        Some(h) => h.to_string(),
        None => tr!(DefaultPcName).to_string(),
    }
}

/// Links the device with a string from the server (`wfsync1:`) or a QR from another device (`wfsync1p:`).
/// `recovery` — the recovery key, if the device joins an existing vault with a string from the server.
/// Returns `true` if fully linked, `false` if the recovery key is still needed.
pub async fn connect<D: Db>(
    db: &D,
    text: &str,
    name: &str,
    recovery: Option<&str>,
    now: i64,
) -> AppResult<bool> {
    let name = name.trim();
    let default_name = if cfg!(target_os = "android") {
        default_device_name(true, None)
    } else {
        tr!(DefaultDeviceName).to_string()
    };
    let name = if name.is_empty() {
        default_name.as_str()
    } else {
        name
    };
    if db.with(|c, _, _| source(c))?.as_deref() == Some(SOURCE_HUB) {
        return Err(AppError::Conflict(tr!(HubActiveDisableFirst)));
    }
    let (server, joined, key, kind) = if text.trim_start().starts_with(PAIR_PREFIX) {
        let p = link::parse_pair(text)?;
        let n = Net::new(&p.server, None)?;
        let j = n.pair_claim(&p.v, &p.s, name).await?;
        let k: [u8; KEY_LEN] = link::decode_b64(&p.k)?
            .try_into()
            .map_err(|_| AppError::Invalid(tr!(QrDamaged)))?;
        let kind = p.t.filter(|t| t == link::SOURCE_PC);
        (p.server, j, Some(Zeroizing::new(k)), kind)
    } else {
        let mut i = link::parse_invite(text)?;
        if let Some(fp) = i.fingerprint() {
            let der = super::net::fetch_root(&i.server, &fp).await?;
            i = i.with_root(&der)?;
        }
        let n = Net::new(&i.server, None)?;
        let j = n.claim(&i.c, name).await?;
        let key = if j.fresh {
            Some(random_key())
        } else if let Some(r) = recovery.filter(|r| !r.trim().is_empty()) {
            let k = Zeroizing::new(seal::parse_recovery(r)?);
            verify_key(&n.with_token(&j.token), &j.vault, &k).await?;
            Some(k)
        } else {
            // Returning to the same vault (the server reissued its certificate) — the key is already here.
            db.with(|c, _, _| {
                Ok(if get(c, "vault")?.as_deref() == Some(&j.vault) {
                    get(c, "vkey")?.and_then(|k| link::decode_b64(&k).ok())
                } else {
                    None
                })
            })?
            .and_then(|k| <[u8; KEY_LEN]>::try_from(k).ok())
            .map(Zeroizing::new)
        };
        (i.server, j, key, None)
    };
    attach(
        db,
        &server,
        &joined,
        key.as_ref(),
        name,
        kind.as_deref(),
        now,
    )?;
    Ok(key.is_some())
}

/// The profile's sync source (`sync_meta.source`): [`SOURCE_HUB`] if this PC serves itself; [`link::SOURCE_PC`] if
/// linked to another PC; absent for a server (also for profiles linked before 0.44).
pub fn source(c: &Connection) -> AppResult<Option<String>> {
    get(c, "source")
}

/// This PC serves sync and is itself a client of its own node.
pub const SOURCE_HUB: &str = "hub";

/// Writes the link into the profile: source addresses and root, token and device, vault key. For a different vault,
/// what was known about the old one is forgotten (the cursor starts from zero) and everything local is queued; merging
/// by `uid`/HLC reconciles records already present in the new vault.
pub fn attach<D: Db>(
    db: &D,
    server: &Server,
    joined: &super::net::Joined,
    key: Option<&Zeroizing<[u8; KEY_LEN]>>,
    name: &str,
    kind: Option<&str>,
    now: i64,
) -> AppResult<()> {
    db.with(|c, _, _| {
        let tx = c.unchecked_transaction()?;
        if get(&tx, "vault")?.as_deref() != Some(&joined.vault) {
            // A different vault: what's known about the old one doesn't apply to the new one.
            tx.execute("DELETE FROM sync_rows", [])?;
            tx.execute("DELETE FROM sync_files", [])?;
            outbox::set_meta(&tx, "cursor", "0")?;
        }
        outbox::set_meta(&tx, "server", &serde_json::to_string(server)?)?;
        outbox::set_meta(&tx, "token", &joined.token)?;
        outbox::set_meta(&tx, "vault", &joined.vault)?;
        outbox::set_meta(&tx, "sdev", &joined.device)?;
        outbox::set_meta(&tx, "name", name)?;
        // A profile copy was linked again — the unlink warning is no longer needed.
        tx.execute(
            "DELETE FROM sync_meta WHERE k = ?1",
            [super::install::COPIED],
        )?;
        match kind {
            Some(k) => outbox::set_meta(&tx, "source", k)?,
            None => {
                tx.execute("DELETE FROM sync_meta WHERE k = 'source'", [])?;
            }
        }
        match key {
            Some(k) => outbox::set_meta(&tx, "vkey", &link::encode_b64(&k[..]))?,
            None => {
                tx.execute("DELETE FROM sync_meta WHERE k = 'vkey'", [])?;
            }
        }
        tx.commit()?;
        outbox::enable(c, now)?;
        Ok(())
    })
}

/// New source location: the addresses changed (the node port or PC IP), or also the name with the root (the node
/// reissued its certificate). The link (vault, token, key) stays. Returns `true` if something changed.
pub fn set_server<D: Db>(db: &D, conf: &Conf, server: &Server) -> AppResult<bool> {
    if conf.server == *server {
        return Ok(false);
    }
    db.with(|c, _, _| {
        same(c, conf)?;
        outbox::set_meta(c, "server", &serde_json::to_string(server)?)
    })?;
    Ok(true)
}

/// Vault and key the profile remembers (also after "Disable" without wiping).
pub fn vault_key(c: &Connection) -> AppResult<Option<(String, Zeroizing<[u8; KEY_LEN]>)>> {
    let (Some(v), Some(k)) = (get(c, "vault")?, get(c, "vkey")?) else {
        return Ok(None);
    };
    Ok(<[u8; KEY_LEN]>::try_from(link::decode_b64(&k)?)
        .ok()
        .map(|k| (v, Zeroizing::new(k))))
}

/// A device linked to another PC: fetch a fresh address list from it, so a change of the PC's IP on the network
/// doesn't break the link. Only `IP:port` addresses (each may have its own port), at most 16. `true` — changed.
pub async fn refresh_addresses<D: Db>(db: &D, conf: &Conf) -> AppResult<bool> {
    if db.with(|c, _, _| source(c))?.as_deref() != Some(link::SOURCE_PC) {
        return Ok(false);
    }
    let Some(list) = net(conf)?.hub_addrs().await? else {
        return Ok(false);
    };
    let mut fresh: Vec<String> = Vec::new();
    for a in list {
        if let Ok(sa) = a.parse::<std::net::SocketAddr>()
            && sa.port() != 0
            && !fresh.contains(&sa.to_string())
            && fresh.len() < 16
        {
            fresh.push(sa.to_string());
        }
    }
    if fresh.is_empty() {
        return Ok(false);
    }
    set_server(
        db,
        conf,
        &Server {
            a: fresh,
            ..conf.server.clone()
        },
    )
}

/// What rescanning a QR on an already linked device did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Rescan {
    /// The same PC (same root and name): only new addresses and port, the device stays the same, the QR code isn't
    /// consumed.
    Addresses,
    /// The PC reissued its certificate: the device was relinked to the same vault (no data lost).
    Reconnected,
}

/// Scans the QR again when the PC is unreachable: if the PC's IP or port changed, the QR gives new addresses without a
/// new device; a reissued certificate means a full relink to the same vault. On a linked device a QR for another vault
/// isn't accepted, because that is a different link: "Disable" comes first.
pub async fn rescan<D: Db>(db: &D, text: &str, name: &str, now: i64) -> AppResult<Rescan> {
    let conf = db
        .with(|c, _, _| load(c))?
        .ok_or_else(|| AppError::Invalid(tr!(SyncNotConnected)))?;
    if !text.trim_start().starts_with(PAIR_PREFIX) {
        return Err(AppError::Invalid(tr!(NotDeviceQr)));
    }
    let p = link::parse_pair(text)?;
    if p.v != conf.vault {
        return Err(AppError::Conflict(tr!(OtherVaultQr)));
    }
    if p.server.h == conf.server.h && p.server.ca == conf.server.ca {
        set_server(db, &conf, &p.server)?;
        return Ok(Rescan::Addresses);
    }
    connect(db, text, name, None, now).await?;
    Ok(Rescan::Reconnected)
}

/// A source address and what's wrong with it.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Checked {
    pub addr: String,
    pub result: Probe,
}

/// "Why is the PC unreachable": probe each address from the link separately and say what's wrong.
pub async fn diagnose<D: Db>(db: &D, timeout: std::time::Duration) -> AppResult<Vec<Checked>> {
    let conf = db
        .with(|c, _, _| load(c))?
        .ok_or_else(|| AppError::Invalid(tr!(SyncNotConnected)))?;
    let checks = conf.server.a.iter().map(|a| {
        let (server, token) = (&conf.server, &conf.token);
        async move {
            Checked {
                addr: a.clone(),
                result: super::net::probe(server, token, a, timeout).await,
            }
        }
    });
    Ok(futures_util::future::join_all(checks).await)
}

/// Recovery key for a device that joined an existing vault with a string from the server.
pub async fn set_recovery<D: Db>(db: &D, recovery: &str) -> AppResult<()> {
    let conf = db
        .with(|c, _, _| load(c))?
        .ok_or_else(|| AppError::Invalid(tr!(SyncNotConnected)))?;
    let k = Zeroizing::new(seal::parse_recovery(recovery)?);
    verify_key(&net(&conf)?, &conf.vault, &k).await?;
    db.with(|c, _, _| {
        same(c, &conf)?;
        outbox::set_meta(c, "vkey", &link::encode_b64(&k[..]))
    })
}

/// The link string and its QR, for the page.
#[derive(serde::Serialize)]
pub struct PairView {
    pub text: String,
    pub svg: String,
}

/// String and QR for a new device: server address and root, a one-time code (5 min) and the vault key.
pub async fn pair<D: Db>(db: &D) -> AppResult<(String, String)> {
    let conf = db
        .with(|c, _, _| load(c))?
        .ok_or_else(|| AppError::Invalid(tr!(SyncNotConnected)))?;
    let key = key_of(&conf)?;
    // A device linked to another PC passes this on: the new device will also update the PC's addresses.
    let kind = db
        .with(|c, _, _| source(c))?
        .filter(|t| t == link::SOURCE_PC);
    let secret = net(&conf)?.pair().await?;
    let text = link::pair_string(&Pair {
        server: conf.server.clone(),
        v: conf.vault.clone(),
        s: secret,
        k: link::encode_b64(key),
        t: kind,
    });
    let svg = link::qr_svg(&text)?;
    Ok((text, svg))
}

pub async fn devices<D: Db>(db: &D) -> AppResult<(String, Vec<Device>)> {
    let conf = db
        .with(|c, _, _| load(c))?
        .ok_or_else(|| AppError::Invalid(tr!(SyncNotConnected)))?;
    Ok(net(&conf)?.devices().await?)
}

pub async fn revoke<D: Db>(db: &D, id: &str) -> AppResult<()> {
    let conf = db
        .with(|c, _, _| load(c))?
        .ok_or_else(|| AppError::Invalid(tr!(SyncNotConnected)))?;
    net(&conf)?.revoke(id).await?;
    if id == conf.me {
        forget(db, false)?;
    }
    Ok(())
}

/// Recovery key for showing to the user.
pub fn recovery<D: Db>(db: &D) -> AppResult<String> {
    let conf = db
        .with(|c, _, _| load(c))?
        .ok_or_else(|| AppError::Invalid(tr!(SyncNotConnected)))?;
    Ok(seal::recovery_string(key_of(&conf)?))
}

/// Disables sync on this device. `wipe` — also wipe the vault on the server (for all devices).
/// Without `wipe` the device revokes itself: data on other devices and on the server stays.
pub async fn disconnect<D: Db>(db: &D, wipe: bool) -> AppResult<()> {
    if let Some(conf) = db.with(|c, _, _| load(c))? {
        let n = net(&conf)?;
        let r = if wipe {
            n.wipe().await
        } else {
            n.revoke(&conf.me).await
        };
        match r {
            Ok(()) | Err(NetError::Denied) => {}
            Err(e) if wipe => return Err(e.into()),
            Err(_) => {} // server unreachable — the device can be revoked later from another one
        }
    }
    forget(db, wipe)
}

/// Forgets the link (and the source). `wiped` — the vault is gone: both the key and what's known about it.
pub fn forget<D: Db>(db: &D, wiped: bool) -> AppResult<()> {
    db.with(|c, _, _| outbox::forget_conn(c, wiped))
}

/// What one round produced.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Round {
    pub pushed: usize,
    pub applied: usize,
    pub conflicts: usize,
    /// Tables changed by remote changes — to refresh screens.
    pub tables: BTreeSet<String>,
    pub head: i64,
    pub files_left: usize,
}

/// Queue the whole list of revoked keys once a day and after an update of the app. A device that still ran a version
/// before 0.65 skipped the entries for good, and a snapshot made by one dropped them from the server.
pub(crate) fn resend_revocations(c: &Connection, now: i64) -> AppResult<()> {
    let stamp = format!("{}/{}", env!("CARGO_PKG_VERSION"), now / 86_400_000);
    if get(c, "revocations_sent")?.as_deref() == Some(&stamp) {
        return Ok(());
    }
    for e in crate::revocations::all(c)? {
        outbox::touch(c, crate::revocations::TABLE, &e.id)?;
    }
    outbox::set_meta(c, "revocations_sent", &stamp)
}

/// One sync round. `pull` — whether to ask the server for new data (otherwise only send ours).
pub async fn round<D: Db>(db: &D, conf: &Conf, pull: bool, prefetch: bool) -> AppResult<Round> {
    let key = key_of(conf)?;
    let n = net(conf)?;
    let mut r = Round::default();

    db.with(|c, _, _| {
        same(c, conf)?;
        resend_revocations(c, crate::store::now_ms())
    })?;

    // 1. Our changes.
    loop {
        let batch = db.with(|c, _, _| {
            same(c, conf)?;
            outbox::collect(c, PUSH_LIMIT)
        })?;
        if batch.is_empty() {
            break;
        }
        if !batch.changes.is_empty() {
            n.push(seal::seal_changes(
                key,
                &conf.vault,
                "batch",
                &batch.changes,
            )?)
            .await?;
        }
        db.with(|c, _, _| {
            same(c, conf)?;
            outbox::ack(c, &batch)
        })?;
        r.pushed += batch.changes.len();
        // Deleted attachments — remove from the server too (if that fails, they stay until the vault is next wiped).
        for ch in batch
            .changes
            .iter()
            .filter(|c| c.t == "attachments" && c.d.is_none())
        {
            let _ = n.delete_file(&ch.u).await;
        }
    }

    // 2. Remote changes.
    let mut cursor = conf.cursor;
    let mut log_bytes = 0;
    if pull || r.pushed > 0 {
        let mut rewound = false;
        loop {
            let p = n.pull(cursor).await?;
            // The server log was rolled back (restored from backup): a new epoch, or the head is behind the cursor.
            // Numbers after the cursor may now belong to other changes, and our already acknowledged ones may be gone.
            // Re-read everything from the start (applying repeats changes nothing) and queue all local records, so the
            // server gets them again.
            let known_epoch = db.with(|c, _, _| get(c, "epoch"))?;
            let new_epoch = matches!((&known_epoch, &p.epoch), (Some(k), Some(e)) if k != e);
            if !rewound && cursor > 0 && (new_epoch || p.head < cursor) {
                log::warn!(
                    "sync: the server log was rolled back — re-reading and resending our changes"
                );
                db.with(|c, _, _| {
                    same(c, conf)?;
                    outbox::set_meta(c, "cursor", "0")?;
                    outbox::enable(c, crate::store::now_ms()).map(|_| ())
                })?;
                rewound = true;
                cursor = 0;
                if let Some(e) = &p.epoch {
                    db.with(|c, _, _| outbox::set_meta(c, "epoch", e))?;
                }
                continue;
            }
            if let Some(e) = &p.epoch
                && known_epoch.as_deref() != Some(e.as_str())
            {
                db.with(|c, _, _| outbox::set_meta(c, "epoch", e))?;
            }
            r.head = p.head;
            log_bytes = p.log_bytes;
            let mut last = cursor;
            if let Some((seq, data)) = &p.snapshot {
                let mut snap = seal::open_changes(key, &conf.vault, "snapshot", data)?;
                apply_all(db, conf, &mut snap, true, &mut r)?;
                last = *seq;
            }
            let mut changes: Vec<Change> = Vec::new();
            for (seq, data) in &p.blobs {
                changes.extend(seal::open_changes(key, &conf.vault, "batch", data)?);
                last = *seq;
            }
            if last <= cursor {
                break;
            }
            apply_all(db, conf, &mut changes, false, &mut r)?;
            db.with(|c, _, _| {
                same(c, conf)?;
                outbox::set_meta(c, "cursor", &last.to_string())
            })?;
            cursor = last;
            if cursor >= p.head {
                break;
            }
        }
    }
    // Server clock, used for change stamps.
    let off = n.offset.load(std::sync::atomic::Ordering::Relaxed);
    db.with(|c, _, _| {
        outbox::set_meta(
            c,
            "skew",
            &(if off.abs() > SKEW_NOISE_MS { off } else { 0 }).to_string(),
        )
    })?;

    // 3. Attachments.
    r.files_left = files(db, conf, &n, prefetch).await?;

    // 4. Snapshot: the log has grown, and this device has everything and nothing waiting to send.
    if log_bytes > SNAPSHOT_AFTER && cursor >= r.head && r.head > 0 {
        let snap = db.with(|c, _, _| {
            same(c, conf)?;
            if outbox::pending_count(c)? > 0
                || c.query_row("SELECT count(*) FROM sync_pending", [], |r| {
                    r.get::<_, i64>(0)
                })? > 0
            {
                return Ok(None);
            }
            Ok(Some(outbox::snapshot(c)?))
        })?;
        if let Some(s) = snap {
            n.snapshot(
                cursor,
                seal::seal_changes(key, &conf.vault, "snapshot", &s)?,
            )
            .await?;
        }
    }
    Ok(r)
}

/// Applies remote changes in parts. `snapshot` marks changes from a snapshot: their author had everything this device
/// got from the log, so they go "on top of" the version known here, not concurrently with it. Only local edits that are
/// not sent yet remain concurrent (the core sees them in the queue).
fn apply_all<D: Db>(
    db: &D,
    conf: &Conf,
    changes: &mut [Change],
    snapshot: bool,
    r: &mut Round,
) -> AppResult<()> {
    changes.sort_by_key(|c| {
        (
            schema::spec(&c.t)
                .map(schema::Spec::order)
                .unwrap_or(usize::MAX),
            c.h.clone(),
        )
    });
    for part in changes.chunks_mut(APPLY_CHUNK) {
        db.with(|c, files, _| {
            same(c, conf)?;
            if snapshot {
                for ch in part.iter_mut() {
                    ch.b = outbox::known(c, &ch.t, &ch.u)?.map(|(h, _)| h);
                }
            }
            let part = &*part;
            let now = crate::store::now_ms() + outbox::skew(c)?;
            let o = super::apply(c, part, now)?;
            r.applied += o.applied;
            r.conflicts += o.conflicts;
            r.tables.extend(o.tables);
            // Attachments deleted on another device — remove the file too.
            for ch in part
                .iter()
                .filter(|ch| ch.t == "attachments" && ch.d.is_none())
            {
                let alive: bool = c.query_row(
                    "SELECT count(*) FROM attachments WHERE id = ?1",
                    [&ch.u],
                    |r| r.get::<_, i64>(0),
                )? > 0;
                if !alive {
                    files.remove(&ch.u)?;
                    c.execute("DELETE FROM sync_files WHERE id = ?1", [&ch.u])?;
                }
            }
            Ok(())
        })?;
    }
    Ok(())
}

fn chunks_of(size: i64) -> u32 {
    ((size.max(0) as usize).div_ceil(CHUNK)).max(1) as u32
}

/// Uploads local attachments to the server and (if `prefetch`) fetches remote ones. Returns how many aren't ready yet.
async fn files<D: Db>(db: &D, conf: &Conf, n: &Net, prefetch: bool) -> AppResult<usize> {
    let key = key_of(conf)?;
    // Local: the row is already on the server (in sync_rows) and the file is here, but not yet uploaded.
    let up: Vec<(String, i64)> = db.with(|c, files, _| {
        let all: Vec<(String, i64)> = c
            .prepare(
                "SELECT a.id, a.size FROM attachments a
                 JOIN sync_rows r ON r.tbl = 'attachments' AND r.uid = a.id AND r.deleted = 0
                 WHERE a.kind <> 'link' AND a.id NOT IN (SELECT id FROM sync_files)",
            )?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        Ok(all.into_iter().filter(|(id, _)| files.exists(id)).collect())
    })?;
    for (id, _) in up {
        // Streaming: one chunk in memory, not the whole attachment; the profile lock only for opening.
        let mut file = db.with(|_, files, k| files.reader(k, &id))?;
        let have: BTreeSet<u32> = n.parts(&id).await?.into_iter().collect();
        let total = chunks_of(file.len() as i64);
        for idx in 0..total {
            let part = file.read_part(CHUNK)?;
            if have.contains(&idx) {
                continue; // uploaded last time — resume from where it broke off
            }
            n.put_chunk(
                &id,
                idx,
                seal::seal_chunk(key, &conf.vault, &id, idx, &part)?,
            )
            .await?;
        }
        db.with(|c, _, _| {
            same(c, conf)?;
            c.execute("INSERT OR IGNORE INTO sync_files(id) VALUES (?1)", [&id])?;
            Ok(())
        })?;
    }
    if !prefetch {
        return Ok(0);
    }
    // Remote: the row exists, the file doesn't.
    let down: Vec<(String, i64)> = db.with(|c, files, _| {
        let all: Vec<(String, i64)> = c
            .prepare("SELECT id, size FROM attachments WHERE kind <> 'link'")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        Ok(all
            .into_iter()
            .filter(|(id, _)| !files.exists(id))
            .collect())
    })?;
    let mut left = 0;
    for (id, size) in down {
        if !fetch_file(db, conf, n, &id, size).await? {
            left += 1;
        }
    }
    Ok(left)
}

/// Android build number from the version (as in `build.gradle.kts`): 0.43.0 → 43000.
pub fn version_code(v: &str) -> u64 {
    let mut p = v.split('.').map(|x| x.parse::<u64>().unwrap_or(0));
    let (a, b, c) = (
        p.next().unwrap_or(0),
        p.next().unwrap_or(0),
        p.next().unwrap_or(0),
    );
    a * 1_000_000 + b * 1_000 + c
}

/// What the page offers the user (without SHA-256, which the core verifies).
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppReleaseView {
    pub version: String,
    pub size: u64,
}

impl From<AppRelease> for AppReleaseView {
    fn from(r: AppRelease) -> Self {
        Self {
            version: r.version,
            size: r.size,
        }
    }
}

/// Whether the sync server has a newer phone app. `None` without sync.
pub async fn android_update<D: Db>(db: &D, current: &str) -> AppResult<Option<AppRelease>> {
    let Some(conf) = db.with(|c, _, _| load(c))? else {
        return Ok(None);
    };
    let rel = net(&conf)?.android_release().await?;
    Ok(rel.filter(|r| r.code > version_code(current)))
}

/// PC: whether the server (or the PC serving sync) has a newer app of this package kind. `None` without sync. Versions
/// are compared by the same build number as on the phone.
pub async fn desktop_update<D: Db>(
    db: &D,
    kind: &str,
    current: &str,
) -> AppResult<Option<(super::net::DesktopRelease, Conf)>> {
    let Some(conf) = db.with(|c, _, _| load(c))? else {
        return Ok(None);
    };
    let rel = net(&conf)?.desktop_release(kind).await?;
    Ok(rel
        .filter(|r| version_code(&r.version) > version_code(current))
        .map(|r| (r, conf)))
}

/// Sync client with the token — for the app updater.
pub fn net_of(conf: &Conf) -> AppResult<Net> {
    net(conf)
}

/// Download the update APK into `dir` and check size and SHA-256 against the descriptor. Returns the file path.
pub async fn download_android<D: Db>(
    db: &D,
    rel: &AppRelease,
    dir: &std::path::Path,
    progress: impl FnMut(u64, Option<u64>),
) -> AppResult<std::path::PathBuf> {
    let conf = db
        .with(|c, _, _| load(c))?
        .ok_or_else(|| AppError::Invalid(tr!(SyncNotConnected)))?;
    save_apk(&net(&conf)?.android_apk(progress).await?, rel, dir)
}

/// Write the downloaded APK into `dir` if its size and SHA-256 match the descriptor.
pub fn save_apk(
    bytes: &[u8],
    rel: &AppRelease,
    dir: &std::path::Path,
) -> AppResult<std::path::PathBuf> {
    use sha2::Digest;
    let sum = data_encoding::HEXLOWER.encode(&sha2::Sha256::digest(bytes));
    if bytes.len() as u64 != rel.size || !sum.eq_ignore_ascii_case(rel.sha256.trim()) {
        // Most often a new version is being uploaded to the server right now; the next check will see it complete.
        return Err(AppError::Conflict(tr!(UpdateMismatchServer)));
    }
    let path = dir.join(format!(
        "Workflowice_{}_arm64.apk",
        rel.version.replace(['/', '\\'], "_")
    ));
    crate::fsutil::write_atomic(&path, bytes)?;
    Ok(path)
}

/// The user needs the attachment now (opened it, showed a photo): if it's not on this device yet, fetch it from
/// the server. On the phone remote files aren't downloaded in the background, so this is their only path.
/// `false` — no such attachment, or another device hasn't uploaded it fully yet.
pub async fn ensure_file<D: Db>(db: &D, id: &str) -> AppResult<bool> {
    let (have, size, conf) = db.with(|c, files, _| {
        let size: Option<i64> = c
            .query_row(
                "SELECT size FROM attachments WHERE id = ?1 AND kind <> 'link'",
                [id],
                |r| r.get(0),
            )
            .optional()?;
        Ok((files.exists(id), size, load(c)?))
    })?;
    if have {
        return Ok(true);
    }
    let (Some(size), Some(conf)) = (size, conf) else {
        return Ok(false);
    };
    fetch_file(db, &conf, &net(&conf)?, id, size).await
}

/// Fetches one attachment. `false` — another device hasn't uploaded it fully yet.
pub async fn fetch_file<D: Db>(
    db: &D,
    conf: &Conf,
    n: &Net,
    id: &str,
    size: i64,
) -> AppResult<bool> {
    let key = key_of(conf)?;
    let total = chunks_of(size);
    let have: BTreeSet<u32> = n.parts(id).await?.into_iter().collect();
    if (0..total).any(|i| !have.contains(&i)) {
        return Ok(false);
    }
    // Streaming: chunk by chunk into a temporary file; the attachment becomes visible only when whole. A break
    // midway (network, error, size limit) drops `file` — the temporary file is removed.
    let mut file = db.with(|_, files, k| files.writer(k, id))?;
    for idx in 0..total {
        let Some(c) = n.get_chunk(id, idx).await? else {
            return Ok(false);
        };
        file.write_all(&seal::open_chunk(key, &conf.vault, id, idx, &c)?)
            .map_err(crate::files::unwrap_io)?;
    }
    db.with(|c, _, _| {
        same(c, conf)?;
        let alive: Option<i64> = c
            .query_row("SELECT 1 FROM attachments WHERE id = ?1", [id], |r| {
                r.get(0)
            })
            .optional()?;
        if alive.is_some() {
            file.finish()?;
            c.execute(
                "INSERT OR IGNORE INTO sync_files(id) VALUES (?1)",
                params![id],
            )?;
        }
        Ok(())
    })?;
    Ok(true)
}

#[cfg(test)]
#[path = "engine_tests.rs"]
mod tests;
