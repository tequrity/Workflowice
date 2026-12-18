//! Server HTTP interface. Change batches and files are opaque encrypted bytes.
//!
//! The `pull` response is binary so large volumes aren't inflated by base64: `WFS1`, then frames
//! `[kind: u8][seq: i64 BE][length: u32 BE][bytes]`, where kind 1 is a snapshot, 2 a change batch.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use axum::extract::{ConnectInfo, DefaultBodyLimit, FromRequestParts, Path, Query, Request, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Extension, Json, Router};
use futures_util::StreamExt;
use futures_util::stream::{self, Stream};
use serde::Deserialize;
use serde_json::json;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, broadcast};

use crate::store::{self, Auth, Error, Store};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Largest change batch and file chunk.
pub const MAX_PUSH: usize = 32 * 1024 * 1024;
pub const MAX_CHUNK: usize = 5 * 1024 * 1024;
/// How many addresses the attempt limiter remembers before purging stale ones.
const MAX_TRACKED_IPS: usize = 4096;

pub const MAX_SNAPSHOT: usize = 512 * 1024 * 1024;
/// Largest body on every other route: pairing and claim requests are a few hundred bytes of JSON, and anyone may send
/// them.
pub const MAX_SMALL: usize = 16 * 1024;

const MIB: usize = 1024 * 1024;
/// How much memory request bodies may take at once, however many requests arrive in parallel. Snapshots have their own
/// share, so one slow large snapshot doesn't hold up everybody's changes and files.
const SNAPSHOT_MEMORY: usize = MAX_SNAPSHOT;
const UPLOAD_MEMORY: usize = 128 * MIB;
/// How long a request waits for its share of that memory before "busy, try later" (less than the clients' timeouts).
const MEMORY_WAIT: Duration = Duration::from_secs(30);
/// A body with no new bytes for this long is abandoned: a dead connection must not keep its share of memory.
const BODY_IDLE: Duration = Duration::from_secs(60);
const PULL_BYTES: usize = 8 * 1024 * 1024;
/// How many code attempts per minute from one address.
const CODE_TRIES_PER_MIN: u32 = 20;

#[derive(Clone)]
pub struct App {
    pub store: Arc<Mutex<Store>>,
    pub news: broadcast::Sender<(String, i64)>,
    tries: Arc<Mutex<HashMap<IpAddr, (Instant, u32)>>>,
    /// Folder with the phone app (`android.apk` + `android.json`, format — [`crate::apps`]): on the server it's
    /// filled by `./Workflowice.sh android publish`, on the PC node by "Phone updates" in the serving card.
    apps: Option<PathBuf>,
    /// Whose X-Real-IP / X-Forwarded-For headers to trust (the proxy's only).
    trust: TrustProxy,
    /// The desktop app's embedded node: its addresses for devices (`/v1/hub`). `Some` — node mode.
    hub: Option<Arc<RwLock<Vec<String>>>>,
    /// Server name from the connection string (`WFS_DOMAIN`). Behind a proxy the Host header is the container's
    /// internal address, so the update file URL is built from this name.
    domain: Option<String>,
    snapshots: Memory,
    uploads: Memory,
    /// The direct path (iroh), if this node offers it.
    direct: Option<Direct>,
}

/// The direct path of this node: who may use it and what devices need to reach it.
#[derive(Clone)]
pub struct Direct {
    pub allow: workflowice_direct::Allow,
    /// The node's key.
    pub node: String,
    /// `none`, `public` or the URL of an own relay.
    pub relay: String,
    /// Addresses where devices may find the node without a relay (its own and `WFS_DIRECT_ADDRS`).
    pub addrs: Vec<String>,
}

impl App {
    pub fn new(store: Store) -> Self {
        let (news, _) = broadcast::channel(256);
        Self {
            store: Arc::new(Mutex::new(store)),
            news,
            tries: Default::default(),
            apps: None,
            trust: TrustProxy::Nobody,
            hub: None,
            domain: None,
            snapshots: Memory::new(SNAPSHOT_MEMORY),
            uploads: Memory::new(UPLOAD_MEMORY),
            direct: None,
        }
    }

