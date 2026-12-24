//! Commands of the Flow channel menu for agent sessions: list them, export one as a pack, import a conversation (a
//! pack, a `.md`, a web chat's export archive) into the channel, and keep files pasted into the channel. Starting a
//! new or a chosen session is `flow_start` with `from` (see `flow_commands`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

use serde::Serialize;
use tauri::State;

use crate::error::{AppError, AppResult};
use crate::flow::sessions::{self, chats, pack};
use crate::flow::transcripts::{Conversation, Meta};
use crate::flow::{agents, drops, feed};
use crate::state::AppState;
use crate::store::{channels, local_messages};
use crate::tr;

type S<'a> = State<'a, AppState>;

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> AppResult<T> + Send + 'static,
) -> AppResult<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| AppError::Other(e.to_string().into()))?
}

fn channel(state: &AppState, id: i64) -> AppResult<channels::Channel> {
    state.with(|s| channels::get(&s.conn, id))
}

fn agent_name(agent: &str) -> String {
    match agent {
        agents::LOCAL => "Workflowice".into(),
        a => agents::find(a).map_or_else(|| a.to_string(), |x| x.name.to_string()),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionsView {
    /// Whether the app can read this agent's sessions (otherwise only "new" and "continue" are offered).
    pub supported: bool,
    pub sessions: Vec<sessions::Session>,
    /// Context the latest session used at its last reply, tokens (for the "long conversation" hint).
    pub context_tokens: Option<u64>,
}

/// The agent's sessions in the channel folder, the latest first.
#[tauri::command]
pub async fn flow_sessions(state: S<'_>, id: i64) -> AppResult<SessionsView> {
    let ch = channel(&state, id)?;
    blocking(move || {
        let env = agents::shell_env();
        let Some(store) = sessions::store(&ch.agent) else {
            return Ok(SessionsView {
                supported: false,
                sessions: vec![],
                context_tokens: None,
            });
        };
        let cwd = Path::new(&ch.dir);
        let list = store.list(cwd, &env);
        let context_tokens = list
            .first()
            .and_then(|s| store.context_tokens(cwd, &env, &s.id));
        Ok(SessionsView {
            supported: true,
            sessions: list,
            context_tokens,
        })
    })
    .await
}

/// The part of a channel's chat the page doesn't have yet.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FeedView {
    /// Whether the app can show this agent's conversation as a chat.
    pub supported: bool,
    /// The session shown: the one asked for, or the folder's latest.
    pub session: Option<String>,
    /// What the session looked like when read; the page sends it back so an unchanged session costs nothing.
    pub stamp: Option<String>,
    /// All the items the chat has.
    pub total: usize,
    /// `items` replace the page's items from this index on; `None` when nothing changed.
    pub start: usize,
    pub items: Option<Vec<feed::Item>>,
}

/// Items a page gets again from the end of what it has: a call's result lands on an item it already has.
const FEED_AGAIN: usize = 30;
/// Items a page gets at first; earlier ones on request (`all`).
const FEED_FIRST: usize = 400;

type FeedCache = HashMap<(String, String), (String, Arc<Vec<feed::Item>>)>;

/// The channel's conversation as a chat: the session `session` (or the folder's latest), from item `have` on. `stamp`
/// is what the page got last time for this session.
#[tauri::command]
pub async fn flow_feed(
    state: S<'_>,
    id: i64,
    session: Option<String>,
    stamp: Option<String>,
    have: usize,
    all: bool,
) -> AppResult<FeedView> {
    static CACHE: LazyLock<Mutex<FeedCache>> = LazyLock::new(Default::default);
    let ch = channel(&state, id)?;
    blocking(move || {
        let env = agents::shell_env();
        let none = |supported| FeedView {
            supported,
            session: None,
            stamp: None,
            total: 0,
            start: 0,
            items: None,
        };
        let Some(store) = sessions::store(&ch.agent) else {
            return Ok(none(false));
        };
        let cwd = Path::new(&ch.dir);
        let session = match session.filter(|s| sessions::valid_id(s)) {
            Some(s) => s,
            None => match sessions::latest(&ch.agent, cwd, &env) {
                Some(s) => s.id,
                None => return Ok(none(true)),
            },
        };
        let key = (ch.agent.clone(), session.clone());
        let cached = CACHE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&key)
            .cloned();
        let Some(chat) = store.chat(cwd, &env, &session, cached.as_ref().map(|c| c.0.as_str()))
        else {
            return Ok(none(true));
        };
        let items = match (chat.items, cached) {
            (Some(items), _) => {
                let items = Arc::new(items);
                CACHE
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(key, (chat.stamp.clone(), items.clone()));
                items
            }
            (None, Some((_, items))) => items,
            (None, None) => return Ok(none(true)),
        };
        let total = items.len();
        let unchanged = stamp.as_deref() == Some(chat.stamp.as_str()) && have == total;
        let start = if have == 0 && !all {
            total.saturating_sub(FEED_FIRST)
        } else if all {
            0
        } else {
            have.min(total).saturating_sub(FEED_AGAIN)
        };
        Ok(FeedView {
            supported: true,
            session: Some(session),
            stamp: Some(chat.stamp),
            total,
            start,
            items: (!unchanged).then(|| items[start..].to_vec()),
        })
    })
    .await
}

