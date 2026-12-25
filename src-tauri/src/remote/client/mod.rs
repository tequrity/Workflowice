//! The device that calls: the person's computers, and work with one of them. Compiled on every platform.
//!
//! Each computer has a connection of its own, and nothing here waits for one computer on behalf of another. What was
//! sent is never sent again by itself: after a break it isn't known whether the computer has done it.

mod fault;
mod net;
mod pairing;
mod stream;
mod terminal;

use std::net::Ipv4Addr;
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::Duration;

use serde::Serialize;
use tokio::runtime::Handle;
use tokio::sync::Notify;
use workflowice_direct::remote::client::{Client, Session, moved};
use workflowice_direct::remote::{AddrPolicy, key};

#[cfg(test)]
pub use self::net::PAGE_BEHIND;
use self::net::{Net, ask};
pub use self::pairing::Offer;
use super::confirm;
use super::wire::{self, Answer, Code, Event, Op, Upload};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::store::remote::{self as trust, Kind, KnownHost, Level};

/// The app around the client.
pub trait Owner: Send + Sync + 'static {
    fn state(&self) -> &AppState;
    /// Tell the page.
    fn emit(&self, news: News);
    /// What this device is; computers ask phones to confirm the person's presence.
    fn kind(&self) -> Kind {
        if cfg!(mobile) {
            Kind::Phone
        } else {
            Kind::Computer
        }
    }
    fn policy(&self) -> AddrPolicy {
        Arc::new(super::private)
    }
    fn bind(&self) -> Ipv4Addr {
        Ipv4Addr::UNSPECIFIED
    }
}

/// What the page hears about a computer by itself. `computer` is always there: several may be open.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum News {
    /// Something happened in its Flow.
    Event {
        computer: String,
        event: Event,
    },
    State {
        computer: String,
        state: Contact,
    },
}

/// The state of a watched computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Contact {
    Online,
    /// No connection; it is being restored.
    Waiting,
    /// The person has to confirm their presence.
    Confirm,
    /// The computer ended the session or no longer lets this device in. Not tried again by itself.
    Closed,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Computer {
    /// Its key.
    pub id: String,
    pub name: String,
    pub level: Level,
    pub added: i64,
    pub last_seen: Option<i64>,
}

