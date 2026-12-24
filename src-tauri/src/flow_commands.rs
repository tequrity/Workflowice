//! "Flow" tab commands for the UI. A thin layer over `store::channels`, `flow::pty`, `flow::agents`,
//! `flow::projects`.

use crate::tr;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::ipc::{Channel as IpcChannel, InvokeResponseBody};
use tauri::{AppHandle, Emitter, State};

use crate::error::{AppError, AppResult};
use crate::flow::pty::Event;
use crate::flow::{agents, projects};
use crate::state::AppState;
use crate::store::{agent_keys, channels, settings};

type S<'a> = State<'a, AppState>;

/// Profile setting: root of the projects folder.
pub use crate::flow::projects::ROOT_SETTING;
/// UI event: a channel's state changed (started, ended, new output with no viewer).
pub const STATUS_EVENT: &str = "flow-status";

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

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelView {
    #[serde(flatten)]
    channel: channels::Channel,
    running: bool,
    unread: bool,
    /// The agent is waiting for the user.
    waiting: bool,
    /// Running in a tmux session.
    tmux: bool,
    /// Exit code, if the process ended but the screen is still kept.
    exit: Option<u32>,
    /// Whether Claude Code in the channel draws with a dark (`true`) or light theme; `None`: not Claude Code or
    /// unknown.
    agent_dark: Option<bool>,
    /// An agent installer is running: when it started (ms), for the time shown above the terminal.
    installing_since: Option<i64>,
}

#[tauri::command]
pub async fn flow_channels(app: AppHandle, state: S<'_>) -> AppResult<Vec<ChannelView>> {
    let list = state.with(|s| channels::list(&s.conn))?;
    let in_tmux = reattach(&app, &state, &list);
    let st = state.terminals.statuses();
    Ok(list
        .into_iter()
        .map(|channel| {
            let s = st.iter().find(|s| s.id == channel.id);
            ChannelView {
                running: s.is_some_and(|s| s.running),
                unread: s.is_some_and(|s| s.unread),
                waiting: s.is_some_and(|s| s.waiting),
                tmux: tmux_flag(
                    in_tmux.contains(&channel.id),
                    s.is_some_and(|s| s.running),
                    launched_in_tmux(channel.id),
                ),
                exit: s.and_then(|s| s.exit),
                agent_dark: agent_dark(channel.id),
                installing_since: s
                    .filter(|s| s.running && agents::installed_by(&channel.command).is_some())
                    .and_then(|s| s.started.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as i64),
                channel,
            }
        })
        .collect())
}

/// Channels just started in tmux: their session appears a moment after launch, and without this list a channel list
/// re-read right after "Start again" would show the channel as "not in tmux".
static LAUNCHED_IN_TMUX: std::sync::LazyLock<std::sync::Mutex<std::collections::HashSet<i64>>> =
    std::sync::LazyLock::new(Default::default);

fn launched_in_tmux(id: i64) -> bool {
    LAUNCHED_IN_TMUX
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .contains(&id)
}

fn set_launched_in_tmux(id: i64, on: bool) {
    let mut m = LAUNCHED_IN_TMUX.lock().unwrap_or_else(|e| e.into_inner());
    if on {
        m.insert(id);
    } else {
        m.remove(&id);
    }
}

/// A channel in tmux: the session already exists, or the channel is running and was started in tmux (session still
/// being created).
fn tmux_flag(live_session: bool, running: bool, launched: bool) -> bool {
    live_session || (running && launched)
}

/// The Claude folder: the chosen one, the one Claude will work with, and whether it exists on disk.
#[tauri::command]
pub async fn flow_claude_dir(state: S<'_>) -> AppResult<crate::flow_claude::Info> {
    state.with(|s| crate::flow_claude::info(&s.conn))
}

/// The agent comes from the app's list; the channel store itself doesn't know the list.
fn known_agent(agent: &str) -> AppResult<()> {
    if agents::is_known(agent) {
        Ok(())
    } else {
        Err(AppError::Invalid(tr!(UnknownAgent, agent = agent)))
    }
}

/// Creates (empty `id`) or updates a channel. Agent or folder changes take effect from the next launch.
#[tauri::command]
pub async fn flow_channel_save(
    state: S<'_>,
    id: Option<i64>,
    name: String,
    dir: String,
    agent: String,
    command: String,
) -> AppResult<channels::Channel> {
    known_agent(&agent)?;
    state.with(|s| match id {
        Some(id) => channels::update(&s.conn, id, &name, &dir, &agent, &command),
        None => channels::create(&s.conn, &name, &dir, &agent, &command),
    })
}

