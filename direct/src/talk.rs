//! Peer talk: a person's own computers exchange small requests directly, with no relay and no address lookup, so no
//! third machine ever takes part. A computer is found on the local network or at an address the person typed (their
//! own VPN). Only keys on the allow list get past the handshake; everyone else is turned away before a byte is read.
//! Each request is one QUIC stream: the request, then the answer, each ending with the stream.

use super::*;
use std::future::Future;

/// The protocol name: requests between a person's own computers, version 1.
pub const TALK_ALPN: &[u8] = b"workflowice/peer-talk/1";
/// The largest request or answer: a long conversation with tool output still fits.
pub const MAX_MESSAGE: usize = 64 << 20;
/// Requests of one connection at once.
const TALK_STREAMS: u32 = 8;
/// How long one request may take, connecting included.
const ASK_TIMEOUT: Duration = Duration::from_secs(30);

/// An endpoint for peer talk on `port` (0 for any free one) of every local address. No relay: only addresses that are
/// directly reachable.
pub async fn bind_talk(secret: &[u8; 32], allow: Allow, port: u16) -> Result<Endpoint> {
    let transport = iroh::endpoint::QuicTransportConfig::builder()
        .max_concurrent_bidi_streams(TALK_STREAMS.into())
        .max_concurrent_uni_streams(0u32.into())
        .build();
    Endpoint::builder(presets::Minimal)
        .secret_key(SecretKey::from_bytes(secret))
        .relay_mode(RelayMode::Disabled)
        .clear_address_lookup()
        .transport_config(transport)
        .hooks(Gate(allow))
        .alpns(vec![TALK_ALPN.to_vec()])
        .clear_ip_transports()
        .bind_addr(SocketAddr::from(([0, 0, 0, 0], port)))
        .map_err(err)?
        .bind()
        .await
        .map_err(err)
}

/// The UDP port the endpoint listens on.
pub fn talk_port(ep: &Endpoint) -> u16 {
    ep.bound_sockets()
        .into_iter()
        .find(|a| a.is_ipv4())
        .map(|a| a.port())
        .unwrap_or(0)
}

/// Answer requests of allowed keys with `handler(key, request)` until the endpoint is closed.
pub async fn serve_talk<F, Fut>(ep: Endpoint, allow: Allow, handler: F)
where
    F: Fn(EndpointId, Vec<u8>) -> Fut + Clone + Send + Sync + 'static,
    Fut: Future<Output = Vec<u8>> + Send + 'static,
{
    let slots = Arc::new(Semaphore::new(MAX_CONNECTIONS));
    while let Some(incoming) = ep.accept().await {
        if !incoming.remote_addr_validated() {
            let _ = incoming.retry();
            continue;
        }
        let Ok(slot) = slots.clone().try_acquire_owned() else {
            incoming.refuse();
            continue;
        };
        let (allow, handler) = (allow.clone(), handler.clone());
        tokio::spawn(async move {
            let _slot = slot;
            let Ok(conn) = incoming.await else { return };
            let id = conn.remote_id();
            while let Ok((mut send, mut recv)) = conn.accept_bi().await {
                if !allow.contains(&id) {
                    conn.close(0u32.into(), b"");
                    return;
                }
                let handler = handler.clone();
                tokio::spawn(async move {
                    let Ok(req) = recv.read_to_end(MAX_MESSAGE).await else {
                        return;
                    };
                    let answer = handler(id, req).await;
                    if send.write_all(&answer).await.is_ok() {
                        let _ = send.finish();
                        // Wait for the other side to read it all before the stream goes away.
                        let _ = send.stopped().await;
                    }
                });
            }
        });
    }
}

/// Asks one peer: keeps one connection per peer and connects again when it was closed.
#[derive(Clone)]
pub struct Talker {
    ep: Endpoint,
    conns: Arc<Mutex<HashMap<EndpointId, Connection>>>,
}

impl Talker {
    pub fn new(ep: Endpoint) -> Self {
        Self {
            ep,
            conns: Arc::default(),
        }
    }

    pub fn endpoint(&self) -> &Endpoint {
        &self.ep
    }

    /// Send `req` to the peer at one of `addrs` and wait for its answer.
    pub async fn ask(&self, peer: EndpointId, addrs: &[SocketAddr], req: &[u8]) -> Result<Vec<u8>> {
        tokio::time::timeout(ASK_TIMEOUT, self.ask_inner(peer, addrs, req))
            .await
            .map_err(|_| "the other computer did not answer in time".to_string())?
    }

    async fn ask_inner(
        &self,
        peer: EndpointId,
        addrs: &[SocketAddr],
        req: &[u8],
    ) -> Result<Vec<u8>> {
        let conn = self.connection(peer, addrs).await?;
        let (mut send, mut recv) = match conn.open_bi().await {
            Ok(s) => s,
            Err(_) => {
                // A connection the other side has just closed: once more with a fresh one.
                self.conns.lock().await.remove(&peer);
                self.connection(peer, addrs)
                    .await?
                    .open_bi()
                    .await
                    .map_err(err)?
            }
        };
        send.write_all(req).await.map_err(err)?;
        send.finish().map_err(err)?;
        recv.read_to_end(MAX_MESSAGE).await.map_err(err)
    }

    async fn connection(&self, peer: EndpointId, addrs: &[SocketAddr]) -> Result<Connection> {
        let mut conns = self.conns.lock().await;
        if let Some(c) = conns.get(&peer).filter(|c| c.close_reason().is_none()) {
            return Ok(c.clone());
        }
        let mut a = EndpointAddr::new(peer);
        for d in addrs {
            a = a.with_ip_addr(*d);
        }
        let c = self.ep.connect(a, TALK_ALPN).await.map_err(err)?;
        conns.insert(peer, c.clone());
        Ok(c)
    }

    /// Forget the connection of a peer (it was removed).
    pub async fn forget(&self, peer: &EndpointId) {
        if let Some(c) = self.conns.lock().await.remove(peer) {
            c.close(0u32.into(), b"");
        }
    }
}

/// The addresses of this computer the endpoint can be reached at (every network it is on).
pub fn local_addrs(ep: &Endpoint) -> Vec<SocketAddr> {
    ep.addr().ip_addrs().copied().collect()
}
