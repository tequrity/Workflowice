//! Agents in tmux: an agent session keeps running while the app window is closed or the profile is locked, and on
//! reopening the channel **attaches to the existing session**. Each channel has a stable session name and is started
//! with `new-session -A` (attach if it exists, create if not), so sessions don't multiply.
//!
//! A separate server (`tmux -L workflowice`) with the app's own config: the user's sessions and `~/.tmux.conf` aren't
//! touched. When the agent exits, the pane stays "dead" (`remain-on-exit`) and a hook detaches the client; the app
//! takes the exit code and the last screen, and only then closes the session. Windows: no tmux.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use super::spec::Spec;

/// The app's tmux server (socket in the user's tmux folder).
pub const SOCKET: &str = "workflowice";
const TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone)]
pub struct Tmux {
    pub bin: PathBuf,
    /// `-L <name>` (the app's server) or `-S <path>` (tests).
    sock: [String; 2],
    pub conf: PathBuf,
}

/// What happens to the session after the channel's client ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The agent exited: code and last screen (with history); the session still exists and must be closed.
    Died { code: u32, screen: Vec<u8> },
    /// The agent keeps running: only the client was detached.
    Alive,
    /// The session is already gone.
    Gone,
}

/// The app server's config. The `pane-died` hook detaches the client as soon as the agent exits.
pub fn conf_text(bin: &Path) -> String {
    let bin = bin
        .to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"");
    // Texts shown after the agent exits are in the app's language at the time the config is written. In tmux formats a
    // comma separates condition branches, so it's escaped; quotes and backslashes are escaped for a quoted string.
    let lang = crate::i18n::current();
    let esc = |m: crate::i18n::Msg, var: &str, value: &str| {
        crate::i18n::fmt(lang, m, &[(var, value)])
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace(',', "#,")
    };
    let stopped = esc(crate::i18n::Msg::TmuxStoppedByButton, "", "");
    let signal = esc(
        crate::i18n::Msg::TmuxKilledBySignal,
        "signal",
        "#{pane_dead_signal}",
    );
    let code = esc(
        crate::i18n::Msg::TmuxExitedWithCode,
        "code",
        "#{pane_dead_status}",
    );
    format!(
        r##"# Created by Workflowice: this config is only for the app's agent sessions; your ~/.tmux.conf is not used.
set -g status off
set -g default-terminal "tmux-256color"
set -s terminal-features[90] "xterm-256color:RGB:clipboard:focus"
# Extended keys are off: the app's terminal doesn't send them, and with them on tmux passed Ctrl+C/Ctrl+D to
# programs that request them (Claude Code) as ESC [27;5;99~, which neither interrupted nor ended those programs.
set -g extended-keys off
set -g escape-time 10
set -g history-limit 50000
set -g mouse on
# Scrolling: in a regular program PageUp/Shift+PageUp scroll the history (without a prefix tmux didn't handle them);
# a program on the alternate screen (less, man, a full-screen agent) gets them as is. The wheel in such a program,
# if it didn't request the mouse, becomes up/down arrows (like "alternate scroll" in regular terminals), because the
# alternate screen has no history. A program that requested the mouse gets the wheel itself (default behavior).
bind -n PPage if -F "#{{||:#{{alternate_on}},#{{pane_in_mode}}}}" {{ send-keys PPage }} {{ copy-mode -eu }}
bind -n S-PPage if -F "#{{||:#{{alternate_on}},#{{pane_in_mode}}}}" {{ send-keys S-PPage }} {{ copy-mode -eu }}
bind -n WheelUpPane if -F "#{{||:#{{pane_in_mode}},#{{mouse_any_flag}}}}" {{ send-keys -M }} {{ if -F "#{{alternate_on}}" {{ send-keys -N 3 Up }} {{ copy-mode -e }} }}
bind -n WheelDownPane if -F "#{{||:#{{pane_in_mode}},#{{mouse_any_flag}}}}" {{ send-keys -M }} {{ if -F "#{{alternate_on}}" {{ send-keys -N 3 Down }} }}
set -g set-clipboard on
set -g focus-events on
# `-q`: tmux before 3.3 (Ubuntu 22.04 has 3.2a) doesn't know this option; an error in the config made tmux show it
# over the pane, so the keys and the mouse no longer reached the program.
set -gq allow-passthrough on
set -g bell-action any
set -g visual-bell off
set -g monitor-bell on
set -g remain-on-exit on
# The line under an exited process's screen: in the app's language and exact, instead of "Pane is dead (signal 1...)".
# `-q`: tmux before 3.4 doesn't know this option, so no config error.
set -gq remain-on-exit-format "#{{?@wf-stopped,{stopped},#{{?pane_dead_signal,{signal},{code}}}}}"
set -g destroy-unattached off
set -g exit-empty on
unbind d
unbind D
# Middle mouse button: only the Workflowice window pastes (text selected anywhere), not the tmux buffer, otherwise the
# text was pasted twice. Middle and right clicks aren't passed to programs in the terminal either: Claude Code itself
# pasted the selection and the clipboard on them, so text the user never pasted ended up in the chat.
# tmux calls a quick repeated click SecondClick/DoubleClick/TripleClick, not MouseDown, so those are bound too.
bind -n MouseDown2Pane select-pane -t =
bind -n MouseUp2Pane select-pane -t =
bind -n MouseDrag2Pane select-pane -t =
bind -n MouseDragEnd2Pane select-pane -t =
bind -n SecondClick2Pane select-pane -t =
bind -n DoubleClick2Pane select-pane -t =
bind -n TripleClick2Pane select-pane -t =
bind -n MouseDown3Pane select-pane -t =
bind -n MouseUp3Pane select-pane -t =
bind -n MouseDrag3Pane select-pane -t =
bind -n MouseDragEnd3Pane select-pane -t =
bind -n SecondClick3Pane select-pane -t =
bind -n DoubleClick3Pane select-pane -t =
bind -n TripleClick3Pane select-pane -t =
set-hook -g pane-died "run-shell -b \"\\\"{bin}\\\" -S \\\"#{{socket_path}}\\\" detach-client -s \\\"=#{{session_name}}\\\"\""
"##
    )
}

/// The channel's session name: stable, so that on reopening the app finds the same session.
pub fn session_name(profile: &str, channel: i64) -> String {
    let p: String = profile
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(12)
        .collect();
    format!("wf-{p}-{channel}")
}

/// Session prefix for the profile (to find live sessions at startup).
pub fn profile_prefix(profile: &str) -> String {
    session_name(profile, 0).trim_end_matches('0').to_string()
}

/// tmux, if available (not on Windows).
pub fn find(env: &std::collections::HashMap<String, String>) -> Option<PathBuf> {
    if cfg!(windows) {
        return None;
    }
    super::agents::which("tmux", env)
}