fn write_pack(
    c: &Conversation,
    ch: &channels::Channel,
    agent: &str,
    original: Option<&Path>,
    dest: &Path,
    name: &str,
) -> AppResult<PathBuf> {
    let meta = Meta {
        channel: &ch.name,
        agent,
        dir: &ch.dir,
    };
    pack::write(c, &meta, crate::i18n::current(), original, dest, name).map_err(AppError::from)
}

fn pack_name(c: &Conversation, ch: &channels::Channel) -> String {
    let when = c
        .started
        .map(|d| d.format("%Y-%m-%d %H-%M ").to_string())
        .unwrap_or_default();
    format!("{when}{}", ch.name)
}

/// Export a session of the channel's agent (or, for the own agent, its conversation) into a new folder in `dest`.
/// Returns the folder.
#[tauri::command]
pub async fn flow_session_export(
    state: S<'_>,
    id: i64,
    session: String,
    dest: String,
) -> AppResult<String> {
    let ch = channel(&state, id)?;
    let local = if ch.agent == agents::LOCAL {
        Some(state.with(|s| local_messages::list(&s.conn, &session))?)
    } else {
        None
    };
    blocking(move || {
        let dest = PathBuf::from(dest);
        if !dest.is_dir() {
            return Err(AppError::Invalid(tr!(FolderMissing, path = dest.display())));
        }
        let name = agent_name(&ch.agent);
        let dir = if let Some(msgs) = local {
            let c = sessions::local::conversation(&session, &msgs);
            if c.turns.is_empty() {
                return Err(AppError::NotFound(tr!(FlowSessionGone)));
            }
            write_pack(&c, &ch, &name, None, &dest, &pack_name(&c, &ch))?
        } else {
            let store = sessions::store(&ch.agent)
                .ok_or_else(|| AppError::Invalid(tr!(FlowNoSessionHistory)))?;
            let env = agents::shell_env();
            let (c, file) = store
                .export(Path::new(&ch.dir), &env, &session)
                .ok_or_else(|| AppError::NotFound(tr!(FlowSessionGone)))?;
            write_pack(&c, &ch, &name, file.as_deref(), &dest, &pack_name(&c, &ch))?
        };
        Ok(dir.to_string_lossy().into_owned())
    })
    .await
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Imported {
    /// The same agent's session file: it became one of the agent's sessions; the UI resumes it.
    Session { id: String },
    /// Text for the agent of the current session to take the conversation over (typed into the channel by the UI).
    Prompt { text: String },
    /// A web chat's export archive: the UI lets the person pick a conversation (`flow_chat_take`).
    Archive { listing: chats::Listing },
}

/// What importing `path` into a channel of `agent` means (see [`Imported`]).
fn import(
    agent: &str,
    cwd: &Path,
    path: &Path,
    env: &std::collections::HashMap<String, String>,
) -> AppResult<Imported> {
    // A pack exported from this same agent carries the original session: take it back as is. The pack is its folder
    // or, picked in a file dialog, its `conversation.md`.
    let pack_dir = if path.file_name().is_some_and(|n| n == pack::TEXT) {
        path.parent().unwrap_or(path)
    } else {
        path
    };
    let original = pack_dir.join("original");
    if let Some(store) = sessions::store(agent)
        && original.is_dir()
        && let Some(file) = std::fs::read_dir(&original)
            .ok()
            .and_then(|rd| rd.flatten().map(|e| e.path()).next())
    {
        match store.import(cwd, env, &file) {
            Ok(id) => return Ok(Imported::Session { id }),
            // Already among the sessions (imported before, or exported on this computer): resume that one.
            Err(e) if e == "exists" => {
                if let Some(id) = file
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .filter(|s| sessions::valid_id(s))
                {
                    return Ok(Imported::Session { id: id.to_string() });
                }
            }
            Err(_) => {} // another agent's session, or unreadable: hand over the text instead
        }
    }
    if let Some(text) = pack::text_of(path) {
        return Ok(Imported::Prompt {
            text: pack::prompt(crate::i18n::current(), &text),
        });
    }
    if path.is_file() {
        return match chats::list(path) {
            Ok(listing) => Ok(Imported::Archive { listing }),
            Err(chats::Error::Unreadable) => Err(AppError::Invalid(tr!(FlowExportUnreadable))),
            Err(chats::Error::Io(e)) => Err(AppError::Other(e.into())),
            Err(_) => Err(AppError::Invalid(tr!(FlowNothingToImport))),
        };
    }
    Err(AppError::Invalid(tr!(FlowNothingToImport)))
}

/// Import a conversation into the channel: a Workflowice export folder, a `.md` file, or a chat export archive.
#[tauri::command]
pub async fn flow_session_import(state: S<'_>, id: i64, path: String) -> AppResult<Imported> {
    let ch = channel(&state, id)?;
    blocking(move || {
        import(
            &ch.agent,
            Path::new(&ch.dir),
            Path::new(&path),
            &agents::shell_env(),
        )
    })
    .await
}

/// The app's cache folder and the profile id: where the channel's files go (see `drops::dir`).
fn files_place(state: &AppState) -> AppResult<(PathBuf, String)> {
    let profile = state.with(|s| Ok(s.meta.id.clone()))?;
    let cache = state
        .temp_dir
        .parent()
        .unwrap_or(&state.temp_dir)
        .to_path_buf();
    Ok((cache, profile))
}

/// Take one conversation of a chat export archive into the channel: it is written as a pack into the channel's files
/// folder, and the returned text hands it to the agent.
#[tauri::command]
pub async fn flow_chat_take(
    state: S<'_>,
    id: i64,
    path: String,
    chat: String,
) -> AppResult<String> {
    let ch = channel(&state, id)?;
    let (cache, profile) = files_place(&state)?;
    blocking(move || {
        let dir = drops::dir(&cache, &profile, id)?;
        let (source, title, c) =
            chats::conversation(Path::new(&path), &chat).map_err(|e| match e {
                chats::Error::NotFound => AppError::NotFound(tr!(FlowSessionGone)),
                chats::Error::NotAnExport => AppError::Invalid(tr!(FlowExportNotRecognized)),
                chats::Error::Io(e) => AppError::Other(e.into()),
                chats::Error::Unreadable => AppError::Invalid(tr!(FlowExportUnreadable)),
            })?;
        let name = if title.is_empty() {
            source.name().to_string()
        } else {
            format!("{} — {title}", source.name())
        };
        let folder = write_pack(&c, &ch, source.name(), None, &dir, &name)?;
        Ok(pack::prompt(
            crate::i18n::current(),
            &folder.join(pack::TEXT),
        ))
    })
    .await
}

/// Keep a file pasted or dropped into the channel (bytes in the call body, its name in the `x-name` header) and return
/// its path, quoted for the agent's prompt. Old pasted files are removed on the way.
#[tauri::command]
pub async fn flow_file_save(state: S<'_>, request: tauri::ipc::Request<'_>) -> AppResult<String> {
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
    if bytes.len() > drops::MAX_BYTES {
        return Err(AppError::Invalid(tr!(FlowFileTooBig)));
    }
    channel(&state, id)?;
    let (cache, profile) = files_place(&state)?;
    let bytes = bytes.into_owned();
    blocking(move || {
        drops::prune(&cache, std::time::SystemTime::now());
        let dir = drops::dir(&cache, &profile, id)?;
        let p = drops::save(&dir, &name, &bytes)?;
        Ok(drops::quoted(&p))
    })
    .await
}

/// What a paste key puts into a channel where the system sends no paste event of its own (Linux): the clipboard's
/// text, or, if it holds a picture, the path of that picture kept for the agent (with a space after it).
#[tauri::command]
pub async fn flow_clipboard_paste(state: S<'_>, id: i64) -> AppResult<String> {
    channel(&state, id)?;
    let (cache, profile) = files_place(&state)?;
    blocking(move || {
        let text = crate::primary::clipboard_text().map_err(|e| AppError::Other(e.into()))?;
        if !text.is_empty() {
            return Ok(text);
        }
        let Some(png) = crate::primary::clipboard_png() else {
            return Ok(String::new());
        };
        drops::prune(&cache, std::time::SystemTime::now());
        let dir = drops::dir(&cache, &profile, id)?;
        let name = chrono::Local::now()
            .format("pasted %Y-%m-%d %H-%M-%S.png")
            .to_string();
        Ok(format!(
            "{} ",
            drops::quoted(&drops::save(&dir, &name, &png)?)
        ))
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
pub async fn flow_open_dir(app: tauri::AppHandle, state: S<'_>, id: i64) -> AppResult<()> {
    let ch = channel(&state, id)?;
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

    #[test]
    fn a_markdown_file_or_pack_becomes_a_prompt_and_other_files_are_refused() {
        let d = tempfile::tempdir().unwrap();
        let md = d.path().join("chat.md");
        std::fs::write(&md, "# x").unwrap();
        let env = std::collections::HashMap::new();
        let got = import("codex", d.path(), &md, &env).unwrap();
        assert!(
            matches!(got, Imported::Prompt { ref text } if text.contains("chat.md")),
            "{got:?}"
        );
        // The same agent's pack, picked by its text file: the original session goes back as a session, and a second
        // time it is resumed rather than copied again.
        let cfg = tempfile::tempdir().unwrap();
        let env = std::collections::HashMap::from([(
            "CLAUDE_CONFIG_DIR".to_string(),
            cfg.path().to_string_lossy().into_owned(),
        )]);
        let pack = d.path().join("pack");
        std::fs::create_dir_all(pack.join("original")).unwrap();
        std::fs::write(pack.join(pack::TEXT), "# x").unwrap();
        let line = serde_json::json!({"type":"user","sessionId":"s-9","timestamp":"2026-12-20T10:00:00Z",
            "message":{"role":"user","content":"hi"}});
        std::fs::write(pack.join("original/s-9.jsonl"), line.to_string()).unwrap();
        let back = Imported::Session { id: "s-9".into() };
        assert_eq!(
            import("claude", d.path(), &pack.join(pack::TEXT), &env).unwrap(),
            back
        );
        assert_eq!(import("claude", d.path(), &pack, &env).unwrap(), back);
        // Another agent gets the text instead.
        assert!(matches!(
            import("codex", d.path(), &pack, &env).unwrap(),
            Imported::Prompt { .. }
        ));
        let txt = d.path().join("a.txt");
        std::fs::write(&txt, "x").unwrap();
        assert!(import("codex", d.path(), &txt, &env).is_err());
        assert!(import("codex", d.path(), &d.path().join("missing"), &env).is_err());
    }
}
