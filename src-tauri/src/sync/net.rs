//! Sync networking. HTTPS trusts only the CA root from the connection string / QR, and only for the server name; server
//! addresses come from the same string, so no DNS is needed.

use crate::tr;
use std::sync::Arc;
use std::time::Duration;

use futures_util::StreamExt;
use reqwest::{Client, Method, StatusCode};
use rustls::pki_types::CertificateDer;
use serde::Deserialize;
use serde_json::json;

use super::link::Server;
use crate::error::{AppError, AppResult};
use crate::fetch::{self, FetchError};

/// Why it failed — this determines what to show the user.
#[derive(Debug, Clone, PartialEq)]
pub enum NetError {
    /// The server is unreachable (no network, tunnel down, server off); sync retries later.
    Offline(crate::i18n::Text),
    /// The server certificate isn't signed by the root we trust: an impostor, or the server was reconfigured.
    Cert,
    /// The device was revoked or the vault wiped.
    Denied,
    /// The code was already used or has expired.
    Gone,
    /// The server ran out of space.
    Full,
    /// 404: no such thing on the server (or the server is older and doesn't know the route).
    NotFound,
    Other(crate::i18n::Text),
}

impl From<NetError> for AppError {
    fn from(e: NetError) -> Self {
        match e {
            NetError::Offline(m) => AppError::Offline(tr!(SyncServerOffline, m = m)),
            NetError::Cert => AppError::Conflict(tr!(ServerCertChanged)),
            NetError::Denied => AppError::Conflict(tr!(DeviceRevoked)),
            NetError::Gone => AppError::Invalid(tr!(InviteGone)),
            NetError::Full => AppError::Conflict(tr!(ServerFull)),
            NetError::NotFound => AppError::Other(tr!(ServerNotFound)),
            NetError::Other(m) => AppError::Other(m),
        }
    }
}

pub type NetResult<T> = Result<T, NetError>;

/// Server refusal in the user's language: the server sends a stable code with an English message
/// (`server/src/api.rs`). Known codes are translated here; the detail of an `invalid` refusal (internal, for
/// developers) is kept as is.
fn server_text(status: StatusCode, body: Option<&serde_json::Value>) -> crate::i18n::Text {
    let code = body.and_then(|v| v["code"].as_str()).unwrap_or("");
    let msg = body.and_then(|v| v["message"].as_str()).unwrap_or("");
    match code {
        "not_found" => tr!(ServerNotFound),
        "forbidden" => tr!(ServerForbidden),
        "internal" => tr!(ServerInternal),
        "too_many" => tr!(TooManyAttempts),
        "invalid" if !msg.is_empty() => tr!(ServerRejected, detail = msg),
        _ => tr!(ServerReplied, status = status),
    }
}

/// APK descriptor on the server: version, Android build number, size and SHA-256.
#[derive(Debug, Clone, PartialEq, Deserialize, serde::Serialize)]
pub struct AppRelease {
    pub version: String,
    pub code: u64,
    pub size: u64,
    pub sha256: String,
}

/// Desktop package descriptor in the Tauri updater format.
#[derive(Debug, Clone, PartialEq, Deserialize, serde::Serialize)]
pub struct DesktopRelease {
    pub version: String,
    pub url: String,
    pub signature: String,
}

#[derive(Debug, Deserialize)]
pub struct Joined {
    pub vault: String,
    pub device: String,
    pub token: String,
    #[serde(default)]
    pub fresh: bool,
}

#[derive(Debug, Clone, Deserialize, serde::Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub id: String,
    pub name: String,
    pub created_at: i64,
    pub seen_at: i64,
    pub revoked: bool,
}

#[derive(Debug, Default)]
pub struct Pulled {
    pub snapshot: Option<(i64, Vec<u8>)>,
    pub blobs: Vec<(i64, Vec<u8>)>,
    pub head: i64,
    pub log_bytes: i64,
    /// Server log epoch; `None` from servers before 0.48.0, which don't send it.
    pub epoch: Option<String>,
}

