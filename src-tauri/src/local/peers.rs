//! The own agent's conversations between the person's own computers, directly: no sync server, no relay, no address
//! lookup service — no third machine at all. Computers find each other on the local network by a sealed beacon, or at
//! an address the person typed (their own VPN); then they talk over QUIC (`workflowice_direct::talk`), where only the
//! keys of the person's own computers get past the handshake.
//!
//! Who belongs: a computer the person let in on this one, either with a short code shown on one computer and typed on the
//! other ([`join`]), or by answering "Allow" to its request ([`requests`]). A request comes from a computer that holds a
//! shared group key: computers of one sync vault derive the same key, so they find each other with nothing to set up.
//! The group key only seals the beacon and gives the right to ask; it never lets anyone in by itself, because every
//! computer that was ever connected still has it. Removing a computer cuts it off at once and spreads to the person's
//! other computers ([`crate::revocations`]).
//!
//! What is exchanged: conversations (`store::local_messages`), merged by message ids, so either side may start and a
//! round is safe to repeat. A conversation with a turn running is announced as busy, so the other computer does not
//! continue it at the same time.

mod beacon;
mod book;
mod join;
mod requests;

use std::{
    collections::{HashMap, HashSet},
    net::{IpAddr, SocketAddr},
    sync::{Arc, Mutex as StdMutex},
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::net::UdpSocket;
use workflowice_direct::{
    Allow, EndpointId, Talker, bind_talk, key_id, local_addrs, new_secret, public_id, serve_talk,
    talk_port,
};
use workflowice_sync::private_peer;

use self::{
    beacon::{BEACON, Hello, Trust, broadcasts, own_ips, pack, unpack},
    book::{Known, Standing},
    join::{Answer, Attempt, JOIN, JOIN2, Pairing, Welcome, code_key},
    requests::Requests,
};
use crate::{
    crypto,
    error::{AppError, AppResult},
    revocations::{self, Entry, Kind, clean_name},
    store::{agent_keys, local_messages as conv, settings},
    sync::engine::{self, Db},
};

/// The UDP port of beacons and joining by code on the local network.
pub const DISCOVERY_PORT: u16 = 47621;
/// How often a computer announces itself.
const BEACON_EVERY: Duration = Duration::from_secs(10);
/// A computer not heard for this long is shown as away.
const AWAY_AFTER: Duration = Duration::from_secs(45);
/// How long a joining computer waits for the answer.
const JOIN_WAIT: Duration = Duration::from_secs(15);
/// How long it tries only the current way of joining before the one computers on 0.62-0.64 understand.
const OLD_JOIN_AFTER: Duration = Duration::from_secs(6);
/// Removed computers shown in the settings at most.
const SHOWN_REMOVED: usize = 5;

const ON: &str = "local_peers_on";
const PORT: &str = "local_peers_port";
const SECRET: &str = agent_keys::PEER_SECRET;
const GROUP: &str = "peer_group";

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

/// A computer that asks to be let in. Name and address are its own claim.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestView {
    pub id: String,
    pub name: String,
    /// The beginning of its key, to compare with what that computer shows.
    pub key: String,
    pub addr: String,
    /// It runs a version before 0.65.
    pub old: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub on: bool,
    /// Whether this computer listens for beacons and join codes on the network (the port may be taken).
    pub discovery: bool,
    /// Where another computer can reach this one through a VPN: `IP:port` of every network.
    pub addresses: Vec<String>,
    /// The beginning of this computer's key, as others see it in a request.
    pub key: String,
    pub peers: Vec<PeerView>,
    pub requests: Vec<RequestView>,
    /// Computers removed on any of the person's computers, the latest first.
    pub removed: Vec<book::Removed>,
    /// This computer itself was removed: where, by that computer's own claim (may be empty).
    pub removed_here: Option<String>,
    /// The join code being shown, while it is valid.
    pub code: Option<String>,
    /// The last code was withdrawn after too many wrong attempts.
    pub code_guessed: bool,
    /// A removed computer on an older version tried to join: it has to be updated first.
    pub outdated: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "camelCase")]
