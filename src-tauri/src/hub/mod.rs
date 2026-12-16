//! Built-in sync node: the PC app itself serves sync to devices on the local network and through a tunnel, without a
//! separate server. It is the same server code (`workflowice_sync`) in node mode: the database is
//! `profiles/<id>/hub/hub.db` under SQLCipher, the certificate root comes from the QR, and only private networks are
//! accepted.
//!
//! The PC is a regular client of its own node via `127.0.0.1:<port>` with the same pinned root, so the sync engine
//! (`sync::engine`) knows nothing about the node. The node runs only while the profile is open: locking or quitting
//! stops it (see [`Hub::tick`]).
//!
//! This module knows nothing about Tauri: it works with any [`Db`] and profile folder, so it is tested against a real
//! node.

pub mod addrs;
pub mod apk;
mod db;
pub mod firewall;
#[cfg(test)]
mod live;
mod node;
#[cfg(test)]
mod tests;
pub mod tls;

use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use rusqlite::Connection;
use serde::Serialize;
use workflowice_sync::Store;
use workflowice_sync::store::Auth;
use zeroize::Zeroizing;

use self::node::{BindError, Node};
use self::tls::Identity;
use crate::crypto::random_key;
use crate::error::{AppError, AppResult};
use crate::sync::engine::{self, Db, SOURCE_HUB};
use crate::sync::link::{self, Pair, SOURCE_PC, Server};
use crate::sync::outbox;

/// How long a new-device QR stays valid.
const PAIR_TTL_MS: i64 = 5 * 60_000;
/// How often to re-read interface addresses (PC IP change, tunnel connected).
const ADDRS_EVERY: Duration = Duration::from_secs(30);
/// Failed to start (a user-specified port is busy) — next attempt no sooner than this.
const RETRY_AFTER: Duration = Duration::from_secs(15);

/// Profile sync source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    /// Sync is not connected.
    #[default]
    Off,
    /// Connected to a standalone server (also all profiles connected before 0.44, which have no source recorded).
    Server,
    /// Connected to another PC that serves sync.
    Pc,
    /// This PC serves sync itself.
    Hub,
}

pub fn mode(c: &Connection) -> AppResult<Mode> {
    let src = engine::source(c)?;
    if src.as_deref() == Some(SOURCE_HUB) {
        return Ok(Mode::Hub);
    }
    Ok(match engine::load(c)? {
        None => Mode::Off,
        Some(_) if src.as_deref() == Some(SOURCE_PC) => Mode::Pc,
        Some(_) => Mode::Server,
    })
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
pub struct PortChange {
    pub from: u16,
    pub to: u16,
}

/// Serving state for the "Settings → Sync" page.
#[derive(Debug, Clone, Serialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct HubStatus {
    pub mode: Mode,
    /// Serving is enabled (`mode == hub`).
    pub enabled: bool,
    /// The node is listening on a port right now.
    pub running: bool,
    /// Node name in the certificate (`pc-xxxxxxxx.wf-direct`).
    pub name: Option<String>,
    pub port: Option<u16>,
    /// The port was set manually: if it is busy, the node does not jump to another one.
    pub port_manual: bool,
    /// Addresses that go into the QR (`IP:port`): manual ones first, then discovered.
    pub addresses: Vec<String>,
    /// Manually entered: IP, or `IP:port` if the external port differs.
    pub manual_addresses: Vec<String>,
    /// Root fingerprint — to compare on the phone.
    pub fingerprint: Option<String>,
    /// The port changed by itself (the old one was busy) — devices must be reconnected by scanning the QR.
    pub port_changed: Option<PortChange>,
    /// Why the node is not running (e.g. the specified port is busy).
    pub error: Option<String>,
    /// The phone app served by the node; `None` — nothing published.
    pub app: Option<HubApp>,
}

/// A published APK: what the phone shows in "About".
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HubApp {
    pub version: String,
    pub version_code: u64,
    pub size: u64,
}

impl From<workflowice_sync::AndroidRelease> for HubApp {
    fn from(r: workflowice_sync::AndroidRelease) -> Self {
        Self {
            version: r.version,
            version_code: r.code,
            size: r.size,
        }
    }
}

