//! Who may do what right now. Everything here is in memory, under one lock, and denies by default: an unknown device, an
//! unknown connection, an unconfirmed phone. Asked again for every operation, every piece of terminal input and every
//! frame that goes out.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

use ring::signature::{ECDSA_P256_SHA256_ASN1, UnparsedPublicKey};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, watch};
use workflowice_direct::EndpointId;
use workflowice_direct::remote::Peer;

use super::super::confirm::{self, NONCE};
use super::super::wire::{Code, Need};
use crate::store::remote::{Device, Kind, Level};

/// How long a phone's confirmation holds.
#[derive(Debug, Clone, Copy)]
pub struct Times {
    /// Without anything the person does.
    pub idle: Duration,
    /// In any case.
    pub longest: Duration,
    /// How long the number to sign is good.
    pub nonce: Duration,
}

impl Default for Times {
    fn default() -> Self {
        Self {
            idle: Duration::from_secs(15 * 60),
            longest: Duration::from_secs(8 * 3600),
            nonce: Duration::from_secs(120),
        }
    }
}

/// Wrong confirmations on one connection; after that it can't be confirmed any more.
const WRONG: u32 = 5;
/// Work of one device at once.
const OPS: usize = 8;
const TERMINALS: usize = 8;
const UPLOADS: usize = 2;
/// Requests a device can make at once, and how many it earns back in a second.
const BURST: f64 = 120.0;
const PER_SECOND: f64 = 30.0;

/// A point in time by both clocks: the monotonic one stops while the computer sleeps, the other can be set back.
#[derive(Debug, Clone, Copy)]
pub struct Moment {
    mono: Instant,
    wall: SystemTime,
}

impl Moment {
    pub fn now() -> Self {
        Self {
            mono: Instant::now(),
            wall: SystemTime::now(),
        }
    }

    fn since(self, earlier: Self) -> Duration {
        let mono = self.mono.saturating_duration_since(earlier.mono);
        let wall = self.wall.duration_since(earlier.wall).unwrap_or_default();
        mono.max(wall)
    }

    #[cfg(test)]
    pub fn after(self, d: Duration) -> Self {
        Self {
            mono: self.mono + d,
            wall: self.wall + d,
        }
    }
}

struct Grant {
    device: Device,
    tokens: f64,
    filled: Moment,
    ops: Arc<Semaphore>,
    terminals: Arc<Semaphore>,
    uploads: Arc<Semaphore>,
}

struct Conn {
    key: EndpointId,
    nonce: Option<([u8; NONCE], Moment)>,
    wrong: u32,
    /// When the person confirmed, and when they last did something.
    confirmed: Option<(Moment, Moment)>,
}

#[derive(Default)]
struct Inner {
    devices: HashMap<EndpointId, Grant>,
    conns: HashMap<u64, Conn>,
}

pub struct Gate {
    inner: Mutex<Inner>,
    times: Times,
    /// Raised with every change of access: streams look again.
    changed: watch::Sender<u64>,
}

/// What is known about whoever asks, after the check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Who {
    pub id: i64,
    pub name: String,
    pub level: Level,
}

/// What the work of a device takes up at once.
#[derive(Debug, Clone, Copy)]
pub enum Seat {
    Op,
    Terminal,
    Upload,
}