/// New terminal: the user's regular shell in the home folder, in tmux like the agents. Name is
/// "<base> N" with the first free number; the UI supplies `base` in its language.
#[tauri::command]
pub async fn flow_terminal_create(state: S<'_>, base: String) -> AppResult<channels::Channel> {
    let env = agents::shell_env();
    let home = env
        .get("HOME")
        .or_else(|| env.get("USERPROFILE"))
        .filter(|h| !h.is_empty())
        .cloned()
        .ok_or_else(|| AppError::Invalid(tr!(NoHomeDir)))?;
    state.with(|s| {
        let name = channels::terminal_name(&channels::list(&s.conn)?, base.trim());
        channels::create(&s.conn, &name, &home, agents::CUSTOM, "")
    })
}

#[tauri::command]
pub async fn flow_channel_delete(state: S<'_>, id: i64) -> AppResult<()> {
    if let Some((tm, name)) = tmux_for(&state, id) {
        tm.kill(&name);
    }
    state.terminals.close(id);
    state.with(|s| {
        crate::flow::restore::forget(&s.conn, id)?;
        crate::store::tasks::unlink_channel(&s.conn, id, crate::store::now_ms())?;
        channels::delete(&s.conn, id)
    })
}

#[tauri::command]
pub async fn flow_channel_reorder(
    state: S<'_>,
    ids: Vec<i64>,
) -> AppResult<Vec<channels::Channel>> {
    state.with(|s| channels::reorder(&s.conn, &ids))
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct StatusPayload {
    id: i64,
    kind: &'static str,
    code: Option<u32>,
    /// Agent notification text ("waiting").
    message: Option<String>,
}

#[tauri::command]
pub async fn flow_start(
    app: AppHandle,
    state: S<'_>,
    id: i64,
    cols: u16,
    rows: u16,
    from: Option<StartFrom>,
) -> AppResult<()> {
    // The own agent has no terminal: the window talks to it through `local_send`.
    if state.with(|s| channels::get(&s.conn, id))?.agent == agents::LOCAL {
        return Ok(());
    }
    launch(&app, &state, id, (cols, rows), from.unwrap_or_default())
}

/// Which conversation a started channel opens with (the channel menu: "New session", "Resume session…").
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum StartFrom {
    /// The last conversation in the folder, if there is one.
    #[default]
    Continue,
    /// A clean conversation; the earlier ones stay in the agent's history.
    New,
    /// This session of the agent.
    Session { id: String },
}

/// Whether Workflowice's theme is currently dark (set by the UI, since only it knows the system theme): Claude Code
/// is launched with the same theme.
pub const UI_DARK: &str = "ui_dark";

/// Which theme (dark = `true`) the Claude Code running in the channel uses: the UI compares it to the app theme and
/// offers to restart the channel. Recorded on every launch and on attaching to a tmux session, including one started by
/// a previous version.
static AGENT_DARK: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<i64, bool>>> =
    std::sync::LazyLock::new(Default::default);

fn agent_dark_set(id: i64, dark: Option<bool>) {
    let mut m = AGENT_DARK.lock().unwrap_or_else(|e| e.into_inner());
    match dark {
        Some(d) => m.insert(id, d),
        None => m.remove(&id),
    };
}

fn agent_dark(id: i64) -> Option<bool> {
    AGENT_DARK
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&id)
        .copied()
}

/// An agent that exits within this time "exited immediately": there was nothing to continue.
const QUICK_FAIL: std::time::Duration = std::time::Duration::from_secs(5);

/// Whether the user chose to start Claude Code without permission prompts. Anything but a saved `true` means no.
fn skip_permissions(conn: &rusqlite::Connection) -> AppResult<bool> {
    let v = settings::get(conn, agents::SKIP_PERMISSIONS_SETTING)?;
    Ok(v.and_then(|v| v.as_bool()).unwrap_or(false))
}

/// The shell for plain terminals chosen in Settings; empty or missing means the system default.
fn chosen_shell(conn: &rusqlite::Connection) -> AppResult<Option<String>> {
    let v = settings::get(conn, crate::flow::shells::SETTING)?;
    Ok(v.and_then(|v| v.as_str().map(str::to_string))
        .filter(|s| !s.is_empty()))
}

