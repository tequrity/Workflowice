//! Starting an agent or a shell in a channel, what happens when it ends, and picking channels up again after a restart.

use std::path::Path;
use std::time::{Duration, SystemTime};

use serde::Deserialize;

use super::service::{Flow, lock, set};
use crate::error::{AppError, AppResult};
use crate::flow::events::StatusKind;
use crate::flow::pty::Event;
use crate::flow::restore::{self, End};
use crate::flow::tmux::{self, Outcome, Tmux};
use crate::flow::{agents, shells};
use crate::store::channels::{self, Channel};
use crate::store::{agent_keys, settings};
use crate::tr;

/// Whether Workflowice's theme is currently dark (set by the UI, since only it knows the system theme): Claude Code
/// is launched with the same theme.
const UI_DARK: &str = "ui_dark";
const TMUX_SETTING: &str = "flowTmux";
/// Channel → the commit its session started from (for change review).
pub(super) const BASE_SETTING: &str = "flowSessionBase";

/// An agent that exits within this time "exited immediately": there was nothing to continue.
const QUICK_FAIL: Duration = Duration::from_secs(5);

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

/// Whether the user chose to start Claude Code without permission prompts. Anything but a saved `true` means no.
pub(super) fn skip_permissions(conn: &rusqlite::Connection) -> AppResult<bool> {
    let v = settings::get(conn, agents::SKIP_PERMISSIONS_SETTING)?;
    Ok(v.and_then(|v| v.as_bool()).unwrap_or(false))
}

/// The shell for plain terminals chosen in Settings; empty or missing means the system default.
pub(super) fn chosen_shell(conn: &rusqlite::Connection) -> AppResult<Option<String>> {
    let v = settings::get(conn, shells::SETTING)?;
    Ok(v.and_then(|v| v.as_str().map(str::to_string))
        .filter(|s| !s.is_empty()))
}

/// What opening a channel's terminal may do.
enum Open {
    /// Start the program, or attach if the channel's session is already there.
    Start(StartFrom),
    /// Only attach to a session that is there. Nothing is started, whatever happens to the session meanwhile.
    Join,
}

/// One launched process, for when it ends.
struct Run {
    channel: Channel,
    size: (u16, u16),
    started: SystemTime,
    tmux: Option<(Tmux, String)>,
    /// If it fails right away there was nothing to continue: start again without it.
    retry: bool,
    /// A custom command, not a plain shell or an agent.
    command: bool,
    installs: Option<&'static agents::Agent>,
}

impl Flow {
    /// `from`: which conversation to open with. The own agent has no terminal: its window talks to it through
    /// `local_send`.
    pub fn start(&self, id: i64, size: (u16, u16), from: StartFrom) -> AppResult<()> {
        if self.channel(id)?.agent == agents::LOCAL {
            return Ok(());
        }
        let op = self.op(id);
        let _turn = lock(&op);
        self.launch(id, size, from)
    }

    /// Start a channel (the caller holds its turn). If the agent exits with an error right away when continuing the
    /// last conversation, the channel is started again without it (the CLI's behavior without saved conversations is
    /// undocumented).
    fn launch(&self, id: i64, size: (u16, u16), from: StartFrom) -> AppResult<()> {
        self.open(id, size, Open::Start(from)).map(|_| ())
    }

