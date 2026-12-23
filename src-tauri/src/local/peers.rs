//! The own agent's conversations between the person's own computers, directly: no sync server, no relay, no address
//! lookup service — no third machine at all. Computers find each other on the local network by a sealed beacon, or at
//! an address the person typed (their own VPN); then they talk over QUIC (`workflowice_direct::talk`), where only the
//! keys of the person's own computers get past the handshake.
//!
//! Who belongs: computers that share a group key. Computers of one sync vault derive the same key from the vault key,
//! so they find each other with nothing to set up; any other computer joins once with a short code shown on one of
//! them (stretched with Argon2id, valid ten minutes, single use). A beacon is sealed with the group key, so a stranger
//! on the network learns neither who is there nor the computer's key.
//!
//! What is exchanged: conversations (`store::local_messages`), merged by message ids, so either side may start and a
//! round is safe to repeat. A conversation with a turn running is announced as busy, so the other computer does not
//! continue it at the same time.

use std::{
    collections::{HashMap, HashSet},
    net::{IpAddr, Ipv4Addr, SocketAddr},
    sync::{Arc, Mutex as StdMutex},
    time::{Duration, Instant},
};

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::net::UdpSocket;
use workflowice_direct::{
    Allow, EndpointId, TalkEndpoint, Talker, bind_talk, key_id, local_addrs, new_secret, public_id,
    serve_talk, talk_port,
};
use zeroize::Zeroizing;

use crate::{
    crypto::{self, KEY_LEN, KdfParams},
    error::{AppError, AppResult},
    store::{agent_keys, local_messages as conv, settings},
    sync::engine::{self, Db},
};

/// The UDP port of beacons and joining by code on the local network.
pub const DISCOVERY_PORT: u16 = 47621;
/// How often a computer announces itself.
const BEACON_EVERY: Duration = Duration::from_secs(10);
/// A computer not heard for this long is shown as away.
const AWAY_AFTER: Duration = Duration::from_secs(45);
/// How long a join code is valid.
const CODE_VALID: Duration = Duration::from_secs(600);
/// How long a joining computer waits for the answer.
const JOIN_WAIT: Duration = Duration::from_secs(15);

const ON: &str = "local_peers_on";
const PORT: &str = "local_peers_port";
const SECRET: &str = "peer_secret";
const GROUP: &str = "peer_group";

const BEACON: &[u8; 4] = b"WFB1";
const JOIN: &[u8; 4] = b"WFJ1";
const WELCOME: &[u8; 4] = b"WFW1";

/// What the app gives the service: which conversations have a turn running here, and what to do when conversations
/// changed (tell the window).
#[derive(Clone)]
pub struct Hooks {
    pub busy: Arc<dyn Fn() -> HashSet<String> + Send + Sync>,
    pub changed: Arc<dyn Fn() + Send + Sync>,
    pub name: String,
}

/// A computer of the person as shown in the settings.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PeerView {
    pub id: String,
    pub name: String,
    /// Typed by the person (own VPN); empty when found on the network.
    pub addr: String,
    pub online: bool,
    pub last_sync: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub on: bool,
    /// Whether this computer listens for beacons and join codes on the network (the port may be taken).
    pub discovery: bool,
    /// Where another computer can reach this one through a VPN: `IP:port` of every network.
    pub addresses: Vec<String>,
    pub peers: Vec<PeerView>,
    /// The join code being shown, while it is valid.
    pub code: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct Hello {
    id: String,
    port: u16,
    name: String,
}

#[derive(Serialize, Deserialize)]
struct Welcome {
    id: String,
    port: u16,
    name: String,
    group: String,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "camelCase")]
enum Req {
    Inv { busy: Vec<String> },
    Get { ids: Vec<String> },
    Put { convs: Vec<conv::Conv> },
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "camelCase")]
enum Resp {
    Inv {
        inv: Vec<conv::Inv>,
        busy: Vec<String>,
    },
    Convs {
        convs: Vec<conv::Conv>,
    },
    Done {
        changed: bool,
    },
    Error,
}

