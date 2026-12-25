//! The own agent of the running app, for remote devices.

use serde_json::Value;
use tauri::{AppHandle, Manager};

use super::OwnAgent;
use crate::error::AppResult;
use crate::local::agent::Decision;
use crate::local_commands::{self as local, Busy, Conversations, LocalState};
use crate::state::AppState;
use crate::store::local_messages;

pub struct AppAgent(pub AppHandle);

impl OwnAgent for AppAgent {
    fn conversations(&self, channel: i64) -> AppResult<Conversations> {
        local::conversations(&self.0.state::<AppState>(), channel)
    }

    fn history(&self, channel: i64, conversation: &str) -> AppResult<Vec<Value>> {
        let state = self.0.state::<AppState>();
        local::check_in(&state, channel, conversation)?;
        state.with(|s| local_messages::list(&s.conn, conversation))
    }

    fn busy(&self) -> Busy {
        local::busy(&self.0.state::<LocalState>())
    }

    fn send(&self, channel: i64, conversation: Option<String>, text: &str) -> AppResult<String> {
        if let Some(c) = &conversation {
            local::check_in(&self.0.state::<AppState>(), channel, c)?;
        }
        local::send(&self.0, channel, conversation, text)
    }

    fn answer(&self, channel: i64, ask: u64, decision: Decision) -> AppResult<()> {
        local::answer_in(&self.0.state::<LocalState>(), channel, ask, decision)
    }

    fn stop(&self, channel: i64) -> AppResult<()> {
        local::stop_turn(&self.0.state::<LocalState>(), channel)
    }
}