impl Gate {
    pub fn new(times: Times) -> Self {
        Self {
            inner: Mutex::default(),
            times,
            changed: watch::Sender::new(0),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn tell(&self) {
        self.changed.send_modify(|n| *n += 1);
    }

    /// A device as it is stored now: new, or with another level. One without access is forgotten.
    pub fn set(&self, key: EndpointId, device: Device) {
        let mut i = self.lock();
        if device.level == Level::None || device.revoked.is_some() {
            i.devices.remove(&key);
        } else {
            match i.devices.get_mut(&key) {
                Some(g) => g.device = device,
                None => {
                    i.devices.insert(
                        key,
                        Grant {
                            device,
                            tokens: BURST,
                            filled: Moment::now(),
                            ops: Arc::new(Semaphore::new(OPS)),
                            terminals: Arc::new(Semaphore::new(TERMINALS)),
                            uploads: Arc::new(Semaphore::new(UPLOADS)),
                        },
                    );
                }
            }
        }
        drop(i);
        self.tell();
    }

    pub fn remove(&self, key: &EndpointId) {
        let mut i = self.lock();
        i.devices.remove(key);
        i.conns.retain(|_, c| c.key != *key);
        drop(i);
        self.tell();
    }

    pub fn connected(&self, peer: &Peer) {
        self.lock().conns.insert(
            peer.conn,
            Conn {
                key: peer.key,
                nonce: None,
                wrong: 0,
                confirmed: None,
            },
        );
    }

    pub fn disconnected(&self, conn: u64) {
        self.lock().conns.remove(&conn);
        self.tell();
    }

    fn lapsed(&self, (since, acted): (Moment, Moment), now: Moment) -> bool {
        now.since(since) >= self.times.longest || now.since(acted) >= self.times.idle
    }

    /// Whether `peer` may do something that needs `need`.
    pub fn check(&self, peer: &Peer, need: Need, now: Moment) -> Result<Who, Code> {
        let i = self.lock();
        let conn = i.conns.get(&peer.conn).filter(|c| c.key == peer.key);
        let (Some(conn), Some(g)) = (conn, i.devices.get(&peer.key)) else {
            return Err(Code::NoAccess);
        };
        let level = g.device.level;
        if level == Level::None {
            return Err(Code::NoAccess);
        }
        let confirmed = match g.device.kind {
            Kind::Computer => true,
            Kind::Phone => conn.confirmed.is_some_and(|c| !self.lapsed(c, now)),
        };
        match need {
            Need::Session => {}
            _ if !confirmed => return Err(Code::Confirm),
            Need::View if level >= Level::View => {}
            Need::Control if level >= Level::Control => {}
            Need::View | Need::Control => return Err(Code::NotAllowed),
        }
        Ok(Who {
            id: g.device.id,
            name: g.device.name.clone(),
            level,
        })
    }

    /// The person did something: the confirmation holds for longer. One that has lapsed stays so.
    pub fn acted(&self, peer: &Peer, now: Moment) {
        if let Some(c) = self.lock().conns.get_mut(&peer.conn)
            && let Some((since, acted)) = c.confirmed
            && !self.lapsed((since, acted), now)
        {
            c.confirmed = Some((since, now));
        }
    }

    /// A number to sign. Only the latest one counts.
    pub fn challenge(&self, peer: &Peer, now: Moment) -> Result<[u8; NONCE], Code> {
        let mut nonce = [0u8; NONCE];
        getrandom::fill(&mut nonce).map_err(|_| Code::Failed)?;
        let mut i = self.lock();
        let c = i.conns.get_mut(&peer.conn).ok_or(Code::NoAccess)?;
        if c.wrong >= WRONG {
            return Err(Code::BadConfirmation);
        }
        c.nonce = Some((nonce, now));
        Ok(nonce)
    }

    /// Checks the signature over the number given last. Right or wrong, the number is spent.
    pub fn confirm(
        &self,
        peer: &Peer,
        host: &EndpointId,
        signature: &[u8],
        now: Moment,
    ) -> Result<(), Code> {
        let mut i = self.lock();
        let key = i
            .devices
            .get(&peer.key)
            .ok_or(Code::NoAccess)?
            .device
            .confirm_key
            .clone();
        let c = i
            .conns
            .get_mut(&peer.conn)
            .filter(|c| c.key == peer.key)
            .ok_or(Code::NoAccess)?;
        let fresh = c
            .nonce
            .take()
            .filter(|(_, at)| c.wrong < WRONG && now.since(*at) < self.times.nonce);
        let right = fresh.zip(key).is_some_and(|((nonce, _), key)| {
            let signed = confirm::message(&nonce, &peer.binding, host, &peer.key);
            UnparsedPublicKey::new(&ECDSA_P256_SHA256_ASN1, key)
                .verify(&signed, signature)
                .is_ok()
        });
        if !right {
            c.wrong += 1;
            return Err(Code::BadConfirmation);
        }
        c.confirmed = Some((now, now));
        Ok(())
    }

    /// Resolves when `peer` may no longer do something that needs `need`.
    pub async fn lost(&self, peer: &Peer, need: Need) {
        let mut changed = self.changed.subscribe();
        loop {
            let now = Moment::now();
            if self.check(peer, need, now).is_err() {
                return;
            }
            let _ = tokio::time::timeout(self.lapse_in(peer, now), changed.changed()).await;
        }
    }

    /// How long until the confirmation may lapse; at most a few seconds, because the computer may sleep in between.
    fn lapse_in(&self, peer: &Peer, now: Moment) -> Duration {
        const LOOK: Duration = Duration::from_secs(5);
        let i = self.lock();
        let Some((since, acted)) = i.conns.get(&peer.conn).and_then(|c| c.confirmed) else {
            return LOOK;
        };
        let left = |limit: Duration, from: Moment| limit.saturating_sub(now.since(from));
        left(self.times.longest, since)
            .min(left(self.times.idle, acted))
            .min(LOOK)
    }

    pub fn subscribe(&self) -> watch::Receiver<u64> {
        self.changed.subscribe()
    }

    /// Pay for a request; `false`: the device asks too much.
    pub fn pay(&self, key: &EndpointId, cost: f64, now: Moment) -> bool {
        let mut i = self.lock();
        let Some(g) = i.devices.get_mut(key) else {
            return false;
        };
        let earned = now.since(g.filled).as_secs_f64() * PER_SECOND;
        g.tokens = (g.tokens + earned).min(BURST);
        g.filled = now;
        let enough = g.tokens >= cost;
        if enough {
            g.tokens -= cost;
        }
        enough
    }

    /// A place for work that takes a while; held until the work is over, even if the device has left.
    pub fn seat(&self, key: &EndpointId, seat: Seat) -> Result<OwnedSemaphorePermit, Code> {
        let i = self.lock();
        let g = i.devices.get(key).ok_or(Code::NoAccess)?;
        let s = match seat {
            Seat::Op => &g.ops,
            Seat::Terminal => &g.terminals,
            Seat::Upload => &g.uploads,
        };
        s.clone().try_acquire_owned().map_err(|_| Code::Busy)
    }
}

#[cfg(test)]
pub(super) mod tests;