#[derive(Clone)]
pub struct Net {
    http: Client,
    server: Arc<Server>,
    base: String,
    token: Option<String>,
    /// Difference "server clock − ours" from the last response, ms.
    pub offset: Arc<std::sync::atomic::AtomicI64>,
}

fn classify(e: reqwest::Error) -> NetError {
    let mut src: Option<&dyn std::error::Error> = Some(&e);
    while let Some(s) = src {
        if let Some(r) = s.downcast_ref::<rustls::Error>()
            && matches!(r, rustls::Error::InvalidCertificate(_))
        {
            return NetError::Cert;
        }
        if s.to_string().contains("invalid peer certificate") {
            return NetError::Cert;
        }
        src = s.source();
    }
    if e.is_connect() || e.is_timeout() {
        return NetError::Offline(if e.is_timeout() {
            tr!(NetNoResponse)
        } else {
            tr!(NetNoConnection)
        });
    }
    NetError::Offline(e.to_string().into())
}

pub fn tls_config(ca_der: &[u8]) -> AppResult<rustls::ClientConfig> {
    let mut roots = rustls::RootCertStore::empty();
    roots
        .add(CertificateDer::from(ca_der.to_vec()))
        .map_err(|e| AppError::Invalid(tr!(LinkCaDamaged, e = e)))?;
    // ring rather than aws-lc: builds without cmake and C tooling for Windows and Android. ring has no post-quantum
    // key exchange — the data is encrypted with the vault key anyway (XChaCha20, symmetric), so traffic recorded
    // today won't be revealed even by a quantum computer.
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    Ok(rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| AppError::Other(format!("TLS: {e}").into()))?
        .with_root_certificates(roots)
        .with_no_client_auth())
}

/// Accepts any certificate. Used only to fetch the server root for the short QR (`fetch_root`), which is trusted only
/// after it is checked against the fingerprint from the QR. Handshake signatures are verified.
#[derive(Debug)]
struct AnyCert(Arc<rustls::crypto::CryptoProvider>);

