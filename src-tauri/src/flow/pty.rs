//! Flow channel terminals: the agent process in a pseudo-terminal (Linux: PTY, Windows: ConPTY).
//! Output accumulates in a ring buffer: the tab can be closed and reopened and the screen is restored.
//! When the process ends, the screen stays (so you can see why the agent closed) until the channel is started again.

use super::spec::Spec;
use super::worklog::Activity;
use crate::tr;
use std::collections::{HashMap, VecDeque};
use std::io::{Read, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};

use super::attention::{Attention, Signal};
use crate::error::{AppError, AppResult};

/// Channel event for the UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// New output while nobody is viewing the channel (once until the next view).
    Unread,
    /// The agent is waiting for the user; `Some` carries its notification text.
    Waiting(Option<String>),
}

/// How much recent output to keep for restoring the screen (per channel).
pub const BUFFER_BYTES: usize = 512 * 1024;

type Sink = Box<dyn Fn(&[u8]) + Send>;

/// App-wide process run number: a `Mark` from a previous run of the same channel doesn't match.
static EPOCH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
/// Viewer attach numbers are global so they don't collide between channel runs.
static ATTACHES: AtomicU64 = AtomicU64::new(0);

/// How much output the UI terminal has already seen: the run and the byte count since the run started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mark {
    pub epoch: u64,
    pub end: u64,
}

/// Header of the first message after attaching: 1 byte (0: full screen, clear the terminal;
/// 1: only new output after the mark) + run and end of output (8 bytes each, little-endian) + the size the output was
/// drawn for (columns and rows, 2 bytes each): the UI draws it at that size first and only then fits its own.
pub const HEADER_BYTES: usize = 21;

fn header(full: bool, m: Mark, (cols, rows): (u16, u16)) -> [u8; HEADER_BYTES] {
    let mut h = [0u8; HEADER_BYTES];
    h[0] = u8::from(!full);
    h[1..9].copy_from_slice(&m.epoch.to_le_bytes());
    h[9..17].copy_from_slice(&m.end.to_le_bytes());
    h[17..19].copy_from_slice(&cols.to_le_bytes());
    h[19..].copy_from_slice(&rows.to_le_bytes());
    h
}

struct Shared {
    buf: VecDeque<u8>,
    /// The run and how many bytes it has output in total (`buf` holds only the tail).
    epoch: u64,
    total: u64,
    /// Current terminal size: columns and rows.
    size: (u16, u16),
    /// Terminal modes from the whole output; `buf` holds only the tail.
    modes: modes::Modes,
    sink: Option<Sink>,
    /// Attach number that owns `sink` (see [`Terminals::detach`]).
    sink_id: u64,
    /// New output while nobody is viewing the channel.
    unread: bool,
    /// Exit code, if the process has already ended.
    exit: Option<u32>,
    att: Attention,
    /// Track whether the agent is waiting for the user: a plain terminal isn't an agent, it never "waits".
    watch: bool,
    /// The user pressed "Stop": a process ended by a signal after that isn't an error.
    stopped: bool,
    /// For agent time tracking.
    act: Activity,
}

impl Shared {
    /// Keep only the tail of the output.
    fn trim(&mut self) {
        let extra = self.buf.len().saturating_sub(BUFFER_BYTES);
        self.buf.drain(..extra);
        self.modes.forget(self.total - self.buf.len() as u64);
    }
}

struct Term {
    /// Run number: an ended process marks only its own run, not a new run of the same channel.
    run: u64,
    /// Start time (for conversation logs: which agent session files changed during this run).
    started: std::time::SystemTime,
    master: Box<dyn MasterPty + Send>,
    /// Separate write lock: an agent terminal that doesn't read input blocks only its own channel, not the whole map.
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    killer: Box<dyn ChildKiller + Send + Sync>,
    /// Everything the channel started (Linux: the process session, Windows: a Job Object).
    tree: super::tree::Tree,
    shared: Arc<Mutex<Shared>>,
}

/// Channel state for the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Status {
    pub id: i64,
    pub running: bool,
    pub unread: bool,
    pub waiting: bool,
    pub exit: Option<u32>,
    pub started: std::time::SystemTime,
    pub act: Activity,
}

#[derive(Default)]
pub struct Terminals {
    map: Mutex<HashMap<i64, Term>>,
    runs: AtomicU64,
}

fn err(e: impl std::fmt::Display) -> AppError {
    AppError::Other(tr!(TerminalError, e = e))
}

fn size(cols: u16, rows: u16) -> PtySize {
    PtySize {
        cols: cols.max(20),
        rows: rows.max(5),
        pixel_width: 0,
        pixel_height: 0,
    }
}

impl Terminals {
    /// Start a process for channel `id` (the screen of a previous, already ended run is replaced).
    /// `on_event`: new output with no viewer, or "the agent is waiting for you";
    /// `on_exit`: when the process ended on its own or after "Stop" (with the exit code).
    pub fn start(
        &self,
        id: i64,
        spec: &Spec,
        size: (u16, u16),
        on_event: impl Fn(Event) + Send + Sync + 'static,
        on_exit: impl FnOnce(u32) + Send + 'static,
    ) -> AppResult<()> {
        self.start_with(id, spec, size, true, on_event, on_exit)
    }