struct Seen {
    addr: SocketAddr,
    at: Instant,
}

struct Pairing {
    code: String,
    key: Zeroizing<[u8; KEY_LEN]>,
    until: Instant,
}

struct Node {
    secret: [u8; 32],
    port: u16,
    talker: Talker,
    allow: Allow,
    udp: Option<Arc<UdpSocket>>,
    tasks: Vec<tokio::task::JoinHandle<()>>,
    last_beacon: Option<Instant>,
}

impl Drop for Node {
    fn drop(&mut self) {
        for t in &self.tasks {
            t.abort();
        }
        self.talker.endpoint().clone().close_now();
    }
}

struct Inner<D> {
    db: D,
    hooks: Hooks,
    discovery_port: u16,
    node: tokio::sync::Mutex<Option<Node>>,
    seen: StdMutex<HashMap<String, Seen>>,
    remote_busy: StdMutex<HashMap<String, HashSet<String>>>,
    pairing: StdMutex<Option<Pairing>>,
}

/// The service; cheap to clone.
pub struct Peers<D>(Arc<Inner<D>>);

impl<D> Clone for Peers<D> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

trait CloseNow {
    fn close_now(self);
}

impl CloseNow for TalkEndpoint {
    fn close_now(self) {
        tokio::spawn(async move { self.close().await });
    }
}

fn other(e: impl std::fmt::Display) -> AppError {
    AppError::Other(e.to_string().into())
}

fn hex32(s: &str) -> Option<[u8; 32]> {
    let v = data_encoding::HEXLOWER_PERMISSIVE
        .decode(s.as_bytes())
        .ok()?;
    <[u8; 32]>::try_from(v.as_slice()).ok()
}

/// The group key of a sync vault: the same on every computer of the vault.
fn group_of_vault(vault_key: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(b"workflowice own-agent peers v1\n");
    h.update(vault_key);
    h.finalize().into()
}

/// The key a join code stands for: slow to guess, so a code overheard on the network cannot be tried offline in the
/// ten minutes it is valid.
fn code_key(code: &str) -> AppResult<Zeroizing<[u8; KEY_LEN]>> {
    let norm: String = code
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    let params = if cfg!(test) {
        KdfParams {
            memory_kib: 64,
            iterations: 1,
            parallelism: 1,
        }
    } else {
        KdfParams {
            memory_kib: 19 * 1024,
            iterations: 2,
            parallelism: 1,
        }
    };
    crypto::derive_key(norm.as_bytes(), b"workflowice peer join v1", params)
}

/// A new join code: 10 letters and digits (50 bits), shown as `XXXXX-XXXXX`.
fn new_code() -> String {
    let raw = data_encoding::BASE32_NOPAD.encode(&crypto::random_bytes::<7>());
    let c: String = raw.chars().take(10).collect();
    format!("{}-{}", &c[..5], &c[5..])
}

fn pack(tag: &[u8; 4], key: &[u8; KEY_LEN], body: &impl Serialize) -> AppResult<Vec<u8>> {
    let plain = serde_json::to_vec(body).map_err(other)?;
    let mut out = tag.to_vec();
    out.extend(crypto::seal(key, &plain, tag)?);
    Ok(out)
}

fn unpack<T: for<'a> Deserialize<'a>>(
    tag: &[u8; 4],
    key: &[u8; KEY_LEN],
    data: &[u8],
) -> Option<T> {
    let rest = data.strip_prefix(tag.as_slice())?;
    let plain = crypto::open(key, rest, tag).ok()?;
    serde_json::from_slice(&plain).ok()
}

/// Broadcast addresses to announce on: the broadcast address of every local IPv4 network this computer is on (from its
/// real netmask: a home /24 as well as an office /16), and the limited broadcast.
fn broadcasts(port: u16) -> Vec<SocketAddr> {
    let mut out = vec![SocketAddr::from((Ipv4Addr::BROADCAST, port))];
    for i in if_addrs::get_if_addrs().unwrap_or_default() {
        if let if_addrs::IfAddr::V4(v4) = &i.addr
            && !v4.ip.is_loopback()
            && !v4.ip.is_link_local()
        {
            let b = v4
                .broadcast
                .unwrap_or_else(|| Ipv4Addr::from(u32::from(v4.ip) | !u32::from(v4.netmask)));
            let b = SocketAddr::from((b, port));
            if !out.contains(&b) {
                out.push(b);
            }
        }
    }
    out
}

