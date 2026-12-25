//! What the running host works with, and the short memory it keeps for its devices.

use std::collections::VecDeque;
use std::net::SocketAddr;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

use serde_json::Value;
use workflowice_direct::EndpointId;

use super::gate::Gate;
use super::revoked::SharedList;
use crate::error::{AppError, AppResult};
use crate::flow_service::Flow;
use crate::local::agent::Decision;
use crate::local_commands::{Busy, Conversations};
use crate::state::Session;
use crate::store::remote as trust;

/// The own agent, which lives with the app and not in the Flow service.
pub trait OwnAgent: Send + Sync + 'static {
    fn conversations(&self, channel: i64) -> AppResult<Conversations>;
    /// Only a conversation of the channel's project.
    fn history(&self, channel: i64, conversation: &str) -> AppResult<Vec<Value>>;
    fn busy(&self) -> Busy;
    /// Only into a conversation of the channel's project, or a new one.
    fn send(&self, channel: i64, conversation: Option<String>, text: &str) -> AppResult<String>;
    fn answer(&self, channel: i64, ask: u64, decision: Decision) -> AppResult<()>;
    fn stop(&self, channel: i64) -> AppResult<()>;
}

/// The last few things given out under a random name.
pub struct Handles<T>(Mutex<VecDeque<(String, T)>>);

impl<T> Default for Handles<T> {
    fn default() -> Self {
        Self(Mutex::default())
    }
}

const HANDLES: usize = 500;

impl<T: Clone> Handles<T> {
    pub fn keep(&self, v: T) -> String {
        let id = uuid::Uuid::new_v4().simple().to_string();
        let mut q = lock(&self.0);
        if q.len() >= HANDLES {
            q.pop_front();
        }
        q.push_back((id.clone(), v));
        id
    }

    pub fn get(&self, id: &str) -> Option<T> {
        let q = lock(&self.0);
        q.iter().find(|(i, _)| i == id).map(|(_, v)| v.clone())
    }
}

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A file a device gave to a channel.
#[derive(Debug, Clone)]
pub struct Given {
    pub channel: String,
    /// The path as it is typed into the agent's prompt.
    pub quoted: String,
}

pub struct Core {
    pub flow: Flow,
    pub own: Arc<dyn OwnAgent>,
    pub gate: Gate,
    /// This computer's key.
    pub me: EndpointId,
    /// The profile the host was started for; it serves no other.
    pub profile: String,
    pub addrs: Box<dyn Fn() -> Vec<SocketAddr> + Send + Sync>,
    pub given: Handles<Given>,
    /// Conversation files found by searches.
    pub found: Handles<String>,
    /// Tells the page that something it shows has changed.
    pub tell: Arc<dyn Fn() + Send + Sync>,
    pub list: Arc<dyn SharedList>,
    /// See `RemoteHost`.
    pub access: Arc<Mutex<()>>,
    pub(super) work: Work,
}

/// Work under way. Once closed, none begins, and whoever closes waits a moment for the rest.
#[derive(Default)]
pub(super) struct Work {
    state: Mutex<(bool, usize)>,
    done: Condvar,
}

/// One piece of work; it is over when this is dropped.
pub struct Working(Arc<Core>);

impl Drop for Working {
    fn drop(&mut self) {
        lock(&self.0.work.state).1 -= 1;
        self.0.work.done.notify_all();
    }
}

impl Core {
    /// `None`: the host is closing.
    pub fn begin(self: &Arc<Self>) -> Option<Working> {
        let mut s = lock(&self.work.state);
        if s.0 {
            return None;
        }
        s.1 += 1;
        Some(Working(self.clone()))
    }

    /// Nothing begins from now on; what is under way gets a moment to end, so that it doesn't meet another profile.
    pub fn close(&self) {
        let mut s = lock(&self.work.state);
        s.0 = true;
        let _ = self
            .work
            .done
            .wait_timeout_while(s, Duration::from_secs(1), |s| s.1 > 0);
    }

    /// The database of the profile the host was started for.
    pub fn with<T>(&self, f: impl FnOnce(&mut Session) -> AppResult<T>) -> AppResult<T> {
        self.flow.state().with(|s| {
            if s.meta.id != self.profile {
                return Err(AppError::Locked);
            }
            f(s)
        })
    }

    /// Write down what a device did, in one of our own words. Off the async threads: the database may be busy.
    pub fn log(self: &Arc<Self>, device: i64, name: &str, what: &'static str) {
        let Some(work) = self.begin() else { return };
        let name = name.to_string();
        tokio::task::spawn_blocking(move || {
            let now = crate::store::now_ms();
            let r = work.0.with(|s| {
                trust::seen(&s.conn, device, now)?;
                trust::log(&s.conn, Some(device), &name, what, now)
            });
            if let Err(e) = r {
                log::warn!("remote: not written to the log: {}", e.log_line());
            }
        });
    }
}