    /// Like [`Self::start`]; `watch = false` means don't track whether the process is "waiting for the user" (plain
    /// terminal).
    pub fn start_with(
        &self,
        id: i64,
        spec: &Spec,
        (cols, rows): (u16, u16),
        watch: bool,
        on_event: impl Fn(Event) + Send + Sync + 'static,
        on_exit: impl FnOnce(u32) + Send + 'static,
    ) -> AppResult<()> {
        let mut map = self.map.lock().map_err(err)?;
        if map
            .get(&id)
            .is_some_and(|t| t.shared.lock().map(|s| s.exit.is_none()).unwrap_or(false))
        {
            return Err(AppError::Conflict(tr!(ChannelAlreadyRunning)));
        }
        let initial = size(cols, rows);
        let pair = native_pty_system().openpty(initial).map_err(err)?;
        let mut cmd = CommandBuilder::new(&spec.program);
        cmd.args(&spec.args);
        cmd.cwd(&spec.cwd);
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        for (k, v) in &spec.env {
            cmd.env(k, v);
        }
        let mut child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| AppError::Invalid(tr!(LaunchFailed, program = spec.program, e = e)))?;
        drop(pair.slave);
        let killer = child.clone_killer();
        let tree = super::tree::Tree::of(&*child);
        let run = self.runs.fetch_add(1, Ordering::Relaxed) + 1;
        let mut reader = pair.master.try_clone_reader().map_err(err)?;
        let writer = Arc::new(Mutex::new(pair.master.take_writer().map_err(err)?));
        let shared = Arc::new(Mutex::new(Shared {
            buf: VecDeque::new(),
            epoch: EPOCH.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            total: 0,
            size: (initial.cols, initial.rows),
            modes: Default::default(),
            sink: None,
            sink_id: 0,
            unread: false,
            exit: None,
            att: Attention::new(std::time::Instant::now()),
            watch,
            stopped: false,
            act: Activity::default(),
        }));
        if let Ok(mut s) = shared.lock() {
            s.act.quiet(crate::store::now_ms()); // the program's first screen (and tmux attaching) isn't work
        }
        let on_event = Arc::new(on_event);
        // Once a second: has the agent gone quiet after working.
        let (sh, ev) = (shared.clone(), on_event.clone());
        std::thread::spawn(move || {
            if !watch {
                return;
            }
            loop {
                std::thread::sleep(std::time::Duration::from_secs(1));
                let Ok(mut s) = sh.lock() else { break };
                if s.exit.is_some() {
                    break;
                }
                if let Some(Signal::Waiting(m)) = s.att.tick(std::time::Instant::now()) {
                    drop(s);
                    ev(Event::Waiting(m));
                }
            }
        });
        let (sh, on_unread) = (shared.clone(), on_event.clone());
        let mut console =
            cfg!(windows).then(|| (super::conpty::Handshake::default(), writer.clone()));
        std::thread::spawn(move || {
            let mut raw = [0u8; 16 * 1024];
            while let Ok(n) = reader.read(&mut raw) {
                if n == 0 {
                    break;
                }
                let mut chunk = std::borrow::Cow::Borrowed(&raw[..n]);
                if let Some((handshake, writer)) = &mut console {
                    let (out, reply) = handshake.feed(&chunk);
                    if !reply.is_empty()
                        && let Ok(mut w) = writer.lock()
                        && let Err(e) = w.write_all(&reply).and_then(|_| w.flush())
                    {
                        log::warn!("Flow: console handshake not answered: {e}");
                    }
                    if out.is_empty() {
                        continue;
                    }
                    chunk = out.into();
                }
                let Ok(mut s) = sh.lock() else { break };
                let signal = if s.watch {
                    s.att.output(&chunk, std::time::Instant::now())
                } else {
                    None
                };
                s.act.output(crate::store::now_ms());
                s.modes.feed(&chunk);
                s.buf.extend(chunk.iter());
                s.total += chunk.len() as u64;
                s.trim();
                match &s.sink {
                    Some(f) => f(&chunk),
                    None if !s.unread => {
                        s.unread = true;
                        on_unread(Event::Unread);
                    }
                    None => {}
                }
                if let Some(Signal::Waiting(m)) = signal {
                    drop(s);
                    on_unread(Event::Waiting(m));
                }
            }
        });
        let sh = shared.clone();
        std::thread::spawn(move || {
            let mut code = child.wait().map(|s| s.exit_code()).unwrap_or(1);
            if let Ok(mut s) = sh.lock() {
                // portable-pty reports the signal from "Stop" as code 1: not a failure.
                if s.stopped {
                    code = 0;
                }
                s.exit = Some(code);
            }
            on_exit(code);
        });
        map.insert(
            id,
            Term {
                run,
                started: std::time::SystemTime::now(),
                master: pair.master,
                writer,
                tree,
                killer,
                shared,
            },
        );
        Ok(())
    }

    /// Current run number of the channel (for checks in tests and the log).
    pub fn run_of(&self, id: i64) -> Option<u64> {
        self.map.lock().ok()?.get(&id).map(|t| t.run)
    }

    pub fn statuses(&self) -> Vec<Status> {
        let Ok(m) = self.map.lock() else {
            return vec![];
        };
        m.iter()
            .map(|(id, t)| {
                let (unread, waiting, exit, act) = t
                    .shared
                    .lock()
                    .map(|s| {
                        (
                            s.unread,
                            s.watch && s.att.waiting() && s.exit.is_none(),
                            s.exit,
                            s.act,
                        )
                    })
                    .unwrap_or((false, false, None, Activity::default()));
                Status {
                    id: *id,
                    running: exit.is_none(),
                    unread,
                    waiting,
                    exit,
                    started: t.started,
                    act,
                }
            })
            .collect()
    }

    pub fn running(&self) -> Vec<i64> {
        self.statuses()
            .into_iter()
            .filter(|s| s.running)
            .map(|s| s.id)
            .collect()
    }

    /// Show the channel output: first the saved screen, then live.
    /// `seen` is the mark from the previous view of this channel: if it's from this same run and its output is still in
    /// `buf`, only newer output is sent (the UI terminal kept the screen); otherwise the whole saved screen.
    pub fn attach(
        &self,
        id: i64,
        seen: Option<Mark>,
        sink: impl Fn(&[u8]) + Send + 'static,
    ) -> AppResult<u64> {
        let map = self.map.lock().map_err(err)?;
        let t = map
            .get(&id)
            .ok_or_else(|| AppError::NotFound(tr!(WhatRunningChannel)))?;
        let mut s = t.shared.lock().map_err(err)?;
        // The saved screen always comes as the first message, even if empty: that way the UI knows the rest is live and
        // doesn't send the program terminal replies to old queries from that screen.
        // After a full screen, the currently active modes: enabling them may have long dropped out of the `buf` tail.
        let mark = Mark {
            epoch: s.epoch,
            end: s.total,
        };
        let start = s.total - s.buf.len() as u64;
        let from = seen
            .filter(|m| m.epoch == s.epoch && m.end >= start && m.end <= s.total)
            .map(|m| (m.end - start) as usize);
        let msg = match from {
            Some(skip) => {
                let tail: Vec<u8> = s.buf.range(skip..).copied().collect();
                [&header(false, mark, s.size)[..], &tail].concat()
            }
            None => {
                let (a, b) = s.buf.as_slices();
                let screen = s.modes.screen_before(start);
                [
                    &header(true, mark, s.size)[..],
                    screen,
                    a,
                    b,
                    &s.modes.restore(),
                ]
                .concat()
            }
        };
        sink(&msg);
        s.sink = Some(Box::new(sink));
        let n = ATTACHES.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        s.sink_id = n;
        s.unread = false;
        s.att.seen();
        Ok(n)
    }

    /// Append to the channel's screen (the tmux session's last screen after the agent exits).
    pub fn inject(&self, id: i64, data: &[u8]) {
        if let Ok(map) = self.map.lock()
            && let Some(t) = map.get(&id)
            && let Ok(mut s) = t.shared.lock()
        {
            s.buf.extend(data);
            s.total += data.len() as u64;
            s.modes.feed(data);
            s.trim();
            if let Some(f) = &s.sink {
                f(data);
            }
        }
    }

    /// Detach a viewer. `attach` is the number of the attach being detached: the UI reattaches to the channel before
    /// the old detach arrives, and without the number a late detach would take away the new output.
    pub fn detach(&self, id: i64, attach: Option<u64>) {
        if let Ok(map) = self.map.lock()
            && let Some(t) = map.get(&id)
            && let Ok(mut s) = t.shared.lock()
            && attach.is_none_or(|n| n == s.sink_id)
        {
            s.sink = None;
        }
    }

    pub fn write(&self, id: i64, data: &[u8]) -> AppResult<()> {
        let writer = {
            let map = self.map.lock().map_err(err)?;
            let t = map
                .get(&id)
                .ok_or_else(|| AppError::NotFound(tr!(WhatRunningChannel)))?;
            if let Ok(mut s) = t.shared.lock() {
                s.att.input(std::time::Instant::now());
                s.act.input(crate::store::now_ms());
            }
            t.writer.clone()
        };
        // Write without the map lock: the write may block until the process reads the input.
        let mut w = writer.lock().map_err(err)?;
        w.write_all(data).and_then(|_| w.flush()).map_err(err)
    }

    pub fn resize(&self, id: i64, cols: u16, rows: u16) -> AppResult<()> {
        let map = self.map.lock().map_err(err)?;
        let t = map
            .get(&id)
            .ok_or_else(|| AppError::NotFound(tr!(WhatRunningChannel)))?;
        let new = size(cols, rows);
        if let Ok(mut s) = t.shared.lock() {
            if s.size == (new.cols, new.rows) {
                return Ok(());
            }
            s.act.quiet(crate::store::now_ms()); // a redraw for the new size isn't work
            s.size = (new.cols, new.rows);
        }
        t.master.resize(new).map_err(err)
    }

    /// The program is about to redraw its screen at our request: that isn't work.
    pub fn quiet(&self, id: i64) {
        if let Ok(map) = self.map.lock()
            && let Some(t) = map.get(&id)
            && let Ok(mut s) = t.shared.lock()
        {
            s.act.quiet(crate::store::now_ms());
        }
    }

    /// Stop: the process gets a termination signal, and the closed terminal is a "hangup" for everything it started.
    /// The screen stays until the next run.
    pub fn stop(&self, id: i64) {
        if let Ok(m) = self.map.lock()
            && let Some(t) = m.get(&id)
        {
            if let Ok(mut s) = t.shared.lock() {
                s.stopped = true;
            }
            let mut k = t.killer.clone_killer();
            let _ = k.kill();
            t.tree.end();
        }
    }

    /// Stop and forget the screen (channel deleted, profile locked).
    pub fn close(&self, id: i64) {
        let t = self.map.lock().ok().and_then(|mut m| m.remove(&id));
        if let Some(mut t) = t {
            let _ = t.killer.kill();
            t.tree.end();
        }
    }

    pub fn close_all(&self) {
        let ids: Vec<i64> = self
            .map
            .lock()
            .map(|m| m.keys().copied().collect())
            .unwrap_or_default();
        for id in ids {
            self.close(id);
        }
    }
}

