//! Chat entries and the steps written in the chat.

use crate::error::AppResult;
use crate::store::{self, messages, processes};

use super::S;

#[tauri::command]
pub async fn messages_day(state: S<'_>, day: String) -> AppResult<Vec<messages::Message>> {
    state.with(|s| messages::list_day(&s.conn, &day))
}

#[tauri::command]
pub async fn message_send(
    state: S<'_>,
    day: String,
    body: String,
    attachment_ids: Vec<String>,
) -> AppResult<messages::Message> {
    state.with(|s| messages::add_text(&s.conn, &day, &body, &attachment_ids, store::now_ms()))
}

#[tauri::command]
pub async fn message_edit(state: S<'_>, id: i64, body: String) -> AppResult<messages::Message> {
    state.with(|s| messages::edit(&s.conn, id, &body, store::now_ms()))
}

/// Renames a process from the "Processes" tab (the first line of the entry); the task and the report follow.
#[tauri::command]
pub async fn message_rename(state: S<'_>, id: i64, title: String) -> AppResult<messages::Message> {
    state.with(|s| messages::rename(&s.conn, id, &title, store::now_ms()))
}

/// Entry marker (emoji or symbols; empty removes it). Not included in the report.
#[tauri::command]
pub async fn message_mark(state: S<'_>, id: i64, mark: String) -> AppResult<messages::Message> {
    state.with(|s| messages::set_mark(&s.conn, id, &mark))
}

/// Processes for the chat's left panel.
#[tauri::command]
pub async fn chat_processes(state: S<'_>, day: String) -> AppResult<Vec<messages::Message>> {
    state.with(|s| messages::chat_processes(&s.conn, &day))
}

/// A message written in the chat while a process is selected becomes a new step of that process.
#[tauri::command]
pub async fn chat_step(
    state: S<'_>,
    ref_type: String,
    ref_id: i64,
    parent_id: Option<i64>,
    text: String,
    attachment_ids: Vec<String>,
) -> AppResult<Vec<processes::Step>> {
    state.with(|s| {
        processes::add_from_chat(
            &s.conn,
            &ref_type,
            ref_id,
            parent_id,
            &text,
            &attachment_ids,
            store::now_ms(),
        )
    })
}

#[tauri::command]
pub async fn message_delete(state: S<'_>, id: i64) -> AppResult<()> {
    state.with(|s| messages::delete(&s.conn, id))
}