/// Start a channel. `from`: which conversation; if the agent exits with an error right away when continuing the last
/// one, the channel is started again without it (the CLI's behavior without saved conversations is undocumented).
fn launch(
    app: &AppHandle,
    state: &AppState,
    id: i64,
    size: (u16, u16),
    from: StartFrom,
) -> AppResult<()> {
    let resume = from != StartFrom::New;
    let session = match &from {
        StartFrom::Session { id } => Some(id.clone()),
        _ => None,
    };
    let (ch, key, root, ui_dark, skip_permissions, shell) = state.with(|s| {
        let ch = channels::get(&s.conn, id)?;
        let key = agent_keys::get(&s.conn, &ch.agent)?;
        let ui_dark = settings::get(&s.conn, UI_DARK)?.and_then(|v| v.as_bool());
        let skip = skip_permissions(&s.conn)?;
        let shell = chosen_shell(&s.conn)?;
        Ok((
            ch,
            key,
            crate::flow_claude::root(&s.conn)?,
            ui_dark,
            skip,
            shell,
        ))
    })?;
    if ch.agent == "claude" {
        crate::flow_claude::before_launch(&agents::shell_env(), root, Path::new(&ch.dir))?;
    }
    // An agent installed a moment ago isn't in the variables read at startup.
    if agents::not_installed(&ch.agent, &agents::shell_env()).is_some() {
        agents::refresh_shell_env();
    }
    let mut spec = agents::spec_with(
        &ch.agent,
        &ch.command,
        Path::new(&ch.dir),
        &agents::shell_env(),
        agents::Launch {
            resume,
            session,
            skip_permissions,
            shell: Some(crate::flow::shells::interactive(
                shell.as_deref(),
                &agents::shell_env(),
            )),
        },
    )?;
    let user_theme = (ch.agent == "claude")
        .then(|| agents::claude_user_theme(&agents::shell_env()))
        .flatten();
    if ch.agent == "claude"
        && let Some(dark) = ui_dark
    {
        let user = user_theme.clone();
        match agents::claude_theme_args(
            user.as_deref(),
            dark,
            &state.temp_dir.with_file_name("claude-theme"),
        ) {
            Ok(Some(a)) => spec.args.extend(a),
            Ok(None) => {}
            Err(e) => log::warn!("Flow: Claude Code theme not set: {}", e.log_line()),
        }
    }
    if let (Some(k), Some(var)) = (key, agents::find(&ch.agent).and_then(|a| a.key_env)) {
        spec.env.retain(|(n, _)| n != var);
        spec.env.push((var.to_string(), k));
    }
    let installs = (ch.agent == agents::CUSTOM)
        .then(|| agents::installed_by(&ch.command))
        .flatten();
    if installs.is_some() {
        // Codex's installer ends with a question whether to start it, which looks like a hang.
        spec.env.push(("CODEX_NON_INTERACTIVE".into(), "1".into()));
    }
    // tmux: if the channel's session exists, attach to it; if not, create it (`new-session -A`).
    let tm = if use_tmux(state) {
        tmux_for(state, id)
    } else {
        None
    };
    let mut attached = false;
    // What the agent is launched with; for an existing tmux session, what it was launched with then (the theme may have
    // differed).
    let mut started = [vec![spec.program.clone()], spec.args.clone()]
        .concat()
        .join(" ");
    if let Some((tm, name)) = &tm {
        attached = tm.alive(name);
        if attached && let Some(c) = tm.start_command(name) {
            started = c;
        }
        let mut names: Vec<&str> = spec.env.iter().map(|(n, _)| n.as_str()).collect();
        names.extend(agents::AGENTS.iter().filter_map(|a| a.key_env));
        names.push("COLORTERM");
        tm.prepare(&names);
        spec = tm.wrap(&spec, name, size);
    }
    if ch.agent == "claude" {
        agent_dark_set(id, agents::launched_dark(&started, user_theme.as_deref()));
    }
    // Reference point for "Session changes": the commit the new agent session started from.
    if !attached {
        let base = crate::flow::git::head(Path::new(&ch.dir));
        let _ = state.with(|s| {
            let mut m = settings::get(&s.conn, BASE_SETTING)?
                .and_then(|v| v.as_object().cloned())
                .unwrap_or_default();
            match base {
                Some(b) => m.insert(id.to_string(), serde_json::Value::String(b)),
                None => m.remove(&id.to_string()),
            };
            settings::set(&s.conn, BASE_SETTING, &serde_json::Value::Object(m))
        });
    }
    // Agent not installed: tell the user rather than run an empty process. A live session is left alone.
    if !attached && let Some(m) = agents::not_installed(&ch.agent, &agents::shell_env()) {
        return Err(AppError::Invalid(m.into()));
    }
    let retry = from == StartFrom::Continue
        && !attached
        && agents::find(&ch.agent).is_some_and(|a| a.resumes());
    let in_tmux = tm.is_some();
    let (a1, a2) = (app.clone(), app.clone());
    let started = std::time::SystemTime::now();
    // "Waiting for you" is for agents only: a plain terminal rings by itself (Tab with no completions), that's no call.
    // An installer asks nothing either, and goes quiet while it downloads.
    let command = ch.agent == agents::CUSTOM && !ch.command.trim().is_empty();
    let watch = (ch.agent != agents::CUSTOM || command) && installs.is_none();
    state.terminals.start_with(
        id,
        &spec,
        size,
        watch,
        move |e| {
            let _ = match e {
                Event::Unread => a1.emit(
                    STATUS_EVENT,
                    StatusPayload {
                        id,
                        kind: "unread",
                        code: None,
                        message: None,
                    },
                ),
                Event::Waiting(message) => a1.emit(
                    STATUS_EVENT,
                    StatusPayload {
                        id,
                        kind: "waiting",
                        code: None,
                        message,
                    },
                ),
            };
        },
        move |code| {
            use tauri::Manager;
            let state = a2.state::<AppState>();
            let mut code = code;
            // Why the client ended: to decide whether to restore the channel after a restart.
            let mut end = if state.terminals.run_of(id).is_some() {
                crate::flow::restore::End::ExitedWhileOpen
            } else {
                crate::flow::restore::End::ClosedByApp
            };
            if let Some((tm, name)) = &tm {
                match tm.outcome(name) {
                    // The agent exited: show its last screen, take its code and close the session.
                    crate::flow::tmux::Outcome::Died { code: c, screen } => {
                        state.terminals.inject(id, &screen);
                        tm.kill(name);
                        code = c;
                        end = crate::flow::restore::End::AgentDied;
                    }
                    // Only the client was detached (window closed, profile locked): the agent keeps running.
                    // If the channel is still open in the app, reattach.
                    crate::flow::tmux::Outcome::Alive => {
                        if state.terminals.run_of(id).is_some()
                            && started.elapsed().is_ok_and(|e| e > QUICK_FAIL)
                            && let Err(e) = launch(&a2, &state, id, size, StartFrom::New)
                        {
                            log::warn!("Flow: reattaching channel {id}: {}", e.log_line());
                        }
                        return;
                    }
                    crate::flow::tmux::Outcome::Gone => {
                        end = crate::flow::restore::End::SessionGone
                    }
                }
            }
            if retry && code != 0 && started.elapsed().is_ok_and(|e| e < QUICK_FAIL) {
                log::info!("Flow: channel {id}: nothing to continue, starting without resume");
                match launch(&a2, &state, id, size, StartFrom::New) {
                    Ok(()) => return,
                    Err(e) => log::warn!("Flow: relaunching channel {id}: {}", e.log_line()),
                }
            }
            // A finished command leaves the screen as it was, with a blinking cursor, as if it hung: say it's over.
            if command {
                std::thread::sleep(LAST_OUTPUT);
                let env = agents::refresh_shell_env();
                let found = |a: &agents::Agent| agents::not_installed(a.id, &env).is_none();
                state.terminals.inject(
                    id,
                    end_note(installs.map(|a| (a.name, found(a))), code).as_bytes(),
                );
            }
            if crate::flow::restore::forget_on(end) {
                let _ = state.with(|s| crate::flow::restore::forget(&s.conn, id));
            }
            let _ = a2.emit(
                STATUS_EVENT,
                StatusPayload {
                    id,
                    kind: "exit",
                    code: Some(code),
                    message: None,
                },
            );
            // The conversation ended: write its log.
            match crate::flow_logs::sync_channel(&state, id, started) {
                Ok(_) | Err(AppError::Locked) => {}
                Err(e) => log::warn!("Flow: channel {id} log was not written: {}", e.log_line()),
            }
        },
    )?;
    set_launched_in_tmux(id, in_tmux);
    if attached {
        log::info!("Flow: channel {id} attached to an existing tmux session");
    } else {
        log::info!(
            "Flow: channel {id} started ({}{}{})",
            ch.agent,
            if resume { "" } else { ", without resume" },
            if in_tmux { ", in tmux" } else { "" }
        );
    }
    // Running: restore after a restart if the app closes before the agent.
    let _ = state.with(|s| crate::flow::restore::mark(&s.conn, id));
    let _ = app.emit(
        STATUS_EVENT,
        StatusPayload {
            id,
            kind: "start",
            code: None,
            message: None,
        },
    );
    Ok(())
}