enum Req {
    /// Versions before 0.65 skip `revoked` and never send it.
    Inv {
        busy: Vec<String>,
        #[serde(default)]
        revoked: Vec<Entry>,
    },
    Get {
        ids: Vec<String>,
    },
    Put {
        convs: Vec<conv::Conv>,
    },
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "camelCase")]
enum Resp {
    Inv {
        inv: Vec<conv::Inv>,
        busy: Vec<String>,
        #[serde(default)]
        revoked: Vec<Entry>,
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
    /// The time inside its last signed beacon: an earlier one is a replay.
    stamp: i64,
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

impl Node {
    /// Close everything and wait until the ports are free, so the next start gets them back.
    async fn stop(mut self) {
        let tasks = std::mem::take(&mut self.tasks);
        for t in &tasks {
            t.abort();
        }
        for t in tasks {
            let _ = t.await;
        }
        self.udp = None;
        let ep = self.talker.endpoint().clone();
        let _ = tokio::time::timeout(Duration::from_secs(3), ep.close()).await;
    }

    /// Set who is let in, and cut off everyone else at once, in both directions.
    fn admit(&self, keys: Vec<EndpointId>) {
        self.allow.set(keys);
        self.talker.prune();
    }
}

impl Drop for Node {
    fn drop(&mut self) {
        for t in &self.tasks {
            t.abort();
        }
        let ep = self.talker.endpoint().clone();
        tokio::spawn(async move { ep.close().await });
    }
}

struct Inner<D> {
    db: D,
    hooks: Hooks,
    discovery_port: u16,
    node: tokio::sync::Mutex<Option<Node>>,
    seen: StdMutex<HashMap<String, Seen>>,
    remote_busy: StdMutex<HashMap<String, HashSet<String>>>,
    pairing: StdMutex<Pairing>,
    requests: StdMutex<Requests>,
}

/// The service; cheap to clone.
pub struct Peers<D>(Arc<Inner<D>>);

impl<D> Clone for Peers<D> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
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

/// The beginning of a key, for a person to compare: 64 bits, too many to imitate.
fn short_key(id: &str) -> String {
    let id = id.get(..16).unwrap_or(id);
    let groups: Vec<&str> = (0..id.len())
        .step_by(4)
        .filter_map(|i| id.get(i..i + 4))
        .collect();
    groups.join(" ")
}

/// `host` or `host:port` typed by the person; without a port, `default`. Public addresses are refused: computers talk
/// only on a local network or in a VPN, and the other side would not answer anyway.
fn parse_addr(s: &str, default: u16) -> AppResult<SocketAddr> {
    use std::net::ToSocketAddrs;
    let s = s.trim();
    let bad = || AppError::Invalid(crate::tr!(PeerBadAddress));
    let addr = if let Ok(a) = s.parse::<SocketAddr>() {
        a
    } else if let Ok(ip) = s.parse::<IpAddr>() {
        SocketAddr::new(ip, default)
    } else {
        let with_port = if s.contains(':') {
            s.to_string()
        } else {
            format!("{s}:{default}")
        };
        let mut found = with_port.to_socket_addrs().map_err(|_| bad())?;
        found.next().ok_or_else(bad)?
    };
    if !private_peer(addr.ip()) {
        return Err(AppError::Invalid(crate::tr!(PeerPublicAddress)));
    }
    Ok(addr)
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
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
            requests: Default::default(),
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

    /// The group keys this computer announces itself with: its own, and the one of the sync vault it is in now (it may
    /// have joined the vault after the first key was made). More groups give more computers the right to ask, not to
    /// be let in.
    fn groups(&self) -> AppResult<Vec<[u8; 32]>> {
        let mut out = vec![self.keys()?.1];
        let vault = self.0.db.with(|c, _, _| engine::vault_key(c))?;
        if let Some((_, k)) = vault {
            let g = group_of_vault(&k[..]);
            if !out.contains(&g) {
                out.push(g);
            }
        }
        Ok(out)
    }

    fn known(&self) -> AppResult<Vec<Known>> {
        self.0.db.with(|c, _, _| book::allowed(c))
    }

    fn allowed(&self) -> AppResult<Vec<EndpointId>> {
        Ok(self
            .known()?
            .into_iter()
            .filter_map(|p| key_id(&p.id).ok())
            .collect())
    }

    /// Database work on behalf of another computer: refused the moment it is no longer let in.
    fn with_peer<T>(
        &self,
        id: &str,
        f: impl FnOnce(&rusqlite::Connection) -> AppResult<T>,
    ) -> AppResult<T> {
        self.0.db.with(|c, _, _| {
            book::check(c, id)?;
            f(c)
        })
    }

    /// Bring the connections in line with the list after it changed.
    async fn refresh(&self) -> AppResult<()> {
        // The node first: a list read before waiting for it could be out of date by then.
        let node = self.0.node.lock().await;
        let known = self.known()?;
        if let Some(n) = node.as_ref() {
            n.admit(known.iter().filter_map(|p| key_id(&p.id).ok()).collect());
        }
        let ids: HashSet<&str> = known.iter().map(|p| p.id.as_str()).collect();
        if let Ok(mut s) = self.0.seen.lock() {
            s.retain(|id, _| ids.contains(id.as_str()));
        }
        if let Ok(mut b) = self.0.remote_busy.lock() {
            b.retain(|id, _| ids.contains(id.as_str()));
        }
        Ok(())
    }

    /// Apply removals made on other computers as soon as they arrive, whichever way they came.
    async fn follow_revocations(self) {
        let mut added = revocations::watch();
        while added.changed().await.is_ok() {
            if let Err(e) = self.refresh().await {
                log::warn!("peers: {e}");
            }
        }
    }

    /// Bring the endpoint up or down to match the setting and the open profile. Called every few seconds; a locked
    /// profile stops everything.
    async fn ensure(&self) -> AppResult<bool> {
        let on = self.is_on().unwrap_or_default();
        let mut node = self.0.node.lock().await;
        if !on {
            if let Some(n) = node.take() {
                n.stop().await;
            }
            return Ok(false);
        }
        let (secret, _, port) = self.keys()?;
        if node.as_ref().is_some_and(|n| n.secret == secret) {
            if let Some(n) = node.as_ref() {
                n.admit(self.allowed()?);
            }
            return Ok(true);
        }
        if let Some(n) = node.take() {
            n.stop().await;
        }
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
            Arc::new(private_peer),
            move |id, req| {
                let me = me.clone();
                async move { me.answer(&id.to_string(), &req) }
            },
        )));
        tasks.push(tokio::spawn(self.clone().follow_revocations()));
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
            talker: Talker::new(ep, allow.clone()),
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
        let Ok(known) = self.known() else { return };
        for p in known {
            let addrs = self.addrs_of(&p);
            if addrs.is_empty() {
                continue;
            }
            if let Err(e) = self.round(&p.id, &addrs).await {
                log::debug!("peers: {}: {e}", &p.id[..8.min(p.id.len())]);
            }
        }
    }

    fn addrs_of(&self, p: &Known) -> Vec<SocketAddr> {
        let mut out = Vec::new();
        if let Ok(seen) = self.0.seen.lock()
            && let Some(s) = seen.get(&p.id)
            && s.at.elapsed() < AWAY_AFTER * 4
        {
            out.push(s.addr);
        }
        // Without a typed port, the one the computer announced; with neither there is nowhere to go yet.
        if !p.addr.is_empty()
            && let Ok(a) = parse_addr(&p.addr, p.port)
            && a.port() != 0
            && !out.contains(&a)
        {
            out.push(a);
        }
        out
    }

    async fn beacon(&self) -> AppResult<()> {
        let groups = self.groups()?;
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
        let hello = self.hello(n).signed(&n.secret, now_ms(), own_ips());
        drop(node);
        let to = broadcasts(self.0.discovery_port);
        for group in groups {
            let pkt = pack(BEACON, &group, &hello)?;
            for to in &to {
                let _ = udp.send_to(&pkt, to).await;
            }
        }
        Ok(())
    }

    fn hello(&self, n: &Node) -> Hello {
        Hello::new(public_id(&n.secret), n.port, self.0.hooks.name.clone())
    }

    /// Beacons and join requests on the discovery port.
    async fn listen(&self, udp: Arc<UdpSocket>) {
        let mut buf = vec![0u8; 4096];
        loop {
            let Ok((n, from)) = udp.recv_from(&mut buf).await else {
                tokio::time::sleep(Duration::from_millis(200)).await;
                continue;
            };
            if let Some(reply) = self.on_packet(&buf[..n], from).await {
                let _ = udp.send_to(&reply, from).await;
            }
        }
    }

    async fn on_packet(&self, data: &[u8], from: SocketAddr) -> Option<Vec<u8>> {
        if !private_peer(from.ip()) {
            return None;
        }
        if data.starts_with(BEACON) {
            self.on_beacon(data, from).await;
            None
        } else if data.starts_with(JOIN) || data.starts_with(JOIN2) {
            self.on_join(data, from).await
        } else {
            None
        }
    }

    async fn on_beacon(&self, data: &[u8], from: SocketAddr) {
        let Ok(groups) = self.groups() else { return };
        let Some(h) = groups.iter().find_map(|g| unpack::<Hello>(BEACON, g, data)) else {
            return;
        };
        let trust = h.trust(from.ip());
        if trust == Trust::Forged || key_id(&h.id).is_err() || self.is_me(&h.id) {
            return;
        }
        let addr = SocketAddr::new(from.ip(), h.port);
        let name = clean_name(&h.name);
        let Ok(standing) = self.0.db.with(|c, _, _| book::standing(c, &h.id)) else {
            return;
        };
        match standing {
            Standing::Allowed => self.heard(&h, &name, addr, trust),
            // It holds the group key, which proves only that it once was in the group: the person decides.
            Standing::Unknown => {
                if let Ok(mut r) = self.0.requests.lock() {
                    r.note(&h.id, name, addr, trust == Trust::Unsigned, Instant::now());
                }
            }
            Standing::Removed | Standing::Refused => {}
        }
    }

    fn is_me(&self, id: &str) -> bool {
        self.keys()
            .is_ok_and(|(secret, ..)| public_id(&secret) == id)
    }

    /// A computer that is let in announced where it is now.
    fn heard(&self, h: &Hello, name: &str, addr: SocketAddr, trust: Trust) {
        let known = self.known().unwrap_or_default();
        let Some(p) = known.into_iter().find(|p| p.id == h.id) else {
            return;
        };
        // A computer that signs its beacons does not stop doing so: an unsigned one is somebody else's or a recording.
        if p.signed && trust != Trust::Signed {
            return;
        }
        if let Ok(mut seen) = self.0.seen.lock() {
            let replay = seen.get(&h.id).is_some_and(|s| {
                trust == Trust::Signed && h.at <= s.stamp && s.at.elapsed() < AWAY_AFTER
            });
            if replay {
                return;
            }
            let at = Instant::now();
            let stamp = h.at;
            seen.insert(h.id.clone(), Seen { addr, at, stamp });
        }
        let _ = self.0.db.with(|c, _, _| match trust {
            Trust::Signed => book::heard(c, &p, name, h.port),
            _ => book::first_port(c, &p.id, h.port),
        });
    }

    /// Let in a computer that asked. It has to be allowed on that computer too, unless it runs an older version.
    pub async fn allow(&self, id: &str) -> AppResult<()> {
        let r = self.answer_request(id)?;
        self.0
            .db
            .with(|c, _, _| book::add(c, &r.id, &r.name, r.addr.port(), None))?;
        self.mark_seen(&r.id, r.addr);
        self.refresh().await
    }

    /// Refuse a computer that asked: this key does not ask here again.
    pub fn refuse(&self, id: &str) -> AppResult<()> {
        let r = self.answer_request(id)?;
        self.0.db.with(|c, _, _| book::refuse(c, &r.id, &r.name))
    }

    fn answer_request(&self, id: &str) -> AppResult<requests::Request> {
        let taken = self.0.requests.lock().map_err(other)?.take(id);
        taken.ok_or_else(|| AppError::Invalid(crate::tr!(PeerRequestGone)))
    }

    /// Whether this computer's own key was removed, and on which computer.
    fn removed_here(&self) -> AppResult<Option<String>> {
        let id = public_id(&self.keys()?.0);
        let all = self
            .0
            .db
            .with(|c, _, _| revocations::revoked(c, Kind::Peer))?;
        Ok(all.into_iter().find(|r| r.key == id).map(|r| r.by))
    }

    /// Take a new key: the old one was removed and never works again.
    async fn new_key(&self) -> AppResult<()> {
        self.0.db.with(|c, _, _| agent_keys::set(c, SECRET, None))?;
        self.ensure().await?;
        Ok(())
    }

    /// Ready to connect a computer with a code: running, and with a key that others will accept.
    async fn ready_to_pair(&self) -> AppResult<()> {
        if !self.ensure().await? {
            return Err(AppError::Invalid(crate::tr!(PeerTurnOnFirst)));
        }
        if self.removed_here()?.is_some() {
            self.new_key().await?;
        }
        Ok(())
    }

    /// Show a join code on this computer for ten minutes.
    pub async fn pair_start(&self) -> AppResult<String> {
        self.ready_to_pair().await?;
        self.0.pairing.lock().map_err(other)?.open(Instant::now())
    }

    /// Hide the code, or what was said about the last one.
    pub fn pair_cancel(&self) {
        if let Ok(mut p) = self.0.pairing.lock() {
            *p = Pairing::default();
        }
    }

    async fn on_join(&self, data: &[u8], from: SocketAddr) -> Option<Vec<u8>> {
        let now = Instant::now();
        let knock = {
            let mut p = self.0.pairing.lock().ok()?;
            if let Some(reply) = p.repeat(data, now) {
                return Some(reply);
            }
            p.knock(data, now)?
        };
        let h = &knock.hello;
        key_id(&h.id).ok()?;
        if self.is_me(&h.id) {
            return None;
        }
        let name = clean_name(&h.name);
        let standing = self.0.db.with(|c, _, _| book::standing(c, &h.id)).ok()?;
        if standing == Standing::Removed {
            // The code stays valid: the computer comes again with a new key. An older version cannot do that.
            if knock.is_old() {
                self.0.pairing.lock().ok()?.outdated = Some(name);
            }
            return knock.reply(&Answer::NewKey);
        }
        let (secret, group, _) = self.keys().ok()?;
        let port = self.0.node.lock().await.as_ref().map(|n| n.port)?;
        let reply = knock.reply(&Answer::Welcome(Welcome {
            id: public_id(&secret),
            port,
            name: self.0.hooks.name.clone(),
            group: crypto::to_hex(&group),
        }))?;
        self.0
            .db
            .with(|c, _, _| book::add(c, &h.id, &name, h.port, None))
            .ok()?;
        self.0.pairing.lock().ok()?.done(&knock, &reply, now);
        let _ = self.0.requests.lock().map(|mut r| r.take(&h.id));
        self.mark_seen(&h.id, SocketAddr::new(from.ip(), h.port));
        self.refresh().await.ok()?;
        (self.0.hooks.changed)();
        Some(reply)
    }

    /// Join the computer showing `code`: found on the network, or at `addr` (its address in the person's VPN). This
    /// computer takes that computer's group key. Returns the other computer's name.
    pub async fn pair_join(&self, code: &str, addr: Option<&str>) -> AppResult<String> {
        self.ready_to_pair().await?;
        let key = code_key(code)?;
        let targets = match addr.map(str::trim).filter(|a| !a.is_empty()) {
            Some(a) => {
                let a = parse_addr(a, self.0.discovery_port)?;
                // The address shown on the other computer has the port of its conversations; codes are answered on the
                // discovery port.
                let mut t = vec![SocketAddr::new(a.ip(), self.0.discovery_port)];
                if !t.contains(&a) {
                    t.push(a);
                }
                t
            }
            None => broadcasts(self.0.discovery_port),
        };
        let typed = addr.is_some_and(|a| !a.trim().is_empty());
        let udp = UdpSocket::bind(SocketAddr::from(([0, 0, 0, 0], 0)))
            .await
            .map_err(other)?;
        let _ = udp.set_broadcast(true);
        let mut attempt = self.attempt(&key).await?;
        let mut renewed = false;
        let start = Instant::now();
        let deadline = start + JOIN_WAIT;
        let mut buf = vec![0u8; 4096];
        let mut next_send = start;
        while Instant::now() < deadline {
            if Instant::now() >= next_send {
                for t in &targets {
                    let _ = udp.send_to(&attempt.request, t).await;
                    if start.elapsed() >= OLD_JOIN_AFTER {
                        let _ = udp.send_to(&attempt.old_request, t).await;
                    }
                }
                next_send = Instant::now() + Duration::from_secs(2);
            }
            let wait = next_send
                .min(deadline)
                .saturating_duration_since(Instant::now());
            let Ok(Ok((n, from))) = tokio::time::timeout(wait, udp.recv_from(&mut buf)).await
            else {
                continue;
            };
            if !private_peer(from.ip()) {
                continue;
            }
            match attempt.read(&buf[..n]) {
                Some(Answer::Welcome(w)) => {
                    if let Some(name) = self.welcomed(&w, from.ip(), typed).await? {
                        return Ok(name);
                    }
                }
                Some(Answer::NewKey) if !renewed => {
                    renewed = true;
                    self.new_key().await?;
                    attempt = self.attempt(&key).await?;
                    next_send = Instant::now();
                }
                _ => {}
            }
        }
        Err(AppError::Invalid(crate::tr!(PeerJoinNoAnswer)))
    }

    async fn attempt(&self, key: &zeroize::Zeroizing<[u8; crypto::KEY_LEN]>) -> AppResult<Attempt> {
        let node = self.0.node.lock().await;
        let n = node.as_ref().ok_or_else(|| other("not running"))?;
        Attempt::new(key.clone(), self.hello(n))
    }

    /// The computer that shows the code answered. `None` if the answer makes no sense.
    async fn welcomed(&self, w: &Welcome, ip: IpAddr, typed: bool) -> AppResult<Option<String>> {
        let (Some(group), Ok(_)) = (hex32(&w.group), key_id(&w.id)) else {
            return Ok(None);
        };
        let reach = SocketAddr::new(ip, w.port);
        let addr = typed.then(|| reach.to_string());
        let name = clean_name(&w.name);
        self.0.db.with(|c, _, _| {
            if book::standing(c, &w.id)? == Standing::Removed {
                return Err(AppError::Conflict(crate::tr!(PeerWasRemoved)));
            }
            agent_keys::set(c, GROUP, Some(&crypto::to_hex(&group)))?;
            book::add(c, &w.id, &name, w.port, addr.as_deref())
        })?;
        self.mark_seen(&w.id, reach);
        self.refresh().await?;
        (self.0.hooks.changed)();
        Ok(Some(name))
    }

    /// Forget a computer: it is cut off at once, here and (as they learn of it) on the person's other computers. Its key
    /// never works again; a new code lets the computer back in with a new one. Conversations it has already got stay
    /// with it.
    pub async fn forget(&self, id: &str) -> AppResult<()> {
        self.0
            .db
            .with(|c, _, _| book::remove(c, id, &self.0.hooks.name))?;
        self.refresh().await
    }

    /// Set or clear the address of a computer in the person's VPN.
    pub fn set_addr(&self, id: &str, addr: &str) -> AppResult<()> {
        if !addr.trim().is_empty() {
            let known = self.known()?.into_iter().find(|p| p.id == id);
            let port = known.map_or(0, |p| p.port);
            if parse_addr(addr, port)?.port() == 0 {
                return Err(AppError::Invalid(crate::tr!(PeerNeedsPort)));
            }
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
        let rows = self.known()?;
        let seen = self.0.seen.lock().map_err(other)?;
        let peers = rows
            .into_iter()
            .map(|p| PeerView {
                online: seen.get(&p.id).is_some_and(|s| s.at.elapsed() < AWAY_AFTER),
                id: p.id,
                name: p.name,
                addr: p.addr,
                last_sync: p.last_sync,
            })
            .collect();
        drop(seen);
        let requests = self
            .0
            .requests
            .lock()
            .map_err(other)?
            .list(Instant::now())
            .iter()
            .map(|r| RequestView {
                id: r.id.clone(),
                name: r.name.clone(),
                key: short_key(&r.id),
                addr: r.addr.ip().to_string(),
                old: r.old,
            })
            .collect();
        let removed = self.0.db.with(|c, _, _| book::removed(c, SHOWN_REMOVED))?;
        let pairing = self.0.pairing.lock().map_err(other)?;
        Ok(View {
            on: on && running,
            discovery,
            addresses,
            key: short_key(&public_id(&self.keys()?.0)),
            peers,
            requests,
            removed,
            removed_here: self.removed_here()?,
            code: pairing.code(Instant::now()),
            code_guessed: pairing.guessed,
            outdated: pairing.outdated.clone(),
        })
    }

    /// The computer was reached at `addr` just now.
    fn mark_seen(&self, id: &str, addr: SocketAddr) {
        if let Ok(mut seen) = self.0.seen.lock() {
            let at = Instant::now();
            seen.entry(id.to_string())
                .and_modify(|s| (s.addr, s.at) = (addr, at))
                .or_insert(Seen { addr, at, stamp: 0 });
        }
    }

    /// Take in removals another computer knows of. [`Self::follow_revocations`] then applies them.
    fn learn(&self, peer: &str, revoked: &[Entry]) -> AppResult<()> {
        if !revoked.is_empty() {
            self.with_peer(peer, |c| revocations::merge(c, revoked))?;
        }
        Ok(())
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
        let revoked = self.with_peer(id, revocations::all)?;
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
            revoked: their_revoked,
        } = ask(Req::Inv { busy, revoked }).await?
        else {
            return Err(other("unexpected answer"));
        };
        self.learn(id, &their_revoked)?;
        if let Some(a) = addrs.first() {
            self.mark_seen(id, *a);
        }
        if let Ok(mut b) = self.0.remote_busy.lock() {
            b.insert(id.to_string(), their_busy.into_iter().collect());
        }
        let mine = self.with_peer(id, conv::inventory)?;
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
                    changed |= self.with_peer(id, |db| conv::merge(db, &c, &busy))?;
                }
            }
        }
        for chunk in give.chunks(16) {
            let convs = self.with_peer(id, |c| {
                chunk
                    .iter()
                    .filter_map(|id| conv::full(c, id).transpose())
                    .collect::<AppResult<Vec<_>>>()
            })?;
            ask(Req::Put { convs }).await?;
        }
        self.with_peer(id, |c| {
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
            Req::Inv { busy, revoked } => {
                self.learn(peer, &revoked)?;
                if let Ok(mut b) = self.0.remote_busy.lock() {
                    b.insert(peer.to_string(), busy.into_iter().collect());
                }
                if let Ok(mut seen) = self.0.seen.lock()
                    && let Some(s) = seen.get_mut(peer)
                {
                    s.at = Instant::now();
                }
                Resp::Inv {
                    inv: self.with_peer(peer, conv::inventory)?,
                    busy: (self.0.hooks.busy)().into_iter().collect(),
                    revoked: self.with_peer(peer, revocations::all)?,
                }
            }
            Req::Get { ids } => Resp::Convs {
                convs: self.with_peer(peer, |c| {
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
                    changed |= self.with_peer(peer, |db| conv::merge(db, c, &busy))?;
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
        if let Some(n) = self.0.node.lock().await.take() {
            n.stop().await;
        }
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod trust_tests;
