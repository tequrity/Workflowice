//! What happens in Flow, for whoever shows it: the app's window and any other client. The core only knows
//! [`EventSink`]; how an event reaches a client is the sink's business.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

use serde::Serialize;

/// What happened to a channel's process.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum StatusKind {
    Start,
    Exit,
    /// New output while nobody is viewing the channel.
    Unread,
    /// The agent is waiting for the user.
    Waiting,
    /// The channel is no longer waiting, or its new output was seen.
    Seen,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub id: i64,
    /// The channel's permanent name for clients: SQLite may give a deleted channel's `id` to a new one.
    pub uid: String,
    pub kind: StatusKind,
    pub code: Option<u32>,
    /// Agent notification text ("waiting").
    pub message: Option<String>,
}

/// What happened to the channel list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Change {
    Created,
    Renamed,
    Edited,
    Reordered,
    Deleted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelsChanged {
    pub change: Change,
    /// The channel concerned; `None` for a new order.
    pub id: Option<i64>,
    pub uid: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FlowEvent {
    Status(Status),
    Channels(ChannelsChanged),
    /// For clients other than the app's window, which hears about its own agent directly.
    OwnAgent(OwnAgentEvent),
}

/// Something happened in a turn of the own agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnAgentEvent {
    /// The channel's.
    pub uid: String,
    pub conversation: String,
    /// `local::agent::Event` as the page gets it.
    pub event: serde_json::Value,
}

/// A client's end. Called on the thread where the event happened, so it must not wait for the client: a remote one puts
/// the event into a queue of its own.
pub trait EventSink: Send + Sync {
    fn emit(&self, event: &FlowEvent);
}

/// Every client that wants to know.
#[derive(Default)]
pub struct Events {
    sinks: RwLock<Vec<(u64, Arc<dyn EventSink>)>>,
    last: AtomicU64,
}

impl Events {
    /// Returns the number to unsubscribe with.
    pub fn subscribe(&self, sink: Arc<dyn EventSink>) -> u64 {
        let n = self.last.fetch_add(1, Ordering::Relaxed) + 1;
        self.sinks
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .push((n, sink));
        n
    }

    pub fn unsubscribe(&self, n: u64) {
        self.sinks
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|(id, _)| *id != n);
    }

    pub fn emit(&self, event: &FlowEvent) {
        // Without the lock: a sink may unsubscribe itself.
        let sinks: Vec<_> = self
            .sinks
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .map(|(_, s)| s.clone())
            .collect();
        for s in sinks {
            s.emit(event);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Kept(Mutex<Vec<FlowEvent>>);
    impl EventSink for Kept {
        fn emit(&self, e: &FlowEvent) {
            self.0.lock().unwrap().push(e.clone());
        }
    }

    #[test]
    fn every_subscriber_gets_an_event_until_it_unsubscribes() {
        let events = Events::default();
        let (a, b) = (Arc::new(Kept::default()), Arc::new(Kept::default()));
        let n = events.subscribe(a.clone());
        events.subscribe(b.clone());
        let e = FlowEvent::Channels(ChannelsChanged {
            change: Change::Reordered,
            id: None,
            uid: None,
        });
        events.emit(&e);
        events.unsubscribe(n);
        events.emit(&e);
        assert_eq!(
            (a.0.lock().unwrap().len(), b.0.lock().unwrap().len()),
            (1, 2)
        );
    }

    #[test]
    fn events_have_the_names_the_page_knows() {
        let s = Status {
            id: 3,
            uid: "u".into(),
            kind: StatusKind::Waiting,
            code: None,
            message: None,
        };
        assert_eq!(
            serde_json::to_value(s).unwrap(),
            serde_json::json!({"id": 3, "uid": "u", "kind": "waiting", "code": null, "message": null})
        );
    }
}
