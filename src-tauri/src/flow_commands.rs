//! "Flow" tab commands for the UI: a thin layer over `flow_service`, which does the work for every client, plus what
//! belongs to this computer only (clipboard, agent keys and installation, opening folders).

use crate::tr;
use std::path::Path;
use std::sync::Arc;

use serde::Serialize;
use tauri::ipc::{Channel as IpcChannel, InvokeResponseBody};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::error::{AppError, AppResult};
use crate::flow::caller::Caller;
use crate::flow::events::{EventSink, FlowEvent};
use crate::flow::pty::Mark;
use crate::flow::{agents, git, projects, search, usage};
use crate::flow_service::{ChannelView, Flow, Host, Listing, StartFrom};
use crate::state::AppState;
use crate::store::agent_keys;
use crate::store::channels::Channel;

type S<'a> = State<'a, AppState>;
type F<'a> = State<'a, Flow>;

/// UI event: a channel's state changed (started, ended, waiting, new output with no viewer).
pub const STATUS_EVENT: &str = "flow-status";
/// UI event: the channel list changed (created, renamed, edited, reordered, deleted), whoever did it.
pub const CHANNELS_EVENT: &str = "channels-changed";

struct App(AppHandle);

impl Host for App {
    fn state(&self) -> &AppState {
        self.0.state::<AppState>().inner()
    }
}

impl EventSink for App {
    fn emit(&self, event: &FlowEvent) {
        let _ = match event {
            FlowEvent::Status(s) => self.0.emit(STATUS_EVENT, s),
            FlowEvent::Channels(c) => self.0.emit(CHANNELS_EVENT, c),
            FlowEvent::OwnAgent(_) => Ok(()),
        };
    }
}

/// The app's Flow service; its events reach the page.
pub fn service(app: &AppHandle) -> Flow {
    let flow = Flow::new(App(app.clone()));
    flow.events().subscribe(Arc::new(App(app.clone())));
    flow
}