struct Running {
    dir: PathBuf,
    node: Node,
    name: String,
    root: Vec<u8>,
}

type AutoAddrs = Box<dyn Fn() -> Vec<Ipv4Addr> + Send + Sync>;

/// The node of a single (open) profile.
pub struct Hub {
    run: tokio::sync::Mutex<Option<Running>>,
    error: std::sync::Mutex<Option<String>>,
    last_fail: std::sync::Mutex<Option<Instant>>,
    last_addrs: std::sync::Mutex<Option<Instant>>,
    auto: AutoAddrs,
}

impl Default for Hub {
    fn default() -> Self {
        Self::with_auto(Box::new(addrs::local))
    }
}

fn server_connected() -> AppError {
    AppError::Conflict(crate::tr!(HubServerConnected))
}

fn not_enabled() -> AppError {
    AppError::Invalid(crate::tr!(HubNotEnabled))
}

fn not_running() -> AppError {
    AppError::Invalid(crate::tr!(HubNotRunning))
}

fn hub_path(dir: &Path) -> PathBuf {
    db::dir_of(dir).join(db::FILE)
}

/// Folder of the phone app: `profiles/<id>/hub/app/` (the APK is a file, not in `hub.db`: tens of MB in an encrypted
/// database protect nothing — the APK is public anyway — and serving a file is simpler; same format as on the server).
pub fn app_dir(dir: &Path) -> PathBuf {
    db::dir_of(dir).join("app")
}

fn conn<D: Db>(d: &D, dir: &Path) -> AppResult<Connection> {
    let key = d.with(|_, _, k| Ok(db::key_from(k)))?;
    db::open(&hub_path(dir), &key)
}

fn load_identity(c: &Connection) -> AppResult<Option<Identity>> {
    let (Some(name), Some(root), Some(cert), Some(key)) = (
        db::get(c, "name")?,
        db::get_bytes(c, "root")?,
        db::get_bytes(c, "cert")?,
        db::get_bytes(c, "key")?,
    ) else {
        return Ok(None);
    };
    Ok(Some(Identity {
        name,
        root_der: root,
        cert_der: cert,
        key_der: Zeroizing::new(key),
    }))
}

fn save_identity(c: &Connection, id: &Identity) -> AppResult<()> {
    let tx = c.unchecked_transaction()?;
    db::set(&tx, "name", id.name.as_bytes())?;
    db::set(&tx, "root", &id.root_der)?;
    db::set(&tx, "cert", &id.cert_der)?;
    db::set(&tx, "key", &id.key_der)?;
    tx.commit()?;
    Ok(())
}

fn stored_port(c: &Connection) -> AppResult<(u16, bool)> {
    Ok((
        db::get(c, "port")?
            .and_then(|p| p.parse().ok())
            .unwrap_or(0),
        db::get(c, "port_manual")?.as_deref() == Some("1"),
    ))
}

fn manual_ips(c: &Connection) -> AppResult<Vec<addrs::Manual>> {
    Ok(db::get(c, "manual")?
        .and_then(|j| serde_json::from_str::<Vec<String>>(&j).ok())
        .unwrap_or_default()
        .iter()
        .filter_map(|s| addrs::Manual::from_stored(s))
        .collect())
}

fn port_changed(c: &Connection) -> AppResult<Option<PortChange>> {
    Ok(db::get(c, "port_changed")?.and_then(|v| {
        let (a, b) = v.split_once(':')?;
        Some(PortChange {
            from: a.parse().ok()?,
            to: b.parse().ok()?,
        })
    }))
}

fn device_name<D: Db>(d: &D) -> String {
    d.with(|c, _, _| outbox::meta(c, "name"))
        .ok()
        .flatten()
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| crate::tr!(DefaultPcName).to_string())
}

impl Hub {
    /// `auto` — where to get interface addresses from (stubs in tests).
    pub fn with_auto(auto: AutoAddrs) -> Self {
        Self {
            run: Default::default(),
            error: Default::default(),
            last_fail: Default::default(),
            last_addrs: Default::default(),
            auto,
        }
    }