/// How long to wait for the last output of an ended process: it's read by another thread.
const LAST_OUTPUT: std::time::Duration = std::time::Duration::from_millis(300);

/// Last line of a channel whose command ended; the cursor is hidden. `installed`: the agent the command was installing
/// and whether it's there now.
fn end_note(installed: Option<(&str, bool)>, code: u32) -> String {
    let (ok, text) = match installed {
        Some((agent, true)) if code == 0 => (true, tr!(InstallDone, agent = agent)),
        Some((agent, _)) => (false, tr!(InstallFailed, agent = agent)),
        None if code == 0 => (true, tr!(CommandDone)),
        None => (false, tr!(CommandFailed, code = code)),
    };
    let (color, mark) = if ok { (32, "✓") } else { (31, "✗") };
    format!("\x1b[0m\x1b[?25l\r\n\x1b[1;{color}m{mark} {text}\x1b[0m\r\n")
}

/// After signing in to the profile: start the channels that were running before the app quit or the computer shut
/// down, continuing the last conversation. Channels with a live tmux session are left alone: the agent is running
/// anyway, and `reattach` attaches them as soon as Flow opens (two attaches at once would be redundant).
pub fn restore(app: &AppHandle, state: &AppState) {
    let mut running: Vec<i64> = state
        .terminals
        .statuses()
        .iter()
        .filter(|s| s.running)
        .map(|s| s.id)
        .collect();
    if let Some((tm, profile)) = tmux_base(state) {
        let live = tm.sessions(&crate::flow::tmux::profile_prefix(&profile));
        let all = state.with(|s| channels::list(&s.conn)).unwrap_or_default();
        running.extend(
            all.iter()
                .filter(|c| live.contains(&crate::flow::tmux::session_name(&profile, c.id)))
                .map(|c| c.id),
        );
    }
    let todo = state.with(|s| {
        let existing: Vec<i64> = channels::list(&s.conn)?.iter().map(|c| c.id).collect();
        crate::flow::restore::pending(&s.conn, &existing, &running)
    });
    for id in todo.unwrap_or_default() {
        match launch(app, state, id, (120, 32), StartFrom::Continue) {
            Ok(()) => log::info!("Flow: channel {id} restored after restart"),
            Err(e) => {
                log::warn!("Flow: channel {id} not restored: {}", e.log_line());
                let _ = state.with(|s| crate::flow::restore::forget(&s.conn, id));
            }
        }
    }
}