impl From<KnownHost> for Computer {
    fn from(h: KnownHost) -> Self {
        Self {
            id: h.key,
            name: h.name,
            level: h.level,
            added: h.added,
            last_seen: h.last_seen,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Probe {
    /// A round trip, ms.
    pub ms: u32,
    pub level: Level,
    pub confirm: bool,
}

pub(super) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

struct Inner {
    owner: Arc<dyn Owner>,
    rt: Handle,
    net: Mutex<Option<Arc<Net>>>,
    binding: tokio::sync::Mutex<()>,
}

/// A cheap handle to the one client of the app.
#[derive(Clone)]
pub struct RemoteClient(Arc<Inner>);

/// How often to look whether the device has moved to another network. Costs a few local calls and sends nothing; a hidden
/// app on a phone is frozen and doesn't even do that.
const LOOK: Duration = Duration::from_secs(2);

/// Another network, a VPN turned on or off: connect anew at once instead of waiting until the old connection times out.
async fn roam(client: Weak<Inner>, net: Weak<Net>) {
    let mut before = Default::default();
    loop {
        tokio::time::sleep(LOOK).await;
        let (Some(inner), Some(n)) = (client.upgrade(), net.upgrade()) else {
            return;
        };
        let now = n.client.ways();
        if moved(&before, &now) {
            RemoteClient(inner).wake().await;
        }
        before = now;
    }
}

const UPLOAD_ANSWER: Duration = Duration::from_secs(45);

impl RemoteClient {
    pub fn new(owner: impl Owner, rt: Handle) -> Self {
        Self(Arc::new(Inner {
            owner: Arc::new(owner),
            rt,
            net: Mutex::default(),
            binding: tokio::sync::Mutex::default(),
        }))
    }

    /// The profile was opened (nothing to do until the person looks at a computer) or is about to be locked.
    pub fn session(&self, open: bool) {
        if !open && let Some(net) = lock(&self.0.net).take() {
            net.client.disconnect_all();
            let _rt = self.0.rt.enter();
            drop(net);
        }
    }

    fn with<T>(&self, f: impl FnOnce(&rusqlite::Connection) -> AppResult<T>) -> AppResult<T> {
        self.0.owner.state().with(|s| f(&s.conn))
    }

    /// The network side, made when first needed.
    async fn net(&self) -> AppResult<Arc<Net>> {
        if let Some(n) = lock(&self.0.net).clone() {
            return Ok(n);
        }
        let _binding = self.0.binding.lock().await;
        if let Some(n) = lock(&self.0.net).clone() {
            return Ok(n);
        }
        let state = self.0.owner.state();
        // A copy of the profile must not call with the original's key, and without this installation's number it can't
        // be told from the original.
        if state.install_id.is_none() {
            return Err(AppError::Other("the installation has no id".into()));
        }
        let (profile, secret) =
            state.with(|s| Ok((s.meta.id.clone(), trust::device_secret(&s.conn)?)))?;
        let client = Client::bind_at(&secret, self.0.owner.bind(), self.0.owner.policy())
            .await
            .map_err(fault::transport)?;
        let net = Arc::new(Net {
            owner: self.0.owner.clone(),
            profile: profile.clone(),
            client,
            offer: Mutex::default(),
            terminals: Mutex::default(),
            watched: Mutex::default(),
            challenged: Mutex::default(),
            again: Notify::new(),
        });
        let mut slot = lock(&self.0.net);
        // Locked while it was being made?
        if state.unlocked_id().as_deref() != Some(&profile) {
            return Err(AppError::Locked);
        }
        *slot = Some(net.clone());
        self.0
            .rt
            .spawn(roam(Arc::downgrade(&self.0), Arc::downgrade(&net)));
        Ok(net)
    }

    /// The open profile.
    pub(super) fn profile(&self) -> AppResult<String> {
        self.0.owner.state().with(|s| Ok(s.meta.id.clone()))
    }

    pub(super) fn known(&self, computer: &str) -> AppResult<KnownHost> {
        self.with(|c| trust::host_by_key(c, computer))
    }

    /// A new connection in place of this one; what goes over it is restored.
    pub(super) async fn reconnect(&self, computer: &str) -> AppResult<()> {
        self.net().await?.link(computer)?.disconnect();
        Ok(())
    }

    pub fn computers(&self) -> AppResult<Vec<Computer>> {
        Ok(self
            .with(trust::hosts)?
            .into_iter()
            .map(Computer::from)
            .collect())
    }

    /// Whether a computer answers, and what this device may do there. Concerns only this computer: the page asks each
    /// one separately and shows whoever answers first.
    pub async fn probe(&self, computer: &str) -> AppResult<Probe> {
        let net = self.net().await?;
        let link = net.link(computer)?;
        let took = link.probe().await.map_err(fault::transport)?;
        let session = link.session().await.map_err(fault::transport)?;
        let (level, confirm) = net.status(computer, &session).await?;
        Ok(Probe {
            ms: took.as_millis().min(u128::from(u32::MAX)) as u32,
            level,
            confirm,
        })
    }

    /// One operation. The page may ask for anything the wire knows except confirming, which has steps of its own.
    pub async fn call(&self, computer: &str, op: Op) -> AppResult<Answer> {
        if matches!(op, Op::Challenge {} | Op::Confirm { .. }) {
            return Err(fault::code(Code::Malformed));
        }
        let net = self.net().await?;
        let session = net
            .link(computer)?
            .session()
            .await
            .map_err(fault::transport)?;
        ask(&session, &op).await
    }

    /// What the phone's key has to sign to confirm the person's presence.
    pub async fn challenge(&self, computer: &str) -> AppResult<Vec<u8>> {
        let net = self.net().await?;
        let link = net.link(computer)?;
        let session = link.session().await.map_err(fault::transport)?;
        let Answer::Challenge { nonce } = ask(&session, &Op::Challenge {}).await? else {
            return Err(fault::code(Code::Version));
        };
        let nonce = data_encoding::BASE64
            .decode(nonce.as_bytes())
            .ok()
            .and_then(|n| <[u8; confirm::NONCE]>::try_from(n).ok())
            .ok_or_else(|| fault::code(Code::Version))?;
        let message = confirm::message(&nonce, session.binding(), &link.host(), &link.own_id());
        lock(&net.challenged).insert(computer.into(), session);
        Ok(message)
    }

    /// The signature over what [`Self::challenge`] gave. Only on the connection it was given on.
    pub async fn confirm(&self, computer: &str, signature: &[u8]) -> AppResult<()> {
        let net = self.net().await?;
        let session = lock(&net.challenged)
            .remove(computer)
            .filter(Session::is_open)
            .ok_or_else(|| fault::code(Code::BadConfirmation))?;
        let op = Op::Confirm {
            signature: data_encoding::BASE64.encode(signature),
        };
        ask(&session, &op).await?;
        // Terminals and events that were waiting for this go on.
        net.again.notify_waiters();
        Ok(())
    }

    async fn send(&self, computer: &str, up: Upload, bytes: &[u8]) -> AppResult<Answer> {
        let net = self.net().await?;
        let session = net
            .link(computer)?
            .session()
            .await
            .map_err(fault::transport)?;
        let answer = session
            .upload(&wire::encode(&up), bytes.len() as u64, bytes, UPLOAD_ANSWER)
            .await
            .map_err(|e| match e {
                workflowice_direct::remote::Error::TooLarge => fault::code(Code::TooLarge),
                _ => fault::unknown_outcome(),
            })?;
        fault::answer(wire::parse_reply(&answer))
    }

    /// Give a file to a channel's agent. The name it returns goes into [`Op::SendMessage`].
    pub async fn upload(
        &self,
        computer: &str,
        channel: &str,
        name: &str,
        bytes: &[u8],
    ) -> AppResult<String> {
        let name = wire::fitting(name, wire::MAX_NAME / 2);
        let up = Upload::Channel {
            channel: channel.into(),
            name: name.into(),
        };
        match self.send(computer, up, bytes).await? {
            Answer::Uploaded { file } => Ok(file),
            _ => Err(fault::code(Code::Version)),
        }
    }

    /// New text of a file; `hash` of the text the person began with. Returns the hash of the new one.
    pub async fn save_text(
        &self,
        computer: &str,
        path: &str,
        hash: &str,
        text: &str,
    ) -> AppResult<String> {
        let up = Upload::Text {
            path: path.into(),
            hash: hash.into(),
        };
        match self.send(computer, up, text.as_bytes()).await? {
            Answer::Saved { hash } => Ok(hash),
            _ => Err(fault::code(Code::Version)),
        }
    }

    /// The app is back on screen or the device has changed its network: connections may be dead without either side knowing. Every computer in use is tried
    /// at once, each on its own.
    pub async fn wake(&self) {
        let Some(net) = lock(&self.0.net).clone() else {
            return;
        };
        net.client.network_changed().await;
        let mut used: Vec<String> = lock(&net.watched).keys().cloned().collect();
        used.extend(lock(&net.terminals).values().map(|t| t.computer.clone()));
        used.sort();
        used.dedup();
        for computer in used {
            if let Ok(link) = net.link(&computer) {
                let net = Arc::downgrade(&net);
                self.0.rt.spawn(async move {
                    let _ = link.wake().await;
                    if let Some(net) = net.upgrade() {
                        net.again.notify_waiters();
                    }
                });
            }
        }
        net.again.notify_waiters();
    }

    /// End the work with one computer; it stays in the list.
    pub fn disconnect(&self, computer: &str) {
        let Some(net) = lock(&self.0.net).clone() else {
            return;
        };
        if let Some(t) = lock(&net.watched).remove(computer) {
            t.abort();
        }
        lock(&net.terminals).retain(|_, t| {
            let keep = t.computer != computer;
            if !keep {
                t.stop();
            }
            keep
        });
        lock(&net.challenged).remove(computer);
        if let Ok(link) = net.link(computer) {
            link.disconnect();
        }
    }

    /// Remove a computer from the list. It keeps this device on its own list until the person revokes it there.
    pub fn forget(&self, computer: &str) -> AppResult<()> {
        self.disconnect(computer);
        if let (Some(net), Ok(k)) = (lock(&self.0.net).clone(), key(computer)) {
            net.client.forget(&k);
        }
        self.with(|c| trust::forget_host(c, computer))
    }
}

/// For the tests of the host: knowing a computer without the pairing.
#[cfg(all(test, desktop))]
impl RemoteClient {
    pub fn db_key(&self) -> String {
        let secret = self.with(trust::device_secret).unwrap();
        key(&workflowice_direct::public_id(&secret))
            .unwrap()
            .to_string()
    }

    /// The connection breaks, as when the network goes.
    pub fn cut(&self, computer: &str) {
        let net = lock(&self.0.net).clone().unwrap();
        net.link(computer).unwrap().disconnect();
    }

    pub fn save(&self, h: &KnownHost) {
        self.with(|c| trust::save_host(c, h)).unwrap();
    }
}
