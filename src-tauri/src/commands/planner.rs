//! Planner: events, countdowns and recurring series.

use tauri::{AppHandle, Emitter};

use crate::error::{AppError, AppResult};
use crate::store::{self, events, messages};

use super::S;

#[tauri::command]
pub async fn events_range(state: S<'_>, from: String, to: String) -> AppResult<Vec<events::Event>> {
    state.with(|s| events::list_range(&s.conn, &from, &to))
}

/// New event. `note_day` is the chat day that shows the system entry about it.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn event_create(
    app: AppHandle,
    state: S<'_>,
    title: String,
    start_at: i64,
    offsets: Vec<i64>,
    note_day: Option<String>,
    repeat: Option<String>,
    until: Option<String>,
    note_id: Option<String>,
) -> AppResult<events::Event> {
    let now = store::now_ms();
    let e = state.with(|s| {
        let e = match repeat.as_deref().filter(|r| !r.is_empty()) {
            Some(rule) => store::series::create(
                &s.conn,
                &title,
                start_at,
                &offsets,
                rule,
                until.as_deref(),
                now,
            )?,
            None => events::create(&s.conn, &title, start_at, &offsets, now)?,
        };
        if let Some(d) = note_day {
            messages::add_event_note(&s.conn, &d, e.id, now)?;
        }
        // An event created from a note (the "Remind" button): its reminder offers to open the note.
        match note_id.as_deref().filter(|n| !n.is_empty()) {
            Some(n) => events::set_note(&s.conn, e.id, Some(n)),
            None => Ok(e),
        }
    })?;
    let _ = app.emit("planner-changed", ());
    Ok(e)
}

#[tauri::command]
pub async fn event_countdown(
    app: AppHandle,
    state: S<'_>,
    title: String,
    minutes: i64,
    note_day: Option<String>,
) -> AppResult<events::Event> {
    let now = store::now_ms();
    let e = state.with(|s| {
        let e = events::countdown(&s.conn, &title, minutes, now)?;
        if let Some(d) = note_day {
            messages::add_event_note(&s.conn, &d, e.id, now)?;
        }
        Ok(e)
    })?;
    let _ = app.emit("planner-changed", ());
    Ok(e)
}

#[tauri::command]
pub async fn event_get(state: S<'_>, id: i64) -> AppResult<events::Event> {
    state.with(|s| events::get(&s.conn, id))
}

/// Edits an event. For a recurring one, `scope = "following"` changes this and the following events (with a new
/// `repeat` rule; empty stops repeating), anything else only this one. A regular event with `repeat` starts a series.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn event_update(
    app: AppHandle,
    state: S<'_>,
    id: i64,
    title: String,
    start_at: i64,
    offsets: Vec<i64>,
    scope: Option<String>,
    repeat: Option<String>,
    until: Option<String>,
) -> AppResult<events::Event> {
    let now = store::now_ms();
    let rule = repeat.as_deref().filter(|r| !r.is_empty());
    let e = state.with(|s| {
        let cur = events::get(&s.conn, id)?;
        if scope.as_deref() == Some("following") || (cur.series_id.is_none() && rule.is_some()) {
            store::series::update_following(
                &s.conn,
                id,
                &title,
                start_at,
                &offsets,
                rule,
                until.as_deref(),
                now,
            )
        } else {
            events::update(&s.conn, id, &title, start_at, &offsets, now)
        }
    })?;
    let _ = app.emit("planner-changed", ());
    Ok(e)
}

#[tauri::command]
pub async fn event_set_status(
    app: AppHandle,
    state: S<'_>,
    id: i64,
    status: String,
) -> AppResult<events::Event> {
    let e = state.with(|s| events::set_status(&s.conn, id, &status, store::now_ms()))?;
    let _ = app.emit("planner-changed", ());
    Ok(e)
}

#[tauri::command]
pub async fn event_delete(
    app: AppHandle,
    state: S<'_>,
    id: i64,
    scope: Option<String>,
) -> AppResult<()> {
    state.with(|s| {
        if scope.as_deref() == Some("following") {
            store::series::delete_following(&s.conn, id)
        } else {
            events::delete(&s.conn, id)
        }
    })?;
    let _ = app.emit("planner-changed", ());
    Ok(())
}

#[tauri::command]
pub async fn event_comment(
    state: S<'_>,
    action: String,
    event_id: Option<i64>,
    comment_id: Option<i64>,
    body: Option<String>,
) -> AppResult<events::Event> {
    let now = store::now_ms();
    let body = body.unwrap_or_default();
    state.with(|s| match (action.as_str(), event_id, comment_id) {
        ("add", Some(e), _) => events::add_comment(&s.conn, e, &body, now),
        ("edit", _, Some(c)) => events::edit_comment(&s.conn, c, &body, now),
        ("delete", _, Some(c)) => events::delete_comment(&s.conn, c),
        _ => Err(AppError::Invalid(crate::tr!(BadCommentAction))),
    })
}

#[tauri::command]
pub async fn event_snooze(state: S<'_>, id: i64, minutes: i64) -> AppResult<events::Event> {
    state.with(|s| events::snooze(&s.conn, id, minutes, store::now_ms()))
}