// ── tmux ──────────────────────────────────────────────────────

pub const TMUX_SETTING: &str = "flowTmux";
/// Channel → the commit its session started from (for change review).
pub const BASE_SETTING: &str = "flowSessionBase";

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
pub async fn flow_search(query: String) -> AppResult<Vec<crate::flow::search::Hit>> {
    let Some(cfg) = agents::claude_config_dir(&agents::shell_env()) else {
        return Ok(vec![]);
    };
    tauri::async_runtime::spawn_blocking(move || {
        crate::flow::search::search(&cfg.join("projects"), &query, crate::flow::search::LIMIT)
    })
    .await
    .map_err(|e| AppError::Other(e.to_string().into()))
}

/// Prepare search: parse conversations in advance while the user types the query.
#[tauri::command]
pub async fn flow_search_warm() -> AppResult<()> {
    if let Some(cfg) = agents::claude_config_dir(&agents::shell_env()) {
        tauri::async_runtime::spawn_blocking(move || {
            crate::flow::search::warm(&cfg.join("projects"))
        });
    }
    Ok(())
}

/// A conversation for viewing. Claude Code session files only; this command reads no other files.
#[tauri::command]
pub async fn flow_conversation(file: String) -> AppResult<crate::flow::search::ConversationView> {
    let cfg = agents::claude_config_dir(&agents::shell_env())
        .ok_or_else(|| AppError::NotFound(tr!(WhatConversation)))?;
    let projects = std::fs::canonicalize(cfg.join("projects"))
        .map_err(|_| AppError::NotFound(tr!(WhatConversation)))?;
    let path =
        std::fs::canonicalize(&file).map_err(|_| AppError::NotFound(tr!(WhatConversation)))?;
    if !path.starts_with(&projects) || path.extension().is_none_or(|x| x != "jsonl") {
        return Err(AppError::Invalid(tr!(NotAConversationFile)));
    }
    tauri::async_runtime::spawn_blocking(move || {
        crate::flow::search::conversation(&path).map(|c| (*c).clone())
    })
    .await
    .map_err(|e| AppError::Other(e.to_string().into()))?
    .ok_or_else(|| AppError::NotFound(tr!(WhatConversation)))
}

/// The channel agent's tokens over the last `days` days by day and model.
#[tauri::command]
pub async fn flow_usage(
    state: S<'_>,
    id: i64,
    days: u32,
) -> AppResult<Vec<crate::flow::usage::Usage>> {
    let ch = state.with(|s| channels::get(&s.conn, id))?;
    let days = days.clamp(1, 366);
    tauri::async_runtime::spawn_blocking(move || {
        crate::flow::usage::channel(&ch.agent, Path::new(&ch.dir), days, &agents::shell_env())
    })
    .await
    .map_err(|e| AppError::Other(e.to_string().into()))
}