    /// `false`: there was no session to join.
    fn open(&self, id: i64, size: (u16, u16), how: Open) -> AppResult<bool> {
        let (from, join) = match how {
            Open::Start(from) => (from, false),
            Open::Join => (StartFrom::New, true),
        };
        // Asked once, before looking at the session: an agent that ends in between would have the start attach to what is
        // left of it.
        if !join && self.state().terminals.running().contains(&id) {
            return Err(AppError::Conflict(tr!(ChannelAlreadyRunning)));
        }
        // A live session is always shown, also with tmux turned off for new channels.
        let tm = if join || self.use_tmux() {
            self.tmux_for(id)
        } else {
            None
        };
        if join && !tm.as_ref().is_some_and(|(tm, name)| tm.alive(name)) {
            return Ok(false);
        }
        let resume = from != StartFrom::New;
        let session = match &from {
            StartFrom::Session { id } => Some(id.clone()),
            _ => None,
        };
        let state = self.state();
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
        let mut attached = join;
        // What the agent is launched with; for an existing tmux session, what it was launched with then (the theme may have
        // differed).
        let mut started = [vec![spec.program.clone()], spec.args.clone()]
            .concat()
            .join(" ");
        if let Some((tm, name)) = &tm {
            // What is left of an agent that has ended is no session to attach to: the start would be lost in it.
            if !join && tm.dead(name) {
                tm.kill(name);
            }
            attached |= tm.alive(name);
            if attached && let Some(c) = tm.start_command(name) {
                started = c;
            }
            let mut names: Vec<&str> = spec.env.iter().map(|(n, _)| n.as_str()).collect();
            names.extend(agents::AGENTS.iter().filter_map(|a| a.key_env));
            names.push("COLORTERM");
            tm.prepare(&names);
            spec = if join {
                tm.join(&spec, name)
            } else {
                tm.wrap(&spec, name, size)
            };
        }
        if ch.agent == "claude" {
            set(
                &self.inner().agent_dark,
                id,
                agents::launched_dark(&started, user_theme.as_deref()),
            );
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
        // "Waiting for you" is for agents only: a plain terminal rings by itself (Tab with no completions), that's no call.
        // An installer asks nothing either, and goes quiet while it downloads.
        let command = ch.agent == agents::CUSTOM && !ch.command.trim().is_empty();
        let watch = (ch.agent != agents::CUSTOM || command) && installs.is_none();
        let in_tmux = tm.is_some();
        let watched = tm.clone();
        let run = Run {
            channel: ch.clone(),
            size,
            started: SystemTime::now(),
            tmux: tm,
            retry: from == StartFrom::Continue
                && !attached
                && agents::find(&ch.agent).is_some_and(|a| a.resumes()),
            command,
            installs,
        };
        let (events, exits, of) = (self.weak(), self.weak(), ch.clone());
        state.terminals.start_with(
            id,
            &spec,
            size,
            watch,
            move |e| {
                let Some(flow) = events.upgrade() else { return };
                match e {
                    Event::Unread => flow.emit_status(&of, StatusKind::Unread, None, None),
                    Event::Waiting(m) => flow.emit_status(&of, StatusKind::Waiting, None, m),
                    Event::Seen => flow.emit_status(&of, StatusKind::Seen, None, None),
                }
            },
            move |code| {
                if let Some(flow) = exits.upgrade() {
                    flow.ended(run, code);
                }
            },
        )?;
        if let Some((tm, name)) = watched {
            self.watch_end(id, tm, name);
            lock(&self.inner().in_tmux).insert(id);
        } else {
            lock(&self.inner().in_tmux).remove(&id);
        }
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
        // Running: restore after a restart if the app closes before the agent. A session only joined keeps what was
        // decided about it: it may be one the person has just stopped.
        if !join {
            let _ = state.with(|s| restore::mark(&s.conn, id));
        }
        self.emit_status(&ch, StatusKind::Start, None, None);
        Ok(true)
    }

    /// tmux tells when the agent ends, but can miss it itself: then the channel would look as if it were running forever.
    /// Looking at one file in `/proc` starts no process, so once a second costs nothing.
    fn watch_end(&self, id: i64, tm: Tmux, name: String) {
        let flow = self.weak();
        let run = self.state().terminals.run_of(id);
        std::thread::spawn(move || {
            let mut pid = None;
            loop {
                std::thread::sleep(Duration::from_secs(1));
                let Some(flow) = flow.upgrade() else { return };
                let terminals = &flow.state().terminals;
                if terminals.run_of(id) != run || !terminals.running().contains(&id) {
                    return;
                }
                if pid.is_none() {
                    pid = tm.pane_pid(&name);
                }
                match pid.as_deref().map(tmux::unnoticed) {
                    Some(Some(true)) => tm.nudge(),
                    // Noticed: the usual way goes on.
                    Some(None) => return,
                    _ => {}
                }
            }
        });
    }

    /// A channel's process ended: the agent exited, or only its tmux client did.
    fn ended(&self, run: Run, mut code: u32) {
        let id = run.channel.id;
        let state = self.state();
        let again = || {
            let op = self.op(id);
            let _turn = lock(&op);
            self.launch(id, run.size, StartFrom::New)
        };
        // Why the client ended: to decide whether to restore the channel after a restart.
        let mut end = if state.terminals.run_of(id).is_some() {
            End::ExitedWhileOpen
        } else {
            End::ClosedByApp
        };
        if let Some((tm, name)) = &run.tmux {
            let outcome = {
                // With the channel's turn: a start in between would have its new session closed here.
                let op = self.op(id);
                let _turn = lock(&op);
                let outcome = tm.outcome(name);
                if let Outcome::Died { screen, .. } = &outcome {
                    state.terminals.inject(id, screen);
                    tm.kill(name);
                }
                outcome
            };
            match outcome {
                // The agent exited: its last screen is shown and its session closed; take its code.
                Outcome::Died { code: c, .. } => {
                    code = c;
                    end = End::AgentDied;
                }
                // Only the client was detached (window closed, profile locked): the agent keeps running.
                // If the channel is still open in the app, reattach.
                Outcome::Alive => {
                    if state.terminals.run_of(id).is_none()
                        || run.started.elapsed().is_ok_and(|e| e <= QUICK_FAIL)
                    {
                        return;
                    }
                    let joined = {
                        let op = self.op(id);
                        let _turn = lock(&op);
                        self.open(id, run.size, Open::Join)
                    };
                    match joined {
                        // It ended meanwhile.
                        Ok(false) => end = End::SessionGone,
                        Ok(true) => return,
                        Err(e) => {
                            log::warn!("Flow: reattaching channel {id}: {}", e.log_line());
                            return;
                        }
                    }
                }
                Outcome::Gone => end = End::SessionGone,
            }
        }
        if run.retry && code != 0 && run.started.elapsed().is_ok_and(|e| e < QUICK_FAIL) {
            log::info!("Flow: channel {id}: nothing to continue, starting without resume");
            match again() {
                Ok(()) => return,
                Err(e) => log::warn!("Flow: relaunching channel {id}: {}", e.log_line()),
            }
        }
        // A finished command leaves the screen as it was, with a blinking cursor, as if it hung: say it's over.
        if run.command {
            std::thread::sleep(LAST_OUTPUT);
            let env = agents::refresh_shell_env();
            let found = |a: &agents::Agent| agents::not_installed(a.id, &env).is_none();
            state.terminals.inject(
                id,
                end_note(run.installs.map(|a| (a.name, found(a))), code).as_bytes(),
            );
        }
        if restore::forget_on(end) {
            let _ = state.with(|s| restore::forget(&s.conn, id));
        }
        self.emit_status(&run.channel, StatusKind::Exit, Some(code), None);
        // The conversation ended: write its log.
        match crate::flow_logs::sync_channel(state, id, run.started) {
            Ok(_) | Err(AppError::Locked) => {}
            Err(e) => log::warn!("Flow: channel {id} log was not written: {}", e.log_line()),
        }
    }

    /// `wait`: return only once the agent session is already closed (for "Restart"): the exit handler shows the last
    /// screen and closes the session only after the channel stopped being "running", and a new launch in that gap
    /// would attach to a dead session.
    pub fn stop(&self, id: i64, wait: bool) -> AppResult<()> {
        let op = self.op(id);
        let turn = lock(&op);
        // The user stopped it themselves: don't restore after a restart.
        let _ = self.state().with(|s| restore::forget(&s.conn, id));
        let Some((tm, name)) = self
            .tmux_for(id)
            .filter(|(tm, name)| self.session_exists(id, tm, name))
        else {
            self.state().terminals.stop(id);
            return Ok(());
        };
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
        drop(turn);
        let gone = || {
            (0..80).any(|_| {
                !tm.alive(&name) || {
                    std::thread::sleep(Duration::from_millis(100));
                    false
                }
            })
        };
        if wait && !gone() {
            return Err(AppError::Other(tr!(AgentDidNotStop)));
        }
        Ok(())
    }

    /// After signing in to the profile: start the channels that were running before the app quit or the computer shut
    /// down, continuing the last conversation. Channels with a live tmux session are left alone: the agent is running
    /// anyway, and `reattach` attaches them as soon as Flow opens (two attaches at once would be redundant).
    pub fn restore(&self) {
        let state = self.state();
        let mut running = state.terminals.running();
        if let Some((tm, profile)) = self.tmux_base() {
            let live = tm.sessions(&tmux::profile_prefix(&profile));
            let all = state.with(|s| channels::list(&s.conn)).unwrap_or_default();
            running.extend(
                all.iter()
                    .filter(|c| live.contains(&tmux::session_name(&profile, c.id)))
                    .map(|c| c.id),
            );
        }
        let todo = state.with(|s| {
            let existing: Vec<i64> = channels::list(&s.conn)?.iter().map(|c| c.id).collect();
            restore::pending(&s.conn, &existing, &running)
        });
        for id in todo.unwrap_or_default() {
            let op = self.op(id);
            let _turn = lock(&op);
            match self.launch(id, (120, 32), StartFrom::Continue) {
                Ok(()) => log::info!("Flow: channel {id} restored after restart"),
                Err(e) => {
                    log::warn!("Flow: channel {id} not restored: {}", e.log_line());
                    let _ = state.with(|s| restore::forget(&s.conn, id));
                }
            }
        }
    }

    /// Channels whose tmux session is alive but have no client in the app (the app was reopened): attach them.
    /// Returns the ids of channels running in tmux.
    pub(super) fn reattach(&self, list: &[Channel]) -> Vec<i64> {
        let Some((tm, profile)) = self.tmux_base() else {
            return vec![];
        };
        let live = tm.sessions(&tmux::profile_prefix(&profile));
        if live.is_empty() {
            return vec![];
        }
        let has_client = |id| self.state().terminals.running().contains(&id);
        for ch in list {
            let name = tmux::session_name(&profile, ch.id);
            if !live.contains(&name) || has_client(ch.id) {
                continue;
            }
            // Several clients may ask for the list at once: only the first one attaches.
            let op = self.op(ch.id);
            let _turn = lock(&op);
            // The agent ended a moment ago and its end is being handled: that shows the last screen and closes the
            // session.
            let ending = self.state().terminals.run_of(ch.id).is_some() && tm.dead(&name);
            if !has_client(ch.id)
                && !ending
                && let Err(e) = self.open(ch.id, tm.size(&name).unwrap_or((120, 32)), Open::Join)
            {
                log::warn!(
                    "Flow: attaching to channel {} session: {}",
                    ch.id,
                    e.log_line()
                );
            }
        }
        list.iter()
            .filter(|c| live.contains(&tmux::session_name(&profile, c.id)))
            .map(|c| c.id)
            .collect()
    }

    // ── tmux ──────────────────────────────────────────────────────

    pub(super) fn launched_in_tmux(&self, id: i64) -> bool {
        lock(&self.inner().in_tmux).contains(&id)
    }

    /// Whether the channel's session is there. One just started appears a moment later: wait for it, or the agent would
    /// go on running in a channel that was stopped or deleted.
    pub(super) fn session_exists(&self, id: i64, tm: &Tmux, name: &str) -> bool {
        for _ in 0..40 {
            if tm.alive(name) {
                return true;
            }
            if !self.launched_in_tmux(id) || !self.state().terminals.running().contains(&id) {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        tm.alive(name)
    }

    /// Whether to start new channels in tmux (yes by default, if tmux is available).
    fn use_tmux(&self) -> bool {
        self.state()
            .with(|s| settings::get(&s.conn, TMUX_SETTING))
            .ok()
            .flatten()
            .and_then(|v| v.as_bool())
            .unwrap_or(true)
    }

    /// The app's tmux and the open profile's session prefix. Regardless of settings: live sessions are always shown and
    /// can always be stopped.
    pub(super) fn tmux_base(&self) -> Option<(Tmux, String)> {
        let state = self.state();
        let bin = tmux::find(&agents::shell_env())?;
        let profile = state.with(|s| Ok(s.meta.id.clone())).ok()?;
        let conf = state.temp_dir.with_file_name("tmux.conf");
        let tm = match self.tmux_socket() {
            Some(path) => Tmux::at_socket(bin, conf, &path),
            None => Tmux::new(bin, conf),
        };
        match tm {
            Ok(t) => Some((t, profile)),
            Err(e) => {
                log::warn!("Flow: tmux config not written: {e}");
                None
            }
        }
    }

    pub(super) fn tmux_for(&self, id: i64) -> Option<(Tmux, String)> {
        self.tmux_base()
            .map(|(t, p)| (t, tmux::session_name(&p, id)))
    }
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
