//! Commands invoked by the UI (`invoke`), one module per domain. A thin layer: session check and calls into the `store`
//! modules.

mod app;
mod attachments;
mod chat;
mod data;
mod notes;
mod planner;
mod processes;
mod profiles;
mod reminders;
mod reports;
mod stats;
mod tasks;

use tauri::State;

use crate::state::AppState;

pub use app::*;
pub use attachments::*;
pub use chat::*;
pub use data::*;
pub use notes::*;
pub use planner::*;
pub use processes::*;
pub use profiles::*;
pub use reminders::*;
pub use reports::*;
pub use stats::*;
pub use tasks::*;

type S<'a> = State<'a, AppState>;