    /// Offer the direct path; the allow list is filled from the database at once.
    pub fn with_direct(mut self, d: Direct) -> Self {
        self.direct = Some(d);
        self.refresh_direct();
        self
    }

    /// Bring the allow list in line with the database (after a key is added, a device revoked or a vault erased; and
    /// on a timer, for revokes made by the admin command in another process). The list is written while the store is
    /// still locked, so a slower refresh can never put back a key that a newer one has already removed.
    pub fn refresh_direct(&self) {
        let Some(d) = &self.direct else { return };
        let Ok(s) = self.store.lock() else { return };
        let Ok(keys) = s.direct_keys() else { return };
        d.allow.set(
            keys.iter()
                .filter_map(|k| workflowice_direct::key_id(k).ok()),
        );
    }

    /// Embedded node mode (the PC serves sync). Only private networks and tunnels are accepted, judged by the
    /// connection address (address headers aren't trusted). There is no `/v1/claim`: the first device is the PC itself,
    /// registered directly via [`Store`]. `/v1/hub` gives linked devices the node's current addresses. The node serves
    /// the phone APK the same way as the server, if a folder is set via [`App::with_apps`].
    pub fn with_hub(mut self, addrs: Arc<RwLock<Vec<String>>>) -> Self {
        self.hub = Some(addrs);
        self.trust = TrustProxy::Nobody;
        self
    }

    pub fn with_apps(mut self, dir: PathBuf) -> Self {
        self.apps = Some(dir);
        self
    }

    pub fn with_domain(mut self, domain: Option<String>) -> Self {
        self.domain = domain.filter(|d| !d.is_empty() && !d.contains('/'));
        self
    }

    pub fn with_trust(mut self, trust: TrustProxy) -> Self {
        self.trust = trust;
        self
    }

    async fn db<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut Store) -> store::Res<T> + Send + 'static,
    ) -> Result<T, ApiError> {
        let s = self.store.clone();
        tokio::task::spawn_blocking(move || {
            let mut g = s.lock().map_err(|_| ApiError::Internal)?;
            f(&mut g).map_err(ApiError::from)
        })
        .await
        .map_err(|_| ApiError::Internal)?
    }

    fn limit(&self, ip: Option<IpAddr>) -> Result<(), ApiError> {
        let ip = ip.unwrap_or(IpAddr::from([0, 0, 0, 0]));
        let mut t = self.tries.lock().map_err(|_| ApiError::Internal)?;
        // Entries older than a minute no longer limit anything — purge them so iterating thousands of addresses (IPv6
        // behind a proxy) doesn't clog a small server's memory.
        if t.len() >= MAX_TRACKED_IPS {
            t.retain(|_, (since, _)| since.elapsed() <= Duration::from_secs(60));
        }
        let e = t.entry(ip).or_insert((Instant::now(), 0));
        if e.0.elapsed() > Duration::from_secs(60) {
            *e = (Instant::now(), 0);
        }
        e.1 += 1;
        if e.1 > CODE_TRIES_PER_MIN {
            return Err(ApiError::TooMany);
        }
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn tracked_ips(&self) -> usize {
        self.tries.lock().unwrap().len()
    }

    /// For tests: all entries are two minutes old.
    #[cfg(test)]
    pub(crate) fn age_tries(&self) {
        let old = Instant::now() - Duration::from_secs(120);
        for v in self.tries.lock().unwrap().values_mut() {
            v.0 = old;
        }
    }

    #[cfg(test)]
    pub(crate) fn try_code(&self, ip: IpAddr) -> bool {
        self.limit(Some(ip)).is_ok()
    }

    #[cfg(test)]
    pub(crate) fn with_upload_memory(
        mut self,
        bytes: usize,
        wait: Duration,
        idle: Duration,
    ) -> Self {
        self.uploads = Memory {
            wait,
            idle,
            ..Memory::new(bytes)
        };
        self
    }

    async fn auth(&self, h: &HeaderMap) -> Result<Auth, ApiError> {
        let token = h
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .map(str::to_string)
            .ok_or(ApiError::Denied)?;
        self.db(move |s| s.auth(&token)).await
    }
}

/// The linked device a request comes from. Reads the headers only, and goes before anything that reads the body, so a
/// stranger's request is refused without taking its body into memory.
struct Device(Auth);

