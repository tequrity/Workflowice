//! Task timers, including work left unfinished the day before.

use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::error::{AppError, AppResult};
use crate::store::{self, tasks};

use super::S;

#[tauri::command]
pub async fn tasks_active(state: S<'_>) -> AppResult<Vec<tasks::Task>> {
    state.with(|s| tasks::active(&s.conn))
}

#[tauri::command]
pub async fn task_start_for_message(state: S<'_>, message_id: i64) -> AppResult<tasks::Task> {
    state.with(|s| tasks::start_for_message(&s.conn, message_id, store::now_ms()))
}

#[tauri::command]
pub async fn task_action(
    app: AppHandle,
    state: S<'_>,
    id: i64,
    action: String,
) -> AppResult<tasks::Task> {
    let now = store::now_ms();
    let t = state.with(|s| {
        let t = match action.as_str() {
            "pause" => tasks::pause(&s.conn, id, now),
            "resume" => tasks::resume(&s.conn, id, now),
            "finish" => tasks::finish(&s.conn, id, now),
            _ => Err(AppError::Invalid(crate::tr!(
                UnknownAction,
                action = action
            ))),
        }?;
        tasks::sync_event(&s.conn, &t, now)?;
        Ok(t)
    })?;
    // The action may come from the "task running long" reminder window, so the main window has to be told.
    let _ = app.emit("planner-changed", ());
    Ok(t)
}

/// Work left unfinished the day before: the tasks and a suggested end time.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OvernightInfo {
    tasks: Vec<store::overnight::Overnight>,
    suggested: i64,
}

#[tauri::command]
pub async fn tasks_overnight(state: S<'_>) -> AppResult<OvernightInfo> {
    use store::overnight;
    let today = store::today();
    let (start, _) = store::stats::day_bounds(&today).unwrap_or((0, 0));
    state.with(|s| {
        let tasks = overnight::pending(&s.conn, &today, start)?;
        let suggested = match tasks.iter().map(|t| t.since).min() {
            Some(since) => overnight::suggested_end(&s.conn, since, start)?,
            None => start,
        };
        Ok(OvernightInfo { tasks, suggested })
    })
}

#[tauri::command]
pub async fn tasks_overnight_resolve(
    app: AppHandle,
    state: S<'_>,
    items: Vec<(i64, store::overnight::Action)>,
    at: i64,
) -> AppResult<()> {
    let now = store::now_ms();
    let today = store::day_of(now);
    state.with(|s| {
        for (id, action) in &items {
            store::overnight::resolve(&s.conn, *id, *action, at, &today, now)?;
        }
        Ok(())
    })?;
    let _ = app.emit("planner-changed", ());
    Ok(())
}

#[tauri::command]
pub async fn task_rename(state: S<'_>, id: i64, title: String) -> AppResult<tasks::Task> {
    state.with(|s| tasks::rename(&s.conn, id, &title))
}

#[tauri::command]
pub async fn task_delete(state: S<'_>, id: i64) -> AppResult<()> {
    state.with(|s| tasks::delete(&s.conn, id))
}