impl Tmux {
    pub fn new(bin: PathBuf, conf: PathBuf) -> std::io::Result<Self> {
        Self::with_sock(bin, conf, ["-L".into(), SOCKET.into()])
    }

    /// A server at its own socket path, not the app's shared one.
    pub fn at_socket(bin: PathBuf, conf: PathBuf, socket: &Path) -> std::io::Result<Self> {
        let path = socket.to_string_lossy().into_owned();
        Self::with_sock(bin, conf, ["-S".into(), path])
    }

    /// Write the config (if changed): the server starts with it.
    fn with_sock(bin: PathBuf, conf: PathBuf, sock: [String; 2]) -> std::io::Result<Self> {
        let text = conf_text(&bin);
        if std::fs::read_to_string(&conf).ok().as_deref() != Some(text.as_str()) {
            if let Some(d) = conf.parent() {
                std::fs::create_dir_all(d)?;
            }
            std::fs::write(&conf, text)?;
        }
        Ok(Self { bin, sock, conf })
    }

    fn cmd(&self) -> Command {
        let mut c = Command::new(&self.bin);
        c.args(&self.sock).arg("-f").arg(&self.conf);
        c.stdin(Stdio::null());
        c
    }

    fn run(&self, args: &[&str]) -> Option<String> {
        self.run_in(None, args)
    }

    fn run_in(&self, dir: Option<&Path>, args: &[&str]) -> Option<String> {
        let mut c = self.cmd();
        if let Some(d) = dir {
            c.current_dir(d);
        }
        c.args(args).stdout(Stdio::piped()).stderr(Stdio::null());
        let child = c.spawn().ok()?;
        let out = super::run::finish(child, TIMEOUT)?;
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    }

    pub fn alive(&self, name: &str) -> bool {
        self.run(&["has-session", "-t", &format!("={name}")])
            .is_some()
    }