/// Changes in the channel folder during the agent session. `None`: the folder isn't in git.
#[tauri::command]
pub async fn flow_diff(state: S<'_>, id: i64) -> AppResult<Option<crate::flow::git::Diff>> {
    let (dir, base) = state.with(|s| {
        let dir = channels::get(&s.conn, id)?.dir;
        let base = settings::get(&s.conn, BASE_SETTING)?
            .and_then(|v| v.get(id.to_string())?.as_str().map(str::to_string));
        Ok((dir, base))
    })?;
    tauri::async_runtime::spawn_blocking(move || {
        crate::flow::git::diff(Path::new(&dir), base.as_deref())
    })
    .await
    .map_err(|e| AppError::Other(e.to_string().into()))
}

/// Whether to start new channels in tmux (yes by default, if tmux is available).
fn use_tmux(state: &AppState) -> bool {
    state
        .with(|s| settings::get(&s.conn, TMUX_SETTING))
        .ok()
        .flatten()
        .and_then(|v| v.as_bool())
        .unwrap_or(true)
}

/// The app's tmux and the open profile's session prefix. Regardless of settings: live sessions are always shown and
/// can always be stopped.
fn tmux_base(state: &AppState) -> Option<(crate::flow::tmux::Tmux, String)> {
    let bin = crate::flow::tmux::find(&agents::shell_env())?;
    let profile = state.with(|s| Ok(s.meta.id.clone())).ok()?;
    let conf = state.temp_dir.with_file_name("tmux.conf");
    match crate::flow::tmux::Tmux::new(bin, conf) {
        Ok(t) => Some((t, profile)),
        Err(e) => {
            log::warn!("Flow: tmux config not written: {e}");
            None
        }
    }
}

fn tmux_for(state: &AppState, id: i64) -> Option<(crate::flow::tmux::Tmux, String)> {
    tmux_base(state).map(|(t, p)| (t, crate::flow::tmux::session_name(&p, id)))
}

/// Channels whose tmux session is alive but have no client in the app (the app was reopened): attach them.
/// Returns the ids of channels running in tmux.
fn reattach(app: &AppHandle, state: &AppState, list: &[channels::Channel]) -> Vec<i64> {
    let Some((tm, profile)) = tmux_base(state) else {
        return vec![];
    };
    let live = tm.sessions(&crate::flow::tmux::profile_prefix(&profile));
    if live.is_empty() {
        return vec![];
    }
    let st = state.terminals.statuses();
    for ch in list {
        let name = crate::flow::tmux::session_name(&profile, ch.id);
        let has_client = st.iter().any(|s| s.id == ch.id && s.running);
        if !has_client
            && live.contains(&name)
            && let Err(e) = launch(
                app,
                state,
                ch.id,
                tm.size(&name).unwrap_or((120, 32)),
                StartFrom::New,
            )
        {
            log::warn!(
                "Flow: attaching to channel {} session: {}",
                ch.id,
                e.log_line()
            );
        }
    }
    list.iter()
        .filter(|c| live.contains(&crate::flow::tmux::session_name(&profile, c.id)))
        .map(|c| c.id)
        .collect()
}

/// Split the channel screen: a shell in the channel folder next to the agent. Only for channels in tmux.
#[tauri::command]
pub async fn flow_split(state: S<'_>, id: i64, vertical: bool) -> AppResult<()> {
    let (dir, shell) =
        state.with(|s| Ok((channels::get(&s.conn, id)?.dir, chosen_shell(&s.conn)?)))?;
    let (tm, name) = tmux_for(&state, id).ok_or_else(|| AppError::Invalid(tr!(SplitNeedsTmux)))?;
    if !tm.alive(&name) {
        return Err(AppError::Invalid(tr!(ChannelNotInTmux)));
    }
    // Without a choice tmux opens the user's own shell itself.
    let shell = shell
        .map(|s| crate::flow::shells::interactive(Some(&s), &agents::shell_env()))
        .map(|(program, args)| [vec![program], args].concat())
        .unwrap_or_default();
    tm.split(&name, Path::new(&dir), vertical, &shell)
        .map(|_| ())
        .ok_or_else(|| AppError::Other(tr!(TmuxSplitFailed)))
}