impl FromRequestParts<App> for Device {
    type Rejection = ApiError;

    async fn from_request_parts(p: &mut Parts, app: &App) -> Result<Self, ApiError> {
        app.auth(&p.headers).await.map(Device)
    }
}

/// Memory shared by the bodies being received, counted in MiB.
#[derive(Clone)]
struct Memory {
    free: Arc<Semaphore>,
    wait: Duration,
    idle: Duration,
}

/// A received body; its share of memory is returned when the body is dropped (after it's written to the database).
struct Upload {
    data: Vec<u8>,
    _share: OwnedSemaphorePermit,
}

impl Memory {
    fn new(bytes: usize) -> Self {
        Self {
            free: Arc::new(Semaphore::new(bytes / MIB)),
            wait: MEMORY_WAIT,
            idle: BODY_IDLE,
        }
    }

    /// Read a body of at most `max` bytes. A declared larger one is refused unread; a body of undeclared length
    /// reserves the maximum.
    async fn receive(&self, req: Request, max: usize) -> Result<Upload, ApiError> {
        let declared = match req.headers().get("content-length") {
            Some(v) => v
                .to_str()
                .ok()
                .and_then(|v| v.parse::<u64>().ok())
                .ok_or(ApiError::Invalid("invalid content length"))?,
            None => max as u64,
        };
        if declared > max as u64 {
            return Err(ApiError::TooLarge);
        }
        let len = declared as usize;
        let share = self
            .free
            .clone()
            .acquire_many_owned(len.div_ceil(MIB).max(1) as u32);
        let share = tokio::time::timeout(self.wait, share)
            .await
            .map_err(|_| ApiError::Busy)?
            .map_err(|_| ApiError::Internal)?;
        let mut data = Vec::new();
        let mut body = req.into_body().into_data_stream();
        while let Some(chunk) = tokio::time::timeout(self.idle, body.next())
            .await
            .map_err(|_| ApiError::Stalled)?
        {
            let chunk = chunk.map_err(|_| ApiError::Invalid("the request was cut off"))?;
            if data.len() + chunk.len() > len {
                return Err(ApiError::TooLarge);
            }
            data.extend_from_slice(&chunk);
        }
        Ok(Upload {
            data,
            _share: share,
        })
    }
}

#[derive(Debug)]
pub enum ApiError {
    Denied,
    NotFound,
    Gone,
    Invalid(&'static str),
    Full,
    TooMany,
    TooLarge,
    /// Other uploads took all the memory for bodies.
    Busy,
    /// The body stopped arriving.
    Stalled,
    Internal,
}

impl From<Error> for ApiError {
    fn from(e: Error) -> Self {
        match e {
            Error::Denied => ApiError::Denied,
            Error::NotFound => ApiError::NotFound,
            Error::Gone => ApiError::Gone,
            Error::Invalid(m) => ApiError::Invalid(m),
            Error::Full => ApiError::Full,
            Error::Db(e) => {
                log::error!("server database: {e}");
                ApiError::Internal
            }
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (code, id, msg) = match self {
            ApiError::Denied => (
                StatusCode::UNAUTHORIZED,
                "denied",
                "The device is not linked or was revoked",
            ),
            ApiError::NotFound => (StatusCode::NOT_FOUND, "not_found", "Not found"),
            ApiError::Gone => (
                StatusCode::GONE,
                "gone",
                "The code was already used or has expired",
            ),
            ApiError::Invalid(m) => (StatusCode::BAD_REQUEST, "invalid", m),
            ApiError::Full => (
                StatusCode::INSUFFICIENT_STORAGE,
                "full",
                "The server is out of space for this vault",
            ),
            ApiError::TooMany => (
                StatusCode::TOO_MANY_REQUESTS,
                "too_many",
                "Too many attempts, wait a minute",
            ),
            ApiError::TooLarge => (
                StatusCode::PAYLOAD_TOO_LARGE,
                "too_large",
                "The request is too large",
            ),
            ApiError::Busy => (
                StatusCode::SERVICE_UNAVAILABLE,
                "busy",
                "The server is busy with other uploads, try again later",
            ),
            ApiError::Stalled => (
                StatusCode::REQUEST_TIMEOUT,
                "stalled",
                "The upload stopped arriving",
            ),
            ApiError::Internal => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal",
                "Server error",
            ),
        };
        (code, Json(json!({ "code": id, "message": msg }))).into_response()
    }
}

/// Who may name the client address via a header (`WFS_TRUST_PROXY`).
#[derive(Clone, Debug, Default, PartialEq)]
pub enum TrustProxy {
    /// The server listens directly: headers are written by the client itself, the address comes only from the
    /// connection.
    #[default]
    Nobody,
    /// Anyone who reached the server: a container without published ports, reachable only by the proxy.
    Any,
    /// Only these addresses (a proxy on another machine).
    Only(Vec<IpAddr>),
}

impl TrustProxy {
    /// Empty or `0` — nobody; `1` or `*` — anyone; otherwise comma-separated addresses.
    pub fn parse(spec: &str) -> Self {
        match spec.trim() {
            "" | "0" => Self::Nobody,
            "1" | "*" => Self::Any,
            list => {
                let ips: Vec<IpAddr> = list
                    .split(',')
                    .filter_map(|a| {
                        let a = a.trim();
                        let ip = a.parse().ok();
                        if ip.is_none() && !a.is_empty() {
                            log::warn!("WFS_TRUST_PROXY: \"{a}\" is not an IP address, skipping");
                        }
                        ip
                    })
                    .collect();
                if ips.is_empty() {
                    Self::Nobody
                } else {
                    Self::Only(ips)
                }
            }
        }
    }