    /// Live sessions with the prefix.
    pub fn sessions(&self, prefix: &str) -> Vec<String> {
        self.run(&["list-sessions", "-F", "#{session_name}"])
            .map(|s| {
                s.lines()
                    .filter(|l| l.starts_with(prefix))
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Prepare a launch: variables the session takes from the client (`update-environment`). API keys of all agents are
    /// always on the list: a session without a key gets them removed, even if the server started with someone else's
    /// key.
    pub fn prepare(&self, names: &[&str]) {
        let mut list: Vec<&str> = names.to_vec();
        list.sort_unstable();
        list.dedup();
        let _ = self.run(&["set-option", "-g", "update-environment", &list.join(" ")]);
        // The server may have started with old settings (agents survived an app update): reload them.
        let _ = self.run(&["source-file", &self.conf.to_string_lossy()]);
    }

    /// A client that attaches to the channel's session or creates it with the agent command.
    pub fn wrap(&self, spec: &Spec, name: &str, (cols, rows): (u16, u16)) -> Spec {
        let mut args: Vec<String> = self.sock.to_vec();
        args.push("-f".into());
        args.push(self.conf.to_string_lossy().into_owned());
        args.extend(
            [
                "new-session",
                "-A",
                "-s",
                name,
                "-x",
                &cols.to_string(),
                "-y",
                &rows.to_string(),
            ]
            .map(String::from),
        );
        if let Some(dir) = start_dir(&spec.cwd) {
            args.extend(["-c".into(), dir]);
        }
        args.push("--".into());
        args.push(spec.program.clone());
        args.extend(spec.args.iter().cloned());
        args.extend(leave_if_dead(name));
        Spec {
            program: self.bin.to_string_lossy().into_owned(),
            args,
            cwd: spec.cwd.clone(),
            env: spec.env.clone(),
            own_screen: true,
        }
    }

    /// A client that attaches to the channel's session and, unlike [`Self::wrap`], never creates it.
    pub fn join(&self, spec: &Spec, name: &str) -> Spec {
        let mut args: Vec<String> = self.sock.to_vec();
        args.push("-f".into());
        args.push(self.conf.to_string_lossy().into_owned());
        args.extend(["attach-session".into(), "-t".into(), format!("={name}")]);
        args.extend(leave_if_dead(name));
        Spec {
            program: self.bin.to_string_lossy().into_owned(),
            args,
            cwd: spec.cwd.clone(),
            env: spec.env.clone(),
            own_screen: true,
        }
    }

    /// Whether the session is still there but its agent has ended.
    pub fn dead(&self, name: &str) -> bool {
        self.run(&[
            "display-message",
            "-p",
            "-t",
            &agent_pane(name),
            "#{pane_dead}",
        ])
        .is_some_and(|s| s.trim() == "1")
    }

    /// The pane's screen with history (up to 2000 lines), with colors, to show it after the client exits.
    pub fn capture(&self, name: &str) -> Option<Vec<u8>> {
        let s = self.run(&[
            "capture-pane",
            "-p",
            "-e",
            "-J",
            "-S",
            "-2000",
            "-t",
            &agent_pane(name),
        ])?;
        let body = s.trim_end_matches('\n').replace('\n', "\r\n");
        Some(format!("\x1b[0m\x1b[H\x1b[2J\x1b[3J{body}\r\n").into_bytes())
    }

    /// The agent pane's entire history as plain text (no colors, width-wrapped lines joined) for "Channel text": the
    /// app's terminal only has tmux's current screen, and selection can't go beyond it.
    pub fn text(&self, name: &str) -> Option<String> {
        let s = self.run(&[
            "capture-pane",
            "-p",
            "-J",
            "-S",
            "-",
            "-E",
            "-",
            "-t",
            &agent_pane(name),
        ])?;
        let lines: Vec<&str> = s.lines().map(str::trim_end).collect();
        let end = lines
            .iter()
            .rposition(|l| !l.is_empty())
            .map_or(0, |i| i + 1);
        Some(lines[..end].join("\n"))
    }

    pub fn outcome(&self, name: &str) -> Outcome {
        let fmt = format!(
            "#{{pane_dead}}|#{{pane_dead_status}}|#{{pane_dead_signal}}|#{{{STOPPED}}}|#{{pane_pid}}"
        );
        let once = || self.run(&["display-message", "-p", "-t", &agent_pane(name), &fmt]);
        // A server that is just exiting answers with nothing, and that must not read as "running".
        let ask = || {
            once()
                .filter(|s| s.contains('|'))
                .or_else(|| once().filter(|s| s.contains('|')))
        };
        let Some(mut s) = ask() else {
            return Outcome::Gone;
        };
        // A pane counts as dead once its terminal is closed, and the code comes only when the server has collected the
        // process, a moment later or never (see `unnoticed`). Without it a success would look like a failure.
        let deadline = std::time::Instant::now() + CODE_WAIT;
        while let Some(pid) = code_to_come(&s)
            && let Some(ended) = unnoticed(pid)
            && std::time::Instant::now() < deadline
        {
            if ended {
                self.nudge();
            }
            std::thread::sleep(Duration::from_millis(20));
            match ask() {
                Some(now) => s = now,
                None => return Outcome::Gone,
            }
        }
        // Collected between the last answer and the look at the process.
        if code_to_come(&s).is_some() {
            s = ask().unwrap_or(s);
        }
        match dead_code(&s) {
            None => Outcome::Alive,
            Some(code) => Outcome::Died {
                code,
                screen: self.capture(name).unwrap_or_default(),
            },
        }
    }

    /// The agent process in the pane (`#{pane_pid}`).
    pub fn pane_pid(&self, name: &str) -> Option<String> {
        let pid = self.run(&[
            "display-message",
            "-p",
            "-t",
            &agent_pane(name),
            "#{pane_pid}",
        ])?;
        let pid = pid.trim();
        (!pid.is_empty() && pid.chars().all(|c| c.is_ascii_digit())).then(|| pid.to_string())
    }

    /// Politely stop the agent: a termination signal to its process (the pane dies → the usual "agent exited" path).
    /// Returns the process that was signaled; `None` if there's no process.
    pub fn hangup(&self, name: &str) -> Option<String> {
        let pid = self.pane_pid(name)?;
        // The "stopped by the user" mark: tmux before 3.3 doesn't show the signal that ended the process.
        let _ = self.run(&["set-option", "-p", "-t", &agent_pane(name), STOPPED, "1"]);
        let sent = Command::new("kill")
            .args(["-HUP", &pid])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        // And everything the agent or user started in the background in this pane (`nohup`, dev servers).
        if sent {
            super::tree::end_session(pid.trim().parse().ok());
        }
        sent.then_some(pid)
    }

    /// Close the session if the very process that was signaled is still alive in it: in the meantime the channel may
    /// have been started again with the same session name.
    pub fn kill_if_pane(&self, name: &str, pid: &str) {
        if self.outcome(name) == Outcome::Alive && self.pane_pid(name).as_deref() == Some(pid) {
            self.kill(name);
        }
    }

    /// Split screen: next to the agent, the user's shell in the channel folder (`npm run dev`, etc.). Its exit just
    /// closes the pane and doesn't count as the agent exiting. Returns the new pane's id.
    /// `shell`: the program and its arguments; empty means the user's own shell.
    pub fn split(
        &self,
        name: &str,
        dir: &Path,
        vertical: bool,
        shell: &[String],
    ) -> Option<String> {
        let start = start_dir(dir);
        let target = agent_pane(name);
        let mut args = vec![
            "split-window",
            if vertical { "-v" } else { "-h" },
            "-t",
            &target,
            "-P",
            "-F",
            "#{pane_id}",
        ];
        if let Some(d) = &start {
            args.extend(["-c", d]);
        }
        args.extend(shell.iter().map(String::as_str));
        let pane = self.run_in(start.is_none().then_some(dir), &args)?;
        let pane = pane.trim().to_string();
        self.run(&["set-option", "-p", "-t", &pane, "remain-on-exit", "off"])?;
        Some(pane)
    }

    /// The size the session is drawn at now. Attaching at another size makes every program in it redraw, which leaves
    /// broken lines in the history.
    pub fn size(&self, name: &str) -> Option<(u16, u16)> {
        let s = self.run(&[
            "display-message",
            "-p",
            "-t",
            &agent_pane(name),
            "#{window_width} #{window_height}",
        ])?;
        let (w, h) = s.trim().split_once(' ')?;
        Some((w.parse().ok()?, h.parse().ok()?))
    }

    /// Draw the whole screen again. The app keeps only the tail of the output, so whatever was printed before it and has
    /// not changed since is missing from the saved screen, and tmux itself does not know that.
    pub fn redraw(&self, name: &str) {
        let target = format!("={name}");
        let list = self.run(&["list-clients", "-t", &target, "-F", "#{client_name}"]);
        for client in list.unwrap_or_default().lines() {
            let _ = self.run(&["refresh-client", "-t", client]);
        }
    }

    /// The command the agent was started with in the session (`#{pane_start_command}`): shows which theme it runs with.
    pub fn start_command(&self, name: &str) -> Option<String> {
        self.run(&[
            "display-message",
            "-p",
            "-t",
            &agent_pane(name),
            "#{pane_start_command}",
        ])
        .map(|s| s.trim().to_string())
    }

    /// Returns from scrolled history to the live screen (if the pane is in copy mode), so typed text reaches the
    /// program instead of becoming copy-mode commands. The pane is the one receiving input.
    pub fn leave_history(&self, name: &str) {
        let target = format!("={name}:");
        let _ = self.run(&[
            "if-shell",
            "-F",
            "-t",
            &target,
            "#{pane_in_mode}",
            &format!("send-keys -t '{target}' -X cancel"),
        ]);
    }

    /// Whether the pane that gets the input shows scrolled history (copy mode) instead of the program's screen.
    pub fn in_history(&self, name: &str) -> bool {
        let target = format!("={name}:");
        self.run(&["display-message", "-p", "-t", &target, "#{pane_in_mode}"])
            .is_some_and(|s| !matches!(s.trim(), "" | "0"))
    }

    /// Any job that ends makes the server collect all its ended processes, also one it has missed (see [`unnoticed`]).
    pub fn nudge(&self) {
        let _ = self.run(&["run-shell", "-b", "true"]);
    }

    pub fn kill(&self, name: &str) {
        let _ = self.run(&["kill-session", "-t", &format!("={name}")]);
    }
}

/// The folder for `-c`. tmux expands formats there, and `#(…)` is a command, so a folder with `#` in its name is not
/// passed: without `-c` tmux takes the folder its client was started in.
fn start_dir(dir: &Path) -> Option<String> {
    let d = dir.to_string_lossy();
    (!d.contains('#')).then(|| d.into_owned())
}

/// Whether the process has ended and its parent hasn't noticed (a zombie). `None`: there is no such process, or no `/proc`.
/// tmux built with utempter (Ubuntu 24.04) can lose the signal about a process that ends just as its terminal closes: the
/// pane is dead then, but `pane-died` never comes.
pub fn unnoticed(pid: &str) -> Option<bool> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // The name in parentheses may contain anything; the state comes after the last one.
    let state = stat.rsplit_once(')')?.1.trim_start().chars().next()?;
    Some(state == 'Z')
}

/// The rest of an attaching command: leave at once if the agent has already ended. `pane-died` in the config detaches only
/// the clients there are when it ends; one that came a moment later would show the channel as running forever.
fn leave_if_dead(name: &str) -> [String; 7] {
    let pane = agent_pane(name);
    [
        ";",
        "if-shell",
        "-F",
        "-t",
        &pane,
        "#{pane_dead}",
        "detach-client",
    ]
    .map(String::from)
}

/// The agent pane is the first pane of the session's first window (a split adds panes after it).
fn agent_pane(name: &str) -> String {
    format!("={name}:0.0")
}

/// The agent's exit code: its own code, or, if stopped by a signal, 0 for "Stop" (HUP, TERM) and 128+signal for the
/// rest (a crash).
/// Pane option: the user stopped the agent with the "Stop" button.
const STOPPED: &str = "@wf-stopped";

/// How long to wait for the code of an agent whose terminal is closed already.
const CODE_WAIT: Duration = Duration::from_secs(2);

/// The process of a dead pane without a code or a signal, from the answer [`Tmux::outcome`] asks for.
fn code_to_come(line: &str) -> Option<&str> {
    let mut it = line.trim().split('|');
    let (dead, status, signal) = (it.next()?, it.next()?, it.next()?);
    let pid = it.nth(1)?;
    (dead == "1" && status.is_empty() && signal.is_empty() && !pid.is_empty()).then_some(pid)
}

/// `#{pane_dead}|#{pane_dead_status}|#{pane_dead_signal}|#{@wf-stopped}|…` → exit code; `None`: the agent is running.
/// A stop by the user (SIGHUP, or an unknown signal on old tmux) isn't an error; a crash is.
pub fn dead_code(line: &str) -> Option<u32> {
    let mut it = line.trim().split('|');
    if it.next() != Some("1") {
        return None;
    }
    let (status, signal, stopped) = (
        it.next().unwrap_or(""),
        it.next().unwrap_or(""),
        it.next().unwrap_or("") == "1",
    );
    let code = exit_code(status, signal);
    Some(
        if stopped && status.trim().is_empty() && signal.trim().is_empty() {
            0
        } else {
            code
        },
    )
}

pub fn exit_code(status: &str, signal: &str) -> u32 {
    if let Ok(c) = status.trim().parse() {
        return c;
    }
    match signal.trim().parse::<u32>() {
        Ok(1 | 15) => 0,
        Ok(n) => 128 + n,
        Err(_) => 1,
    }
}

/// What the user typed into the terminal, from the point of view of history scrolled in tmux.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    /// Scrolling back: wheel up, PageUp (with Shift too); tmux may enter copy mode.
    ScrollBack,
    /// What should work in copy mode: other mouse buttons and wheel, arrows, PageDown, Home/End, Esc,
    /// focus reports. Copy mode is left alone.
    Navigate,
    /// Typing text, Enter, Backspace, Ctrl+…, paste: must reach the program, as in a normal terminal.
    Type,
}

/// Parse a chunk of input from xterm.js.
pub fn input_kind(data: &[u8]) -> Input {
    // SGR mouse reports: `ESC [ < b ; x ; y M|m` (64 is wheel up).
    if let Some(rest) = data.strip_prefix(b"\x1b[<") {
        let b: String = rest
            .iter()
            .take_while(|c| c.is_ascii_digit())
            .map(|&c| c as char)
            .collect();
        return match b.parse::<u32>() {
            Ok(b) if b & 64 != 0 && b & 3 == 0 => Input::ScrollBack,
            _ => Input::Navigate,
        };
    }
    // Legacy mouse format: `ESC [ M` + 3 bytes.
    if let Some(rest) = data.strip_prefix(b"\x1b[M") {
        return match rest.first() {
            Some(&b) if (b.wrapping_sub(32)) & 64 != 0 && (b.wrapping_sub(32)) & 3 == 0 => {
                Input::ScrollBack
            }
            _ => Input::Navigate,
        };
    }
    match data {
        b"\x1b[5~" | b"\x1b[5;2~" | b"\x1b[5;5~" => Input::ScrollBack,
        b"\x1b" | b"\x1b[6~" | b"\x1b[6;2~" | b"\x1b[6;5~" | b"\x1b[H" | b"\x1b[F" | b"\x1bOH"
        | b"\x1bOF" | b"\x1b[1~" | b"\x1b[4~" | b"\x1b[I" | b"\x1b[O" => Input::Navigate,
        // Arrows (with modifiers too): `ESC [ A`, `ESC O A`, `ESC [ 1 ; 2 A`.
        [0x1b, b'[' | b'O', k] if (b'A'..=b'D').contains(k) => Input::Navigate,
        [0x1b, b'[', b'1', b';', m, k] if m.is_ascii_digit() && (b'A'..=b'D').contains(k) => {
            Input::Navigate
        }
        _ => Input::Type,
    }
}

/// Whether the channel history was scrolled since the last typing: only then is it worth asking tmux before typing
/// whether the pane is in copy mode (an extra tmux call on every key is not).
#[derive(Debug, Default, Clone, Copy)]
pub struct Scrolled(bool);

impl Scrolled {
    /// Account for input; `true` means copy mode must be left first ([`Tmux::leave_history`]).
    pub fn before_input(&mut self, data: &[u8]) -> bool {
        match input_kind(data) {
            Input::ScrollBack => {
                self.0 = true;
                false
            }
            Input::Navigate => false,
            Input::Type => std::mem::take(&mut self.0),
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::super::pty::{Event, Terminals};
    use super::*;
    use std::sync::mpsc;

    /// A separate server per test: the app's real server isn't touched.
    fn tmux(d: &Path, tag: &str) -> Option<Tmux> {
        let env: std::collections::HashMap<String, String> = std::env::vars().collect();
        let bin = find(&env)?;
        // The socket is in the test's temp folder and disappears with it.
        Tmux::with_sock(
            bin,
            d.join("tmux.conf"),
            [
                "-S".into(),
                d.join(format!("sock-{tag}")).to_string_lossy().into_owned(),
            ],
        )
        .ok()
    }

    /// Every tmux the packages run on (3.2a on Ubuntu 22.04 and newer) reads the config without an error: tmux shows a
    /// config error over the pane, and then the keys and the mouse don't reach the program.
    #[cfg(target_os = "linux")]
    #[test]
    fn an_ended_process_nobody_collected_is_seen() {
        let mut c = Command::new("sleep").arg("0.2").spawn().unwrap();
        let pid = c.id().to_string();
        assert_eq!(unnoticed(&pid), Some(false));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while unnoticed(&pid) != Some(true) {
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        c.wait().unwrap();
        assert_eq!(unnoticed(&pid), None);
    }

    #[test]
    fn the_config_loads_without_errors_on_this_tmux() {
        let d = tempfile::tempdir().unwrap();
        let Some(tm) = tmux(d.path(), "conf") else {
            return;
        };
        let started = tm
            .cmd()
            .args(["new-session", "-d", "-s", "wf-t-conf", "sleep 30"])
            .status()
            .unwrap();
        assert!(started.success(), "the session starts");
        let out = tm
            .cmd()
            .arg("source-file")
            .arg(&tm.conf)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .unwrap();
        let _ = tm.cmd().arg("kill-server").status();
        let errors = String::from_utf8_lossy(&out.stderr).into_owned()
            + &String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success() && errors.trim().is_empty(),
            "config errors: {errors}"
        );
    }

    fn sh(script: &str, d: &Path) -> Spec {
        Spec {
            program: "/bin/sh".into(),
            args: vec!["-c".into(), script.into()],
            cwd: d.to_path_buf(),
            env: vec![("WF_T".into(), "так".into())],
            own_screen: false,
        }
    }

    fn start(t: &Terminals, id: i64, spec: &Spec) -> mpsc::Receiver<u32> {
        let (tx, rx) = mpsc::channel();
        t.start(
            id,
            spec,
            (80, 24),
            |_: Event| {},
            move |c| tx.send(c).unwrap(),
        )
        .unwrap();
        rx
    }

    #[test]
    fn exit_codes_from_dead_panes() {
        assert_eq!(exit_code("3", ""), 3);
        assert_eq!(exit_code("", "1"), 0, "\"Stop\" isn't an error");
        assert_eq!(exit_code("", "11"), 139);
        assert_eq!(exit_code("", ""), 1);
    }

    // tmux 3.2 doesn't know `pane_dead_signal`: an agent stopped with the "Stop" button must not look like "exited with
    // error 1" there.
    #[test]
    fn stop_by_person_is_not_an_error_even_on_old_tmux() {
        assert_eq!(
            dead_code("1|0||"),
            Some(0),
            "agent exited successfully on its own"
        );
        assert_eq!(dead_code("1|3||"), Some(3));
        assert_eq!(
            dead_code("1||1|"),
            Some(0),
            "tmux 3.3+: SIGHUP from \"Stop\""
        );
        assert_eq!(
            dead_code("1|||1"),
            Some(0),
            "tmux 3.2: no signal visible, but the user requested the stop"
        );
        assert_eq!(dead_code("1|||"), Some(1), "unknown reason: error");
        assert_eq!(dead_code("1||11|1"), Some(139), "a crash stays a crash");
        assert_eq!(dead_code("0|||"), None, "agent running");
    }

    #[test]
    fn a_dead_pane_without_a_code_names_the_process_to_wait_for() {
        assert_eq!(code_to_come("1||||4242\n"), Some("4242"));
        assert_eq!(code_to_come("1|||1|4242"), Some("4242"));
        for settled in ["0||||4242", "1|3|||4242", "1||9||4242", "1||||", "1|||", ""] {
            assert_eq!(code_to_come(settled), None, "{settled}");
        }
        assert_eq!(dead_code("1|3|||4242"), Some(3));
    }

    #[test]
    fn names_are_stable_and_safe() {
        assert_eq!(session_name("a1b2-c3:d4.e5", 7), "wf-a1b2c3d4e5-7");
        assert_eq!(
            session_name("a1b2-c3:d4.e5", 7),
            session_name("a1b2-c3:d4.e5", 7)
        );
        assert!(session_name("p", 12).starts_with(&profile_prefix("p")));
        assert!(conf_text(Path::new("/usr/bin/tmux")).contains("remain-on-exit on"));
    }

    /// Claude Code asks the terminal for extended keys (`CSI > 4;2 m`). With `extended-keys on` tmux would then deliver
    /// Ctrl+C and Ctrl+D as `ESC [27;5;99~`, and they would neither interrupt nor exit.
    #[test]
    fn ctrl_c_and_ctrl_d_reach_a_program_as_plain_control_bytes_even_after_it_asks_for_extended_keys()
     {
        let d = tempfile::tempdir().unwrap();
        let Some(tm) = tmux(d.path(), "keys") else {
            return;
        };
        let name = "wf-t-keys";
        tm.prepare(&[]);
        let (out, ready) = (d.path().join("keys.hex"), d.path().join("ready"));
        // Keys only once the terminal is already "raw": otherwise Ctrl+C would interrupt the script itself (on a slow
        // CI machine).
        let script = format!(
            "printf '\\033[>4;2m'; stty raw -echo; touch '{}'; dd bs=1 count=2 2>/dev/null | od -An -tx1 > '{}.tmp' && mv '{}.tmp' '{}'; sleep 60",
            ready.display(),
            out.display(),
            out.display(),
            out.display()
        );
        let t = Terminals::default();
        let _ex = start(&t, 1, &tm.wrap(&sh(&script, d.path()), name, (80, 24)));
        let wait = |p: &Path| {
            (0..100).any(|_| {
                p.exists() || {
                    std::thread::sleep(Duration::from_millis(100));
                    false
                }
            })
        };
        assert!(wait(&ready), "script didn't start in tmux");
        std::thread::sleep(Duration::from_millis(200));
        // Like xterm.js: bytes go into the tmux client's terminal, not via send-keys (on tmux 3.2a in CI it didn't
        // arrive).
        t.write(1, b"\x03\x04").unwrap();
        wait(&out);
        let got = std::fs::read_to_string(&out).unwrap_or_default();
        tm.kill(name);
        t.close_all();
        assert_eq!(
            got.split_whitespace().collect::<Vec<_>>(),
            vec!["03", "04"],
            "received: {got}"
        );
    }

    /// Claude Code itself pastes on the middle (selection) and right (clipboard) buttons, so text the user didn't paste
    /// would end up in the conversation. These buttons aren't passed to the program in the terminal; the left one is.
    #[test]
    fn middle_and_right_clicks_do_not_reach_a_program_that_asked_for_the_mouse() {
        let d = tempfile::tempdir().unwrap();
        let Some(tm) = tmux(d.path(), "mouse") else {
            return;
        };
        let name = "wf-t-mouse";
        tm.prepare(&[]);
        let (out, ready) = (d.path().join("mouse.txt"), d.path().join("ready"));
        let script = format!(
            "printf '\\033[?1003h\\033[?1006h'; stty raw -echo; touch '{}'; dd bs=1 of='{}' 2>/dev/null",
            ready.display(),
            out.display()
        );
        let t = Terminals::default();
        let _ex = start(&t, 1, &tm.wrap(&sh(&script, d.path()), name, (80, 24)));
        let wait = |p: &Path| {
            (0..100).any(|_| {
                p.exists() || {
                    std::thread::sleep(Duration::from_millis(100));
                    false
                }
            })
        };
        assert!(wait(&ready), "script didn't start in tmux");
        std::thread::sleep(Duration::from_millis(300));
        // Like xterm.js: middle, right (each three times quickly: for tmux that's no longer a "press" but a "second"
        // and "third" click, a double tap on a touchpad), then the left button, in SGR format.
        for b in ["1", "2"] {
            for _ in 0..3 {
                t.write(1, format!("\x1b[<{b};5;5M\x1b[<{b};5;5m").as_bytes())
                    .unwrap();
                std::thread::sleep(Duration::from_millis(40));
            }
            std::thread::sleep(Duration::from_millis(600));
        }
        t.write(1, b"\x1b[<0;5;5M\x1b[<0;5;5m").unwrap();
        let got = (0..50)
            .map(|_| {
                std::thread::sleep(Duration::from_millis(100));
                std::fs::read_to_string(&out).unwrap_or_default()
            })
            .find(|s| s.contains("\x1b[<0;5;5m"))
            .unwrap_or_else(|| std::fs::read_to_string(&out).unwrap_or_default());
        tm.kill(name);
        t.close_all();
        assert!(
            got.contains("\x1b[<0;"),
            "left button reaches the program: {got:?}"
        );
        assert!(
            !got.contains("\x1b[<1;") && !got.contains("\x1b[<2;"),
            "middle and right don't: {got:?}"
        );
    }

    /// The mouse wheel and PageUp scroll tmux history for a regular program (one that didn't request the mouse and
    /// isn't on the alternate screen).
    #[test]
    fn wheel_and_page_up_scroll_back_through_history() {
        let d = tempfile::tempdir().unwrap();
        let Some(tm) = tmux(d.path(), "scroll") else {
            return;
        };
        let name = "wf-t-scroll";
        tm.prepare(&[]);
        let t = Terminals::default();
        let _ex = start(
            &t,
            1,
            &tm.wrap(&sh("seq 1 300; sleep 60", d.path()), name, (80, 24)),
        );
        std::thread::sleep(Duration::from_millis(1200));
        let state = || {
            tm.run(&[
                "display",
                "-p",
                "-t",
                &agent_pane(name),
                "#{pane_in_mode} #{scroll_position}",
            ])
            .unwrap_or_default()
        };
        let scrolled = |what: &str| {
            let s = (0..20)
                .map(|_| {
                    std::thread::sleep(Duration::from_millis(100));
                    state()
                })
                .find(|s| {
                    s.starts_with('1')
                        && s.split_whitespace()
                            .nth(1)
                            .and_then(|n| n.parse::<u32>().ok())
                            .unwrap_or(0)
                            > 0
                })
                .unwrap_or_else(state);
            assert!(
                s.starts_with('1'),
                "{what}: history doesn't scroll, state {s:?}"
            );
        };
        for _ in 0..3 {
            t.write(1, b"\x1b[<64;5;5M").unwrap();
            std::thread::sleep(Duration::from_millis(50));
        }
        scrolled("wheel up");
        let _ = tm.run(&["send-keys", "-t", &agent_pane(name), "-X", "cancel"]);
        std::thread::sleep(Duration::from_millis(300));
        t.write(1, b"\x1b[5~").unwrap();
        scrolled("PageUp");
        tm.kill(name);
        t.close_all();
    }

    /// After scrolling history (wheel, PageUp), typed text must not go into tmux copy mode as its commands. As in
    /// regular terminals, typing returns to the live screen and reaches the program.
    #[test]
    fn typing_after_scrolling_back_reaches_the_shell() {
        let d = tempfile::tempdir().unwrap();
        let Some(tm) = tmux(d.path(), "typeback") else {
            return;
        };
        let name = "wf-t-typeback";
        tm.prepare(&[]);
        let out = d.path().join("typed.txt");
        let script = format!(
            "seq 1 300; read x; printf '%s' \"$x\" > '{}'; sleep 60",
            out.display()
        );
        let t = Terminals::default();
        let _ex = start(&t, 1, &tm.wrap(&sh(&script, d.path()), name, (80, 24)));
        std::thread::sleep(Duration::from_millis(1200));
        let in_mode = || {
            tm.run(&["display", "-p", "-t", &agent_pane(name), "#{pane_in_mode}"])
                .unwrap_or_default()
                .trim()
                == "1"
        };
        // Like the UI: every input first goes through `Scrolled`, then into the tmux client's terminal.
        let mut scrolled = Scrolled::default();
        let mut send = |data: &[u8]| {
            if scrolled.before_input(data) {
                tm.leave_history(name);
            }
            t.write(1, data).unwrap();
        };
        for _ in 0..3 {
            send(b"\x1b[<64;5;5M");
            std::thread::sleep(Duration::from_millis(50));
        }
        send(b"\x1b[5~");
        assert!(
            (0..20).any(|_| {
                std::thread::sleep(Duration::from_millis(100));
                in_mode()
            }),
            "history scrolled"
        );
        // An arrow in copy mode keeps scrolling.
        send(b"\x1b[A");
        std::thread::sleep(Duration::from_millis(200));
        assert!(in_mode(), "an arrow doesn't leave the history");
        for k in ["п", "р", "и", "в", "і", "т"] {
            send(k.as_bytes());
        }
        send(b"\r");
        let got = (0..30)
            .map(|_| {
                std::thread::sleep(Duration::from_millis(100));
                std::fs::read_to_string(&out).unwrap_or_default()
            })
            .find(|s| !s.is_empty())
            .unwrap_or_default();
        let mode = in_mode();
        tm.kill(name);
        t.close_all();
        assert_eq!(got, "привіт", "typed text reached the shell");
        assert!(!mode, "the screen returned to the bottom");
    }

    #[test]
    fn input_kinds_for_scrolling_and_typing() {
        assert_eq!(input_kind(b"\x1b[<64;5;5M"), Input::ScrollBack, "wheel up");
        assert_eq!(input_kind(b"\x1b[<65;5;5M"), Input::Navigate, "wheel down");
        assert_eq!(input_kind(b"\x1b[<0;5;5M"), Input::Navigate, "click");
        assert_eq!(
            input_kind(b"\x1b[M`!!"),
            Input::ScrollBack,
            "wheel up, legacy format"
        );
        assert_eq!(input_kind(b"\x1b[5~"), Input::ScrollBack);
        assert_eq!(input_kind(b"\x1b[5;2~"), Input::ScrollBack, "Shift+PageUp");
        for nav in [
            &b"\x1b[6~"[..],
            b"\x1b[A",
            b"\x1bOB",
            b"\x1b[1;5C",
            b"\x1b",
            b"\x1b[I",
            b"\x1b[H",
        ] {
            assert_eq!(input_kind(nav), Input::Navigate, "{nav:?}");
        }
        for typed in [
            &b"a"[..],
            b"\r",
            b"\x7f",
            b"\x03",
            "ї".as_bytes(),
            b"\x1b[200~ls\x1b[201~",
            b"\x1bb",
        ] {
            assert_eq!(input_kind(typed), Input::Type, "{typed:?}");
        }
        let mut s = Scrolled::default();
        assert!(!s.before_input(b"a"), "not scrolled: tmux isn't asked");
        assert!(!s.before_input(b"\x1b[5~"));
        assert!(!s.before_input(b"\x1b[A"));
        assert!(s.before_input(b"a"), "after scrolling: leave the history");
        assert!(!s.before_input(b"b"), "only once");
    }

    #[test]
    fn dead_pane_line_is_in_ukrainian() {
        let c = conf_text(Path::new("/usr/bin/tmux"));
        assert!(c.contains("set -gq remain-on-exit-format") && c.contains("Зупинено кнопкою"));
    }

    /// A program on the alternate screen without the mouse (less, man): the wheel becomes arrows, PageUp goes to it.
    #[test]
    fn on_the_alternate_screen_the_wheel_becomes_arrows_and_page_up_reaches_the_program() {
        let d = tempfile::tempdir().unwrap();
        let Some(tm) = tmux(d.path(), "altscroll") else {
            return;
        };
        let name = "wf-t-altscroll";
        tm.prepare(&[]);
        let (out, ready) = (d.path().join("keys.txt"), d.path().join("ready"));
        let script = format!(
            "printf '\\033[?1049h'; stty raw -echo; touch '{}'; dd bs=1 of='{}' 2>/dev/null",
            ready.display(),
            out.display()
        );
        let t = Terminals::default();
        let _ex = start(&t, 1, &tm.wrap(&sh(&script, d.path()), name, (80, 24)));
        assert!(
            (0..100).any(|_| ready.exists() || {
                std::thread::sleep(Duration::from_millis(100));
                false
            }),
            "script didn't start in tmux"
        );
        std::thread::sleep(Duration::from_millis(300));
        t.write(1, b"\x1b[<64;5;5M").unwrap();
        std::thread::sleep(Duration::from_millis(300));
        t.write(1, b"\x1b[5~").unwrap();
        let got = (0..30)
            .map(|_| {
                std::thread::sleep(Duration::from_millis(100));
                std::fs::read_to_string(&out).unwrap_or_default()
            })
            .find(|s| s.contains("[5~"))
            .unwrap_or_else(|| std::fs::read_to_string(&out).unwrap_or_default());
        tm.kill(name);
        t.close_all();
        assert!(
            got.matches("[A").count() + got.matches("OA").count() >= 3,
            "the wheel is three up arrows: {got:?}"
        );
        assert!(got.contains("[5~"), "PageUp reaches the program: {got:?}");
    }

    #[test]
    fn whole_history_is_copyable_as_plain_text() {
        // xterm.js only has tmux's current screen and selection can't go beyond it, so "Channel text" takes the pane's
        // whole history, without colors and with whole lines.
        let d = tempfile::tempdir().unwrap();
        let Some(tm) = tmux(d.path(), "text") else {
            return;
        };
        let name = "wf-t-7";
        let long = "ж".repeat(150);
        let script = format!(
            "for i in $(seq 1 200); do printf '\\033[32mрядок %s\\033[0m\\n' $i; done; echo {long}; sleep 60"
        );
        let t = Terminals::default();
        let _exited = start(&t, 7, &tm.wrap(&sh(&script, d.path()), name, (80, 24)));
        std::thread::sleep(Duration::from_millis(1200));
        let text = tm.text(name).expect("pane text");
        assert!(
            text.starts_with("рядок 1\n"),
            "start of history: {}",
            text.chars().take(80).collect::<String>()
        );
        assert!(text.contains("\nрядок 200\n"), "end of history");
        assert!(
            text.lines().any(|l| l == long),
            "a long line isn't broken by the screen wrap"
        );
        assert!(!text.contains('\x1b'), "no color sequences");
        assert!(!text.ends_with('\n'), "no empty lines at the bottom");
        tm.kill(name);
        t.close_all();
    }

    #[test]
    fn reopening_attaches_to_the_same_session_instead_of_making_a_new_one() {
        let d = tempfile::tempdir().unwrap();
        let Some(tm) = tmux(d.path(), "reopen") else {
            return;
        };
        let name = "wf-t-1";
        tm.prepare(&["WF_T"]);
        let first = tm.wrap(&sh("echo старт $WF_T; sleep 60", d.path()), name, (80, 24));
        let t = Terminals::default();
        let exited = start(&t, 1, &first);
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while !tm.alive(name) {
            assert!(std::time::Instant::now() < deadline, "the session starts");
            std::thread::sleep(Duration::from_millis(50));
        }
        // The window was closed (client gone): the agent lives on.
        t.close_all();
        exited.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(tm.alive(name), "the session survived closing the client");
        assert_eq!(tm.outcome(name), Outcome::Alive);
        // Reopened: the same launch again attaches, no new session and no new agent.
        let again = tm.wrap(&sh("echo ДРУГИЙ; sleep 60", d.path()), name, (80, 24));
        let t2 = Terminals::default();
        let _ex = start(&t2, 1, &again);
        std::thread::sleep(Duration::from_millis(800));
        assert_eq!(tm.sessions("wf-t-"), vec![name.to_string()], "one session");
        let screen = String::from_utf8_lossy(&tm.capture(name).unwrap()).into_owned();
        assert!(
            screen.contains("старт так") && !screen.contains("ДРУГИЙ"),
            "the first agent is running: {screen}"
        );
        tm.kill(name);
        t2.close_all();
    }

    #[test]
    fn middle_click_does_not_paste_tmux_buffer_even_on_a_server_started_with_old_settings() {
        let d = tempfile::tempdir().unwrap();
        let Some(tm) = tmux(d.path(), "paste") else {
            return;
        };
        let name = "wf-t-5";
        // A server started by an old app version: the middle button there pasted the tmux buffer.
        let t = Terminals::default();
        let _exited = start(&t, 5, &tm.wrap(&sh("sleep 60", d.path()), name, (80, 24)));
        std::thread::sleep(Duration::from_millis(800));
        tm.run(&["bind", "-n", "MouseDown2Pane", "paste-buffer", "-p"]);
        // A new channel launch reloads the app settings on the live server.
        tm.prepare(&["WF_T"]);
        let keys = tm.run(&["list-keys", "-T", "root"]).unwrap_or_default();
        let middle: Vec<&str> = keys
            .lines()
            .filter(|l| l.contains("MouseDown2Pane"))
            .collect();
        assert!(
            !middle.is_empty() && middle.iter().all(|l| !l.contains("paste-buffer")),
            "{middle:?}"
        );
        tm.kill(name);
        t.close_all();
    }

    #[test]
    fn agent_exit_gives_code_and_last_screen() {
        let d = tempfile::tempdir().unwrap();
        let Some(tm) = tmux(d.path(), "exit") else {
            return;
        };
        let name = "wf-t-2";
        let t = Terminals::default();
        let exited = start(
            &t,
            2,
            // The pause is for tmux 3.2a: on a busy computer it can lose what a program prints right before its end.
            &tm.wrap(
                &sh("echo прощавай; sleep 0.3; exit 3", d.path()),
                name,
                (80, 24),
            ),
        );
        // tmux may miss the end by itself; the app looks after it the same way (`watch_end`).
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        while exited.recv_timeout(Duration::from_secs(1)).is_err() {
            assert!(
                std::time::Instant::now() < deadline,
                "the hook detached the client"
            );
            tm.nudge();
        }
        match tm.outcome(name) {
            Outcome::Died { code, screen } => {
                assert_eq!(code, 3);
                assert!(String::from_utf8_lossy(&screen).contains("прощавай"));
            }
            o => panic!("expected Died, got {o:?}"),
        }
        tm.kill(name);
        assert_eq!(tm.outcome(name), Outcome::Gone);
    }

    #[test]
    fn split_pane_closing_does_not_end_the_agent() {
        let d = tempfile::tempdir().unwrap();
        let Some(tm) = tmux(d.path(), "split") else {
            return;
        };
        let name = "wf-t-4";
        let t = Terminals::default();
        let exited = start(
            &t,
            4,
            &tm.wrap(&sh("echo агент; sleep 60", d.path()), name, (80, 24)),
        );
        // On a busy computer the server takes a while to start.
        for _ in 0..100 {
            if tm.alive(name) {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let pane = tm.split(name, d.path(), false, &[]).expect("pane");
        assert_eq!(
            tm.run(&["list-panes", "-t", &format!("={name}:0"), "-F", "x"])
                .unwrap()
                .lines()
                .count(),
            2
        );
        assert_eq!(
            tm.size(name),
            Some((80, 24)),
            "the whole window, not one pane"
        );
        // The user closed the shell in the adjacent pane.
        tm.run(&["kill-pane", "-t", &pane]).unwrap();
        std::thread::sleep(Duration::from_millis(500));
        assert!(exited.try_recv().is_err(), "client not detached");
        assert_eq!(tm.outcome(name), Outcome::Alive, "agent running");
        tm.kill(name);
        exited.recv_timeout(Duration::from_secs(5)).unwrap();
    }

    /// A line printed once and pushed out of the saved tail by later output comes back with a redraw.
    #[test]
    fn redraw_brings_back_what_the_saved_tail_lost() {
        let d = tempfile::tempdir().unwrap();
        let Some(tm) = tmux(d.path(), "redraw") else {
            return;
        };
        let name = "wf-t-redraw";
        let t = Terminals::default();
        let script = "printf '\\033[2J\\033[HONCE'; printf '\\033[5;1HREADY'; sleep 60";
        start(&t, 4, &tm.wrap(&sh(script, d.path()), name, (80, 24)));
        let (tx, rx) = mpsc::channel::<Vec<u8>>();
        t.attach(4, None, move |b| {
            let _ = tx.send(b.to_vec());
        })
        .unwrap();
        let wait = |text: &str| {
            let mut all = String::new();
            let end = std::time::Instant::now() + Duration::from_secs(10);
            while !all.contains(text) {
                assert!(std::time::Instant::now() < end, "never got {text}");
                if let Ok(b) = rx.recv_timeout(Duration::from_millis(200)) {
                    all.push_str(&String::from_utf8_lossy(&b));
                }
            }
        };
        wait("READY");
        std::thread::sleep(Duration::from_millis(300));
        while rx.try_recv().is_ok() {}
        tm.redraw(name);
        wait("ONCE");
        tm.kill(name);
    }

    #[test]
    fn stop_hangs_up_the_agent() {
        let d = tempfile::tempdir().unwrap();
        let Some(tm) = tmux(d.path(), "stop") else {
            return;
        };
        let name = "wf-t-3";
        let t = Terminals::default();
        let exited = start(
            &t,
            3,
            &tm.wrap(&sh("echo працюю; sleep 60", d.path()), name, (80, 24)),
        );
        std::thread::sleep(Duration::from_millis(800));
        assert!(tm.hangup(name).is_some());
        exited.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(
            matches!(tm.outcome(name), Outcome::Died { code: 0, .. }),
            "a stop isn't an error"
        );
        tm.kill(name);
        assert!(tm.hangup(name).is_none(), "the process is already gone");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn stop_ends_background_jobs_of_the_pane_too() {
        let d = tempfile::tempdir().unwrap();
        let Some(tm) = tmux(d.path(), "stopbg") else {
            return;
        };
        let name = "wf-t-6";
        let t = Terminals::default();
        let pidf = d.path().join("bg.pid");
        let script = format!(
            "set -m; nohup sleep 1000 >/dev/null 2>&1 & echo $! > '{}'; wait",
            pidf.display()
        );
        let _exited = start(&t, 6, &tm.wrap(&sh(&script, d.path()), name, (80, 24)));
        let bg: i32 = (0..50)
            .find_map(|_| {
                std::thread::sleep(Duration::from_millis(100));
                std::fs::read_to_string(&pidf).ok()?.trim().parse().ok()
            })
            .expect("the background job started");
        assert!(tm.hangup(name).is_some());
        let gone = (0..60).any(|_| {
            std::thread::sleep(Duration::from_millis(100));
            // SAFETY: only checks that the process exists.
            unsafe { libc::kill(bg, 0) != 0 }
        });
        if !gone {
            unsafe { libc::kill(bg, libc::SIGKILL) };
        }
        tm.kill(name);
        assert!(gone, "the pane's background job ended");
    }

    /// "Stop" closes the session after 5 s, and "Restart" may already have started a new one with the same name: the
    /// late stop must not kill the new launch.
    #[test]
    fn late_stop_does_not_kill_a_new_session_with_the_same_name() {
        let d = tempfile::tempdir().unwrap();
        let Some(tm) = tmux(d.path(), "restart") else {
            return;
        };
        let name = "wf-t-restart";
        let t = Terminals::default();
        let _old = start(
            &t,
            4,
            &tm.wrap(&sh("trap '' HUP TERM; sleep 60", d.path()), name, (80, 24)),
        );
        std::thread::sleep(Duration::from_millis(800));
        let old_pid = tm.hangup(name).expect("signal sent");
        tm.kill(name);
        let t2 = Terminals::default();
        let _new = start(
            &t2,
            4,
            &tm.wrap(&sh("trap '' HUP TERM; sleep 60", d.path()), name, (80, 24)),
        );
        std::thread::sleep(Duration::from_millis(800));
        tm.kill_if_pane(name, &old_pid);
        assert_eq!(tm.outcome(name), Outcome::Alive, "the new launch is alive");
        let new_pid = tm.hangup(name).expect("the new process exists");
        std::thread::sleep(Duration::from_millis(300));
        tm.kill_if_pane(name, &new_pid);
        assert!(
            !tm.alive(name),
            "the same pane that ignored the signal is closed"
        );
    }
}