/// "Channel text": the agent's whole history in tmux as plain text; `None` if the channel isn't in tmux (then the UI
/// takes the text from the xterm.js buffer itself).
#[tauri::command]
pub async fn flow_text(state: S<'_>, id: i64) -> AppResult<Option<String>> {
    Ok(tmux_for(&state, id)
        .filter(|(tm, name)| tm.alive(name))
        .and_then(|(tm, name)| tm.text(&name)))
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

/// "Install": an "Installing …" channel with the official command in the home folder. The user sees all output and
/// presses "Start" themselves (consent is given in the plan dialog beforehand).
#[tauri::command]
pub async fn flow_agent_install(state: S<'_>, agent: String) -> AppResult<channels::Channel> {
    let a =
        agents::find(&agent).ok_or_else(|| AppError::Invalid(tr!(UnknownAgent, agent = agent)))?;
    let cmd = a
        .install_command()
        .ok_or_else(|| AppError::Invalid(tr!(AgentManualInstall, agent = a.name)))?;
    let env = agents::shell_env();
    let home = env
        .get("HOME")
        .or_else(|| env.get("USERPROFILE"))
        .cloned()
        .ok_or_else(|| AppError::Other(tr!(NoHomeDir)))?;
    let command = if cfg!(windows) && cmd.contains("irm ") {
        let note = tr!(InstallDownloading, agent = a.name).to_string();
        crate::flow::windows::install_line(cmd, &note)
    } else {
        cmd.to_string()
    };
    state.with(|s| {
        channels::create(
            &s.conn,
            &tr!(InstallChannelName, agent = a.name).to_string(),
            &home,
            agents::CUSTOM,
            &command,
        )
    })
}

/// `wait`: return only once the agent session is already closed (for "Restart"): the exit handler shows the last
/// screen and closes the session only after the channel stopped being "running", and a new launch in that gap
/// would attach to a dead session.
#[tauri::command]
pub async fn flow_stop(state: S<'_>, id: i64, wait: Option<bool>) -> AppResult<()> {
    // The user stopped it themselves: don't restore after a restart.
    let _ = state.with(|s| crate::flow::restore::forget(&s.conn, id));
    if let Some((tm, name)) = tmux_for(&state, id)
        && tm.alive(&name)
    {
        // Signal the agent, then the usual "agent exited" path (the screen stays). If it doesn't obey within 5 s, close
        // the session, but only if the same process is still in it: the channel may already have been started again.
        match tm.hangup(&name) {
            Some(pid) => {
                let (tm2, name2) = (tm.clone(), name.clone());
                std::thread::spawn(move || {
                    std::thread::sleep(QUICK_FAIL);
                    tm2.kill_if_pane(&name2, &pid);
                });
            }
            None => tm.kill(&name),
        }
        if wait == Some(true) {
            let gone = tauri::async_runtime::spawn_blocking(move || {
                (0..80).any(|_| {
                    !tm.alive(&name) || {
                        std::thread::sleep(std::time::Duration::from_millis(100));
                        false
                    }
                })
            });
            if !gone.await.unwrap_or(false) {
                return Err(AppError::Other(tr!(AgentDidNotStop)));
            }
        }
        return Ok(());
    }
    state.terminals.stop(id);
    Ok(())
}

/// Show the channel output in the UI: first the saved screen, then live (raw bytes, no JSON).
#[tauri::command]
pub async fn flow_attach(
    state: S<'_>,
    id: i64,
    epoch: Option<u64>,
    end: Option<u64>,
    on_data: IpcChannel<InvokeResponseBody>,
) -> AppResult<u64> {
    let seen = epoch
        .zip(end)
        .map(|(epoch, end)| crate::flow::pty::Mark { epoch, end });
    let n = state.terminals.attach(id, seen, move |b| {
        let _ = on_data.send(InvokeResponseBody::Raw(b.to_vec()));
    })?;
    // After the saved screen, the real one.
    if let Some((t, name)) = tmux_for(&state, id) {
        state.terminals.quiet(id);
        tauri::async_runtime::spawn_blocking(move || t.redraw(&name));
    }
    Ok(n)
}

#[tauri::command]
pub async fn flow_detach(state: S<'_>, id: i64, attach: Option<u64>) -> AppResult<()> {
    state.terminals.detach(id, attach);
    Ok(())
}

/// Whether the channel history in tmux was scrolled before typing (see `tmux::Scrolled`).
static SCROLLED: std::sync::LazyLock<
    std::sync::Mutex<std::collections::HashMap<i64, crate::flow::tmux::Scrolled>>,
> = std::sync::LazyLock::new(Default::default);

#[tauri::command]
pub async fn flow_input(state: S<'_>, id: i64, data: String) -> AppResult<()> {
    let leave = SCROLLED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry(id)
        .or_default()
        .before_input(data.as_bytes());
    // History was scrolled: first return to the live screen so the typed text reaches the program.
    if leave
        && launched_in_tmux(id)
        && let Some((tm, name)) = tmux_for(&state, id)
    {
        tm.leave_history(&name);
    }
    state.terminals.write(id, data.as_bytes())
}

#[tauri::command]
pub async fn flow_resize(state: S<'_>, id: i64, cols: u16, rows: u16) -> AppResult<()> {
    state.terminals.resize(id, cols, rows)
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

fn root(state: &AppState) -> AppResult<PathBuf> {
    let v = state.with(|s| settings::get(&s.conn, ROOT_SETTING))?;
    match v
        .as_ref()
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
    {
        Some(p) => Ok(PathBuf::from(p)),
        None => Err(AppError::Invalid(tr!(ChooseProjectsDir))),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Listing {
    root: String,
    dir: String,
    entries: Vec<projects::Entry>,
}

/// Folder contents (empty `path`: the root).
/// Git state of folders. `remotes`: also ask the servers (up to 10 s; nothing is written to the repository).
#[tauri::command]
pub async fn flow_git(dir: String, remotes: bool) -> AppResult<crate::flow::git::GitState> {
    tauri::async_runtime::spawn_blocking(move || crate::flow::git::state(Path::new(&dir), remotes))
        .await
        .map_err(|e| AppError::Other(e.to_string().into()))
}

#[tauri::command]
pub async fn flow_ls(state: S<'_>, path: Option<String>) -> AppResult<Listing> {
    let root = root(&state)?;
    if !root.is_dir() {
        return Err(AppError::NotFound(tr!(
            WhatProjectsDir,
            path = root.display()
        )));
    }
    let dir = path
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| root.clone());
    let entries = projects::list(&root, &dir)?;
    Ok(Listing {
        root: root.to_string_lossy().into_owned(),
        dir: dir.to_string_lossy().into_owned(),
        entries,
    })
}

#[tauri::command]
pub async fn flow_mkdir(state: S<'_>, parent: String, name: String) -> AppResult<projects::Entry> {
    projects::mkdir(&root(&state)?, Path::new(&parent), &name)
}

#[tauri::command]
pub async fn flow_new_md(state: S<'_>, parent: String, name: String) -> AppResult<projects::Entry> {
    projects::new_md(&root(&state)?, Path::new(&parent), &name)
}

#[tauri::command]
pub async fn flow_rename(state: S<'_>, path: String, name: String) -> AppResult<projects::Entry> {
    projects::rename(&root(&state)?, Path::new(&path), &name)
}

#[tauri::command]
pub async fn flow_trash(state: S<'_>, path: String) -> AppResult<()> {
    projects::trash(&root(&state)?, Path::new(&path))
}

#[tauri::command]
pub async fn flow_read(state: S<'_>, path: String) -> AppResult<String> {
    projects::read_text(&root(&state)?, Path::new(&path))
}

#[tauri::command]
pub async fn flow_save(state: S<'_>, path: String, content: String) -> AppResult<()> {
    projects::write_text(&root(&state)?, Path::new(&path), &content)
}

#[cfg(test)]
mod tests {
    use super::{known_agent, tmux_flag};
    use crate::error::AppError;

    /// The session is still being created right after "Stop" → "Start again"; the channel must already count as a tmux
    /// one, or the split-screen button disappears.
    #[test]
    fn claude_skips_permission_prompts_only_after_an_explicit_choice() {
        let c = crate::db::open_memory_for_tests();
        assert!(!super::skip_permissions(&c).unwrap(), "never set");
        for (v, want) in [
            (serde_json::json!(true), true),
            (serde_json::json!(false), false),
            (serde_json::json!("true"), false),
            (serde_json::Value::Null, false),
        ] {
            crate::store::settings::set(&c, crate::flow::agents::SKIP_PERMISSIONS_SETTING, &v)
                .unwrap();
            assert_eq!(super::skip_permissions(&c).unwrap(), want, "{v}");
        }
    }

    #[test]
    fn channel_just_launched_in_tmux_counts_as_tmux_before_its_session_appears() {
        assert!(
            tmux_flag(false, true, true),
            "started in tmux, session still being created"
        );
        assert!(
            tmux_flag(true, false, false),
            "live session without a client"
        );
        assert!(!tmux_flag(false, true, false), "started without tmux");
        assert!(!tmux_flag(false, false, true), "ended: no longer in tmux");
    }

    #[test]
    fn channel_with_an_unknown_agent_is_refused() {
        assert!(known_agent("claude").is_ok() && known_agent("custom").is_ok());
        assert!(matches!(
            known_agent("chatgpt-web"),
            Err(AppError::Invalid(_))
        ));
    }
}