impl Drop for Terminals {
    fn drop(&mut self) {
        self.close_all();
    }
}

pub mod modes {
    //! Terminal modes the program in the channel turned on: bracketed paste (2004), mouse, focus, cursor. The program
    //! turns them on once at the start, while the channel's saved screen is only the output tail, so a new UI terminal
    //! attached later wouldn't know them: a multi-line paste would reach the agent line by line with Enter after each,
    //! and in a shell the lines would run as commands. This keeps the latest state of each mode from the output; on
    //! attach it's appended after the saved screen.
    use std::collections::BTreeMap;

    /// Modes worth restoring: cursor keys, cursor visibility, mouse reports, focus, paste.
    /// The alternate screen (1049 etc.) is kept apart: the saved tail has to be drawn on the screen it was printed for,
    /// so it goes before the tail (see [`Modes::screen_before`]).
    const TRACKED: [u16; 10] = [1, 25, 1000, 1002, 1003, 1004, 1005, 1006, 1015, 2004];
    const ALTERNATE: [u16; 3] = [47, 1047, 1049];
    /// The longest sequence we wait for across output chunk boundaries.
    const MAX_PENDING: usize = 64;

    #[derive(Default)]
    pub struct Modes {
        state: BTreeMap<u16, bool>,
        pending: Vec<u8>,
        /// How many bytes of output were read in total.
        fed: u64,
        /// Switches of the alternate screen: where in the output each one starts and whether it turns the screen on.
        screens: Vec<(u64, bool)>,
    }