/// `host` or `host:port` typed by the person; the port defaults to `default`.
fn parse_addr(s: &str, default: u16) -> AppResult<SocketAddr> {
    let s = s.trim();
    if let Ok(a) = s.parse::<SocketAddr>() {
        return Ok(a);
    }
    if let Ok(ip) = s.parse::<IpAddr>() {
        return Ok(SocketAddr::new(ip, default));
    }
    use std::net::ToSocketAddrs;
    let with_port = if s.contains(':') {
        s.to_string()
    } else {
        format!("{s}:{default}")
    };
    with_port
        .to_socket_addrs()
        .ok()
        .and_then(|mut i| i.next())
        .ok_or_else(|| AppError::Invalid(crate::tr!(PeerBadAddress)))
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// A known computer: key, name, typed address, last exchange.
type PeerRow = (String, String, String, Option<i64>);

fn peers_of(c: &Connection) -> AppResult<Vec<PeerRow>> {
    let mut st = c.prepare(
        "SELECT id, name, addr, last_sync FROM local_peers WHERE blocked = 0 ORDER BY name, id",
    )?;
    Ok(st
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<Result<_, _>>()?)
}

fn upsert_peer(c: &Connection, id: &str, name: &str, addr: Option<&str>) -> AppResult<()> {
    c.execute(
        "INSERT INTO local_peers(id, name, addr) VALUES (?1, ?2, COALESCE(?3, '')) \
         ON CONFLICT(id) DO UPDATE SET name = excluded.name, addr = COALESCE(?3, local_peers.addr)",
        rusqlite::params![id, name, addr],
    )?;
    Ok(())
}

/// A computer the person joined by code: let in again even if it was forgotten before.
fn unblock(c: &Connection, id: &str) -> AppResult<()> {
    c.execute("UPDATE local_peers SET blocked = 0 WHERE id = ?1", [id])?;
    Ok(())
}

impl<D: Db> Peers<D> {
    pub fn new(db: D, hooks: Hooks) -> Self {
        Self::with_discovery_port(db, hooks, DISCOVERY_PORT)
    }

    /// Tests run several computers in one process, each on its own discovery port.
    pub fn with_discovery_port(db: D, hooks: Hooks, discovery_port: u16) -> Self {
        Self(Arc::new(Inner {
            db,
            hooks,
            discovery_port,
            node: Default::default(),
            seen: Default::default(),
            remote_busy: Default::default(),
            pairing: Default::default(),
        }))
    }

    fn is_on(&self) -> AppResult<bool> {
        self.0.db.with(|c, _, _| {
            Ok(settings::get(c, ON)?
                .and_then(|v| v.as_bool())
                .unwrap_or(false))
        })
    }

    pub fn set_on(&self, on: bool) -> AppResult<()> {
        self.0
            .db
            .with(|c, _, _| settings::set(c, ON, &Value::Bool(on)))
    }

    /// This computer's key and the group key, made the first time.
    fn keys(&self) -> AppResult<([u8; 32], [u8; 32], u16)> {
        self.0.db.with(|c, _, _| {
            let secret = match agent_keys::get(c, SECRET)?.as_deref().and_then(hex32) {
                Some(s) => s,
                None => {
                    let s = new_secret();
                    agent_keys::set(c, SECRET, Some(&crypto::to_hex(&s)))?;
                    s
                }
            };
            let group = match agent_keys::get(c, GROUP)?.as_deref().and_then(hex32) {
                Some(g) => g,
                None => {
                    let g = match engine::vault_key(c)? {
                        Some((_, k)) => group_of_vault(&k[..]),
                        None => crypto::random_bytes::<32>(),
                    };
                    agent_keys::set(c, GROUP, Some(&crypto::to_hex(&g)))?;
                    g
                }
            };
            let port = settings::get(c, PORT)?
                .and_then(|v| v.as_u64())
                .and_then(|p| u16::try_from(p).ok())
                .unwrap_or(0);
            Ok((secret, group, port))
        })
    }

    fn group(&self) -> AppResult<[u8; 32]> {
        Ok(self.keys()?.1)
    }

    fn allowed(&self) -> AppResult<Vec<EndpointId>> {
        Ok(self
            .0
            .db
            .with(|c, _, _| peers_of(c))?
            .into_iter()
            .filter_map(|(id, ..)| key_id(&id).ok())
            .collect())
    }

    /// Bring the endpoint up or down to match the setting and the open profile. Called every few seconds; a locked
    /// profile stops everything.
    async fn ensure(&self) -> AppResult<bool> {
        let on = self.is_on().unwrap_or_default();
        let mut node = self.0.node.lock().await;
        if !on {
            *node = None;
            return Ok(false);
        }
        let (secret, _, port) = self.keys()?;
        if node.as_ref().is_some_and(|n| n.secret == secret) {
            if let Some(n) = node.as_ref() {
                n.allow.set(self.allowed()?);
            }
            return Ok(true);
        }
        *node = None;
        let allow = Allow::new(self.allowed()?);
        // The port this computer had before, so an address typed on another computer keeps working; another one if
        // it is taken now.
        let ep = match bind_talk(&secret, allow.clone(), port).await {
            Ok(ep) => ep,
            Err(_) if port != 0 => bind_talk(&secret, allow.clone(), 0).await.map_err(other)?,
            Err(e) => return Err(other(e)),
        };
        let got = talk_port(&ep);
        if got != port {
            self.0
                .db
                .with(|c, _, _| settings::set(c, PORT, &json!(got)))?;
        }
        let mut tasks = Vec::new();
        let me = self.clone();
        tasks.push(tokio::spawn(serve_talk(
            ep.clone(),
            allow.clone(),
            move |id, req| {
                let me = me.clone();
                async move { me.answer(&id.to_string(), &req) }
            },
        )));
        let udp =
            match UdpSocket::bind(SocketAddr::from(([0, 0, 0, 0], self.0.discovery_port))).await {
                Ok(s) => {
                    let _ = s.set_broadcast(true);
                    let s = Arc::new(s);
                    let me = self.clone();
                    let rx = s.clone();
                    tasks.push(tokio::spawn(async move { me.listen(rx).await }));
                    Some(s)
                }
                Err(e) => {
                    log::warn!(
                        "peers: the discovery port {} is taken ({e}); only typed addresses work",
                        self.0.discovery_port
                    );
                    None
                }
            };
        *node = Some(Node {
            secret,
            port: got,
            talker: Talker::new(ep),
            allow,
            udp,
            tasks,
            last_beacon: None,
        });
        Ok(true)
    }

    /// One step of the service: announce this computer and exchange conversations with every computer in reach.
    pub async fn tick(&self) {
        match self.ensure().await {
            Ok(true) => {}
            Ok(false) => return,
            Err(e) => {
                log::warn!("peers: {e}");
                return;
            }
        }
        if let Err(e) = self.beacon().await {
            log::debug!("peers: beacon: {e}");
        }
        let peers = match self.0.db.with(|c, _, _| peers_of(c)) {
            Ok(p) => p,
            Err(_) => return,
        };
        for (id, _, addr, _) in peers {
            let addrs = self.addrs_of(&id, &addr);
            if addrs.is_empty() {
                continue;
            }
            if let Err(e) = self.round(&id, &addrs).await {
                log::debug!("peers: {}: {e}", &id[..8.min(id.len())]);
            }
        }
    }

    fn addrs_of(&self, id: &str, typed: &str) -> Vec<SocketAddr> {
        let mut out = Vec::new();
        if let Ok(seen) = self.0.seen.lock()
            && let Some(s) = seen.get(id)
            && s.at.elapsed() < AWAY_AFTER * 4
        {
            out.push(s.addr);
        }
        if !typed.is_empty()
            && let Ok(a) = parse_addr(typed, DISCOVERY_PORT)
            && !out.contains(&a)
        {
            out.push(a);
        }
        out
    }

    async fn beacon(&self) -> AppResult<()> {
        let group = self.group()?;
        let mut node = self.0.node.lock().await;
        let Some(n) = node.as_mut() else {
            return Ok(());
        };
        if n.last_beacon.is_some_and(|t| t.elapsed() < BEACON_EVERY) {
            return Ok(());
        }
        n.last_beacon = Some(Instant::now());
        let Some(udp) = n.udp.clone() else {
            return Ok(());
        };
        let hello = Hello {
            id: public_id(&n.secret),
            port: n.port,
            name: self.0.hooks.name.clone(),
        };
        let pkt = pack(BEACON, &group, &hello)?;
        drop(node);
        for to in broadcasts(self.0.discovery_port) {
            let _ = udp.send_to(&pkt, to).await;
        }
        Ok(())
    }

    /// Beacons and join requests on the discovery port.
    async fn listen(&self, udp: Arc<UdpSocket>) {
        let mut buf = vec![0u8; 4096];
        loop {
            let Ok((n, from)) = udp.recv_from(&mut buf).await else {
                tokio::time::sleep(Duration::from_millis(200)).await;
                continue;
            };
            let data = &buf[..n];
            if data.starts_with(BEACON) {
                self.on_beacon(data, from).await;
            } else if data.starts_with(JOIN)
                && let Some(reply) = self.on_join(data, from).await
            {
                let _ = udp.send_to(&reply, from).await;
            }
        }
    }

    async fn on_beacon(&self, data: &[u8], from: SocketAddr) {
        let Ok(group) = self.group() else { return };
        let Some(h) = unpack::<Hello>(BEACON, &group, data) else {
            return;
        };
        let me = self
            .0
            .node
            .lock()
            .await
            .as_ref()
            .map(|n| public_id(&n.secret));
        if me.as_deref() == Some(h.id.as_str()) || key_id(&h.id).is_err() {
            return;
        }
        if let Ok(mut seen) = self.0.seen.lock() {
            seen.insert(
                h.id.clone(),
                Seen {
                    addr: SocketAddr::new(from.ip(), h.port),
                    at: Instant::now(),
                },
            );
        }
        // A computer that holds the group key is one of the person's own: it is remembered and let in.
        let known = self
            .0
            .db
            .with(|c, _, _| upsert_peer(c, &h.id, &h.name, None))
            .is_ok();
        if known
            && let Some(n) = self.0.node.lock().await.as_ref()
            && let Ok(a) = self.allowed()
        {
            n.allow.set(a);
        }
    }

    /// Show a join code on this computer for ten minutes.
    pub async fn pair_start(&self) -> AppResult<String> {
        if !self.ensure().await? {
            return Err(AppError::Invalid(crate::tr!(PeerTurnOnFirst)));
        }
        let code = new_code();
        let key = code_key(&code)?;
        *self.0.pairing.lock().map_err(other)? = Some(Pairing {
            code: code.clone(),
            key,
            until: Instant::now() + CODE_VALID,
        });
        Ok(code)
    }

    pub fn pair_cancel(&self) {
        if let Ok(mut p) = self.0.pairing.lock() {
            *p = None;
        }
    }

    async fn on_join(&self, data: &[u8], from: SocketAddr) -> Option<Vec<u8>> {
        let key = {
            let p = self.0.pairing.lock().ok()?;
            let p = p.as_ref().filter(|p| p.until > Instant::now())?;
            p.key.clone()
        };
        let hello = unpack::<Hello>(JOIN, &key, data)?;
        key_id(&hello.id).ok()?;
        // Single use: the code is gone once a computer joined with it.
        if let Ok(mut p) = self.0.pairing.lock() {
            *p = None;
        }
        let (secret, group, _) = self.keys().ok()?;
        let port = self.0.node.lock().await.as_ref().map(|n| n.port)?;
        self.0
            .db
            .with(|c, _, _| {
                upsert_peer(c, &hello.id, &hello.name, None)?;
                unblock(c, &hello.id)
            })
            .ok()?;
        if let Ok(mut seen) = self.0.seen.lock() {
            seen.insert(
                hello.id.clone(),
                Seen {
                    addr: SocketAddr::new(from.ip(), hello.port),
                    at: Instant::now(),
                },
            );
        }
        if let Some(n) = self.0.node.lock().await.as_ref() {
            n.allow.set(self.allowed().ok()?);
        }
        (self.0.hooks.changed)();
        pack(
            WELCOME,
            &key,
            &Welcome {
                id: public_id(&secret),
                port,
                name: self.0.hooks.name.clone(),
                group: crypto::to_hex(&group),
            },
        )
        .ok()
    }

    /// Join the computer showing `code`: found on the network, or at `addr` (its address in the person's VPN). This
    /// computer takes that computer's group key. Returns the other computer's name.
    pub async fn pair_join(&self, code: &str, addr: Option<&str>) -> AppResult<String> {
        if !self.ensure().await? {
            return Err(AppError::Invalid(crate::tr!(PeerTurnOnFirst)));
        }
        let key = code_key(code)?;
        let (secret, _, _) = self.keys()?;
        let port = {
            let n = self.0.node.lock().await;
            n.as_ref().ok_or_else(|| other("not running"))?.port
        };
        let pkt = pack(
            JOIN,
            &key,
            &Hello {
                id: public_id(&secret),
                port,
                name: self.0.hooks.name.clone(),
            },
        )?;
        let typed = match addr.map(str::trim).filter(|a| !a.is_empty()) {
            Some(a) => Some(parse_addr(a, self.0.discovery_port)?),
            None => None,
        };
        let udp = UdpSocket::bind(SocketAddr::from(([0, 0, 0, 0], 0)))
            .await
            .map_err(other)?;
        let _ = udp.set_broadcast(true);
        let targets: Vec<SocketAddr> = match typed {
            Some(a) => vec![a],
            None => broadcasts(self.0.discovery_port),
        };
        let deadline = Instant::now() + JOIN_WAIT;
        let mut buf = vec![0u8; 4096];
        let mut next_send = Instant::now();
        loop {
            if Instant::now() >= deadline {
                return Err(AppError::Invalid(crate::tr!(PeerJoinNoAnswer)));
            }
            if Instant::now() >= next_send {
                for t in &targets {
                    let _ = udp.send_to(&pkt, t).await;
                }
                next_send = Instant::now() + Duration::from_secs(2);
            }
            let wait = next_send.min(deadline) - Instant::now();
            let Ok(Ok((n, from))) = tokio::time::timeout(wait, udp.recv_from(&mut buf)).await
            else {
                continue;
            };
            let Some(w) = unpack::<Welcome>(WELCOME, &key, &buf[..n]) else {
                continue;
            };
            let (Some(group), Ok(_)) = (hex32(&w.group), key_id(&w.id)) else {
                continue;
            };
            let reach = SocketAddr::new(from.ip(), w.port);
            let typed_addr = typed.map(|_| reach.to_string());
            self.0.db.with(|c, _, _| {
                agent_keys::set(c, GROUP, Some(&crypto::to_hex(&group)))?;
                upsert_peer(c, &w.id, &w.name, typed_addr.as_deref())?;
                unblock(c, &w.id)
            })?;
            if let Ok(mut seen) = self.0.seen.lock() {
                seen.insert(
                    w.id.clone(),
                    Seen {
                        addr: reach,
                        at: Instant::now(),
                    },
                );
            }
            if let Some(n) = self.0.node.lock().await.as_ref() {
                n.allow.set(self.allowed()?);
            }
            (self.0.hooks.changed)();
            return Ok(w.name);
        }
    }

    /// Forget a computer: it is no longer let in, not even when its beacon comes again (it still holds the group key);
    /// only a new code lets it back. Its conversations here stay.
    pub async fn forget(&self, id: &str) -> AppResult<()> {
        self.0.db.with(|c, _, _| {
            Ok(c.execute(
                "UPDATE local_peers SET blocked = 1, addr = '' WHERE id = ?1",
                [id],
            )?)
        })?;
        if let Ok(mut s) = self.0.seen.lock() {
            s.remove(id);
        }
        if let Ok(mut b) = self.0.remote_busy.lock() {
            b.remove(id);
        }
        if let Some(n) = self.0.node.lock().await.as_ref() {
            n.allow.set(self.allowed()?);
            if let Ok(k) = key_id(id) {
                n.talker.forget(&k).await;
            }
        }
        Ok(())
    }

    /// Set or clear the address of a computer in the person's VPN.
    pub fn set_addr(&self, id: &str, addr: &str) -> AppResult<()> {
        if !addr.trim().is_empty() {
            parse_addr(addr, DISCOVERY_PORT)?;
        }
        self.0.db.with(|c, _, _| {
            Ok(c.execute(
                "UPDATE local_peers SET addr = ?2 WHERE id = ?1",
                rusqlite::params![id, addr.trim()],
            )?)
        })?;
        Ok(())
    }

    /// Conversations with a turn running on another computer.
    pub fn busy_elsewhere(&self) -> HashSet<String> {
        let seen = self.0.seen.lock().ok();
        self.0
            .remote_busy
            .lock()
            .map(|b| {
                b.iter()
                    .filter(|(peer, _)| {
                        seen.as_ref()
                            .and_then(|s| s.get(*peer))
                            .is_some_and(|s| s.at.elapsed() < AWAY_AFTER)
                    })
                    .flat_map(|(_, c)| c.iter().cloned())
                    .collect()
            })
            .unwrap_or_default()
    }

    pub async fn view(&self) -> AppResult<View> {
        let on = self.is_on()?;
        let (running, discovery, addresses) = match self.0.node.lock().await.as_ref() {
            Some(n) => (
                true,
                n.udp.is_some(),
                local_addrs(n.talker.endpoint())
                    .into_iter()
                    .filter(|a| a.is_ipv4() && !a.ip().is_loopback())
                    .map(|a| SocketAddr::new(a.ip(), n.port).to_string())
                    .collect::<Vec<_>>(),
            ),
            None => (false, false, Vec::new()),
        };
        let rows = self.0.db.with(|c, _, _| peers_of(c))?;
        let seen = self.0.seen.lock().map_err(other)?;
        let peers = rows
            .into_iter()
            .map(|(id, name, addr, last_sync)| PeerView {
                online: seen.get(&id).is_some_and(|s| s.at.elapsed() < AWAY_AFTER),
                id,
                name,
                addr,
                last_sync,
            })
            .collect();
        drop(seen);
        let code = self.0.pairing.lock().ok().and_then(|p| {
            p.as_ref()
                .filter(|p| p.until > Instant::now())
                .map(|p| p.code.clone())
        });
        Ok(View {
            on: on && running,
            discovery,
            addresses,
            peers,
            code,
        })
    }

    fn mark_seen(&self, id: &str, addr: SocketAddr) {
        if let Ok(mut seen) = self.0.seen.lock() {
            seen.insert(
                id.to_string(),
                Seen {
                    addr,
                    at: Instant::now(),
                },
            );
        }
    }

    /// One exchange with a computer: compare what each has, take what differs, give what differs.
    pub async fn round(&self, id: &str, addrs: &[SocketAddr]) -> AppResult<bool> {
        let talker = {
            let n = self.0.node.lock().await;
            n.as_ref()
                .ok_or_else(|| other("not running"))?
                .talker
                .clone()
        };
        let peer = key_id(id).map_err(other)?;
        let busy: Vec<String> = (self.0.hooks.busy)().into_iter().collect();
        let ask = |req: Req| {
            let talker = talker.clone();
            async move {
                let body = serde_json::to_vec(&req).map_err(other)?;
                let a = talker.ask(peer, addrs, &body).await.map_err(other)?;
                serde_json::from_slice::<Resp>(&a).map_err(other)
            }
        };
        let Resp::Inv {
            inv: theirs,
            busy: their_busy,
        } = ask(Req::Inv { busy }).await?
        else {
            return Err(other("unexpected answer"));
        };
        if let Some(a) = addrs.first() {
            self.mark_seen(id, *a);
        }
        if let Ok(mut b) = self.0.remote_busy.lock() {
            b.insert(id.to_string(), their_busy.into_iter().collect());
        }
        let mine = self.0.db.with(|c, _, _| conv::inventory(c))?;
        let mine_map: HashMap<&str, &str> = mine
            .iter()
            .map(|i| (i.id.as_str(), i.digest.as_str()))
            .collect();
        let theirs_map: HashMap<&str, &str> = theirs
            .iter()
            .map(|i| (i.id.as_str(), i.digest.as_str()))
            .collect();
        let want: Vec<String> = theirs
            .iter()
            .filter(|i| mine_map.get(i.id.as_str()) != Some(&i.digest.as_str()))
            .map(|i| i.id.clone())
            .collect();
        let give: Vec<String> = mine
            .iter()
            .filter(|i| theirs_map.get(i.id.as_str()) != Some(&i.digest.as_str()))
            .map(|i| i.id.clone())
            .collect();
        let mut changed = false;
        for chunk in want.chunks(16) {
            if let Resp::Convs { convs } = ask(Req::Get {
                ids: chunk.to_vec(),
            })
            .await?
            {
                let busy = (self.0.hooks.busy)();
                for c in convs {
                    changed |= self.0.db.with(|db, _, _| conv::merge(db, &c, &busy))?;
                }
            }
        }
        for chunk in give.chunks(16) {
            let convs = self.0.db.with(|c, _, _| {
                chunk
                    .iter()
                    .filter_map(|id| conv::full(c, id).transpose())
                    .collect::<AppResult<Vec<_>>>()
            })?;
            ask(Req::Put { convs }).await?;
        }
        self.0.db.with(|c, _, _| {
            Ok(c.execute(
                "UPDATE local_peers SET last_sync = ?2 WHERE id = ?1",
                rusqlite::params![id, now_ms()],
            )?)
        })?;
        if changed {
            (self.0.hooks.changed)();
        }
        Ok(changed)
    }

    /// Answer a request of an allowed computer.
    fn answer(&self, peer: &str, req: &[u8]) -> Vec<u8> {
        let resp = match serde_json::from_slice::<Req>(req) {
            Ok(r) => self.handle(peer, r).unwrap_or(Resp::Error),
            Err(_) => Resp::Error,
        };
        serde_json::to_vec(&resp).unwrap_or_default()
    }

    fn handle(&self, peer: &str, req: Req) -> AppResult<Resp> {
        Ok(match req {
            Req::Inv { busy } => {
                if let Ok(mut b) = self.0.remote_busy.lock() {
                    b.insert(peer.to_string(), busy.into_iter().collect());
                }
                if let Ok(mut seen) = self.0.seen.lock()
                    && let Some(s) = seen.get_mut(peer)
                {
                    s.at = Instant::now();
                }
                Resp::Inv {
                    inv: self.0.db.with(|c, _, _| conv::inventory(c))?,
                    busy: (self.0.hooks.busy)().into_iter().collect(),
                }
            }
            Req::Get { ids } => Resp::Convs {
                convs: self.0.db.with(|c, _, _| {
                    ids.iter()
                        .take(64)
                        .filter_map(|id| conv::full(c, id).transpose())
                        .collect::<AppResult<Vec<_>>>()
                })?,
            },
            Req::Put { convs } => {
                let busy = (self.0.hooks.busy)();
                let mut changed = false;
                for c in convs.iter().take(64) {
                    changed |= self.0.db.with(|db, _, _| conv::merge(db, c, &busy))?;
                }
                if changed {
                    (self.0.hooks.changed)();
                }
                Resp::Done { changed }
            }
        })
    }

    /// Stop everything (the profile was locked or the app quits).
    pub async fn shutdown(&self) {
        *self.0.node.lock().await = None;
    }
}

#[cfg(test)]
mod tests;