    fn set_error(&self, e: Option<String>) -> bool {
        let mut g = self.error.lock().unwrap_or_else(|p| p.into_inner());
        let changed = *g != e;
        *g = e;
        changed
    }

    /// Enable serving from this PC. `port` is manual (otherwise a free one chosen by the OS, then kept);
    /// `name` is how this PC will be called among devices.
    pub async fn enable<D: Db>(
        &self,
        d: &D,
        dir: &Path,
        port: Option<u16>,
        name: Option<&str>,
    ) -> AppResult<()> {
        let m = d.with(|c, _, _| mode(c))?;
        if matches!(m, Mode::Server | Mode::Pc) {
            return Err(server_connected());
        }
        let mut run = self.run.lock().await;
        if let Some(n) = name.map(str::trim).filter(|n| !n.is_empty()) {
            d.with(|c, _, _| outbox::set_meta(c, "name", n))?;
        }
        {
            let c = conn(d, dir)?;
            db::del(&c, "port_changed")?;
            if let Some(p) = port {
                if run.as_ref().is_none_or(|r| r.node.port != p) {
                    // Checked before stopping the current node: if the port is busy, nothing changes.
                    match node::bind(p) {
                        Ok(l) => drop(l),
                        Err(BindError::Busy) => return Err(busy(p)),
                        Err(BindError::Other(e)) => return Err(e),
                    }
                }
                db::set(&c, "port", p.to_string().as_bytes())?;
                db::set(&c, "port_manual", b"1")?;
            }
        }
        if let Some(r) = run.take() {
            if port.is_none_or(|p| p == r.node.port) && r.dir == dir {
                *run = Some(r);
            } else {
                r.node.stop().await;
            }
        }
        let res = self.ensure(&mut run, d, dir).await;
        self.set_error(res.as_ref().err().map(|e| e.to_string()));
        res
    }

