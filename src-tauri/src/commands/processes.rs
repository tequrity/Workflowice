//! Processes: steps of a task or event.

use tauri::{AppHandle, Emitter};

use crate::error::{AppError, AppResult};
use crate::store::{self, processes};

use super::S;

#[tauri::command]
pub async fn process_items(
    state: S<'_>,
    from: String,
    to: String,
) -> AppResult<Vec<processes::Item>> {
    state.with(|s| processes::items(&s.conn, &from, &to))
}

/// Cancel a process or take the cancellation back; its sub-items and time stay.
#[tauri::command]
pub async fn process_cancel(
    app: AppHandle,
    state: S<'_>,
    ref_type: String,
    ref_id: i64,
    on: bool,
) -> AppResult<()> {
    let now = store::now_ms();
    state.with(|s| store::cancel::set(&s.conn, &ref_type, ref_id, on, now))?;
    let _ = app.emit("planner-changed", ());
    Ok(())
}

/// How many nested steps are deleted along with a step.
#[tauri::command]
pub async fn process_step_descendants(state: S<'_>, id: i64) -> AppResult<i64> {
    state.with(|s| processes::descendants(&s.conn, id))
}

#[tauri::command]
pub async fn process_steps(
    state: S<'_>,
    ref_type: String,
    ref_id: i64,
) -> AppResult<Vec<processes::Step>> {
    state.with(|s| processes::list(&s.conn, &ref_type, ref_id))
}

#[tauri::command]
#[allow(clippy::too_many_arguments)] // one command for all step actions — the arguments are optional
pub async fn process_step(
    state: S<'_>,
    action: String,
    ref_type: Option<String>,
    ref_id: Option<i64>,
    id: Option<i64>,
    parent_id: Option<i64>,
    title: Option<String>,
    body: Option<String>,
    delta: Option<i64>,
) -> AppResult<Vec<processes::Step>> {
    let now = store::now_ms();
    let (title, body) = (title.unwrap_or_default(), body.unwrap_or_default());
    state.with(|s| match (action.as_str(), ref_type, ref_id, id) {
        ("add", Some(t), Some(r), _) => {
            processes::add(&s.conn, &t, r, parent_id, &title, &body, now)
        }
        ("update", _, _, Some(i)) => processes::update(&s.conn, i, &title, &body, now),
        ("delete", _, _, Some(i)) => processes::delete(&s.conn, i),
        ("move", _, _, Some(i)) => processes::move_step(&s.conn, i, delta.unwrap_or(0)),
        _ => Err(AppError::Invalid(crate::tr!(BadStepAction))),
    })
}
