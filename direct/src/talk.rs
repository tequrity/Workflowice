//! Peer talk: a person's own computers exchange small requests directly, with no relay and no address lookup, so no
//! third machine ever takes part. A computer is found on the local network or at an address the person typed (their
//! own VPN). Three doors, as in [`crate::remote::host`]: the source address before any handshake work, the key right
//! after the handshake, the limits. Each request is one QUIC stream: the request, then the answer, each ending with the
//! stream. A key that leaves the allow list loses its connections at once, with the requests being answered on them.

use super::*;
use crate::remote::{AddrPolicy, Seats, forbidden_path};
use iroh::endpoint::IncomingAddr;
use std::future::Future;
use tokio::task::JoinSet;

/// The protocol name: requests between a person's own computers, version 1.
pub const TALK_ALPN: &[u8] = b"workflowice/peer-talk/1";
/// The largest request or answer: a long conversation with tool output still fits.
pub const MAX_MESSAGE: usize = 64 << 20;
/// Requests of one connection at once.
const TALK_STREAMS: u32 = 8;
/// How long one request may take, connecting included.
const ASK_TIMEOUT: Duration = Duration::from_secs(30);
/// How long a handshake may take.
const HANDSHAKE: Duration = Duration::from_secs(10);
/// Handshakes at once, and how many of them from one address: a stranger cannot take them all.
const HANDSHAKES: usize = 16;
const HANDSHAKES_PER_ADDRESS: usize = 4;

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

/// Answer requests of allowed keys with `handler(key, request)` until the endpoint is closed. `policy` says which source
/// addresses may take part at all.
pub async fn serve_talk<F, Fut>(ep: Endpoint, allow: Allow, policy: AddrPolicy, handler: F)
where
    F: Fn(EndpointId, Vec<u8>) -> Fut + Clone + Send + Sync + 'static,
    Fut: Future<Output = Vec<u8>> + Send + 'static,
{
    let handshakes = Seats::new(HANDSHAKES, HANDSHAKES_PER_ADDRESS);
    let connections = Arc::new(Seats::new(MAX_CONNECTIONS, PER_DEVICE));
    while let Some(incoming) = ep.accept().await {
        // No handshake and no answer for an address that has no business here.
        let IncomingAddr::Ip(from) = incoming.remote_addr() else {
            incoming.ignore();
            continue;
        };
        let ip = from.ip().to_canonical();
        if !policy(ip) {
            incoming.ignore();
            continue;
        }
        // See `Seats::take_unproven`: the proof is only asked for when many come at once.
        let proven = incoming.remote_addr_validated();
        let seat = if proven {
            handshakes.take(ip)
        } else {
            handshakes.take_unproven(ip)
        };
        let Some(handshake) = seat else {
            if proven {
                incoming.refuse();
            } else {
                let _ = incoming.retry();
            }
            continue;
        };
        let (allow, policy, handler) = (allow.clone(), policy.clone(), handler.clone());
        let connections = connections.clone();
        tokio::spawn(async move {
            let Ok(Ok(conn)) = tokio::time::timeout(HANDSHAKE, incoming.into_future()).await else {
                return;
            };
            drop(handshake);
            let Some(_seat) = connections.take(conn.remote_id()) else {
                conn.close(0u32.into(), b"");
                return;
            };
            tokio::select! {
                () = requests(&conn, &allow, handler) => {}
                () = forbidden_path(&conn, &policy) => {}
            }
            conn.close(0u32.into(), b"");
        });
    }
}

/// Answer one connection until it closes or its key leaves the list. Dropping this stops the answers in progress.
async fn requests<F, Fut>(conn: &Connection, allow: &Allow, handler: F)
where
    F: Fn(EndpointId, Vec<u8>) -> Fut + Clone + Send + Sync + 'static,
    Fut: Future<Output = Vec<u8>> + Send + 'static,
{
    let id = conn.remote_id();
    let mut answers = JoinSet::new();
    loop {
        // Armed before the check, so a change between the check and the wait is not missed.
        let changed = allow.0.changed.notified();
        tokio::pin!(changed);
        changed.as_mut().enable();
        if !allow.contains(&id) {
            return;
        }
        tokio::select! {
            () = &mut changed => {}
            Some(_) = answers.join_next() => {}
            s = conn.accept_bi() => {
                let Ok((mut send, mut recv)) = s else { return };
                // QUIC counts open streams; an answer may outlive its stream, so tasks are counted too.
                if answers.len() >= TALK_STREAMS as usize {
                    continue;
                }
                let handler = handler.clone();
                answers.spawn(async move {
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
        }
    }
}

/// Asks one peer: keeps one connection per peer and connects again when it was closed. Only keys on `allow` are asked.
#[derive(Clone)]
pub struct Talker {
    ep: Endpoint,
    allow: Allow,
    conns: Arc<std::sync::Mutex<HashMap<EndpointId, Connection>>>,
}

impl Talker {
    pub fn new(ep: Endpoint, allow: Allow) -> Self {
        Self {
            ep,
            allow,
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

    pub(crate) fn open(&self, peer: &EndpointId) -> Option<Connection> {
        crate::remote::lock(&self.conns)
            .get(peer)
            .filter(|c| c.close_reason().is_none())
            .cloned()
    }

    async fn connection(&self, peer: EndpointId, addrs: &[SocketAddr]) -> Result<Connection> {
        if let Some(c) = self.open(&peer) {
            return Ok(c);
        }
        let mut a = EndpointAddr::new(peer);
        for d in addrs {
            a = a.with_ip_addr(*d);
        }
        // The list of connections is not locked meanwhile: forgetting a peer must not wait for a computer that is off.
        let c = self.ep.connect(a, TALK_ALPN).await.map_err(err)?;
        let mut conns = crate::remote::lock(&self.conns);
        // Checked under the lock `prune` takes, so a peer removed while connecting is not kept.
        if !self.allow.contains(&peer) {
            c.close(0u32.into(), b"");
            return Err("this computer was removed".into());
        }
        if let Some(first) = conns.get(&peer).filter(|c| c.close_reason().is_none()) {
            c.close(0u32.into(), b"");
            return Ok(first.clone());
        }
        conns.insert(peer, c.clone());
        Ok(c)
    }

    /// Close the connections to peers that are no longer on the list; call it after changing the list.
    pub fn prune(&self) {
        crate::remote::lock(&self.conns).retain(|peer, c| {
            let keep = self.allow.contains(peer);
            if !keep {
                c.close(0u32.into(), b"");
            }
            keep
        });
    }
}

/// The addresses of this computer the endpoint can be reached at (every network it is on).
pub fn local_addrs(ep: &Endpoint) -> Vec<SocketAddr> {
    ep.addr().ip_addrs().copied().collect()
}