    impl Modes {
        /// Read a chunk of program output: `ESC [ ? n ; m … h|l`.
        pub fn feed(&mut self, data: &[u8]) {
            let mut bytes = std::mem::take(&mut self.pending);
            bytes.extend_from_slice(data);
            self.fed += data.len() as u64;
            let base = self.fed - bytes.len() as u64;
            let mut i = 0;
            while i < bytes.len() {
                if bytes[i] != 0x1b {
                    i += 1;
                    continue;
                }
                match parse(&bytes[i..]) {
                    Parsed::Set(len, modes, on) => {
                        if modes.iter().any(|m| ALTERNATE.contains(m)) {
                            self.screens.push((base + i as u64, on));
                        }
                        for m in modes.into_iter().filter(|m| TRACKED.contains(m)) {
                            self.state.insert(m, on);
                        }
                        i += len;
                    }
                    Parsed::Incomplete if bytes.len() - i <= MAX_PENDING => {
                        self.pending = bytes[i..].to_vec();
                        return;
                    }
                    _ => i += 1,
                }
            }
        }

        /// The output before `start` is no longer kept: only the last switch before it still matters.
        pub fn forget(&mut self, start: u64) {
            let before = self.screens.partition_point(|(at, _)| *at < start);
            self.screens.drain(..before.saturating_sub(1));
        }

        /// What puts a new terminal on the screen that was in use at `start`. Without it the tail of a full-screen
        /// program (tmux, an agent) is drawn on the normal screen, which collects a scroll history it never had.
        pub fn screen_before(&self, start: u64) -> &'static [u8] {
            match self.screens.iter().rev().find(|(at, _)| *at < start) {
                Some((_, true)) => b"\x1b[?1049h",
                _ => b"",
            }
        }

