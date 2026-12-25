//! What works while one profile is open: the connections to the person's computers. Tasks hold it weakly, so that all
//! of it ends with the profile.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::{Notify, mpsc, oneshot};
use tokio::task::AbortHandle;
use workflowice_direct::remote::Error;
use workflowice_direct::remote::client::{Client, Link, Session};
use workflowice_direct::remote::key;
use workflowice_direct::remote::pairing::PairOffer;

use super::super::wire::{self, Answer, Code, Need, Op};
use super::{Owner, fault, lock};
use crate::error::{AppError, AppResult};
use crate::store::remote::{self as trust, Level};

pub struct Net {
    pub owner: Arc<dyn Owner>,
    pub profile: String,
    pub client: Client,
    pub offer: Mutex<Option<Pending>>,
    pub terminals: Mutex<HashMap<u64, Terminal>>,
    /// Per computer: the task that listens to its events.
    pub watched: Mutex<HashMap<String, AbortHandle>>,
    /// The connection a number to sign was given on.
    pub challenged: Mutex<HashMap<String, Session>>,
    /// Whoever waits (for the network, for a confirmation) looks again.
    pub again: Notify,
}

pub enum Pending {
    Offered(Box<PairOffer>),
    /// Waiting for the person at the computer; dropped to give up.
    Confirming(#[allow(dead_code)] oneshot::Sender<()>),
}

pub struct Terminal {
    pub computer: String,
    pub input: mpsc::Sender<Vec<u8>>,
    pub shared: Arc<Shared>,
    pub task: AbortHandle,
}

#[derive(Default)]
pub struct Shared {
    /// The stream is open: input has somewhere to go.
    live: AtomicBool,
    size: Mutex<Option<(u16, u16)>>,
    /// Bytes given to the page that it hasn't drawn yet.
    behind: AtomicUsize,
    drawn: Notify,
}

/// How far the page may fall behind. More waits on the other computer, not in this device's memory.
pub const PAGE_BEHIND: usize = 1 << 20;

impl Shared {
    pub fn is_live(&self) -> bool {
        self.live.load(Ordering::Acquire)
    }

    /// The stream is open for as long as `stream` runs.
    pub async fn while_live<T>(&self, stream: impl Future<Output = T>) -> T {
        self.live.store(true, Ordering::Release);
        let r = stream.await;
        self.live.store(false, Ordering::Release);
        r
    }

    /// The size the page asked for last.
    pub fn size(&self) -> Option<(u16, u16)> {
        *lock(&self.size)
    }

    pub fn set_size(&self, size: (u16, u16)) {
        *lock(&self.size) = Some(size);
    }

    pub fn given(&self, bytes: usize) {
        self.behind.fetch_add(bytes, Ordering::AcqRel);
    }

    /// The page has drawn this much. What it says about itself can't bring the count below zero.
    pub fn drawn(&self, bytes: usize) {
        let _ = self
            .behind
            .try_update(Ordering::AcqRel, Ordering::Acquire, |b| {
                Some(b.saturating_sub(bytes))
            });
        self.drawn.notify_one();
    }

    /// Returns when the page has caught up enough for more.
    pub async fn room(&self) {
        while self.behind.load(Ordering::Acquire) > PAGE_BEHIND {
            self.drawn.notified().await;
        }
    }
}

impl Terminal {
    pub fn stop(&self) {
        self.task.abort();
    }
}

impl Drop for Net {
    fn drop(&mut self) {
        for t in lock(&self.terminals).values() {
            t.stop();
        }
        for t in lock(&self.watched).values() {
            t.abort();
        }
    }
}

impl Net {
    /// The database of the profile this belongs to.
    pub fn with<T>(&self, f: impl FnOnce(&rusqlite::Connection) -> AppResult<T>) -> AppResult<T> {
        self.owner
            .state()
            .with(|s| match s.meta.id == self.profile {
                true => f(&s.conn),
                false => Err(AppError::Locked),
            })
    }

    pub fn link(&self, computer: &str) -> AppResult<Link> {
        let h = self.with(|c| trust::host_by_key(c, computer))?;
        let k = key(&h.key).map_err(|e| AppError::Other(e.into()))?;
        Ok(self.client.link(k, &h.addrs))
    }

    /// Ask what this device may do, and remember what the computer said.
    pub async fn status(&self, computer: &str, session: &Session) -> AppResult<(Level, bool)> {
        let Answer::Status {
            level,
            confirm,
            addrs,
        } = ask(session, &Op::Status {}).await?
        else {
            return Err(fault::code(Code::Version));
        };
        let now = crate::store::now_ms();
        let addrs = self.with(|c| trust::host_seen(c, computer, level, &addrs, now))?;
        if let Ok(k) = key(computer) {
            self.client.link(k, &addrs);
        }
        Ok((level, confirm))
    }

    /// A live session for a stream, or why there is none.
    pub async fn ready(&self, computer: &str) -> Result<Session, Ended> {
        let link = self.link(computer).map_err(|_| Ended::Closed)?;
        let session = link.session().await.map_err(|e| ended(&e))?;
        match self.status(computer, &session).await {
            Ok((_, false)) => Ok(session),
            Ok((_, true)) => Err(Ended::Confirm),
            Err(e) => Err(why(&e)),
        }
    }

    /// A stream ended without a word: ask why.
    pub async fn why_ended(&self, computer: &str, session: &Session) -> Ended {
        if !session.is_open() {
            return ended(&session.closed().await);
        }
        match self.status(computer, session).await {
            Ok((_, true)) => Ended::Confirm,
            Ok(_) => Ended::Cut,
            Err(e) => why(&e),
        }
    }
}

/// How long the computer may take: some operations ask git servers or read a lot.
fn limit(op: &Op) -> Duration {
    Duration::from_secs(match op {
        Op::Status {} | Op::Challenge {} | Op::Confirm { .. } => 5,
        Op::Git { .. }
        | Op::Diff { .. }
        | Op::Usage { .. }
        | Op::Conversation { .. }
        | Op::Start { .. }
        | Op::DeleteChannel { .. } => 45,
        Op::Search { .. } => 120,
        _ => 20,
    })
}

/// Send one operation and read the answer.
pub async fn ask(session: &Session, op: &Op) -> AppResult<Answer> {
    let answer = session
        .request(&wire::encode(op), limit(op))
        .await
        .map_err(|e| match e {
            Error::TooLarge => fault::code(Code::TooLarge),
            // It answers, but not in time: a first search reads every conversation there is.
            Error::Timeout if op.needs() == Need::View => fault::code(Code::Busy),
            // Looking again does no harm; doing again may.
            _ if op.needs() == Need::Control => fault::unknown_outcome(),
            e => fault::transport(e),
        })?;
    fault::answer(wire::parse_reply(&answer))
}

/// Why a stream ended.
pub enum Ended {
    /// The network: try again.
    Cut,
    Confirm,
    /// The computer closed it or doesn't let this device in.
    Closed,
}

pub fn ended(e: &Error) -> Ended {
    match e {
        Error::Refused => Ended::Closed,
        _ => Ended::Cut,
    }
}

pub fn why(e: &AppError) -> Ended {
    match e.code() {
        "remote_confirm" => Ended::Confirm,
        "remote_no_access" | "remote_version" | "locked" | "not_found" => Ended::Closed,
        _ => Ended::Cut,
    }
}