    fn trusts(&self, peer: IpAddr) -> bool {
        match self {
            Self::Nobody => false,
            Self::Any => true,
            Self::Only(ips) => ips.contains(&peer.to_canonical()),
        }
    }
}

/// Client address for attempt limiting. Headers are trusted only from a trusted proxy: nginx
/// overwrites X-Real-IP with its `$remote_addr`, while the left part of X-Forwarded-For comes from the client, so
/// only the last address is taken from it (appended by the proxy itself).
fn client_ip(h: &HeaderMap, peer: Option<IpAddr>, trust: &TrustProxy) -> Option<IpAddr> {
    let peer = peer.map(|p| p.to_canonical());
    if !peer.is_some_and(|p| trust.trusts(p)) {
        return peer;
    }
    let header = |name: &str, pick_last: bool| -> Option<IpAddr> {
        let v = h.get(name)?.to_str().ok()?;
        let part = if pick_last { v.rsplit(',').next()? } else { v };
        part.trim().parse().ok()
    };
    header("x-real-ip", false)
        .or_else(|| header("x-forwarded-for", true))
        .or(peer)
}

/// Connection address (present when the server is started with `into_make_service_with_connect_info`).
type Peer = Option<Extension<ConnectInfo<SocketAddr>>>;

fn peer_ip(p: &Peer) -> Option<IpAddr> {
    p.as_ref().map(|Extension(ConnectInfo(a))| a.ip())
}

fn valid_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 128 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

#[derive(Deserialize)]
struct ClaimReq {
    code: String,
    name: String,
}

#[derive(Deserialize)]
struct PairClaimReq {
    vault: String,
    secret: String,
    name: String,
}

#[derive(Deserialize)]
struct PullQ {
    #[serde(default)]
    after: i64,
}

#[derive(Deserialize)]
struct SnapQ {
    upto: i64,
}

/// Server CA root, served without a token: a device with the short QR isn't linked yet, and trusts the root only after
/// checking it against the fingerprint from the QR. The certificate is public.
async fn root_ca(State(app): State<App>) -> Result<Response, ApiError> {
    let dir = app.apps.clone().ok_or(ApiError::NotFound)?;
    let der = tokio::fs::read(dir.join(crate::apps::CA))
        .await
        .map_err(|_| ApiError::NotFound)?;
    Ok(([("content-type", "application/pkix-cert")], der).into_response())
}

async fn health() -> impl IntoResponse {
    Json(json!({ "ok": true, "version": VERSION, "time": store::now_ms() }))
}

/// Phone app updates: which version is on the server. Linked devices only. The server checks nothing in the APK:
/// Android itself won't install an update signed with a different key, and the phone checks the downloaded file's
/// SHA-256 against this descriptor.
async fn android_info(State(app): State<App>, _: Device) -> Result<Response, ApiError> {
    let dir = app.apps.clone().ok_or(ApiError::NotFound)?;
    let meta = tokio::fs::read(dir.join(crate::apps::META))
        .await
        .map_err(|_| ApiError::NotFound)?;
    let v: serde_json::Value = serde_json::from_slice(&meta).map_err(|_| ApiError::NotFound)?;
    Ok(Json(v).into_response())
}

async fn android_apk(
    State(app): State<App>,
    _: Device,
    h: HeaderMap,
) -> Result<Response, ApiError> {
    let dir = app.apps.clone().ok_or(ApiError::NotFound)?;
    stream_file(
        &dir.join(crate::apps::APK),
        "application/vnd.android.package-archive",
        &h,
    )
    .await
}

/// Desktop app updates in the Tauri updater format: `{version, url, signature}`; 204 ("no update") if nothing is
/// published. The client pins the root and addresses for exactly the server name from the connection string
/// (`WFS_DOMAIN`), so the file URL uses that name. Without it the URL falls back to Host, the name the device used;
/// behind a proxy Host is the container's internal address.
async fn desktop_info(
    State(app): State<App>,
    _: Device,
    Path(kind): Path<String>,
    h: HeaderMap,
) -> Result<Response, ApiError> {
    if crate::apps::desktop_files(&kind).is_none() {
        return Err(ApiError::NotFound);
    }
    let dir = app.apps.clone().ok_or(ApiError::NotFound)?;
    let Some(rel) = crate::apps::read_desktop(&dir, &kind) else {
        return Ok(StatusCode::NO_CONTENT.into_response());
    };
    let host = app.domain.as_deref().unwrap_or_else(|| {
        h.get("host")
            .and_then(|v| v.to_str().ok())
            .filter(|v| !v.is_empty() && !v.contains('/'))
            .unwrap_or("localhost")
    });
    Ok(Json(json!({
        "version": rel.version,
        "url": format!("https://{host}/v1/app/desktop/{kind}/file"),
        "signature": rel.signature,
        "notes": "",
    }))
    .into_response())
}

/// The package itself, streamed.
async fn desktop_file(
    State(app): State<App>,
    _: Device,
    Path(kind): Path<String>,
    h: HeaderMap,
) -> Result<Response, ApiError> {
    let (pkg, _) = crate::apps::desktop_files(&kind).ok_or(ApiError::NotFound)?;
    let dir = app.apps.clone().ok_or(ApiError::NotFound)?;
    stream_file(&dir.join(pkg), "application/octet-stream", &h).await
}

/// `Range: bytes=N-`, the only form the app uses to continue a broken download. Anything else gets the whole file.
fn resume_from(h: &HeaderMap, len: u64) -> Option<u64> {
    let from = h.get("range")?.to_str().ok()?;
    let from = from.strip_prefix("bytes=")?.strip_suffix('-')?;
    from.parse().ok().filter(|n| *n < len)
}

/// File streamed in 256 KB chunks: the app package (APK, AppImage over 100 MB) isn't held in memory.
async fn stream_file(
    path: &std::path::Path,
    content_type: &'static str,
    h: &HeaderMap,
) -> Result<Response, ApiError> {
    let mut file = tokio::fs::File::open(path)
        .await
        .map_err(|_| ApiError::NotFound)?;
    let len = file.metadata().await.map(|m| m.len()).ok();
    let from = len.and_then(|n| resume_from(h, n));
    if let Some(from) = from {
        use tokio::io::AsyncSeekExt;
        file.seek(std::io::SeekFrom::Start(from))
            .await
            .map_err(|_| ApiError::NotFound)?;
    }
    let stream = futures_util::stream::unfold(file, |mut f| async move {
        use tokio::io::AsyncReadExt;
        let mut buf = vec![0u8; 256 * 1024];
        match f.read(&mut buf).await {
            Ok(0) => None,
            Ok(n) => {
                buf.truncate(n);
                Some((Ok::<_, std::io::Error>(axum::body::Bytes::from(buf)), f))
            }
            Err(e) => Some((Err(e), f)),
        }
    });
    let mut r = (
        [("content-type", content_type)],
        axum::body::Body::from_stream(stream),
    )
        .into_response();
    if let Some(n) = len {
        r.headers_mut()
            .insert("content-length", (n - from.unwrap_or(0)).into());
        if let Some(from) = from
            && let Ok(v) = format!("bytes {from}-{}/{n}", n - 1).parse()
        {
            *r.status_mut() = StatusCode::PARTIAL_CONTENT;
            r.headers_mut().insert("content-range", v);
        }
    }
    Ok(r)
}

async fn claim(
    State(app): State<App>,
    peer: Peer,
    h: HeaderMap,
    Json(r): Json<ClaimReq>,
) -> Result<impl IntoResponse, ApiError> {
    app.limit(client_ip(&h, peer_ip(&peer), &app.trust))?;
    let j = app.db(move |s| s.claim(r.code.trim(), &r.name)).await?;
    log::info!("linked first device {} to vault {}", j.device, j.vault);
    Ok(Json(j))
}

async fn pair(State(app): State<App>, Device(a): Device) -> Result<impl IntoResponse, ApiError> {
    let secret = app.db(move |s| s.pair(&a, 5 * 60_000)).await?;
    Ok(Json(json!({ "secret": secret, "expiresIn": 300 })))
}

async fn pair_claim(
    State(app): State<App>,
    peer: Peer,
    h: HeaderMap,
    Json(r): Json<PairClaimReq>,
) -> Result<impl IntoResponse, ApiError> {
    app.limit(client_ip(&h, peer_ip(&peer), &app.trust))?;
    let j = app
        .db(move |s| s.pair_claim(&r.vault, r.secret.trim(), &r.name))
        .await?;
    log::info!("linked device {} to vault {}", j.device, j.vault);
    Ok(Json(j))
}

async fn devices(State(app): State<App>, Device(a): Device) -> Result<impl IntoResponse, ApiError> {
    let me = a.device.clone();
    let list = app.db(move |s| s.devices(&a)).await?;
    Ok(Json(json!({ "me": me, "devices": list })))
}

async fn revoke(
    State(app): State<App>,
    Device(a): Device,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, ApiError> {
    if !valid_id(&id) {
        return Err(ApiError::Invalid("invalid device id"));
    }
    app.db(move |s| s.revoke(&a, &id)).await?;
    app.refresh_direct();
    Ok(StatusCode::NO_CONTENT)
}

/// What a device needs to reach this node directly: its key and relay. 404 — the node has no direct path.
async fn direct_info(State(app): State<App>, _: Device) -> Result<impl IntoResponse, ApiError> {
    let d = app.direct.as_ref().ok_or(ApiError::NotFound)?;
    Ok(Json(
        json!({ "node": d.node, "relay": d.relay, "addrs": d.addrs }),
    ))
}

#[derive(Deserialize)]
struct DirectKey {
    key: String,
    /// The key's signature over this device and the key ([`workflowice_direct::proof_text`]): only the holder of the
    /// secret can register it, and only for itself.
    #[serde(default)]
    proof: String,
}

/// A device registers its key for the direct path (over the usual, authenticated path).
async fn direct_key(
    State(app): State<App>,
    Device(a): Device,
    Json(b): Json<DirectKey>,
) -> Result<impl IntoResponse, ApiError> {
    if app.direct.is_none() {
        return Err(ApiError::NotFound);
    }
    let key = workflowice_direct::key_id(&b.key)
        .map_err(|_| ApiError::Invalid("invalid key"))?
        .to_string();
    if !workflowice_direct::proof_ok(&key, &a.device, &b.proof) {
        return Err(ApiError::Invalid("invalid key proof"));
    }
    app.db(move |s| s.set_direct_key(&a, &key)).await?;
    app.refresh_direct();
    Ok(StatusCode::NO_CONTENT)
}

async fn push(
    State(app): State<App>,
    Device(a): Device,
    req: Request,
) -> Result<impl IntoResponse, ApiError> {
    let body = app.uploads.receive(req, MAX_PUSH).await?;
    let vault = a.vault.clone();
    let seq = app.db(move |s| s.push(&a, &body.data)).await?;
    let _ = app.news.send((vault, seq));
    Ok(Json(json!({ "seq": seq })))
}

async fn pull(
    State(app): State<App>,
    Device(a): Device,
    Query(q): Query<PullQ>,
) -> Result<Response, ApiError> {
    let p = app.db(move |s| s.pull(&a, q.after, PULL_BYTES)).await?;
    let mut out = Vec::with_capacity(4 + p.blobs.iter().map(|b| b.1.len() + 13).sum::<usize>());
    out.extend_from_slice(b"WFS1");
    let mut frame = |kind: u8, seq: i64, data: &[u8]| {
        out.push(kind);
        out.extend_from_slice(&seq.to_be_bytes());
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend_from_slice(data);
    };
    if let Some((seq, d)) = &p.snapshot {
        frame(1, *seq, d);
    }
    for (seq, d) in &p.blobs {
        frame(2, *seq, d);
    }
    let mut r = out.into_response();
    let hh = r.headers_mut();
    hh.insert(
        "content-type",
        HeaderValue::from_static("application/octet-stream"),
    );
    hh.insert("x-head", HeaderValue::from(p.head));
    hh.insert("x-log-bytes", HeaderValue::from(p.log_bytes));
    if let Ok(v) = HeaderValue::from_str(&p.epoch) {
        hh.insert("x-epoch", v);
    }
    Ok(r)
}

async fn snapshot(
    State(app): State<App>,
    Device(a): Device,
    Query(q): Query<SnapQ>,
    req: Request,
) -> Result<impl IntoResponse, ApiError> {
    let body = app.snapshots.receive(req, MAX_SNAPSHOT).await?;
    app.db(move |s| s.snapshot(&a, q.upto, &body.data)).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn put_file(
    State(app): State<App>,
    Device(a): Device,
    Path((fid, idx)): Path<(String, i64)>,
    req: Request,
) -> Result<impl IntoResponse, ApiError> {
    if !valid_id(&fid) || !(0..100_000).contains(&idx) {
        return Err(ApiError::Invalid("invalid file id"));
    }
    let body = app.uploads.receive(req, MAX_CHUNK).await?;
    app.db(move |s| s.put_file(&a, &fid, idx, &body.data))
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn get_file(
    State(app): State<App>,
    Device(a): Device,
    Path((fid, idx)): Path<(String, i64)>,
) -> Result<impl IntoResponse, ApiError> {
    if !valid_id(&fid) {
        return Err(ApiError::Invalid("invalid file id"));
    }
    let d = app.db(move |s| s.get_file(&a, &fid, idx)).await?;
    Ok(([("content-type", "application/octet-stream")], d))
}

async fn file_parts(
    State(app): State<App>,
    Device(a): Device,
    Path(fid): Path<String>,
) -> Result<impl IntoResponse, ApiError> {
    if !valid_id(&fid) {
        return Err(ApiError::Invalid("invalid file id"));
    }
    let parts = app.db(move |s| s.file_parts(&a, &fid)).await?;
    Ok(Json(json!({ "parts": parts })))
}

async fn delete_file(
    State(app): State<App>,
    Device(a): Device,
    Path(fid): Path<String>,
) -> Result<impl IntoResponse, ApiError> {
    if !valid_id(&fid) {
        return Err(ApiError::Invalid("invalid file id"));
    }
    app.db(move |s| s.delete_file(&a, &fid)).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn wipe(State(app): State<App>, Device(a): Device) -> Result<impl IntoResponse, ApiError> {
    log::info!(
        "vault {} wiped at the request of device {}",
        a.vault,
        a.device
    );
    app.db(move |s| s.wipe_vault(&a)).await?;
    app.refresh_direct();
    Ok(StatusCode::NO_CONTENT)
}

/// Live connection: the server sends the last batch number when there's something new, and the device then pulls the
/// changes.
async fn events(
    State(app): State<App>,
    Device(a): Device,
) -> Result<Sse<impl Stream<Item = Result<Event, std::convert::Infallible>>>, ApiError> {
    let vault = a.vault.clone();
    let head = app.db(move |s| s.head(&vault)).await?;
    let rx = app.news.subscribe();
    let first =
        stream::once(async move { Ok(Event::default().event("head").data(head.to_string())) });
    let rest = stream::unfold((rx, a.vault), |(mut rx, vault)| async move {
        loop {
            match rx.recv().await {
                Ok((v, seq)) if v == vault => {
                    return Some((
                        Ok(Event::default().event("head").data(seq.to_string())),
                        (rx, vault),
                    ));
                }
                Ok(_) => continue,
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    return Some((Ok(Event::default().event("head").data("0")), (rx, vault)));
                }
                Err(broadcast::error::RecvError::Closed) => return None,
            }
        }
    });
    Ok(Sse::new(first.chain(rest)).keep_alive(KeepAlive::new().interval(Duration::from_secs(25))))
}

/// Node addresses for an already linked device: the phone updates them locally, so a change of the PC's IP on the
/// network doesn't break the link.
async fn hub_info(State(app): State<App>, _: Device) -> Result<impl IntoResponse, ApiError> {
    let addrs = app
        .hub
        .as_ref()
        .and_then(|a| a.read().ok().map(|v| v.clone()))
        .unwrap_or_default();
    Ok(Json(json!({ "addrs": addrs })))
}

/// An address from a network the PC node accepts connections from: the PC itself, home and office networks (10/8,
/// 172.16/12, 192.168/16), tunnels (100.64/10: Tailscale and other CGNAT), link-local, IPv6 ULA (fc00::/7) and ::1. Not
/// public addresses: the PC node isn't for the internet.
pub fn private_peer(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || (o[0] == 100 && (o[1] & 0xc0) == 64)
        }
        IpAddr::V6(v6) => {
            let s = v6.segments()[0];
            v6.is_loopback() || (s & 0xfe00) == 0xfc00 || (s & 0xffc0) == 0xfe80
        }
    }
}

/// Node: only the connection address; X-Real-IP / X-Forwarded-For headers don't matter.
async fn private_only(req: axum::extract::Request, next: axum::middleware::Next) -> Response {
    let peer = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ConnectInfo(a)| a.ip());
    if peer.is_some_and(private_peer) {
        next.run(req).await
    } else {
        (
            StatusCode::FORBIDDEN,
            Json(json!({ "code": "forbidden", "message": "Only from the local network or a tunnel" })),
        )
            .into_response()
    }
}

async fn server_time(req: axum::extract::Request, next: axum::middleware::Next) -> Response {
    let mut r = next.run(req).await;
    r.headers_mut()
        .insert("x-server-time", HeaderValue::from(store::now_ms()));
    r.headers_mut()
        .insert("cache-control", HeaderValue::from_static("no-store"));
    r
}

pub fn router(app: App) -> Router {
    let hub = app.hub.is_some();
    let mut r = Router::new()
        .route("/v1/health", get(health))
        .route("/v1/ca", get(root_ca))
        .route("/v1/pair", post(pair))
        .route("/v1/pair/claim", post(pair_claim))
        .route("/v1/devices", get(devices))
        .route("/v1/devices/{id}", delete(revoke))
        .route("/v1/push", post(push))
        .route("/v1/pull", get(pull))
        .route("/v1/snapshot", post(snapshot))
        .route("/v1/files/{fid}", get(file_parts).delete(delete_file))
        .route("/v1/files/{fid}/{idx}", put(put_file).get(get_file))
        .route("/v1/vault", delete(wipe))
        .route("/v1/events", get(events))
        .route("/v1/direct", get(direct_info).put(direct_key));
    r = if hub {
        r.route("/v1/hub", get(hub_info))
    } else {
        r.route("/v1/claim", post(claim))
    };
    r = r
        .route("/v1/app/android", get(android_info))
        .route("/v1/app/android/apk", get(android_apk))
        .route("/v1/app/desktop/{kind}", get(desktop_info))
        .route("/v1/app/desktop/{kind}/file", get(desktop_file));
    r = r
        .layer(DefaultBodyLimit::max(MAX_SMALL))
        .layer(axum::middleware::from_fn(server_time));
    if hub {
        r = r.layer(axum::middleware::from_fn(private_only));
    }
    r.with_state(app)
}