    /// Disable serving. Without `wipe` the node database stays: re-enabling continues the same store with the
    /// same devices and QR. `wipe` erases the node database and forgets the store (data on the PC itself stays).
    pub async fn disable<D: Db>(&self, d: &D, dir: &Path, wipe: bool) -> AppResult<()> {
        let mut run = self.run.lock().await;
        if let Some(r) = run.take() {
            r.node.stop().await;
        }
        self.set_error(None);
        if d.with(|c, _, _| mode(c))? == Mode::Hub {
            engine::forget(d, wipe)?;
        }
        if wipe {
            match std::fs::remove_dir_all(db::dir_of(dir)) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e.into()),
            }
        }
        Ok(())
    }

    /// New root and new node name: old QR codes and strings stop working, all other devices are revoked —
    /// they must be reconnected with a new QR. The PC itself stays connected.
    pub async fn reissue<D: Db>(&self, d: &D, dir: &Path) -> AppResult<()> {
        if d.with(|c, _, _| mode(c))? != Mode::Hub {
            return Err(not_running());
        }
        let mut run = self.run.lock().await;
        {
            let c = conn(d, dir)?;
            save_identity(&c, &tls::issue(&tls::random_name())?)?;
            db::del(&c, "port_changed")?;
        }
        if let Some(r) = run.take() {
            r.node.stop().await;
        }
        self.ensure(&mut run, d, dir).await?;
        let r = run.as_ref().ok_or_else(not_running)?;
        let conf = d.with(|c, _, _| engine::load(c))?.ok_or_else(not_running)?;
        let s = r.node.app.store.lock().map_err(|_| not_running())?;
        for dev in s.all_devices(&conf.vault).map_err(store_err)? {
            if dev.id != conf.me && !dev.revoked {
                s.admin_revoke(&dev.id).map_err(store_err)?;
            }
        }
        Ok(())
    }

    /// Manually entered addresses (IP or `IP:port`; the port may differ — port forwarding, tunnel).
    pub async fn set_addresses<D: Db>(&self, d: &D, dir: &Path, list: &[String]) -> AppResult<()> {
        let run = self.run.lock().await;
        let c = conn(d, dir)?;
        let (port, _) = stored_port(&c)?;
        let port = run.as_ref().map(|r| r.node.port).unwrap_or(port);
        let mut ips: Vec<String> = Vec::new();
        for s in list.iter().filter(|s| !s.trim().is_empty()) {
            let ip = addrs::parse_manual(s, port)?.to_string();
            if !ips.contains(&ip) {
                ips.push(ip);
            }
        }
        if ips.len() > addrs::MAX_MANUAL {
            return Err(AppError::Invalid(crate::tr!(
                HubTooManyAddresses,
                max = addrs::MAX_MANUAL
            )));
        }
        db::set(&c, "manual", serde_json::to_string(&ips)?.as_bytes())?;
        if let Some(r) = run.as_ref() {
            r.node
                .set_addrs(addrs::for_qr(&manual_ips(&c)?, &(self.auto)(), r.node.port));
        }
        Ok(())
    }

    /// Port back to automatic (the current one is kept; if busy at the next start, the node picks another).
    pub async fn set_port_auto<D: Db>(&self, d: &D, dir: &Path) -> AppResult<()> {
        let _run = self.run.lock().await;
        db::del(&conn(d, dir)?, "port_manual")
    }

    /// String and QR for a new device: PC addresses, root, one-time code (5 min), store key and `t: "pc"`.
    pub async fn pair<D: Db>(&self, d: &D, dir: &Path) -> AppResult<(String, String)> {
        let run = self.run.lock().await;
        let r = run
            .as_ref()
            .filter(|r| r.dir == dir)
            .ok_or_else(not_running)?;
        let conf = d.with(|c, _, _| engine::load(c))?.ok_or_else(not_running)?;
        let key = conf
            .key
            .as_deref()
            .ok_or_else(|| AppError::Invalid(crate::tr!(VaultKeyMissing)))?;
        let c = conn(d, dir)?;
        let list = addrs::for_qr(&manual_ips(&c)?, &(self.auto)(), r.node.port);
        r.node.set_addrs(list.clone());
        if list.is_empty() {
            return Err(AppError::Invalid(crate::tr!(HubNoAddress)));
        }
        let secret = {
            let s = r.node.app.store.lock().map_err(|_| not_running())?;
            s.pair(
                &Auth {
                    vault: conf.vault.clone(),
                    device: conf.me.clone(),
                },
                PAIR_TTL_MS,
            )
            .map_err(store_err)?
        };
        db::del(&c, "port_changed")?;
        let text = link::pair_string(&Pair {
            server: Server {
                h: r.name.clone(),
                a: list,
                ca: link::encode_b64(&r.root),
            },
            v: conf.vault.clone(),
            s: secret,
            k: link::encode_b64(key),
            t: Some(SOURCE_PC.into()),
        });
        let svg = link::qr_svg(&text)?;
        Ok((text, svg))
    }

    /// Serve this APK to phones: id, version and build number come from the APK manifest, the file
    /// is copied into the node folder (replacing the previous one). Only while serving is enabled.
    pub async fn publish_app<D: Db>(&self, d: &D, dir: &Path, apk: &Path) -> AppResult<HubApp> {
        if d.with(|c, _, _| mode(c))? != Mode::Hub {
            return Err(not_enabled());
        }
        let (to, from) = (app_dir(dir), apk.to_path_buf());
        tokio::task::spawn_blocking(move || {
            let info = apk::inspect(&from)?;
            Ok(
                workflowice_sync::apps::publish_android(&to, &from, &info.version, info.code)?
                    .into(),
            )
        })
        .await
        .map_err(|e| AppError::Other(e.to_string().into()))?
    }

    /// Stop serving the APK: phones will stop offering updates from this PC.
    pub async fn remove_app(&self, dir: &Path) -> AppResult<()> {
        Ok(workflowice_sync::apps::remove_android(&app_dir(dir))?)
    }

    pub async fn status<D: Db>(&self, d: &D, dir: &Path) -> AppResult<HubStatus> {
        let m = d.with(|c, _, _| mode(c))?;
        let mut st = HubStatus {
            mode: m,
            enabled: m == Mode::Hub,
            error: self.error.lock().ok().and_then(|g| g.clone()),
            ..Default::default()
        };
        if m != Mode::Hub {
            st.error = None;
            return Ok(st);
        }
        let run = self.run.lock().await;
        let r = run.as_ref().filter(|r| r.dir == dir);
        let c = conn(d, dir)?;
        let (port, manual) = stored_port(&c)?;
        let ips = manual_ips(&c)?;
        st.running = r.is_some();
        st.name = db::get(&c, "name")?;
        st.fingerprint = db::get_bytes(&c, "root")?.map(|r| tls::fingerprint(&r));
        st.port = r.map(|r| r.node.port).or((port != 0).then_some(port));
        st.port_manual = manual;
        st.manual_addresses = ips.iter().map(addrs::Manual::to_string).collect();
        st.addresses = match r {
            Some(r) => r.node.addrs.read().map(|a| a.clone()).unwrap_or_default(),
            None => st
                .port
                .map(|p| addrs::for_qr(&ips, &(self.auto)(), p))
                .unwrap_or_default(),
        };
        st.port_changed = port_changed(&c)?;
        st.app = workflowice_sync::apps::read_android(&app_dir(dir)).map(Into::into);
        Ok(st)
    }

    /// Profile closed or app quitting — stop gracefully.
    pub async fn stop(&self) {
        if let Some(r) = self.run.lock().await.take() {
            r.node.stop().await;
        }
    }

    /// Port of the running node (for tests and the log).
    pub async fn port(&self) -> Option<u16> {
        self.run.lock().await.as_ref().map(|r| r.node.port)
    }

    /// Watcher step: `profile` is the open profile (none — locked). Serving enabled — the node runs,
    /// otherwise it is stopped; addresses are refreshed every half minute. `true` — state changed (notify the page).
    pub async fn tick<D: Db>(&self, profile: Option<(&D, &Path)>) -> bool {
        let want = profile.and_then(|(d, dir)| {
            let m = d.with(|c, _, _| mode(c)).ok()?;
            (m == Mode::Hub).then_some((d, dir))
        });
        let mut run = self.run.lock().await;
        let Some((d, dir)) = want else {
            let was = run.take();
            let had = was.is_some();
            if let Some(r) = was {
                r.node.stop().await;
            }
            return self.set_error(None) || had;
        };
        if let Some(r) = run.as_ref().filter(|r| r.dir == dir) {
            let due = self
                .last_addrs
                .lock()
                .map(|g| g.is_none_or(|t| t.elapsed() > ADDRS_EVERY))
                .unwrap_or(true);
            if due {
                if let Ok(mut g) = self.last_addrs.lock() {
                    *g = Some(Instant::now());
                }
                if let Ok(c) = conn(d, dir)
                    && let Ok(ips) = manual_ips(&c)
                {
                    r.node
                        .set_addrs(addrs::for_qr(&ips, &(self.auto)(), r.node.port));
                }
            }
            return false;
        }
        let wait = self
            .last_fail
            .lock()
            .map(|g| g.is_some_and(|t| t.elapsed() < RETRY_AFTER))
            .unwrap_or(false);
        if wait {
            return false;
        }
        if let Some(r) = run.take() {
            r.node.stop().await;
        }
        let res = self.ensure(&mut run, d, dir).await;
        if let Ok(mut g) = self.last_fail.lock() {
            *g = res.is_err().then(Instant::now);
        }
        if let Err(e) = &res {
            log::warn!("sync node not started: {}", e.log_line());
        }
        self.set_error(res.err().map(|e| e.to_string()));
        true
    }

    /// Start the profile's node (if not running yet) and make sure the PC itself is its client.
    async fn ensure<D: Db>(&self, run: &mut Option<Running>, d: &D, dir: &Path) -> AppResult<()> {
        if run.as_ref().is_none_or(|r| r.dir != dir) {
            if let Some(r) = run.take() {
                r.node.stop().await;
            }
            let key = d.with(|_, _, k| Ok(db::key_from(k)))?;
            let path = hub_path(dir);
            let c = db::open(&path, &key)?;
            let id = match load_identity(&c)? {
                Some(id) => id,
                None => {
                    let id = tls::issue(&tls::random_name())?;
                    save_identity(&c, &id)?;
                    id
                }
            };
            let (want, manual) = stored_port(&c)?;
            let listener = match node::bind(want) {
                Ok(l) => l,
                Err(BindError::Busy) if want != 0 && !manual => {
                    let l = node::bind(0).map_err(|e| match e {
                        BindError::Busy => busy(0),
                        BindError::Other(e) => e,
                    })?;
                    let to = l.local_addr()?.port();
                    log::info!("node port {want} is busy — now {to}");
                    db::set(&c, "port_changed", format!("{want}:{to}").as_bytes())?;
                    l
                }
                Err(BindError::Busy) => return Err(busy(want)),
                Err(BindError::Other(e)) => return Err(e),
            };
            let port = listener.local_addr()?.port();
            db::set(&c, "port", port.to_string().as_bytes())?;
            let list = addrs::for_qr(&manual_ips(&c)?, &(self.auto)(), port);
            drop(c);
            let store = Store::from_connection(db::open(&path, &key)?).map_err(store_err)?;
            let node = Node::start(store, &id, listener, list, app_dir(dir))?;
            log::info!("sync node listening on port {port}");
            *run = Some(Running {
                dir: dir.to_path_buf(),
                node,
                name: id.name.clone(),
                root: id.root_der.clone(),
            });
        }
        let r = run.as_ref().ok_or_else(not_running)?;
        attach_self(r, d, dir)
    }
}

