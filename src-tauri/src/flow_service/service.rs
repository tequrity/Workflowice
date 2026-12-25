//! The service itself: the app's state, who hears about events, and what is remembered about running channels.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::Instant;

use crate::error::AppResult;
use crate::flow::events::{Change, ChannelsChanged, Events, FlowEvent, Status, StatusKind};
use crate::flow::{feed, tmux};
use crate::state::AppState;
use crate::store::channels::{self, Channel};

/// Where the service lives: whoever owns the app's state.
pub trait Host: Send + Sync + 'static {
    fn state(&self) -> &AppState;

    /// A tmux server of its own instead of the app's (tests).
    fn tmux_socket(&self) -> Option<PathBuf> {
        None
    }
}

/// A cheap handle to the one service of the app.
#[derive(Clone)]
pub struct Flow(Arc<Inner>);

/// What a session's items were read from (its stamp), and the items.
pub(super) type Chat = (String, Arc<Vec<feed::Item>>);

pub(super) struct Inner {
    host: Box<dyn Host>,
    events: Events,
    /// One start, stop or deletion of a channel at a time: a channel deleted while it is starting must not leave an
    /// agent running.
    ops: Mutex<HashMap<i64, Arc<Mutex<()>>>>,
    /// Channels just started in tmux: their session appears a moment after launch, and without this list a channel list
    /// re-read right after "Start again" would show the channel as "not in tmux".
    pub(super) in_tmux: Mutex<HashSet<i64>>,
    /// Which theme (dark = `true`) the Claude Code running in the channel uses: the UI compares it to the app theme and
    /// offers to restart the channel. Recorded on every launch and on attaching to a tmux session, including one
    /// started by a previous version.
    pub(super) agent_dark: Mutex<HashMap<i64, bool>>,
    /// Whether the channel history in tmux was scrolled before typing (see `tmux::Scrolled`).
    pub(super) scrolled: Mutex<HashMap<i64, tmux::Scrolled>>,
    /// When the channel's screen was last drawn again at the app's request.
    pub(super) redrawn: Mutex<HashMap<i64, Instant>>,
    /// The chats read last, by agent and session; the latest at the end. A long one is large, so only a few stay.
    pub(super) chats: Mutex<Vec<((String, String), Chat)>>,
}

/// The lock, whatever happened to a thread that held it: these maps are valid after any step.
pub(super) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Remember or forget a channel's value.
pub(super) fn set<K: Eq + Hash, V>(m: &Mutex<HashMap<K, V>>, k: K, v: Option<V>) {
    match v {
        Some(v) => lock(m).insert(k, v),
        None => lock(m).remove(&k),
    };
}

impl Flow {
    pub fn new(host: impl Host) -> Self {
        Self(Arc::new(Inner {
            host: Box::new(host),
            events: Events::default(),
            ops: Mutex::default(),
            in_tmux: Mutex::default(),
            agent_dark: Mutex::default(),
            scrolled: Mutex::default(),
            redrawn: Mutex::default(),
            chats: Mutex::default(),
        }))
    }

    /// For what outlives a request: a running process must not keep the service alive.
    pub(super) fn weak(&self) -> WeakFlow {
        WeakFlow(Arc::downgrade(&self.0))
    }

    /// Subscribe here to channel status and changes of the channel list.
    pub fn events(&self) -> &Events {
        &self.0.events
    }

    pub fn state(&self) -> &AppState {
        self.0.host.state()
    }

    pub(super) fn inner(&self) -> &Inner {
        &self.0
    }

    pub(super) fn tmux_socket(&self) -> Option<PathBuf> {
        self.0.host.tmux_socket()
    }

    /// The channel's turn to be started, stopped or deleted: lock the result.
    pub(super) fn op(&self, id: i64) -> Arc<Mutex<()>> {
        lock(&self.0.ops).entry(id).or_default().clone()
    }

    pub fn channel(&self, id: i64) -> AppResult<Channel> {
        self.state().with(|s| channels::get(&s.conn, id))
    }

    /// The channel another device means. It names channels only by `uid`; see [`Channel::uid`].
    pub fn channel_by_uid(&self, uid: &str) -> AppResult<Channel> {
        self.state().with(|s| channels::by_uid(&s.conn, uid))
    }

    pub(super) fn emit_status(
        &self,
        ch: &Channel,
        kind: StatusKind,
        code: Option<u32>,
        message: Option<String>,
    ) {
        self.0.events.emit(&FlowEvent::Status(Status {
            id: ch.id,
            uid: ch.uid.clone(),
            kind,
            code,
            message,
        }));
    }

    /// Tell every client about a change of the list. `None`: the order.
    pub(super) fn emit_change(&self, change: Change, ch: Option<&Channel>) {
        self.0.events.emit(&FlowEvent::Channels(ChannelsChanged {
            change,
            id: ch.map(|c| c.id),
            uid: ch.map(|c| c.uid.clone()),
        }));
    }
}

pub(super) struct WeakFlow(Weak<Inner>);

impl WeakFlow {
    pub(super) fn upgrade(&self) -> Option<Flow> {
        self.0.upgrade().map(Flow)
    }
}
