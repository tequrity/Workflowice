//! A channel's terminal: who watches it, what is typed into it, and what its screen shows.

use std::path::Path;
use std::time::{Duration, Instant};

use super::launch::chosen_shell;
use super::service::{Flow, lock};
use crate::error::{AppError, AppResult};
use crate::flow::caller::Caller;
use crate::flow::pty::{Frame, Mark};
use crate::flow::screen::{Key, Snapshot};
use crate::flow::{agents, message, shells};
use crate::store::channels;
use crate::tr;

/// Output during a redraw isn't noticed as the agent's work, so another device can't ask for one after another.
const REDRAW_AGAIN: Duration = Duration::from_secs(5);

impl Flow {
    /// Show the channel in the app's window: first the saved screen, then live (see `Terminals::attach`).
    pub fn attach(
        &self,
        id: i64,
        seen: Option<Mark>,
        sink: impl Fn(&[u8]) + Send + 'static,
    ) -> AppResult<u64> {
        let n = self.state().terminals.attach(id, seen, sink)?;
        self.redraw(id, Duration::ZERO);
        Ok(n)
    }

    /// Show the channel on another device. The person at the computer notices nothing: their size and marks stay (see
    /// `Terminals::attach_as`).
    pub fn attach_remote(
        &self,
        id: i64,
        seen: Option<Mark>,
        sink: impl FnMut(Frame) -> bool + Send + 'static,
    ) -> AppResult<u64> {
        let n = self
            .state()
            .terminals
            .attach_as(id, Caller::Remote, seen, sink)?;
        self.redraw(id, REDRAW_AGAIN);
        Ok(n)
    }

    /// After the saved screen, the real one; not if that was done less than `again` ago: it is in the saved one then.
    fn redraw(&self, id: i64, again: Duration) {
        {
            let mut redrawn = lock(&self.inner().redrawn);
            if redrawn.get(&id).is_some_and(|t| t.elapsed() < again) {
                return;
            }
            redrawn.insert(id, Instant::now());
        }
        if let Some((t, name)) = self.tmux_for(id) {
            self.state().terminals.quiet(id);
            std::thread::spawn(move || t.redraw(&name));
        }
    }

    /// `attach` is what attaching returned; `None`: the app's window, whatever its number.
    pub fn detach(&self, id: i64, attach: Option<u64>) {
        self.state().terminals.detach(id, attach);
    }

    /// Input as a terminal sends it.
    pub fn input(&self, id: i64, caller: Caller, data: &[u8]) -> AppResult<()> {
        let leave = lock(&self.inner().scrolled)
            .entry(id)
            .or_default()
            .before_input(data);
        // History was scrolled: first return to the live screen so the typed text reaches the program.
        if leave
            && self.launched_in_tmux(id)
            && let Some((tm, name)) = self.tmux_for(id)
        {
            tm.leave_history(&name);
        }
        self.state().terminals.write_as(id, caller, data)
    }

    /// `false`: another device can't change the size while the app's window shows the channel.
    pub fn resize(&self, id: i64, caller: Caller, cols: u16, rows: u16) -> AppResult<bool> {
        self.state().terminals.resize_as(id, caller, cols, rows)
    }

    /// Send the agent a message: paste and Enter as one action. Escape sequences and control characters are removed, so
    /// the text stays a text whatever is in it. Refused while the agent asks a question: Enter would answer it.
    pub fn send_message(&self, id: i64, caller: Caller, text: &str) -> AppResult<()> {
        let text = message::clean(text);
        let text = text.trim_end();
        if text.trim().is_empty() {
            return Err(AppError::Invalid(tr!(MessageEmpty)));
        }
        if self.launched_in_tmux(id)
            && let Some((tm, name)) = self.tmux_for(id)
        {
            tm.leave_history(&name);
        }
        // Whether the agent asks something is judged by the whole screen.
        self.screen_snapshot(id)?;
        self.state().terminals.message(id, caller, text)
    }

    /// What the channel's screen shows now.
    pub fn screen_snapshot(&self, id: i64) -> AppResult<Snapshot> {
        let terminals = &self.state().terminals;
        let (mut last, fresh) = terminals.snapshot(id)?;
        // Only part of the output is kept, and tmux doesn't print again what hasn't changed: ask it to, and wait until
        // the screen settles.
        if fresh
            && self.launched_in_tmux(id)
            && let Some((tm, name)) = self.tmux_for(id)
        {
            terminals.quiet(id);
            tm.redraw(&name);
            for _ in 0..8 {
                std::thread::sleep(Duration::from_millis(80));
                let now = terminals.snapshot(id)?.0;
                let settled = now == last;
                last = now;
                if settled {
                    break;
                }
            }
        }
        Ok(last)
    }

    /// Press a key on the screen the person saw; `seen` is the hash of its snapshot. If the program asks something else
    /// by now, nothing is pressed (conflict). Keys that only interrupt (Esc, Ctrl+C) can come without it.
    pub fn press_key(
        &self,
        id: i64,
        caller: Caller,
        key: Key,
        seen: Option<&str>,
    ) -> AppResult<()> {
        // With the history scrolled, the screen isn't what the program shows, and the key wouldn't reach it.
        if self.launched_in_tmux(id)
            && let Some((tm, name)) = self.tmux_for(id)
            && tm.in_history(&name)
        {
            tm.leave_history(&name);
            if seen.is_some() || !key.interrupts() {
                return Err(AppError::Conflict(tr!(AgentScreenChanged)));
            }
        }
        self.state().terminals.press(id, caller, key, seen)
    }

    /// Split the channel screen: a shell in the channel folder next to the agent. Only for channels in tmux.
    pub fn split(&self, id: i64, vertical: bool) -> AppResult<()> {
        let (dir, shell) = self
            .state()
            .with(|s| Ok((channels::get(&s.conn, id)?.dir, chosen_shell(&s.conn)?)))?;
        let (tm, name) = self
            .tmux_for(id)
            .ok_or_else(|| AppError::Invalid(tr!(SplitNeedsTmux)))?;
        if !tm.alive(&name) {
            return Err(AppError::Invalid(tr!(ChannelNotInTmux)));
        }
        // Without a choice tmux opens the user's own shell itself.
        let shell = shell
            .map(|s| shells::interactive(Some(&s), &agents::shell_env()))
            .map(|(program, args)| [vec![program], args].concat())
            .unwrap_or_default();
        tm.split(&name, Path::new(&dir), vertical, &shell)
            .map(|_| ())
            .ok_or_else(|| AppError::Other(tr!(TmuxSplitFailed)))
    }

    /// "Channel text": the agent's whole history in tmux as plain text; `None` if the channel isn't in tmux (then the UI
    /// takes the text from the xterm.js buffer itself).
    pub fn text(&self, id: i64) -> Option<String> {
        self.tmux_for(id)
            .filter(|(tm, name)| tm.alive(name))
            .and_then(|(tm, name)| tm.text(&name))
    }
}
