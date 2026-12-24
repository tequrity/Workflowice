//! Commands of the Flow channel menu for agent sessions: list them, show one as a chat, export and import (the work is
//! in `flow_service`). Starting a new or a chosen session is `flow_start` with `from` (see `flow_commands`).

use std::path::PathBuf;

use tauri::State;

use crate::error::{AppError, AppResult};
use crate::flow::feed::page;
use crate::flow_commands::blocking;
use crate::flow_service::{FeedAsk, FeedView, Flow, Imported, SessionsView};
use crate::tr;

type F<'a> = State<'a, Flow>;

/// The agent's sessions in the channel folder, the latest first.
#[tauri::command]
pub async fn flow_sessions(flow: F<'_>, id: i64) -> AppResult<SessionsView> {
    blocking(&flow, move |f| f.sessions(id)).await
}

/// The channel's conversation as a chat: the session `session` (or the folder's latest), from item `have` on. `stamp`
/// is what the page got last time for this session.
#[tauri::command]
pub async fn flow_feed(
    flow: F<'_>,
    id: i64,
    session: Option<String>,
    stamp: Option<String>,
    have: usize,
    all: bool,
) -> AppResult<FeedView> {
    let ask = FeedAsk {
        session,
        stamp,
        page: page::Ask {
            have,
            all,
            ..Default::default()
        },
    };
    blocking(&flow, move |f| f.feed(id, &ask)).await
}

/// Export a session of the channel's agent into a new folder in `dest`. Returns the folder.
#[tauri::command]
pub async fn flow_session_export(
    flow: F<'_>,
    id: i64,
    session: String,
    dest: PathBuf,
) -> AppResult<String> {
    blocking(&flow, move |f| {
        let dir = f.export_session(id, &session, &dest)?;
        Ok(dir.to_string_lossy().into_owned())
    })
    .await
}

/// Import a conversation into the channel: a Workflowice export folder, a `.md` file, or a chat export archive.
#[tauri::command]
pub async fn flow_session_import(flow: F<'_>, id: i64, path: PathBuf) -> AppResult<Imported> {
    blocking(&flow, move |f| f.import_session(id, &path)).await
}

/// Take one conversation of a chat export archive into the channel; the returned text hands it to the agent.
#[tauri::command]
pub async fn flow_chat_take(
    flow: F<'_>,
    id: i64,
    path: PathBuf,
    chat: String,
) -> AppResult<String> {
    blocking(&flow, move |f| f.take_chat(id, &path, &chat)).await
}

/// Keep a file pasted or dropped into the channel (bytes in the call body, its name in the `x-name` header) and return
/// its path, quoted for the agent's prompt. Old pasted files are removed on the way.
#[tauri::command]
pub async fn flow_file_save(flow: F<'_>, request: tauri::ipc::Request<'_>) -> AppResult<String> {
    let h = |k: &str| {
        request
            .headers()
            .get(k)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string)
    };
    let id: i64 = h("x-channel")
        .and_then(|v| v.parse().ok())
        .ok_or_else(|| AppError::Invalid(tr!(ErrFileBytesExpected)))?;
    // The name comes percent-encoded (headers are ASCII).
    let name = h("x-name").map(|n| percent_decode(&n)).unwrap_or_default();
    let bytes = crate::upload::request_bytes(&request)?;
    let bytes = bytes.into_owned();
    blocking(&flow, move |f| f.keep_file(id, &name, &bytes)).await
}

/// What a paste key puts into a channel where the system sends no paste event of its own (Linux): the clipboard's
/// text, or, if it holds a picture, the path of that picture kept for the agent (with a space after it).
#[tauri::command]
pub async fn flow_clipboard_paste(flow: F<'_>, id: i64) -> AppResult<String> {
    blocking(&flow, move |f| {
        f.channel(id)?;
        let text = crate::primary::clipboard_text().map_err(|e| AppError::Other(e.into()))?;
        if !text.is_empty() {
            return Ok(text);
        }
        let Some(png) = crate::primary::clipboard_png() else {
            return Ok(String::new());
        };
        let name = chrono::Local::now()
            .format("pasted %Y-%m-%d %H-%M-%S.png")
            .to_string();
        Ok(format!("{} ", f.keep_file(id, &name, &png)?))
    })
    .await
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Ok(v) =
                u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or(""), 16)
        {
            out.push(v);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Open the channel's folder in the file manager.
#[tauri::command]
pub async fn flow_open_dir(app: tauri::AppHandle, flow: F<'_>, id: i64) -> AppResult<()> {
    let ch = flow.channel(id)?;
    use tauri_plugin_opener::OpenerExt;
    app.opener()
        .open_path(&ch.dir, None::<&str>)
        .map_err(crate::error::open_failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_encoded_names_are_decoded() {
        assert_eq!(
            percent_decode("%D0%B1%D0%B0%D0%B3%20shot.png"),
            "баг shot.png"
        );
        assert_eq!(percent_decode("a%2"), "a%2");
    }
}
