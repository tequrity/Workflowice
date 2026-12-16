//! Reminder windows.

use std::collections::HashMap;

use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};

use crate::error::{AppError, AppResult};

use super::S;

#[tauri::command]
pub async fn reminder_payload(state: S<'_>, label: String) -> AppResult<Value> {
    let map = state
        .reminder_payloads
        .lock()
        .map_err(|_| AppError::Other(crate::tr!(StateUnavailable)))?;
    map.get(&label)
        .cloned()
        .ok_or_else(|| AppError::NotFound(crate::tr!(WhatReminder)))
}

#[tauri::command]
pub async fn reminder_close(app: AppHandle, state: S<'_>, label: String) -> AppResult<()> {
    if let Ok(mut m) = state.reminder_payloads.lock() {
        m.remove(&label);
    }
    if let Some(w) = app.get_webview_window(&label) {
        let _ = w.close();
    }
    crate::reminders::restack(&app);
    Ok(())
}

/// "Note" in a reminder: shows the main window with the note the event was created from.
#[tauri::command]
pub async fn reminder_open_note(
    app: AppHandle,
    state: S<'_>,
    label: String,
    note_id: String,
) -> AppResult<()> {
    crate::window::show_main(&app);
    let _ = app.emit_to("main", "open-note", note_id);
    reminder_close(app, state, label).await
}

/// "Open" in a reminder: shows the main window on the event's day.
#[tauri::command]
pub async fn reminder_open(
    app: AppHandle,
    state: S<'_>,
    label: String,
    day: String,
    event_id: i64,
) -> AppResult<()> {
    crate::window::show_main(&app);
    let mut payload = HashMap::new();
    payload.insert("day", Value::from(day));
    payload.insert("eventId", Value::from(event_id));
    let _ = app.emit_to("main", "open-event", payload);
    reminder_close(app, state, label).await
}