fn busy(port: u16) -> AppError {
    AppError::Conflict(crate::tr!(HubPortBusy, port = port))
}

fn store_err(e: workflowice_sync::store::Error) -> AppError {
    AppError::Other(crate::tr!(HubDbError, detail = format!("{e:?}")))
}

/// The PC is a client of its own node: if already connected, just update the address (port) and root; otherwise
/// register directly via the store (no network and no `/v1/claim`, which the node doesn't have).
fn attach_self<D: Db>(r: &Running, d: &D, dir: &Path) -> AppResult<()> {
    let server = Server {
        h: r.name.clone(),
        a: vec![format!("127.0.0.1:{}", r.node.port)],
        ca: link::encode_b64(&r.root),
    };
    let c = conn(d, dir)?;
    let hub_vault = db::get(&c, "vault")?;
    let (src, conf, known) =
        d.with(|c, _, _| Ok((engine::source(c)?, engine::load(c)?, engine::vault_key(c)?)))?;
    let store = || r.node.app.store.lock().map_err(|_| not_running());
    if src.as_deref() == Some(SOURCE_HUB)
        && let Some(conf) = conf
        && hub_vault.as_deref() == Some(conf.vault.as_str())
        && store()?.auth(&conf.token).is_ok()
    {
        engine::set_server(d, &conf, &server)?;
        return Ok(());
    }
    let name = device_name(d);
    let (joined, key) = {
        let mut s = store()?;
        let reuse = match (&hub_vault, known) {
            (Some(v), Some((pv, k))) if *v == pv => Some((v.clone(), k)),
            (Some(v), _) => {
                // The node store exists, but the profile has no key for it: start a new one.
                s.wipe_vault(&Auth {
                    vault: v.clone(),
                    device: String::new(),
                })
                .map_err(store_err)?;
                None
            }
            (None, _) => None,
        };
        match reuse {
            Some((v, k)) => {
                if let Some(old) = db::get(&c, "self_device")? {
                    let _ = s.admin_revoke(&old);
                }
                let code = s.invite(Some(&v), 60_000).map_err(store_err)?;
                (s.claim(&code, &name).map_err(store_err)?, k)
            }
            None => {
                let code = s.invite(None, 60_000).map_err(store_err)?;
                (s.claim(&code, &name).map_err(store_err)?, random_key())
            }
        }
    };
    db::set(&c, "vault", joined.vault.as_bytes())?;
    db::set(&c, "self_device", joined.device.as_bytes())?;
    let joined = crate::sync::net::Joined {
        vault: joined.vault,
        device: joined.device,
        token: joined.token,
        fresh: joined.fresh,
    };
    engine::attach(
        d,
        &server,
        &joined,
        Some(&key),
        &name,
        Some(SOURCE_HUB),
        crate::store::now_ms(),
    )
}
