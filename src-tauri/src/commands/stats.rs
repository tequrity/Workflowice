//! Statistics of the user's own work and of agents.

use crate::error::{AppError, AppResult};
use crate::store::{self, stats};

use super::S;

#[tauri::command]
pub async fn stats_days(state: S<'_>, days: Vec<String>) -> AppResult<Vec<stats::DayStats>> {
    if days.len() > 400 {
        return Err(AppError::Invalid(crate::tr!(TooManyDays)));
    }
    state.with(|s| stats::for_days(&s.conn, &days, store::now_ms()))
}

/// One day's tasks for the timeline.
#[tauri::command]
pub async fn stats_day_tasks(state: S<'_>, day: String) -> AppResult<Vec<stats::DayTask>> {
    state.with(|s| stats::day_tasks(&s.conn, &day, store::now_ms()))
}

/// Agent work by day and channel.
#[tauri::command]
pub async fn stats_agents(state: S<'_>, days: Vec<String>) -> AppResult<Vec<stats::AgentDay>> {
    if days.len() > 400 {
        return Err(AppError::Invalid(crate::tr!(TooManyDays)));
    }
    state.with(|s| {
        stats::agents_for_days(
            &s.conn,
            &days,
            store::now_ms(),
            crate::flow::worklog::commits_in,
        )
    })
}