/// Disk, git and tmux work off the async threads.
pub(crate) async fn blocking<T: Send + 'static>(
    flow: &Flow,
    f: impl FnOnce(&Flow) -> AppResult<T> + Send + 'static,
) -> AppResult<T> {
    let flow = flow.clone();
    tauri::async_runtime::spawn_blocking(move || f(&flow))
        .await
        .map_err(|e| AppError::Other(e.to_string().into()))?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentInfo {
    id: &'static str,
    name: &'static str,
}

#[tauri::command]
pub async fn flow_agents() -> Vec<AgentInfo> {
    agents::AGENTS
        .iter()
        .map(|a| AgentInfo {
            id: a.id,
            name: a.name,
        })
        // The UI names these two in its own language.
        .chain([
            AgentInfo {
                id: agents::LOCAL,
                name: "",
            },
            AgentInfo {
                id: agents::CUSTOM,
                name: "",
            },
        ])
        .collect()
}

#[tauri::command]
pub async fn flow_channels(flow: F<'_>) -> AppResult<Vec<ChannelView>> {
    flow.channels()
}

/// The Claude folder: the chosen one, the one Claude will work with, and whether it exists on disk.
#[tauri::command]
pub async fn flow_claude_dir(state: S<'_>) -> AppResult<crate::flow_claude::Info> {
    state.with(|s| crate::flow_claude::info(&s.conn))
}

/// Creates (empty `id`) or updates a channel; an update needs the `revision` the person was editing.
#[tauri::command]
pub async fn flow_channel_save(
    flow: F<'_>,
    id: Option<i64>,
    revision: Option<i64>,
    name: String,
    dir: String,
    agent: String,
    command: String,
) -> AppResult<Channel> {
    match id {
        // Without a revision nothing matches: the edit is refused.
        Some(id) => flow.edit_channel(
            id,
            revision.unwrap_or_default(),
            &name,
            &dir,
            &agent,
            &command,
        ),
        None => flow.create_channel(&name, &dir, &agent, &command),
    }
}

#[tauri::command]
pub async fn flow_channel_rename(flow: F<'_>, id: i64, name: String) -> AppResult<Channel> {
    flow.rename_channel(id, &name)
}

/// New terminal in the home folder, "<base> N".
#[tauri::command]
pub async fn flow_terminal_create(flow: F<'_>, base: String) -> AppResult<Channel> {
    flow.create_terminal(&base)
}

#[tauri::command]
pub async fn flow_channel_delete(flow: F<'_>, id: i64) -> AppResult<()> {
    flow.delete_channel(id)
}

#[tauri::command]
pub async fn flow_channel_reorder(flow: F<'_>, ids: Vec<i64>) -> AppResult<Vec<Channel>> {
    flow.reorder_channels(&ids)
}

#[tauri::command]
pub async fn flow_start(
    flow: F<'_>,
    id: i64,
    cols: u16,
    rows: u16,
    from: Option<StartFrom>,
) -> AppResult<()> {
    flow.start(id, (cols, rows), from.unwrap_or_default())
}

/// `wait`: return only once the agent session is already closed (for "Restart").
#[tauri::command]
pub async fn flow_stop(flow: F<'_>, id: i64, wait: Option<bool>) -> AppResult<()> {
    blocking(&flow, move |f| f.stop(id, wait == Some(true))).await
}

/// Show the channel output in the UI: first the saved screen, then live (raw bytes, no JSON).
#[tauri::command]
pub async fn flow_attach(
    flow: F<'_>,
    id: i64,
    epoch: Option<u64>,
    end: Option<u64>,
    on_data: IpcChannel<InvokeResponseBody>,
) -> AppResult<u64> {
    let seen = epoch.zip(end).map(|(epoch, end)| Mark { epoch, end });
    flow.attach(id, seen, move |b| {
        let _ = on_data.send(InvokeResponseBody::Raw(b.to_vec()));
    })
}

#[tauri::command]
pub async fn flow_detach(flow: F<'_>, id: i64, attach: Option<u64>) -> AppResult<()> {
    flow.detach(id, attach);
    Ok(())
}

#[tauri::command]
pub async fn flow_input(flow: F<'_>, id: i64, data: String) -> AppResult<()> {
    // The write can wait: for the program to read, or for tmux to open its screen.
    blocking(&flow, move |f| f.input(id, Caller::Local, data.as_bytes())).await
}

#[tauri::command]
pub async fn flow_resize(flow: F<'_>, id: i64, cols: u16, rows: u16) -> AppResult<()> {
    flow.resize(id, Caller::Local, cols, rows)
}

/// Split the channel screen: a shell in the channel folder next to the agent. Only for channels in tmux.
#[tauri::command]
pub async fn flow_split(flow: F<'_>, id: i64, vertical: bool) -> AppResult<()> {
    flow.split(id, vertical)
}

/// "Channel text": the agent's whole history in tmux; `None` if the channel isn't in tmux.
#[tauri::command]
pub async fn flow_text(flow: F<'_>, id: i64) -> AppResult<Option<String>> {
    Ok(flow.text(id))
}

/// Text to paste into a Flow terminal.
#[tauri::command]
pub async fn flow_clipboard() -> AppResult<String> {
    tauri::async_runtime::spawn_blocking(crate::primary::clipboard_text)
        .await
        .map_err(|e| e.to_string())
        .and_then(|r| r)
        .map_err(|e| AppError::Other(e.into()))
}

/// Terminal selection goes to the Linux primary selection (middle click). An error doesn't interrupt anything: log
/// only.
#[tauri::command]
pub async fn flow_primary(text: String) -> AppResult<()> {
    if text.is_empty() || text.len() > 1024 * 1024 {
        return Ok(());
    }
    tauri::async_runtime::spawn_blocking(move || {
        if let Err(e) = crate::primary::set(&text) {
            log::warn!("Flow: selection not passed to the middle mouse button: {e}");
        }
    });
    Ok(())
}

/// The UI blocked a paste to the agent that the user didn't make: log only its size and what preceded it, not the text
/// itself (it could be anything from the clipboard).
#[tauri::command]
pub async fn flow_paste_blocked(
    id: i64,
    lines: u32,
    chars: u32,
    since_gesture_ms: Option<u32>,
    focused_ms: Option<u32>,
) -> AppResult<()> {
    log::warn!(
        "Flow: channel {id}: blocked a paste without user action ({lines} lines, {chars} chars; last paste key or wheel: {}; terminal focused: {})",
        since_gesture_ms.map_or("none".into(), |m| format!("{m} ms ago")),
        focused_ms.map_or("no".into(), |m| format!("{m} ms")),
    );
    Ok(())
}

/// Search in Claude Code conversations.
#[tauri::command]
pub async fn flow_search(flow: F<'_>, query: String) -> AppResult<Vec<search::Hit>> {
    blocking(&flow, move |f| Ok(f.search(&query))).await
}

/// Prepare search: parse conversations in advance while the user types the query.
#[tauri::command]
pub async fn flow_search_warm(flow: F<'_>) -> AppResult<()> {
    let flow = flow.inner().clone();
    tauri::async_runtime::spawn_blocking(move || flow.warm_search());
    Ok(())
}

/// A conversation for viewing. Claude Code session files only; this command reads no other files.
#[tauri::command]
pub async fn flow_conversation(flow: F<'_>, file: String) -> AppResult<search::ConversationView> {
    blocking(&flow, move |f| f.conversation(&file)).await
}

/// The channel agent's tokens over the last `days` days by day and model.
#[tauri::command]
pub async fn flow_usage(flow: F<'_>, id: i64, days: u32) -> AppResult<Vec<usage::Usage>> {
    blocking(&flow, move |f| f.usage(id, days)).await
}

/// Changes in the channel folder during the agent session. `None`: the folder isn't in git.
#[tauri::command]
pub async fn flow_diff(flow: F<'_>, id: i64) -> AppResult<Option<git::Diff>> {
    blocking(&flow, move |f| f.diff(id)).await
}

/// Shells installed on this computer, for the choice in Settings.
#[tauri::command]
pub async fn flow_shells() -> Vec<crate::flow::shells::Shell> {
    crate::flow::shells::installed(&agents::shell_env())
}

#[tauri::command]
pub async fn flow_tmux_available() -> bool {
    crate::flow::tmux::find(&agents::shell_env()).is_some()
}

// ── Agents: status, keys, installation ──────────────────────────────────────

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentStatus {
    id: &'static str,
    name: &'static str,
    /// Where installed; `None`: not found.
    path: Option<String>,
    version: Option<String>,
    /// Signed in (by presence of the credentials file); `None`: the app can't check.
    signed_in: Option<bool>,
    has_key: bool,
    key_env: Option<&'static str>,
    /// Official install command for this system; `None`: installed manually.
    install: Option<&'static str>,
    /// What's missing for installation (e.g. `npm`).
    missing: Option<&'static str>,
}

/// Agent status for "Settings → Agents". Shell variables are re-read so a freshly installed agent is found.
#[tauri::command]
pub async fn flow_agents_status(state: S<'_>) -> AppResult<Vec<AgentStatus>> {
    let env = agents::refresh_shell_env();
    let keys: Vec<bool> = state.with(|s| {
        agents::AGENTS
            .iter()
            .map(|a| agent_keys::has(&s.conn, a.id))
            .collect()
    })?;
    let out = std::thread::scope(|sc| {
        let jobs: Vec<_> = agents::AGENTS
            .iter()
            .map(|a| {
                let env = &env;
                sc.spawn(move || {
                    let path = agents::which(a.program, env);
                    let version = path.as_deref().and_then(|p| agents::version(p, env));
                    (path, version, a.signed_in(env))
                })
            })
            .collect();
        jobs.into_iter()
            .map(|j| j.join().unwrap_or((None, None, None)))
            .collect::<Vec<_>>()
    });
    Ok(agents::AGENTS
        .iter()
        .zip(out)
        .zip(keys)
        .map(|((a, (path, version, signed_in)), has_key)| AgentStatus {
            id: a.id,
            name: a.name,
            path: path.map(|p| p.to_string_lossy().into_owned()),
            version,
            signed_in,
            has_key,
            key_env: a.key_env,
            install: a.install_command(),
            missing: a.install.needs.filter(|n| agents::which(n, &env).is_none()),
        })
        .collect())
}

#[tauri::command]
pub async fn flow_agent_key_set(state: S<'_>, agent: String, key: Option<String>) -> AppResult<()> {
    if agents::find(&agent).and_then(|a| a.key_env).is_none() {
        return Err(AppError::Invalid(tr!(AgentNoEnvKey, agent = agent)));
    }
    state.with(|s| agent_keys::set(&s.conn, &agent, key.as_deref()))
}

/// "Install": an "Installing …" channel with the official command; the user presses "Start" themselves.
#[tauri::command]
pub async fn flow_agent_install(flow: F<'_>, agent: String) -> AppResult<Channel> {
    flow.create_installer(&agent)
}

/// "Open the conversation logs folder".
#[tauri::command]
pub async fn flow_logs_open(app: AppHandle, state: S<'_>) -> AppResult<()> {
    let (ls, _) = crate::flow_logs::log_settings(&state)?;
    if ls.dir.is_empty() {
        return Err(AppError::Invalid(tr!(LogsDirNotChosen)));
    }
    std::fs::create_dir_all(&ls.dir)?;
    use tauri_plugin_opener::OpenerExt;
    app.opener()
        .open_path(&ls.dir, None::<&str>)
        .map_err(crate::error::open_failed)
}

// ── Projects folder ────────────────────────────────────────────────────────

/// Git state of folders. `remotes`: also ask the servers (up to 10 s; nothing is written to the repository).
#[tauri::command]
pub async fn flow_git(flow: F<'_>, dir: String, remotes: bool) -> AppResult<git::GitState> {
    blocking(&flow, move |_| Ok(git::state(Path::new(&dir), remotes))).await
}

/// Folder contents (empty `path`: the root).
#[tauri::command]
pub async fn flow_ls(flow: F<'_>, path: Option<String>) -> AppResult<Listing> {
    flow.list_files(Caller::Local, path.as_deref())
}

#[tauri::command]
pub async fn flow_mkdir(flow: F<'_>, parent: String, name: String) -> AppResult<projects::Entry> {
    flow.projects(Caller::Local)?
        .mkdir(Path::new(&parent), &name)
}

#[tauri::command]
pub async fn flow_new_md(flow: F<'_>, parent: String, name: String) -> AppResult<projects::Entry> {
    flow.projects(Caller::Local)?
        .new_md(Path::new(&parent), &name)
}

#[tauri::command]
pub async fn flow_rename(flow: F<'_>, path: String, name: String) -> AppResult<projects::Entry> {
    flow.projects(Caller::Local)?
        .rename(Path::new(&path), &name)
}

#[tauri::command]
pub async fn flow_trash(flow: F<'_>, path: String) -> AppResult<()> {
    flow.projects(Caller::Local)?.trash(Path::new(&path))
}

#[tauri::command]
pub async fn flow_read(flow: F<'_>, path: String) -> AppResult<String> {
    flow.projects(Caller::Local)?.read_text(Path::new(&path))
}

#[tauri::command]
pub async fn flow_save(flow: F<'_>, path: String, content: String) -> AppResult<()> {
    flow.projects(Caller::Local)?
        .write_text(Path::new(&path), &content)
}