impl rustls::client::danger::ServerCertVerifier for AnyCert {
    fn verify_server_cert(
        &self,
        _: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &rustls::pki_types::ServerName<'_>,
        _: &[u8],
        _: rustls::pki_types::UnixTime,
    ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        Ok(rustls::client::danger::ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        m: &[u8],
        c: &CertificateDer<'_>,
        d: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(m, c, d, &self.0.signature_verification_algorithms)
    }

    fn verify_tls13_signature(
        &self,
        m: &[u8],
        c: &CertificateDer<'_>,
        d: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(m, c, d, &self.0.signature_verification_algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

/// Fetches the server CA root for the short QR from `/v1/ca` and accepts it only if its SHA-256 matches the QR.
pub async fn fetch_root(server: &Server, fingerprint: &[u8]) -> AppResult<Vec<u8>> {
    use sha2::Digest;
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let tls = rustls::ClientConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()
        .map_err(|e| AppError::Other(format!("TLS: {e}").into()))?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(AnyCert(provider)))
        .with_no_client_auth();
    let http = Client::builder()
        .use_preconfigured_tls(tls)
        .resolve_to_addrs(&server.h, &server.addrs())
        .https_only(true)
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| AppError::Other(tr!(HttpClient, e = e)))?;
    let r = http
        .get(format!("https://{}/v1/ca", server.h))
        .send()
        .await
        .map_err(|e| AppError::Offline(e.to_string().into()))?;
    if !r.status().is_success() {
        return Err(AppError::Invalid(tr!(ServerTooOldForQr)));
    }
    let der = r
        .bytes()
        .await
        .map_err(|e| AppError::Offline(e.to_string().into()))?;
    if der.len() > 64 * 1024 || sha2::Sha256::digest(&der).as_slice() != fingerprint {
        return Err(AppError::Invalid(tr!(ServerCertQrMismatch)));
    }
    Ok(der.to_vec())
}

/// Probing a single address: what exactly is wrong when the source is unreachable.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(tag = "kind", content = "detail", rename_all = "camelCase")]
pub enum Probe {
    /// Responds, and the device is linked.
    Ok,
    /// The computer is reachable but nobody listens on the port: the app is closed, serving is off, the profile is
    /// locked or the port changed.
    Refused,
    /// Nobody answered: the PC is off or asleep, the phone is on another network, the tunnel is down, or a firewall
    /// silently drops.
    Timeout,
    /// No route to the address: no network, or it's an address on another network.
    Unreachable,
    /// A different certificate answers: the PC reissued it, or another program is at this address.
    Cert,
    /// The device was revoked or the vault wiped.
    Denied,
    /// The source sees us from outside a private network (the PC node only accepts local networks and tunnels).
    Forbidden,
    Other(String),
}

fn probe_error(e: &reqwest::Error) -> Probe {
    let mut src: Option<&dyn std::error::Error> = Some(e);
    while let Some(s) = src {
        if let Some(r) = s.downcast_ref::<rustls::Error>()
            && matches!(r, rustls::Error::InvalidCertificate(_))
        {
            return Probe::Cert;
        }
        if s.to_string().contains("invalid peer certificate") {
            return Probe::Cert;
        }
        if let Some(io) = s.downcast_ref::<std::io::Error>() {
            use std::io::ErrorKind as K;
            match io.kind() {
                K::ConnectionRefused => return Probe::Refused,
                K::TimedOut => return Probe::Timeout,
                K::NetworkUnreachable
                | K::HostUnreachable
                | K::NetworkDown
                | K::AddrNotAvailable => {
                    return Probe::Unreachable;
                }
                _ => {}
            }
        }
        src = s.source();
    }
    if e.is_timeout() {
        return Probe::Timeout;
    }
    Probe::Other(e.to_string())
}

fn client(server: &Server, connect: Duration) -> AppResult<Client> {
    configure(Client::builder(), server, connect)?
        .build()
        .map_err(|e| AppError::Other(tr!(HttpClient, e = e)))
}

/// Sync client settings: trust only the pinned root, use only the addresses from the connection string. The desktop
/// app's updater gets the same settings, to download the package over the same secure path.
pub fn configure(
    b: reqwest::ClientBuilder,
    server: &Server,
    connect: Duration,
) -> AppResult<reqwest::ClientBuilder> {
    Ok(b.use_preconfigured_tls(tls_config(&server.ca_der()?)?)
        .resolve_to_addrs(&server.h, &server.addrs())
        .https_only(true)
        .connect_timeout(connect)
        .pool_idle_timeout(Duration::from_secs(60))
        .user_agent(concat!("Workflowice/", env!("CARGO_PKG_VERSION"))))
}

/// Probes one source address: connection, certificate, and whether it lets us in (`/v1/hub`; a server without this
/// route answers 404, which also counts as reachable).
pub async fn probe(server: &Server, token: &str, addr: &str, timeout: Duration) -> Probe {
    let one = Server {
        a: vec![addr.to_string()],
        ..server.clone()
    };
    let http = match client(&one, timeout) {
        Ok(h) => h,
        Err(e) => return Probe::Other(e.to_string()),
    };
    let r = http
        .get(format!("https://{}/v1/hub", one.h))
        .bearer_auth(token)
        .timeout(timeout * 2)
        .send()
        .await;
    match r {
        Err(e) => probe_error(&e),
        Ok(r) => match r.status() {
            s if s.is_success() || s == StatusCode::NOT_FOUND => Probe::Ok,
            StatusCode::UNAUTHORIZED => Probe::Denied,
            StatusCode::FORBIDDEN => Probe::Forbidden,
            s => Probe::Other(tr!(ProbeResponse, status = s).to_string()),
        },
    }
}

impl Net {
    pub fn new(server: &Server, token: Option<String>) -> AppResult<Self> {
        let http = client(server, Duration::from_secs(5))?;
        Ok(Self {
            http,
            server: Arc::new(server.clone()),
            // No port in the URL: then each address from the connection string goes with its own port (a tunnel or
            // router port forwarding may have a different external port). A port in the URL would override them all.
            base: format!("https://{}", server.h),
            token,
            offset: Default::default(),
        })
    }

    pub fn with_token(&self, token: &str) -> Self {
        Self {
            token: Some(token.to_string()),
            ..self.clone()
        }
    }

    async fn send(
        &self,
        method: Method,
        path: &str,
        body: Option<reqwest::Body>,
        json_body: Option<serde_json::Value>,
        timeout: Duration,
    ) -> NetResult<reqwest::Response> {
        let mut rb = self
            .http
            .request(method, format!("{}{path}", self.base))
            .timeout(timeout);
        if let Some(t) = &self.token {
            rb = rb.bearer_auth(t);
        }
        let uploading = body.is_some();
        if let Some(b) = body {
            rb = rb
                .header("content-type", "application/octet-stream")
                .body(b);
        }
        if let Some(j) = json_body {
            rb = rb.json(&j);
        }
        let r = match rb.send().await {
            Ok(r) => r,
            Err(e) if uploading && !e.is_connect() && self.is_denied().await => {
                return Err(NetError::Denied);
            }
            Err(e) => return Err(classify(e)),
        };
        if let Some(t) = r
            .headers()
            .get("x-server-time")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse::<i64>().ok())
        {
            self.offset.store(
                t - crate::store::now_ms(),
                std::sync::atomic::Ordering::Relaxed,
            );
        }
        match r.status() {
            s if s.is_success() => Ok(r),
            StatusCode::UNAUTHORIZED => Err(NetError::Denied),
            StatusCode::GONE => Err(NetError::Gone),
            StatusCode::INSUFFICIENT_STORAGE => Err(NetError::Full),
            StatusCode::TOO_MANY_REQUESTS => Err(NetError::Other(tr!(TooManyAttempts))),
            StatusCode::NOT_FOUND => Err(NetError::NotFound),
            StatusCode::BAD_GATEWAY if uploading && self.is_denied().await => Err(NetError::Denied),
            s => {
                let v = r.json::<serde_json::Value>().await.ok();
                Err(NetError::Other(server_text(s, v.as_ref())))
            }
        }
    }

    /// Whether the server refuses this device. It refuses an upload without reading the body, so a large one may end
    /// as a broken connection (or the gateway's 502) before the refusal is seen; a request without a body tells.
    async fn is_denied(&self) -> bool {
        let mut rb = self
            .http
            .get(format!("{}/v1/devices", self.base))
            .timeout(Duration::from_secs(10));
        if let Some(t) = &self.token {
            rb = rb.bearer_auth(t);
        }
        rb.send()
            .await
            .is_ok_and(|r| r.status() == StatusCode::UNAUTHORIZED)
    }

    async fn json<T: for<'de> Deserialize<'de>>(
        &self,
        method: Method,
        path: &str,
        body: Option<serde_json::Value>,
    ) -> NetResult<T> {
        self.send(method, path, None, body, Duration::from_secs(20))
            .await?
            .json()
            .await
            .map_err(classify)
    }

    pub async fn health(&self) -> NetResult<()> {
        self.send(
            Method::GET,
            "/v1/health",
            None,
            None,
            Duration::from_secs(10),
        )
        .await
        .map(|_| ())
    }

    pub async fn claim(&self, code: &str, name: &str) -> NetResult<Joined> {
        self.json(
            Method::POST,
            "/v1/claim",
            Some(json!({ "code": code, "name": name })),
        )
        .await
    }

    pub async fn pair(&self) -> NetResult<String> {
        let v: serde_json::Value = self.json(Method::POST, "/v1/pair", Some(json!({}))).await?;
        v["secret"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| NetError::Other(tr!(ServerNoCode)))
    }

    pub async fn pair_claim(&self, vault: &str, secret: &str, name: &str) -> NetResult<Joined> {
        self.json(
            Method::POST,
            "/v1/pair/claim",
            Some(json!({ "vault": vault, "secret": secret, "name": name })),
        )
        .await
    }

    pub async fn devices(&self) -> NetResult<(String, Vec<Device>)> {
        #[derive(Deserialize)]
        struct R {
            me: String,
            devices: Vec<Device>,
        }
        let r: R = self.json(Method::GET, "/v1/devices", None).await?;
        Ok((r.me, r.devices))
    }

    pub async fn revoke(&self, id: &str) -> NetResult<()> {
        self.send(
            Method::DELETE,
            &format!("/v1/devices/{id}"),
            None,
            None,
            Duration::from_secs(20),
        )
        .await
        .map(|_| ())
    }

    pub async fn push(&self, data: Vec<u8>) -> NetResult<i64> {
        let r = self
            .send(
                Method::POST,
                "/v1/push",
                Some(data.into()),
                None,
                Duration::from_secs(120),
            )
            .await?;
        let v: serde_json::Value = r.json().await.map_err(classify)?;
        v["seq"]
            .as_i64()
            .ok_or_else(|| NetError::Other(tr!(ServerNoAck)))
    }

    pub async fn pull(&self, after: i64) -> NetResult<Pulled> {
        let r = self
            .send(
                Method::GET,
                &format!("/v1/pull?after={after}"),
                None,
                None,
                Duration::from_secs(300),
            )
            .await?;
        let num = |k: &str| {
            r.headers()
                .get(k)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse::<i64>().ok())
                .unwrap_or(0)
        };
        let (head, log_bytes) = (num("x-head"), num("x-log-bytes"));
        let epoch = r
            .headers()
            .get("x-epoch")
            .and_then(|v| v.to_str().ok())
            .filter(|v| !v.is_empty() && v.len() <= 64)
            .map(str::to_string);
        let body = r.bytes().await.map_err(classify)?;
        let mut p = parse_frames(&body).map_err(NetError::Other)?;
        p.head = head;
        p.log_bytes = log_bytes;
        p.epoch = epoch;
        Ok(p)
    }