        /// Sequences that put a new terminal into the same state.
        pub fn restore(&self) -> Vec<u8> {
            self.state
                .iter()
                .map(|(m, on)| format!("\x1b[?{m}{}", if *on { 'h' } else { 'l' }))
                .collect::<String>()
                .into_bytes()
        }
    }

    enum Parsed {
        Set(usize, Vec<u16>, bool),
        Incomplete,
        Other,
    }

    fn parse(b: &[u8]) -> Parsed {
        let prefix = [0x1b, b'[', b'?'];
        if b.len() < 3 {
            return if prefix.starts_with(b) {
                Parsed::Incomplete
            } else {
                Parsed::Other
            };
        }
        if b[..3] != prefix {
            return Parsed::Other;
        }
        let mut j = 3;
        while j < b.len() && (b[j].is_ascii_digit() || b[j] == b';') {
            j += 1;
        }
        let Some(&end) = b.get(j) else {
            return Parsed::Incomplete;
        };
        if end != b'h' && end != b'l' {
            return Parsed::Other;
        }
        let modes = std::str::from_utf8(&b[3..j])
            .unwrap_or("")
            .split(';')
            .filter_map(|x| x.parse().ok())
            .collect();
        Parsed::Set(j + 1, modes, end == b'h')
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn restored(chunks: &[&[u8]]) -> String {
            let mut m = Modes::default();
            for c in chunks {
                m.feed(c);
            }
            String::from_utf8(m.restore()).unwrap()
        }

        #[test]
        fn bracketed_paste_enabled_long_ago_is_restored() {
            assert_eq!(
                restored(&[b"\x1b[?2004h", b"hello world\r\n"]),
                "\x1b[?2004h"
            );
        }

        #[test]
        fn latest_state_wins_and_combined_modes_are_split() {
            assert_eq!(
                restored(&[b"\x1b[?1000;1006h text \x1b[?1000l"]),
                "\x1b[?1000l\x1b[?1006h"
            );
        }

        #[test]
        fn sequence_split_between_chunks_is_understood() {
            assert_eq!(restored(&[b"abc\x1b[?20", b"04h def"]), "\x1b[?2004h");
            assert_eq!(restored(&[b"abc\x1b", b"[?25l"]), "\x1b[?25l");
        }

        #[test]
        fn alternate_screen_and_other_sequences_are_not_restored() {
            assert_eq!(restored(&[b"\x1b[?1049h\x1b[2J\x1b[31mred\x1b[0m"]), "");
        }

        #[test]
        fn the_screen_in_use_where_the_tail_starts_is_known() {
            let mut m = Modes::default();
            m.feed(b"abc\x1b[?10"); // the switch starts at 3 and is split between chunks
            m.feed(b"49hfull\x1b[?1049lend"); // the way back starts at 15
            assert_eq!(m.screen_before(3), b"", "the switch itself is in the tail");
            assert_eq!(m.screen_before(5), b"\x1b[?1049h", "cut in the middle");
            assert_eq!(m.screen_before(15), b"\x1b[?1049h");
            assert_eq!(m.screen_before(16), b"");
            m.forget(12);
            assert_eq!(m.screen_before(12), b"\x1b[?1049h");
            m.forget(20);
            assert_eq!((m.screens.len(), m.screen_before(20)), (1, &b""[..]));
        }

        #[test]
        fn nothing_seen_means_nothing_to_restore() {
            assert_eq!(restored(&[b"plain output\r\n"]), "");
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    fn sh(script: &str) -> Spec {
        Spec {
            program: "/bin/sh".into(),
            args: vec!["-c".into(), script.into()],
            cwd: std::env::temp_dir(),
            env: vec![],
        }
    }

    fn read_until(rx: &mpsc::Receiver<Vec<u8>>, needle: &str) -> String {
        let mut all = String::new();
        while !all.contains(needle) {
            all.push_str(&String::from_utf8_lossy(
                &rx.recv_timeout(Duration::from_secs(10)).expect("output"),
            ));
        }
        all
    }

    #[test]
    fn a_channel_that_does_not_read_input_does_not_freeze_the_others() {
        // The agent "hung" and doesn't read input: pasting a large text blocks writing to its terminal. Other channels
        // (and the channel list) must keep working.
        let t = Arc::new(Terminals::default());
        t.start(
            1,
            &sh("stty -icanon -echo; sleep 30"),
            (80, 24),
            |_| {},
            |_| {},
        )
        .unwrap();
        t.start(2, &sh("cat > /dev/null"), (80, 24), |_| {}, |_| {})
            .unwrap();
        std::thread::sleep(Duration::from_millis(300));
        let t1 = t.clone();
        std::thread::spawn(move || {
            let _ = t1.write(1, &vec![b'x'; 4 << 20]);
        });
        std::thread::sleep(Duration::from_millis(500));
        let (tx, rx) = mpsc::channel();
        let t2 = t.clone();
        std::thread::spawn(move || {
            t2.write(2, b"ok").unwrap();
            let _ = t2.statuses();
            tx.send(()).unwrap();
        });
        let ok = rx.recv_timeout(Duration::from_secs(3)).is_ok();
        assert!(
            ok,
            "another channel responds while the first one doesn't read input"
        );
        t.stop(1);
        t.stop(2);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn stop_ends_background_processes_of_the_channel_too() {
        let t = Terminals::default();
        // A background process that ignores SIGHUP (like `nohup`) must not survive "Stop".
        t.start(
            6,
            // `set -m`: as in an interactive shell, the background job is in its own process group.
            &sh("set -m; trap '' HUP; nohup sleep 1000 >/dev/null 2>&1 & echo \"PID=$!=\"; wait"),
            (80, 24),
            |_| {},
            |_| {},
        )
        .unwrap();
        let (tx, rx) = mpsc::channel();
        t.attach(6, None, move |b| {
            let _ = tx.send(b.to_vec());
        })
        .unwrap();
        let out = read_until(&rx, "=\r");
        let bg: i32 = out
            .split("PID=")
            .nth(1)
            .and_then(|r| r.split('=').next())
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        t.stop(6);
        let gone = (0..60).any(|_| {
            std::thread::sleep(Duration::from_millis(100));
            // SAFETY: only checks that the process exists.
            unsafe { libc::kill(bg, 0) != 0 }
        });
        if !gone {
            unsafe { libc::kill(bg, libc::SIGKILL) };
        }
        assert!(gone, "the channel's background process ended");
    }

    #[test]
    fn a_late_detach_of_the_previous_view_does_not_cut_off_the_new_one() {
        let t = Terminals::default();
        t.start(
            5,
            &sh("sleep 1; printf 'наживо'; sleep 30"),
            (80, 24),
            |_| {},
            |_| {},
        )
        .unwrap();
        let old = t.attach(5, None, |_| {}).unwrap();
        let (tx, rx) = mpsc::channel();
        let new = t
            .attach(5, None, move |b| {
                let _ = tx.send(b.to_vec());
            })
            .unwrap();
        assert_ne!(old, new);
        t.detach(5, Some(old)); // the old view's detach arrived after the new attach
        read_until(&rx, "наживо");
        t.detach(5, Some(new));
        t.stop(5);
    }

    #[test]
    fn screen_survives_exit_and_is_replayed_on_attach() {
        let t = Terminals::default();
        let (ex_tx, ex_rx) = mpsc::channel();
        let (un_tx, un_rx) = mpsc::channel();
        t.start(
            1,
            &sh("printf 'привіт з каналу'; exit 3"),
            (80, 24),
            move |e| {
                if e == Event::Unread {
                    un_tx.send(()).unwrap()
                }
            },
            move |c| ex_tx.send(c).unwrap(),
        )
        .unwrap();
        assert_eq!(ex_rx.recv_timeout(Duration::from_secs(10)).unwrap(), 3);
        un_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("output without a viewer is marked as new");
        std::thread::sleep(Duration::from_millis(100));
        let st = t.statuses();
        assert_eq!(
            (st.len(), st[0].id, st[0].running, st[0].unread, st[0].exit),
            (1, 1, false, true, Some(3))
        );
        assert!(t.running().is_empty());
        let (tx, rx) = mpsc::channel();
        t.attach(1, None, move |b| tx.send(b.to_vec()).unwrap())
            .unwrap();
        read_until(&rx, "привіт з каналу");
        assert!(!t.statuses()[0].unread, "viewing clears the new mark");
    }

    #[test]
    fn modes_enabled_before_the_saved_tail_are_restored_on_attach() {
        // The agent enabled bracketed paste at the start, then output more than the saved screen holds.
        let t = Terminals::default();
        let script = format!(
            "printf '\\033[?2004h'; head -c {} /dev/zero | tr '\\0' x; printf КІНЕЦЬ; sleep 30",
            BUFFER_BYTES + 100_000
        );
        t.start(11, &sh(&script), (80, 24), |_| {}, |_| {}).unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        let (tx, rx) = mpsc::channel::<Vec<u8>>();
        loop {
            let (probe_tx, probe_rx) = mpsc::channel::<Vec<u8>>();
            t.attach(11, None, move |b| {
                let _ = probe_tx.send(b.to_vec());
            })
            .unwrap();
            let first = probe_rx.recv_timeout(Duration::from_secs(1)).unwrap();
            t.detach(11, None);
            if String::from_utf8_lossy(&first).contains("КІНЕЦЬ")
                || std::time::Instant::now() > deadline
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        t.attach(11, None, move |b| {
            let _ = tx.send(b.to_vec());
        })
        .unwrap();
        let first = rx.recv_timeout(Duration::from_secs(1)).unwrap();
        let text = String::from_utf8_lossy(&first[HEADER_BYTES..]);
        assert!(text.contains("КІНЕЦЬ"), "output arrived");
        assert!(
            !text[..text.len() - 8].contains("\x1b[?2004h"),
            "the enabling is no longer in the saved tail"
        );
        assert!(
            text.ends_with("\x1b[?2004h"),
            "paste mode restored after the screen"
        );
        t.close_all();
    }

    /// The tail of a full-screen program drawn on the normal screen got a false scroll history and shifted lines.
    #[test]
    fn the_tail_of_a_full_screen_program_is_drawn_on_the_alternate_screen() {
        let t = Terminals::default();
        let script = format!(
            "printf '\\033[?1049h'; head -c {} /dev/zero | tr '\\0' x; printf КІНЕЦЬ; sleep 30",
            BUFFER_BYTES + 100_000
        );
        t.start(12, &sh(&script), (80, 24), |_| {}, |_| {}).unwrap();
        wait_for(&t, 12, "КІНЕЦЬ");
        let (_, _, text) = first(&t, 12, None);
        assert!(text.starts_with("\x1b[?1049hx"));
        t.close_all();
    }

    #[test]
    fn saved_screen_is_always_the_first_message_even_if_empty() {
        let t = Terminals::default();
        t.start(9, &sh("sleep 30"), (80, 24), |_| {}, |_| {})
            .unwrap();
        let (tx, rx) = mpsc::channel::<Vec<u8>>();
        t.attach(9, None, move |b| {
            let _ = tx.send(b.to_vec());
        })
        .unwrap();
        let first = rx.recv_timeout(Duration::from_secs(1)).unwrap();
        assert_eq!(
            (first.len(), first[0]),
            (HEADER_BYTES, 0),
            "only the \"full screen\" header"
        );
        t.close_all();
    }

    /// The UI draws the saved screen at the size it was printed for; otherwise its lines land in the wrong places.
    #[test]
    fn the_header_carries_the_size_the_output_was_drawn_for() {
        let t = Terminals::default();
        t.start(21, &sh("sleep 30"), (120, 32), |_| {}, |_| {})
            .unwrap();
        let size = || {
            let (tx, rx) = mpsc::channel::<Vec<u8>>();
            t.attach(21, None, move |b| {
                let _ = tx.send(b.to_vec());
            })
            .unwrap();
            let m = rx.recv_timeout(Duration::from_secs(1)).unwrap();
            t.detach(21, None);
            let n = |at: usize| u16::from_le_bytes([m[at], m[at + 1]]);
            (n(17), n(19))
        };
        assert_eq!(size(), (120, 32));
        t.resize(21, 150, 45).unwrap();
        assert_eq!(size(), (150, 45));
        t.close_all();
    }

    /// Parse the header of the first message: (newer only?, mark, rest).
    fn split(m: &[u8]) -> (bool, Mark, String) {
        let n = |r: std::ops::Range<usize>| u64::from_le_bytes(m[r].try_into().unwrap());
        (
            m[0] == 1,
            Mark {
                epoch: n(1..9),
                end: n(9..17),
            },
            String::from_utf8_lossy(&m[HEADER_BYTES..]).into_owned(),
        )
    }

    /// Attach and take the first message.
    fn first(t: &Terminals, id: i64, seen: Option<Mark>) -> (bool, Mark, String) {
        let (tx, rx) = mpsc::channel::<Vec<u8>>();
        t.attach(id, seen, move |b| {
            let _ = tx.send(b.to_vec());
        })
        .unwrap();
        let m = rx.recv_timeout(Duration::from_secs(1)).unwrap();
        t.detach(id, None);
        split(&m)
    }

    /// Wait until the text appears in the saved screen.
    fn wait_for(t: &Terminals, id: i64, text: &str) -> Mark {
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        loop {
            let (_, m, s) = first(t, id, None);
            if s.contains(text) {
                return m;
            }
            assert!(std::time::Instant::now() < deadline, "never got {text}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    #[test]
    fn known_mark_gets_only_newer_output() {
        let t = Terminals::default();
        t.start(
            21,
            &sh("printf ПЕРШЕ; sleep 0.5; printf ДРУГЕ; sleep 30"),
            (80, 24),
            |_| {},
            |_| {},
        )
        .unwrap();
        let seen = wait_for(&t, 21, "ПЕРШЕ");
        wait_for(&t, 21, "ДРУГЕ");
        let (delta, m, text) = first(&t, 21, Some(seen));
        assert!(delta, "newer only");
        assert!(
            text.contains("ДРУГЕ") && !text.contains("ПЕРШЕ"),
            "without what was already shown: {text:?}"
        );
        assert_eq!((m.epoch, m.end), (seen.epoch, seen.end + text.len() as u64));
        let (delta, _, text) = first(&t, 21, Some(m));
        assert!(delta && text.is_empty(), "nothing new: empty");
        t.close_all();
    }

    #[test]
    fn mark_of_another_run_or_cut_tail_gets_the_full_screen() {
        let t = Terminals::default();
        t.start(22, &sh("printf ЕКРАН; sleep 30"), (80, 24), |_| {}, |_| {})
            .unwrap();
        let m = wait_for(&t, 22, "ЕКРАН");
        let (delta, _, text) = first(
            &t,
            22,
            Some(Mark {
                epoch: m.epoch + 1000,
                end: m.end,
            }),
        );
        assert!(
            !delta && text.contains("ЕКРАН"),
            "mark from another run: whole screen"
        );
        let (delta, _, text) = first(
            &t,
            22,
            Some(Mark {
                epoch: m.epoch,
                end: m.end + 1,
            }),
        );
        assert!(
            !delta && text.contains("ЕКРАН"),
            "mark from the future: whole screen"
        );
        t.close_all();
        // The tail is truncated: the run's start mark is already outside the saved screen.
        let script = format!(
            "printf ПОЧАТОК; head -c {} /dev/zero | tr '\\0' x; printf КІНЕЦЬ; sleep 30",
            BUFFER_BYTES + 100_000
        );
        t.start(23, &sh(&script), (80, 24), |_| {}, |_| {}).unwrap();
        let m = wait_for(&t, 23, "КІНЕЦЬ");
        let (delta, _, _) = first(
            &t,
            23,
            Some(Mark {
                epoch: m.epoch,
                end: 3,
            }),
        );
        assert!(!delta, "truncated tail: whole screen");
        t.close_all();
    }

    #[test]
    fn new_run_of_the_same_channel_gets_a_new_epoch() {
        let t = Terminals::default();
        t.start(24, &sh("printf РАЗ; sleep 30"), (80, 24), |_| {}, |_| {})
            .unwrap();
        let a = wait_for(&t, 24, "РАЗ");
        t.close_all();
        t.start(24, &sh("printf ДВА; sleep 30"), (80, 24), |_| {}, |_| {})
            .unwrap();
        let b = wait_for(&t, 24, "ДВА");
        assert_ne!(a.epoch, b.epoch);
        let (delta, _, text) = first(&t, 24, Some(a));
        assert!(!delta && text.contains("ДВА") && !text.contains("РАЗ"));
        t.close_all();
    }

    #[test]
    fn input_reaches_the_process_and_stop_ends_it() {
        let t = Terminals::default();
        let (ex_tx, ex_rx) = mpsc::channel();
        t.start(
            7,
            &sh("read x; echo \"отримано:$x\"; sleep 30"),
            (80, 24),
            |_| {},
            move |c| ex_tx.send(c).unwrap(),
        )
        .unwrap();
        let (tx, rx) = mpsc::channel::<Vec<u8>>();
        t.attach(7, None, move |b| {
            let _ = tx.send(b.to_vec());
        })
        .unwrap();
        t.write(7, "так\r".as_bytes()).unwrap();
        read_until(&rx, "отримано:так");
        t.resize(7, 100, 30).unwrap();
        assert!(matches!(
            t.start(7, &sh("true"), (80, 24), |_| {}, |_| {}),
            Err(AppError::Conflict(_))
        ));
        t.stop(7);
        assert_eq!(
            ex_rx
                .recv_timeout(Duration::from_secs(10))
                .expect("process ended after \"Stop\""),
            0,
            "a stop by the user isn't an error"
        );
        assert!(t.running().is_empty());
        t.close(7);
        assert!(t.statuses().is_empty());
        assert!(matches!(t.write(7, b"x"), Err(AppError::NotFound(_))));
    }

    #[test]
    fn restart_after_stop_is_a_new_run_and_old_exit_does_not_touch_it() {
        let t = Terminals::default();
        let (ex_tx, ex_rx) = mpsc::channel();
        t.start(
            2,
            &sh("sleep 30"),
            (80, 24),
            |_| {},
            move |c| ex_tx.send(c).unwrap(),
        )
        .unwrap();
        let first = t.run_of(2).unwrap();
        t.stop(2);
        ex_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        t.start(2, &sh("echo знову; sleep 30"), (80, 24), |_| {}, |_| {})
            .unwrap();
        assert!(t.run_of(2).unwrap() > first);
        assert_eq!(t.running(), vec![2]);
        let (tx, rx) = mpsc::channel();
        t.attach(2, None, move |b| {
            let _ = tx.send(b.to_vec());
        })
        .unwrap();
        let screen = read_until(&rx, "знову");
        assert!(
            !screen.contains("sleep"),
            "the new run's screen doesn't contain the old one"
        );
        t.close_all();
    }

    /// A plain terminal must not get the yellow "Agent is waiting for you" dot and a menu counter from a shell bell
    /// (Tab with no completions): "waiting" is for agents only.
    #[test]
    fn only_agents_wait_for_the_person_not_plain_terminals() {
        let waited = |watch: bool| {
            let t = Terminals::default();
            let (tx, rx) = mpsc::channel();
            t.start_with(
                31,
                &sh("printf 'дзвінок\\a'; sleep 30"),
                (80, 24),
                watch,
                move |e| {
                    if matches!(e, Event::Waiting(_)) {
                        let _ = tx.send(());
                    }
                },
                |_| {},
            )
            .unwrap();
            let got = rx.recv_timeout(Duration::from_secs(3)).is_ok();
            let status = t.statuses()[0].waiting;
            t.close_all();
            (got, status)
        };
        assert_eq!(waited(true), (true, true), "agent with a bell: waiting");
        assert_eq!(waited(false), (false, false), "terminal: not waiting");
    }

    #[test]
    fn missing_program_is_reported_to_the_person() {
        let t = Terminals::default();
        let spec = Spec {
            program: "/nonexistent/agent-cli".into(),
            args: vec![],
            cwd: std::env::temp_dir(),
            env: vec![],
        };
        // On Linux portable-pty checks the file before launch; if not, the process exits with an error right away.
        match t.start(3, &spec, (80, 24), |_| {}, |_| {}) {
            Err(AppError::Invalid(m)) => assert!(m.to_string().contains("agent-cli"), "{m}"),
            other => {
                other.unwrap();
                std::thread::sleep(Duration::from_millis(500));
                assert!(t.running().is_empty());
            }
        }
    }
}