    pub async fn snapshot(&self, upto: i64, data: Vec<u8>) -> NetResult<()> {
        self.send(
            Method::POST,
            &format!("/v1/snapshot?upto={upto}"),
            Some(data.into()),
            None,
            Duration::from_secs(600),
        )
        .await
        .map(|_| ())
    }

    pub async fn put_chunk(&self, fid: &str, idx: u32, data: Vec<u8>) -> NetResult<()> {
        self.send(
            Method::PUT,
            &format!("/v1/files/{fid}/{idx}"),
            Some(data.into()),
            None,
            Duration::from_secs(300),
        )
        .await
        .map(|_| ())
    }

    pub async fn get_chunk(&self, fid: &str, idx: u32) -> NetResult<Option<Vec<u8>>> {
        match self
            .send(
                Method::GET,
                &format!("/v1/files/{fid}/{idx}"),
                None,
                None,
                Duration::from_secs(300),
            )
            .await
        {
            Ok(r) => Ok(Some(
                read_capped(
                    r.bytes_stream().map(|c| c.map_err(classify)),
                    MAX_CHUNK_BODY,
                )
                .await?,
            )),
            Err(NetError::NotFound) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Which phone app version is on the server; `None` if nothing is published.
    pub async fn android_release(&self) -> NetResult<Option<AppRelease>> {
        match self.json(Method::GET, "/v1/app/android", None).await {
            Ok(v) => Ok(Some(v)),
            Err(NetError::NotFound) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// The desktop package of this kind on the server; `None` if nothing is published (204) or the server is older and
    /// doesn't know this route (404).
    pub async fn desktop_release(&self, kind: &str) -> NetResult<Option<DesktopRelease>> {
        let r = match self
            .send(
                Method::GET,
                &format!("/v1/app/desktop/{kind}"),
                None,
                None,
                Duration::from_secs(20),
            )
            .await
        {
            Ok(r) => r,
            Err(NetError::NotFound) => {
                return Ok(None);
            }
            Err(e) => return Err(e),
        };
        if r.status() == StatusCode::NO_CONTENT {
            return Ok(None);
        }
        r.json().await.map(Some).map_err(classify)
    }

    /// What the Tauri updater needs to go the same way: descriptor URL, token and a client with the
    /// pinned root and the addresses from the connection string.
    pub fn desktop_endpoint(&self, kind: &str) -> String {
        format!("{}/v1/app/desktop/{kind}", self.base)
    }

    pub fn token(&self) -> Option<&str> {
        self.token.as_deref()
    }

    /// Downloads an app package, continuing after a broken connection.
    async fn package(
        &self,
        path: &str,
        progress: impl FnMut(u64, Option<u64>),
    ) -> NetResult<Vec<u8>> {
        // Its own client: pings tell a dead connection from a slow one, and a retry must not get the dead one back.
        let http = fetch::watched(
            configure(Client::builder(), &self.server, Duration::from_secs(10))
                .map_err(|e| NetError::Other(e.to_string().into()))?,
        )
        .build()
        .map_err(|e| NetError::Other(tr!(HttpClient, e = e)))?;
        let get = || {
            let rb = http.get(format!("{}{path}", self.base));
            match &self.token {
                Some(t) => rb.bearer_auth(t),
                None => rb,
            }
        };
        fetch::resume(get, fetch::PAUSE, progress)
            .await
            .map_err(|e| match e {
                FetchError::Status(StatusCode::UNAUTHORIZED) => NetError::Denied,
                FetchError::Status(StatusCode::NOT_FOUND) => NetError::NotFound,
                FetchError::Net(e) if e.is_connect() => classify(e),
                e => NetError::Other(tr!(UpdateFailed, m = e)),
            })
    }

    pub async fn android_apk(&self, progress: impl FnMut(u64, Option<u64>)) -> NetResult<Vec<u8>> {
        self.package("/v1/app/android/apk", progress).await
    }

    pub async fn desktop_package(
        &self,
        kind: &str,
        progress: impl FnMut(u64, Option<u64>),
    ) -> NetResult<Vec<u8>> {
        self.package(&format!("/v1/app/desktop/{kind}/file"), progress)
            .await
    }

    /// The node's key, relay and addresses for the direct path; `None` — the node has none.
    pub async fn direct_info(&self) -> NetResult<Option<(String, String, Vec<String>)>> {
        #[derive(Deserialize)]
        struct R {
            node: String,
            relay: String,
            #[serde(default)]
            addrs: Vec<String>,
        }
        match self.json::<R>(Method::GET, "/v1/direct", None).await {
            Ok(r) => Ok(Some((r.node, r.relay, r.addrs))),
            Err(NetError::NotFound) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Register this device's key for the direct path.
    pub async fn direct_register(&self, key: &str, proof: &str) -> NetResult<()> {
        self.send(
            Method::PUT,
            "/v1/direct",
            None,
            Some(json!({ "key": key, "proof": proof })),
            Duration::from_secs(20),
        )
        .await
        .map(|_| ())
    }

    /// Current addresses of the PC node. A standalone server has no such route — `None`.
    pub async fn hub_addrs(&self) -> NetResult<Option<Vec<String>>> {
        #[derive(Deserialize)]
        struct R {
            addrs: Vec<String>,
        }
        match self.json::<R>(Method::GET, "/v1/hub", None).await {
            Ok(r) => Ok(Some(r.addrs)),
            Err(NetError::NotFound) => Ok(None),
            Err(e) => Err(e),
        }
    }

    pub async fn parts(&self, fid: &str) -> NetResult<Vec<u32>> {
        let v: serde_json::Value = self
            .json(Method::GET, &format!("/v1/files/{fid}"), None)
            .await?;
        Ok(v["parts"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_u64().map(|n| n as u32))
                    .collect()
            })
            .unwrap_or_default())
    }

    pub async fn delete_file(&self, fid: &str) -> NetResult<()> {
        self.send(
            Method::DELETE,
            &format!("/v1/files/{fid}"),
            None,
            None,
            Duration::from_secs(60),
        )
        .await
        .map(|_| ())
    }

    pub async fn wipe(&self) -> NetResult<()> {
        self.send(
            Method::DELETE,
            "/v1/vault",
            None,
            None,
            Duration::from_secs(60),
        )
        .await
        .map(|_| ())
    }

    /// Live connection: calls `on_head` with the last batch number whenever something new appears on the server.
    /// Returns when the connection drops.
    pub async fn events(&self, mut on_head: impl FnMut(i64)) -> NetResult<()> {
        let r = self
            .send(
                Method::GET,
                "/v1/events",
                None,
                None,
                Duration::from_secs(24 * 3600),
            )
            .await?;
        let mut stream = r.bytes_stream();
        let mut buf = String::new();
        let idle = Duration::from_secs(70); // the server sends a keep-alive every 25 s
        loop {
            let next = tokio::time::timeout(idle, stream.next())
                .await
                .map_err(|_| NetError::Offline(tr!(LiveConnectionSilent)))?;
            let Some(chunk) = next else { return Ok(()) };
            buf.push_str(&String::from_utf8_lossy(&chunk.map_err(classify)?));
            while let Some(end) = buf.find("\n\n") {
                let ev: String = buf.drain(..end + 2).collect();
                if let Some(seq) = ev
                    .lines()
                    .find_map(|l| l.strip_prefix("data:"))
                    .and_then(|d| d.trim().parse::<i64>().ok())
                {
                    on_head(seq);
                }
            }
        }
    }
}

/// Parsing a `pull` response: `WFS1` and frames `[kind u8][seq i64][length u32][bytes]`.
pub fn parse_frames(b: &[u8]) -> Result<Pulled, crate::i18n::Text> {
    if b.len() < 4 || &b[..4] != b"WFS1" {
        return Err(tr!(ServerBadFormat));
    }
    let mut p = Pulled::default();
    let mut i = 4;
    while i < b.len() {
        if i + 13 > b.len() {
            return Err(tr!(ServerTruncated));
        }
        let kind = b[i];
        let seq = i64::from_be_bytes(b[i + 1..i + 9].try_into().unwrap_or_default());
        let len = u32::from_be_bytes(b[i + 9..i + 13].try_into().unwrap_or_default()) as usize;
        if i + 13 + len > b.len() {
            return Err(tr!(ServerTruncated));
        }
        let data = b[i + 13..i + 13 + len].to_vec();
        match kind {
            1 => p.snapshot = Some((seq, data)),
            2 => p.blobs.push((seq, data)),
            _ => {}
        }
        i += 13 + len;
    }
    Ok(p)
}

/// Largest attachment chunk in a server response: the server's chunk limit (`MAX_CHUNK`, 5 MB). Anything larger means a
/// foreign server or a corrupt response and is not read into memory.
const MAX_CHUNK_BODY: usize = 5 * 1024 * 1024;

/// Response body in parts, but no more than `cap` bytes.
async fn read_capped<B: AsRef<[u8]>>(
    mut s: impl futures_util::Stream<Item = NetResult<B>> + Unpin,
    cap: usize,
) -> NetResult<Vec<u8>> {
    let mut out = Vec::new();
    while let Some(part) = s.next().await {
        let part = part?;
        if out.len() + part.as_ref().len() > cap {
            return Err(NetError::Other(tr!(ServerChunkTooBig)));
        }
        out.extend_from_slice(part.as_ref());
    }
    Ok(out)
}

/// The local door of the direct path (see `crate::sync_direct`): while it is up, the node's client goes through it
/// first. Kept here, next to the client that uses it, so the sync core does not depend on how the door is made.
pub struct Front {
    pub vault: String,
    /// Vault, node key, relay and addresses the door was made for: a change of any of them makes a new one.
    pub tag: String,
    pub fwd: std::sync::Arc<workflowice_direct::Forwarder>,
}

static FRONT: std::sync::Mutex<Option<Front>> = std::sync::Mutex::new(None);

/// The door's local address for this vault, if it is up.
pub fn front(vault: &str) -> Option<std::net::SocketAddr> {
    let g = FRONT.lock().ok()?;
    g.as_ref().filter(|f| f.vault == vault).map(|f| f.fwd.local)
}

/// The door itself, to ask which way it goes.
pub fn front_door() -> Option<std::sync::Arc<workflowice_direct::Forwarder>> {
    FRONT.lock().ok()?.as_ref().map(|f| f.fwd.clone())
}

/// Whether the door is up and made for exactly this tag.
pub fn front_is(tag: &str) -> bool {
    FRONT
        .lock()
        .is_ok_and(|g| g.as_ref().is_some_and(|f| f.tag == tag))
}

pub fn set_front(f: Front) {
    if let Ok(mut g) = FRONT.lock() {
        *g = Some(f);
    }
}

/// Close the door of this vault (another profile's door is left alone).
pub fn close_front(vault: &str) {
    if let Ok(mut g) = FRONT.lock()
        && g.as_ref().is_some_and(|f| f.vault == vault)
    {
        *g = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_chunk_body_is_read_up_to_the_limit_and_no_further() {
        let parts = |n: usize| {
            futures_util::stream::iter((0..n).map(|_| Ok::<_, NetError>(vec![1u8; 1024])))
        };
        assert_eq!(read_capped(parts(4), 4096).await.unwrap().len(), 4096);
        assert!(matches!(
            read_capped(parts(5), 4096).await,
            Err(NetError::Other(_))
        ));
        let broken = futures_util::stream::iter(vec![
            Ok(vec![1u8]),
            Err(NetError::Offline("dropped".into())),
        ]);
        assert!(matches!(
            read_capped(broken, 4096).await,
            Err(NetError::Offline(_))
        ));
    }

    #[test]
    fn server_refusals_are_localized_by_code_not_by_the_server_text() {
        use crate::i18n::Msg;
        let refusal = |code: &str| {
            let body = json!({ "code": code, "message": "English fallback" });
            server_text(StatusCode::BAD_REQUEST, Some(&body))
        };
        for (code, msg) in [
            ("not_found", Msg::ServerNotFound),
            ("forbidden", Msg::ServerForbidden),
            ("internal", Msg::ServerInternal),
            ("too_many", Msg::TooManyAttempts),
            ("invalid", Msg::ServerRejected),
            ("something_new", Msg::ServerReplied),
        ] {
            assert!(refusal(code).is(msg), "{code}");
        }
    }

    #[test]
    fn frames_are_parsed_and_truncation_is_detected() {
        let mut b = b"WFS1".to_vec();
        for (k, s, d) in [(1u8, 5i64, b"snap".to_vec()), (2, 6, b"x".to_vec())] {
            b.push(k);
            b.extend(s.to_be_bytes());
            b.extend((d.len() as u32).to_be_bytes());
            b.extend(d);
        }
        let p = parse_frames(&b).unwrap();
        assert_eq!(
            (p.snapshot, p.blobs),
            (Some((5, b"snap".to_vec())), vec![(6, b"x".to_vec())])
        );
        assert!(parse_frames(&b[..b.len() - 1]).is_err());
        assert!(parse_frames(b"HTTP").is_err());
    }
}
