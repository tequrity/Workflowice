//! Flow channel terminals: the agent process in a pseudo-terminal (Linux: PTY, Windows: ConPTY).
//! Output accumulates in a ring buffer: the tab can be closed and reopened and the screen is restored.
//! When the process ends, the screen stays (so you can see why the agent closed) until the channel is started again.
//!
//! Any number of viewers can watch a channel. Each has a thread of its own and a position in the ring buffer, so a slow
//! or dead one holds back neither the channel nor the others; one that falls out of the buffer gets the whole screen
//! again. The terminal has the size of whoever took it last, as with `tmux attach`: a device that opens it, or the app's
//! window on this computer, which also gets it back when the last device leaves.

use super::caller::Caller;
use super::screen::{Emulator, Key, Snapshot};
use super::spec::Spec;
use super::worklog::Activity;
use crate::tr;
use std::collections::{HashMap, VecDeque};
use std::io::{Read, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, LockResult, Mutex, MutexGuard};
use std::time::{Duration, Instant};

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
    /// The channel is no longer waiting, or its new output was seen.
    Seen,
}

/// What a viewer receives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Frame<'a> {
    /// The header ([`HEADER_BYTES`]) and the saved screen, or only what the viewer hasn't seen. Always comes first, and
    /// again when the viewer fell too far behind.
    Screen(&'a [u8]),
    /// New output.
    Output(&'a [u8]),
    /// The terminal now has this many columns and rows; the output after it is drawn for them.
    Size(u16, u16),
    /// Nothing more will come: detached, replaced, or the channel was closed or started again.
    End,
}

/// How much recent output to keep for restoring the screen (per channel).
pub const BUFFER_BYTES: usize = 512 * 1024;

/// The largest piece of output a viewer gets at once.
const CHUNK_BYTES: usize = 64 * 1024;
/// Under a flood of output the channel gives the app's own window this long to catch up, so that it doesn't have to
/// redraw the whole screen. Only once: a window that doesn't answer isn't waited for again until it has caught up.
const LOCAL_GRACE: Duration = Duration::from_millis(100);
/// How long the emulator behind [`Terminals::snapshot`] is kept up to date after it was last asked.
/// How long a redraw we asked for may take. While it lasts, real output isn't noticed either, so it is short.
const REDRAW: Duration = Duration::from_millis(1000);
const EMULATOR_IDLE: Duration = Duration::from_secs(300);
/// How long input waits for a program that still has to open its own screen ([`Spec::own_screen`]).
const SCREEN_WAIT: Duration = Duration::from_secs(10);
/// The pause between a pasted message and Enter: agents take an Enter that comes with the paste for a line break.
const PASTE_PAUSE: Duration = Duration::from_millis(80);
/// Input without a second part.
const NOTHING_MORE: Option<LastPart> = None;
type LastPart = fn(&mut Shared) -> AppResult<Vec<u8>>;

/// Number of a process run: a `Mark` from a previous run of the same channel doesn't match, not even one that a remote
/// viewer kept from before this app was restarted. So counting begins with the time of the start; the page can still
/// hold it exactly (below 2^53).
pub(crate) fn next_epoch() -> u64 {
    static EPOCH: std::sync::LazyLock<AtomicU64> = std::sync::LazyLock::new(|| {
        AtomicU64::new(
            u64::try_from(crate::store::now_ms())
                .unwrap_or(1)
                .saturating_mul(1000),
        )
    });
    EPOCH.fetch_add(1, Ordering::Relaxed)
}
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

/// Tells the app's window that somebody else changed the size: a header with the first byte 2, of which only the size
/// counts.
fn sized(cols: u16, rows: u16) -> [u8; HEADER_BYTES] {
    let mut h = header(false, Mark { epoch: 0, end: 0 }, (cols, rows));
    h[0] = 2;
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
    /// Where in the output the size last changed.
    sized_at: u64,
    /// The size the app's window asked for; it returns when the window shows the channel again or the last device leaves.
    local_size: Option<(u16, u16)>,
    viewers: Vec<Viewer>,
    /// A remote viewer typed here, so what it sees counts as seen until it leaves.
    remote_active: bool,
    /// The current screen as text; only while somebody asks for it.
    emulator: Option<(Emulator, Instant)>,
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
    /// Input would be lost until the program has switched to its own screen (see [`Spec::own_screen`]).
    own_screen: bool,
    /// Until then output is the screen drawn again at the app's request (see [`Terminals::quiet`]).
    redraw_until: Option<Instant>,
}

struct Viewer {
    /// Attach number.
    id: u64,
    caller: Caller,
    /// How much of the output was handed over.
    pos: u64,
    /// The size the viewer knows.
    size: (u16, u16),
    /// Didn't catch up within [`LOCAL_GRACE`].
    stalled: bool,
}

/// What to hand to a viewer next.
enum Next {
    Screen(Vec<u8>),
    Output(Vec<u8>),
    Size(u16, u16),
}

impl Shared {
    /// Where the saved output starts.
    fn start(&self) -> u64 {
        self.total - self.buf.len() as u64
    }

    fn running(&self) -> AppResult<()> {
        match self.exit {
            None => Ok(()),
            Some(_) => Err(AppError::NotFound(tr!(WhatRunningChannel))),
        }
    }

    /// Append output, keep only its tail.
    fn push(&mut self, data: &[u8]) {
        self.modes.feed(data);
        self.buf.extend(data);
        self.total += data.len() as u64;
        let extra = self.buf.len().saturating_sub(BUFFER_BYTES);
        self.buf.drain(..extra);
        self.modes.forget(self.start());
        match &mut self.emulator {
            Some((_, asked)) if asked.elapsed() > EMULATOR_IDLE => self.emulator = None,
            Some((e, _)) => e.feed(data),
            None => {}
        }
    }

    fn set_size(&mut self, size: (u16, u16)) {
        self.act.quiet(crate::store::now_ms()); // a redraw for the new size isn't work
        self.size = size;
        self.sized_at = self.total;
        if let Some((e, _)) = &mut self.emulator {
            e.resize(size);
        }
    }

    /// The window's size, if a device had changed it and nobody but the window is looking any more.
    fn window_size_back(&self) -> Option<(u16, u16)> {
        let alone = self.has(Caller::Local) && !self.has(Caller::Remote);
        self.local_size.filter(|l| alone && *l != self.size)
    }

    fn has(&self, caller: Caller) -> bool {
        self.viewers.iter().any(|v| v.caller == caller)
    }

    /// Whether somebody is following the output, so that it isn't "new".
    fn watched(&self) -> bool {
        self.has(Caller::Local) || self.remote_active
    }

    fn leave(&mut self, gone: impl Fn(&Viewer) -> bool) {
        self.viewers.retain(|v| !gone(v));
        self.remote_active &= self.has(Caller::Remote);
    }

    /// The marks a client shows on the channel: (waiting, unread).
    fn marks(&self) -> (bool, bool) {
        (self.watch && self.att.waiting(), self.unread)
    }

    /// [`Event::Seen`], if one of the marks from `before` is gone.
    fn cleared(&self, before: (bool, bool)) -> Option<Event> {
        let now = self.marks();
        ((before.0 && !now.0) || (before.1 && !now.1)).then_some(Event::Seen)
    }

    /// Somebody typed: whatever the channel called for is answered.
    fn typed(&mut self, caller: Caller) -> Option<Event> {
        let before = self.marks();
        self.att.input(Instant::now());
        self.act.input(crate::store::now_ms());
        self.unread = false;
        self.remote_active |= caller == Caller::Remote && self.has(Caller::Remote);
        self.cleared(before)
    }

    /// The first message for a viewer that has already seen the output up to `seen`: if the mark is from this same run
    /// and its output is still in `buf`, only newer output; otherwise the whole saved screen and, after it, the
    /// currently active modes (enabling them may have long dropped out of the tail).
    fn screen(&self, seen: Option<Mark>) -> Vec<u8> {
        let mark = Mark {
            epoch: self.epoch,
            end: self.total,
        };
        let start = self.start();
        match seen.filter(|m| m.epoch == self.epoch && (start..=self.total).contains(&m.end)) {
            Some(m) => {
                let mut msg = header(false, mark, self.size).to_vec();
                msg.extend(self.buf.range((m.end - start) as usize..));
                msg
            }
            None => {
                let (a, b) = self.buf.as_slices();
                [
                    &header(true, mark, self.size)[..],
                    self.modes.screen_before(start),
                    a,
                    b,
                    &self.modes.restore(),
                ]
                .concat()
            }
        }
    }

    /// The next piece for viewer number `i`, if there is one.
    fn next(&mut self, i: usize) -> Option<Next> {
        let (start, total, size, sized_at) = (self.start(), self.total, self.size, self.sized_at);
        let (pos, known) = (self.viewers[i].pos, self.viewers[i].size);
        let next = if pos < start {
            // Too slow: the output after its mark is no longer kept.
            let seen = Mark {
                epoch: self.epoch,
                end: pos,
            };
            let msg = self.screen(Some(seen));
            self.viewers[i].pos = total;
            self.viewers[i].size = size;
            Next::Screen(msg)
        } else if known != size && pos >= sized_at {
            self.viewers[i].size = size;
            Next::Size(size.0, size.1)
        } else if pos < total {
            let end = if known != size { sized_at } else { total };
            let end = end.min(pos + CHUNK_BYTES as u64);
            self.viewers[i].pos = end;
            let range = (pos - start) as usize..(end - start) as usize;
            Next::Output(self.buf.range(range).copied().collect())
        } else {
            return None;
        };
        Some(next)
    }

    /// The app's window is close to losing output it hasn't been given yet.
    fn local_behind(&self) -> Option<&Viewer> {
        self.viewers
            .iter()
            .find(|v| v.caller == Caller::Local && self.total - v.pos > (BUFFER_BYTES / 2) as u64)
    }

    fn emulator(&mut self) -> (&Emulator, bool) {
        let fresh = self.emulator.is_none();
        if fresh {
            let mut e = Emulator::new(self.size);
            e.feed(self.modes.screen_before(self.start()));
            let (a, b) = self.buf.as_slices();
            e.feed(a);
            e.feed(b);
            self.emulator = Some((e, Instant::now()));
        }
        let (e, asked) = self.emulator.as_mut().expect("just made");
        *asked = Instant::now();
        (e, fresh)
    }
}

/// A channel's output and state, and the bell for its viewers.
struct Channel {
    shared: Mutex<Shared>,
    changed: Condvar,
}

impl Channel {
    fn lock(&self) -> LockResult<MutexGuard<'_, Shared>> {
        self.shared.lock()
    }

    /// Before reading on: a short, bounded wait for the app's window (see [`LOCAL_GRACE`]).
    fn wait_for_local(&self) {
        let Ok(mut s) = self.lock() else { return };
        let end = Instant::now() + LOCAL_GRACE;
        while s.local_behind().is_some_and(|v| !v.stalled) {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                s.viewers.iter_mut().for_each(|v| v.stalled = true);
                return;
            }
            match self.changed.wait_timeout(s, left) {
                Ok((g, _)) => s = g,
                Err(_) => return,
            }
        }
        if s.local_behind().is_none() {
            s.viewers.iter_mut().for_each(|v| v.stalled = false);
        }
    }

    /// The state input meets: a program that opens its own screen first has opened it, has ended, or takes too long.
    fn ready_for_input(&self) -> AppResult<MutexGuard<'_, Shared>> {
        let s = self.lock().map_err(err)?;
        let opening = |s: &mut Shared| s.own_screen && s.exit.is_none() && !s.modes.switched();
        let (mut s, _) = self
            .changed
            .wait_timeout_while(s, SCREEN_WAIT, opening)
            .map_err(err)?;
        // Waited for once, however it went.
        s.own_screen = false;
        Ok(s)
    }

    /// A viewer's thread: hands it everything in order, without the lock, until it leaves.
    fn serve(&self, id: u64, first: Vec<u8>, mut sink: impl FnMut(Frame) -> bool) {
        let mut alive = sink(Frame::Screen(&first));
        drop(first);
        while alive {
            let next = {
                let Ok(mut s) = self.lock() else { return };
                loop {
                    let Some(i) = s.viewers.iter().position(|v| v.id == id) else {
                        break None;
                    };
                    if let Some(n) = s.next(i) {
                        break Some(n);
                    }
                    match self.changed.wait(s) {
                        Ok(g) => s = g,
                        Err(_) => return,
                    }
                }
            };
            // The reader may be waiting for this viewer to move on.
            self.changed.notify_all();
            alive = match next {
                Some(Next::Screen(b)) => sink(Frame::Screen(&b)),
                Some(Next::Output(b)) => sink(Frame::Output(&b)),
                Some(Next::Size(cols, rows)) => sink(Frame::Size(cols, rows)),
                None => {
                    sink(Frame::End);
                    return;
                }
            };
        }
        // The client is gone.
        if let Ok(mut s) = self.lock() {
            s.leave(|v| v.id == id);
        }
    }
}

type OnEvent = Arc<dyn Fn(Event) + Send + Sync>;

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
    shared: Arc<Channel>,
    on_event: OnEvent,
}

impl Drop for Term {
    /// Closed, or replaced by a new run: its viewers have nothing more to wait for.
    fn drop(&mut self) {
        if let Ok(mut s) = self.shared.lock() {
            s.leave(|_| true);
        }
        self.shared.changed.notify_all();
    }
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
        let shared = Arc::new(Channel {
            shared: Mutex::new(Shared {
                buf: VecDeque::new(),
                epoch: next_epoch(),
                total: 0,
                size: (initial.cols, initial.rows),
                modes: Default::default(),
                sized_at: 0,
                local_size: None,
                viewers: Vec::new(),
                remote_active: false,
                emulator: None,
                unread: false,
                exit: None,
                att: Attention::new(std::time::Instant::now()),
                watch,
                stopped: false,
                act: Activity::default(),
                own_screen: spec.own_screen,
                redraw_until: None,
            }),
            changed: Condvar::new(),
        });
        if let Ok(mut s) = shared.lock() {
            s.act.quiet(crate::store::now_ms()); // the program's first screen (and tmux attaching) isn't work
        }
        let on_event: OnEvent = Arc::new(on_event);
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
                let mut events = Vec::new();
                {
                    let Ok(mut s) = sh.lock() else { break };
                    let before = s.marks();
                    let now = Instant::now();
                    let redraw = s.redraw_until.is_some_and(|t| now < t);
                    let signal = if s.watch {
                        s.att.output(&chunk, now, redraw)
                    } else {
                        None
                    };
                    s.act.output(crate::store::now_ms());
                    s.push(&chunk);
                    events.extend(s.cleared(before));
                    if !redraw && !s.unread && !s.watched() {
                        s.unread = true;
                        events.push(Event::Unread);
                    }
                    if let Some(Signal::Waiting(m)) = signal {
                        events.push(Event::Waiting(m));
                    }
                }
                sh.changed.notify_all();
                events.into_iter().for_each(|e| on_unread(e));
                sh.wait_for_local();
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
            sh.changed.notify_all();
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
                on_event,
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

    /// The channel's terminal, if it was started; for a closed or never started one, "not found".
    fn term<T>(&self, id: i64, f: impl FnOnce(&Term) -> AppResult<T>) -> AppResult<T> {
        let map = self.map.lock().map_err(err)?;
        f(map
            .get(&id)
            .ok_or_else(|| AppError::NotFound(tr!(WhatRunningChannel)))?)
    }

    /// Show the channel output in the app's window (see [`Self::attach_as`]). `sink` gets the bytes of
    /// [`Frame::Screen`] and [`Frame::Output`]; an empty piece says that the next one is a screen again.
    pub fn attach(
        &self,
        id: i64,
        seen: Option<Mark>,
        sink: impl Fn(&[u8]) + Send + 'static,
    ) -> AppResult<u64> {
        let mut first = true;
        self.attach_as(id, Caller::Local, seen, move |f| {
            match f {
                Frame::Screen(b) => {
                    if !std::mem::take(&mut first) {
                        sink(&[]);
                    }
                    sink(b);
                }
                Frame::Output(b) => sink(b),
                Frame::Size(cols, rows) => {
                    sink(&[]);
                    sink(&sized(cols, rows));
                }
                Frame::End => {}
            }
            true
        })
    }

    /// Add a viewer: first the saved screen, then live. The saved screen always comes, even if empty: that way the
    /// client knows the rest is live and doesn't send the program terminal replies to old queries from that screen.
    /// `seen` is the mark from the previous view of this channel (the client kept the screen).
    ///
    /// `sink` runs on a thread of its own and may take its time; `false` means the client is gone. The app's window is
    /// one viewer: a new attach replaces its previous one, clears the channel's marks and brings back the window's size.
    /// A remote attach changes nothing for the person at the computer.
    pub fn attach_as(
        &self,
        id: i64,
        caller: Caller,
        seen: Option<Mark>,
        sink: impl FnMut(Frame) -> bool + Send + 'static,
    ) -> AppResult<u64> {
        let (n, event) = self.term(id, |t| {
            let n = ATTACHES.fetch_add(1, Ordering::Relaxed) + 1;
            let mut s = t.shared.lock().map_err(err)?;
            let first = s.screen(seen);
            let viewer = Viewer {
                id: n,
                caller,
                pos: s.total,
                size: s.size,
                stalled: false,
            };
            let ch = t.shared.clone();
            std::thread::Builder::new()
                .name(format!("flow-viewer-{n}"))
                .spawn(move || ch.serve(n, first, sink))
                .map_err(err)?;
            let mut event = None;
            let mut back = None;
            if caller == Caller::Local {
                s.leave(|v| v.caller == Caller::Local);
                let before = s.marks();
                s.unread = false;
                s.att.seen();
                event = s.cleared(before);
                back = s.local_size.filter(|l| *l != s.size);
            }
            s.viewers.push(viewer);
            if let Some(size) = back {
                s.set_size(size);
            }
            drop(s);
            t.shared.changed.notify_all();
            if let Some((cols, rows)) = back {
                t.master.resize(size(cols, rows)).map_err(err)?;
            }
            Ok((n, event.map(|e| (t.on_event.clone(), e))))
        })?;
        if let Some((on_event, e)) = event {
            on_event(e);
        }
        Ok(n)
    }

    /// Append to the channel's screen (the tmux session's last screen after the agent exits).
    pub fn inject(&self, id: i64, data: &[u8]) {
        let _ = self.term(id, |t| {
            t.shared.lock().map_err(err)?.push(data);
            t.shared.changed.notify_all();
            Ok(())
        });
    }

    /// Detach a viewer. `attach` is the number of the attach being detached: the UI reattaches to the channel before
    /// the old detach arrives, and without the number a late detach would take away the new output. `None`: the app's
    /// window, whatever its number.
    pub fn detach(&self, id: i64, attach: Option<u64>) {
        let _ = self.term(id, |t| {
            let mut s = t.shared.lock().map_err(err)?;
            s.leave(|v| match attach {
                Some(n) => v.id == n,
                None => v.caller == Caller::Local,
            });
            let back = s.window_size_back();
            if let Some(size) = back {
                s.set_size(size);
            }
            drop(s);
            t.shared.changed.notify_all();
            if let Some((cols, rows)) = back {
                t.master.resize(size(cols, rows)).map_err(err)?;
            }
            Ok(())
        });
    }

    /// Input from the app's window.
    pub fn write(&self, id: i64, data: &[u8]) -> AppResult<()> {
        self.write_as(id, Caller::Local, data)
    }

    pub fn write_as(&self, id: i64, caller: Caller, data: &[u8]) -> AppResult<()> {
        self.send(id, caller, |_| Ok(data.to_vec()), NOTHING_MORE)
    }

    /// A message for the program: pasted whole (`text` is already [`super::message::clean`]), then Enter. Nothing else
    /// typed into the channel can get in between. While the program asks something, Enter would confirm the highlighted
    /// answer, so nothing is sent; if the question comes up right after the paste, the Enter isn't pressed.
    pub fn message(&self, id: i64, caller: Caller, text: &str) -> AppResult<()> {
        let paste = |s: &mut Shared| {
            s.running()?;
            if s.emulator().0.snapshot().asks("") {
                return Err(AppError::Conflict(tr!(AgentAsks)));
            }
            Ok(super::message::paste(text, s.modes.on(2004)))
        };
        let enter = |s: &mut Shared| {
            if s.emulator().0.snapshot().asks(text) {
                return Err(AppError::Conflict(tr!(AgentAsks)));
            }
            Ok(b"\r".to_vec())
        };
        self.send(id, caller, paste, Some(enter))
    }

    /// Press a key on the screen the person saw. `seen` is that screen's [`Snapshot::hash`]; if the program shows
    /// something else by now, the key is refused. Only a key that [`Key::interrupts`] can come without it.
    pub fn press(&self, id: i64, caller: Caller, key: Key, seen: Option<&str>) -> AppResult<()> {
        let bytes = |s: &mut Shared| {
            s.running()?;
            let same = match seen {
                Some(h) => s.emulator().0.snapshot().hash == h,
                None => key.interrupts(),
            };
            if !same {
                return Err(AppError::Conflict(tr!(AgentScreenChanged)));
            }
            Ok(key.bytes(s.modes.on(1)).to_vec())
        };
        self.send(id, caller, bytes, NOTHING_MORE)
    }

    /// Write what `data` makes of the channel's current state, then, after a pause, `last`.
    fn send(
        &self,
        id: i64,
        caller: Caller,
        data: impl FnOnce(&mut Shared) -> AppResult<Vec<u8>>,
        last: Option<impl FnOnce(&mut Shared) -> AppResult<Vec<u8>>>,
    ) -> AppResult<()> {
        let (writer, shared, on_event) = self.term(id, |t| {
            Ok((t.writer.clone(), t.shared.clone(), t.on_event.clone()))
        })?;
        // Write without the map lock: the write may block until the process reads the input. The writer comes first, so
        // the state `data` sees is the one the bytes meet.
        let mut w = writer.lock().map_err(err)?;
        let (data, event) = {
            let mut s = shared.ready_for_input()?;
            let data = data(&mut s)?;
            (data, s.typed(caller))
        };
        if let Some(e) = event {
            on_event(e);
        }
        w.write_all(&data).and_then(|_| w.flush()).map_err(err)?;
        if let Some(last) = last {
            std::thread::sleep(PASTE_PAUSE);
            let last = last(&mut *shared.lock().map_err(err)?)?;
            w.write_all(&last).and_then(|_| w.flush()).map_err(err)?;
        }
        Ok(())
    }

    /// The current screen as text. The flag: the emulator was just made from the saved tail, so a program that draws
    /// only what changed may have left something out (tmux can be asked to redraw).
    pub fn snapshot(&self, id: i64) -> AppResult<(Snapshot, bool)> {
        self.term(id, |t| {
            let mut s = t.shared.lock().map_err(err)?;
            let (e, fresh) = s.emulator();
            Ok((e.snapshot(), fresh))
        })
    }

    /// The app's window has this size.
    pub fn resize(&self, id: i64, cols: u16, rows: u16) -> AppResult<()> {
        self.resize_as(id, Caller::Local, cols, rows)
    }

    /// Whoever asks last gets the size; the others are told.
    pub fn resize_as(&self, id: i64, caller: Caller, cols: u16, rows: u16) -> AppResult<()> {
        self.term(id, |t| {
            let new = size(cols, rows);
            let mut s = t.shared.lock().map_err(err)?;
            if caller == Caller::Local {
                s.local_size = Some((new.cols, new.rows));
                // The window has it already: hearing its own size later could undo a newer one.
                for v in s.viewers.iter_mut().filter(|v| v.caller == Caller::Local) {
                    v.size = (new.cols, new.rows);
                }
            }
            if s.size == (new.cols, new.rows) {
                return Ok(());
            }
            s.set_size((new.cols, new.rows));
            drop(s);
            t.shared.changed.notify_all();
            t.master.resize(new).map_err(err)?;
            Ok(())
        })
    }

    /// The program is about to redraw its screen at our request: that isn't work, nothing new, and no answer to what
    /// the agent waits for.
    pub fn quiet(&self, id: i64) {
        if let Ok(map) = self.map.lock()
            && let Some(t) = map.get(&id)
            && let Ok(mut s) = t.shared.lock()
        {
            s.act.quiet(crate::store::now_ms());
            s.redraw_until = Some(Instant::now() + REDRAW);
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

        /// Whether the program turned the mode on.
        pub fn on(&self, mode: u16) -> bool {
            self.state.get(&mode) == Some(&true)
        }

        /// Whether the program has ever used the alternate screen.
        pub fn switched(&self) -> bool {
            !self.screens.is_empty()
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
            own_screen: false,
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

    /// A tmux client throws away what was typed before it took over the terminal.
    #[test]
    fn input_waits_for_a_program_that_opens_its_own_screen_first() {
        let t = Terminals::default();
        let spec = Spec {
            own_screen: true,
            // Whatever comes too early is thrown away, as the client does.
            ..sh(
                "sleep 0.5; timeout --foreground 0.1 cat >/dev/null; printf '\\033[?1049h'; read x; echo got-$x; sleep 60",
            )
        };
        t.start(1, &spec, (80, 24), |_| {}, |_| {}).unwrap();
        t.write(1, b"first\n").unwrap();
        wait_for(&t, 1, "got-first");
        t.close_all();
    }

    #[test]
    fn input_does_not_wait_for_a_program_that_ended_before_its_screen() {
        let t = Terminals::default();
        let spec = Spec {
            own_screen: true,
            ..sh("sleep 0.2")
        };
        t.start(1, &spec, (80, 24), |_| {}, |_| {}).unwrap();
        let begun = Instant::now();
        let _ = t.write(1, b"x");
        assert!(begun.elapsed() < SCREEN_WAIT / 2, "{:?}", begun.elapsed());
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

    /// What a viewer got, in order.
    #[derive(Debug, PartialEq)]
    enum Got {
        Screen(bool, Mark, String),
        Output(String),
        Size(u16, u16),
        End,
    }

    fn view(
        t: &Terminals,
        id: i64,
        caller: Caller,
        seen: Option<Mark>,
    ) -> (u64, mpsc::Receiver<Got>) {
        let (tx, rx) = mpsc::channel();
        let n = t
            .attach_as(id, caller, seen, move |f| {
                tx.send(match f {
                    Frame::Screen(b) => {
                        let (delta, mark, text) = split(b);
                        Got::Screen(delta, mark, text)
                    }
                    Frame::Output(b) => Got::Output(String::from_utf8_lossy(b).into_owned()),
                    Frame::Size(c, r) => Got::Size(c, r),
                    Frame::End => Got::End,
                })
                .is_ok()
            })
            .unwrap();
        (n, rx)
    }

    /// Everything a viewer gets until the text appears.
    fn text_until(rx: &mpsc::Receiver<Got>, needle: &str) -> String {
        let mut all = String::new();
        while !all.contains(needle) {
            match rx.recv_timeout(Duration::from_secs(10)).expect("output") {
                Got::Screen(_, _, s) | Got::Output(s) => all.push_str(&s),
                Got::Size(..) => {}
                Got::End => panic!("the view ended before {needle}"),
            }
        }
        all
    }

    fn wait_until(what: &str, f: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !f() {
            assert!(Instant::now() < deadline, "never: {what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn size_of(t: &Terminals, id: i64) -> (u16, u16) {
        t.term(id, |t| Ok(t.shared.lock().unwrap().size)).unwrap()
    }

    fn viewers(t: &Terminals, id: i64) -> usize {
        t.term(id, |t| Ok(t.shared.lock().unwrap().viewers.len()))
            .unwrap()
    }

    #[test]
    fn two_viewers_get_the_same_output_and_leave_independently() {
        let t = Terminals::default();
        t.start(
            41,
            &sh("while read x; do echo \"<$x>\"; done"),
            (80, 24),
            |_| {},
            |_| {},
        )
        .unwrap();
        let (_, pc) = view(&t, 41, Caller::Local, None);
        let (phone_n, phone) = view(&t, 41, Caller::Remote, None);
        t.write_as(41, Caller::Remote, b"one\r").unwrap();
        text_until(&pc, "<one>");
        text_until(&phone, "<one>\r\n");
        t.detach(41, Some(phone_n));
        assert_eq!(phone.recv_timeout(Duration::from_secs(5)), Ok(Got::End));
        t.write(41, b"two\r").unwrap();
        text_until(&pc, "<two>");
        assert!(phone.try_recv().is_err(), "nothing after leaving");
        t.close_all();
        while pc.recv_timeout(Duration::from_secs(5)).expect("the end") != Got::End {}
    }

    #[test]
    fn a_new_attach_of_the_window_replaces_its_old_one_but_not_a_remote_viewer() {
        let t = Terminals::default();
        t.start(42, &sh("cat"), (80, 24), |_| {}, |_| {}).unwrap();
        let (_, remote) = view(&t, 42, Caller::Remote, None);
        let (_, old) = view(&t, 42, Caller::Local, None);
        let (_, new) = view(&t, 42, Caller::Local, None);
        assert_eq!(viewers(&t, 42), 2);
        t.write(42, b"hello\r").unwrap();
        text_until(&new, "hello");
        text_until(&remote, "hello");
        assert!(matches!(
            old.recv_timeout(Duration::from_secs(5)),
            Ok(Got::Screen(..))
        ));
        assert_eq!(old.recv_timeout(Duration::from_secs(5)), Ok(Got::End));
        // Without a number only the window is detached.
        t.detach(42, None);
        assert_eq!(viewers(&t, 42), 1);
        t.close_all();
    }

    /// A viewer that never comes back from its sink, and one that is slow: the channel and the other viewer go on, and
    /// the slow one gets the whole screen again once it has fallen out of the buffer.
    #[test]
    fn slow_and_dead_viewers_hold_back_nobody_and_the_slow_one_is_resynchronised() {
        let t = Terminals::default();
        let script = format!(
            "read go; head -c {} /dev/zero | tr '\\0' x; printf КІНЕЦЬ; sleep 30",
            BUFFER_BYTES * 4
        );
        t.start(43, &sh(&script), (80, 24), |_| {}, |_| {}).unwrap();
        let (hold, held) = mpsc::channel::<()>();
        t.attach_as(43, Caller::Remote, None, move |_| held.recv().is_ok())
            .unwrap();
        let (go, wait) = mpsc::channel::<()>();
        let (tx, slow) = mpsc::channel();
        t.attach_as(43, Caller::Remote, None, move |f| {
            let _ = match f {
                Frame::Screen(b) => tx.send(Some(split(b))),
                _ => tx.send(None),
            };
            let _ = wait.recv(); // after `go` is dropped it no longer waits
            true
        })
        .unwrap();
        let (_, pc) = view(&t, 43, Caller::Local, None);
        assert!(
            !slow
                .recv_timeout(Duration::from_secs(5))
                .unwrap()
                .unwrap()
                .0
        );
        let began = Instant::now();
        t.write(43, b"\r").unwrap();
        text_until(&pc, "КІНЕЦЬ");
        assert!(
            began.elapsed() < Duration::from_secs(8),
            "{:?}",
            began.elapsed()
        );
        assert!(!t.statuses().is_empty());
        let total = t.term(43, |t| Ok(t.shared.lock().unwrap().total)).unwrap();
        drop(go);
        let mut last = None;
        while last.is_none() {
            last = slow.recv_timeout(Duration::from_secs(5)).unwrap();
        }
        let (delta, mark, text) = last.unwrap();
        assert!(!delta, "what it missed is gone: the whole screen");
        assert_eq!(mark.end, total);
        assert!(text.ends_with("КІНЕЦЬ"));
        drop(hold);
        t.close_all();
    }

    /// The window that does not answer is waited for once and briefly, not on every piece of output.
    #[test]
    fn a_dead_window_does_not_stop_the_channel() {
        let t = Terminals::default();
        let script = format!(
            "head -c {} /dev/zero | tr '\\0' x; printf КІНЕЦЬ; sleep 30",
            BUFFER_BYTES * 8
        );
        let (hold, held) = mpsc::channel::<()>();
        t.start(
            44,
            &sh(&format!("read go; {script}")),
            (80, 24),
            |_| {},
            |_| {},
        )
        .unwrap();
        t.attach_as(44, Caller::Local, None, move |_| held.recv().is_ok())
            .unwrap();
        let (_, remote) = view(&t, 44, Caller::Remote, None);
        let began = Instant::now();
        t.write(44, b"\r").unwrap();
        text_until(&remote, "КІНЕЦЬ");
        assert!(
            began.elapsed() < Duration::from_secs(8),
            "{:?}",
            began.elapsed()
        );
        drop(hold);
        t.close_all();
    }

    #[test]
    fn a_viewer_whose_client_is_gone_is_forgotten() {
        let t = Terminals::default();
        t.start(45, &sh("cat"), (80, 24), |_| {}, |_| {}).unwrap();
        let (_, rx) = view(&t, 45, Caller::Remote, None);
        drop(rx);
        t.write(45, b"x\r").unwrap();
        wait_until("the viewer left", || viewers(&t, 45) == 0);
        t.close_all();
    }

    #[test]
    fn a_new_run_ends_the_views_of_the_old_one() {
        let t = Terminals::default();
        t.start(46, &sh("exit 0"), (80, 24), |_| {}, |_| {})
            .unwrap();
        let (_, rx) = view(&t, 46, Caller::Remote, None);
        wait_until("ended", || t.running().is_empty());
        t.start(46, &sh("sleep 30"), (80, 24), |_| {}, |_| {})
            .unwrap();
        while rx.recv_timeout(Duration::from_secs(5)).expect("the end") != Got::End {}
        t.close_all();
    }

    #[test]
    fn whoever_took_the_size_last_has_it_and_the_window_gets_it_back() {
        let t = Terminals::default();
        t.start(
            47,
            &sh("while read x; do stty size; done"),
            (100, 30),
            |_| {},
            |_| {},
        )
        .unwrap();
        let (pc, window) = view(&t, 47, Caller::Local, None);
        t.resize(47, 120, 40).unwrap();
        let told = |size: (u16, u16)| {
            while window.recv_timeout(Duration::from_secs(5)).expect("a size")
                != Got::Size(size.0, size.1)
            {}
        };
        // A device opens the channel and leaves: the window follows, then has its own size again.
        let (first, _first_rx) = view(&t, 47, Caller::Remote, None);
        t.resize_as(47, Caller::Remote, 50, 20).unwrap();
        told((50, 20));
        t.detach(47, Some(first));
        told((120, 40));
        assert_eq!(size_of(&t, 47), (120, 40));
        // The person at the computer takes it back while the device is still there.
        let (_, phone) = view(&t, 47, Caller::Remote, None);
        t.resize_as(47, Caller::Remote, 60, 20).unwrap();
        t.resize(47, 120, 40).unwrap();
        assert_eq!(size_of(&t, 47), (120, 40));
        t.detach(47, Some(pc));
        t.resize_as(47, Caller::Remote, 50, 20).unwrap();
        t.write_as(47, Caller::Remote, b"\r").unwrap();
        let mut sized = false;
        loop {
            match phone.recv_timeout(Duration::from_secs(5)).unwrap() {
                Got::Size(50, 20) => sized = true,
                Got::Output(s) if s.contains("20 50") => break,
                _ => {}
            }
        }
        assert!(
            sized,
            "a viewer is told the size before the output drawn for it"
        );
        // The window shows the channel again: the saved screen says what it was drawn for, and the size is back.
        let (_, pc) = view(&t, 47, Caller::Local, None);
        assert!(matches!(
            pc.recv_timeout(Duration::from_secs(5)),
            Ok(Got::Screen(..))
        ));
        assert_eq!(
            pc.recv_timeout(Duration::from_secs(5)),
            Ok(Got::Size(120, 40))
        );
        t.write(47, b"\r").unwrap();
        text_until(&phone, "40 120");
        t.close_all();
    }

    #[test]
    fn only_the_window_or_an_answer_clears_the_marks() {
        let t = Terminals::default();
        let (tx, rx) = mpsc::channel();
        t.start(
            48,
            &sh("stty -echo; printf 'ask\\a'; while read x; do echo $x; done"),
            (80, 24),
            move |e| {
                let _ = tx.send(e);
            },
            |_| {},
        )
        .unwrap();
        let marks = || {
            let s = t.statuses()[0];
            (s.waiting, s.unread)
        };
        wait_until("waiting", || marks() == (true, true));
        let (n, view_rx) = view(&t, 48, Caller::Remote, None);
        text_until(&view_rx, "ask");
        assert_eq!(marks(), (true, true), "a look from afar clears nothing");
        t.write_as(48, Caller::Remote, b"yes\r").unwrap();
        text_until(&view_rx, "yes");
        assert_eq!(
            marks(),
            (false, false),
            "an answer does, and its result is seen"
        );
        let events: Vec<Event> = rx.try_iter().collect();
        assert_eq!(
            events,
            [Event::Unread, Event::Waiting(None), Event::Seen],
            "one event when the marks go"
        );
        // Nobody is left: new output is new again.
        t.detach(48, Some(n));
        t.write(48, b"more\r").unwrap();
        wait_until("unread", || marks() == (false, true));
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Ok(Event::Unread));
        let _pc = view(&t, 48, Caller::Local, None);
        assert_eq!(marks(), (false, false));
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Ok(Event::Seen));
        t.close_all();
    }

    /// The page's channel carries only bytes: an empty piece announces another screen.
    #[test]
    fn the_window_is_told_when_the_screen_starts_over() {
        let t = Terminals::default();
        let script = format!(
            "read go; head -c {} /dev/zero | tr '\\0' x; printf КІНЕЦЬ; sleep 30",
            BUFFER_BYTES * 4
        );
        t.start(49, &sh(&script), (80, 24), |_| {}, |_| {}).unwrap();
        let (go, wait) = mpsc::channel::<()>();
        let (tx, rx) = mpsc::channel::<Vec<u8>>();
        t.attach(49, None, move |b| {
            let _ = tx.send(b.to_vec());
            let _ = wait.recv();
        })
        .unwrap();
        t.write(49, b"\r").unwrap();
        wait_until("all output", || {
            t.term(49, |t| Ok(t.shared.lock().unwrap().total)).unwrap() > (BUFFER_BYTES * 4) as u64
        });
        drop(go);
        assert!(!rx.recv_timeout(Duration::from_secs(5)).unwrap().is_empty());
        while !rx.recv_timeout(Duration::from_secs(5)).unwrap().is_empty() {}
        let (delta, _, text) = split(&rx.recv_timeout(Duration::from_secs(5)).unwrap());
        assert!(!delta && text.contains("xxx"));
        t.close_all();
    }

    #[test]
    fn a_message_is_pasted_whole_and_entered() {
        let t = Terminals::default();
        // Reads raw bytes: what exactly reached the program.
        t.start(
            51,
            &sh("printf '\\033[?2004h'; stty raw -echo; printf READY; dd bs=1 count=17 2>/dev/null | od -An -w40 -c; sleep 30"),
            (80, 24),
            |_| {},
            |_| {},
        )
        .unwrap();
        let (_, rx) = view(&t, 51, Caller::Remote, None);
        text_until(&rx, "READY");
        t.message(51, Caller::Remote, "a\nb\n").unwrap();
        let got = text_until(&rx, "~  \\r");
        let bytes: Vec<&str> = got.split_whitespace().collect();
        let bytes = bytes.join(" ");
        assert!(
            bytes.contains("033 [ 2 0 0 ~ a \\r b \\r 033 [ 2 0 1"),
            "{bytes}"
        );
        t.close_all();
        assert!(matches!(
            t.message(51, Caller::Remote, "x"),
            Err(AppError::NotFound(_))
        ));
    }

    #[test]
    fn a_message_does_not_answer_an_open_question() {
        let t = Terminals::default();
        t.start(
            54,
            &sh("printf 'Delete?\\r\\n❯ 1. Yes\\r\\n  2. No\\r\\n'; read a; printf \"got<$a>\"; sleep 30"),
            (80, 24),
            |_| {},
            |_| {},
        )
        .unwrap();
        let shows = |text: &str| {
            let s = t.snapshot(54).unwrap().0;
            s.lines.iter().any(|l| l.contains(text))
        };
        wait_until("the question", || shows("2. No"));
        let e = t.message(54, Caller::Remote, "go on").unwrap_err();
        assert!(e.is(crate::i18n::Msg::AgentAsks), "{e}");
        std::thread::sleep(PASTE_PAUSE * 3);
        assert!(!shows("got<") && !shows("go on"), "nothing was typed");
        t.close_all();
    }

    #[test]
    fn a_question_that_comes_up_after_the_paste_is_not_confirmed() {
        let t = Terminals::default();
        // Asks as soon as the paste arrives; what comes next is printed.
        t.start(
            55,
            &sh("stty raw -echo; printf READY; dd bs=1 count=5 >/dev/null 2>&1; printf '\\r\\n❯ 1. Yes\\r\\n  2. No\\r\\n'; dd bs=1 count=1 2>/dev/null | od -An -c; sleep 30"),
            (80, 24),
            |_| {},
            |_| {},
        )
        .unwrap();
        let shows = |text: &str| {
            let s = t.snapshot(55).unwrap().0;
            s.lines.iter().any(|l| l.contains(text))
        };
        wait_until("ready", || shows("READY"));
        let e = t.message(55, Caller::Remote, "hello").unwrap_err();
        assert!(e.is(crate::i18n::Msg::AgentAsks), "{e}");
        std::thread::sleep(PASTE_PAUSE * 3);
        assert!(!shows("\\r"), "Enter was not pressed");
        t.close_all();
    }

    #[test]
    fn a_key_is_pressed_only_on_the_screen_the_person_saw() {
        let t = Terminals::default();
        t.start(
            52,
            &sh("stty raw -echo; printf 'delete a?'; dd bs=1 count=1 2>/dev/null; printf '\\033[2J\\033[Hdelete b?'; dd bs=1 count=1 2>/dev/null | od -An -c; exit 0"),
            (80, 24),
            |_| {},
            |_| {},
        )
        .unwrap();
        let line = |text: &str| t.snapshot(52).unwrap().0.lines[0].starts_with(text);
        wait_until("the first question", || line("delete a?"));
        let first = t.snapshot(52).unwrap().0.hash;
        t.press(52, Caller::Remote, Key::Y, Some(&first)).unwrap();
        wait_until("the second question", || line("delete b?"));
        let conflict = |r| assert!(matches!(r, Err(AppError::Conflict(_))), "{r:?}");
        conflict(t.press(52, Caller::Remote, Key::Y, Some(&first))); // late
        conflict(t.press(52, Caller::Remote, Key::Y, None));
        conflict(t.press(52, Caller::Remote, Key::Enter, None));
        conflict(t.press(52, Caller::Remote, Key::Esc, Some(&first)));
        assert!(t.statuses()[0].running, "nothing reached the program");
        t.press(52, Caller::Remote, Key::Esc, None).unwrap();
        wait_until("ended", || !t.statuses()[0].running);
        assert!(matches!(
            t.press(52, Caller::Remote, Key::Esc, None),
            Err(AppError::NotFound(_))
        ));
        t.close_all();
    }

    #[test]
    fn the_screen_as_text_follows_the_output_and_the_size() {
        let t = Terminals::default();
        t.start(
            53,
            &sh("printf 'one\\r\\n'; read x; printf 'two'; sleep 30"),
            (80, 24),
            |_| {},
            |_| {},
        )
        .unwrap();
        wait_until("one", || t.snapshot(53).unwrap().0.lines[0] == "one");
        assert!(
            !t.snapshot(53).unwrap().1,
            "kept up to date, not made again"
        );
        t.resize(53, 60, 10).unwrap();
        t.write(53, b"\r").unwrap();
        wait_until("two", || {
            t.snapshot(53).unwrap().0.lines.iter().any(|l| l == "two")
        });
        let s = t.snapshot(53).unwrap().0;
        assert_eq!((s.cols, s.rows), (60, 10));
        t.close_all();
        assert!(matches!(t.snapshot(53), Err(AppError::NotFound(_))));
    }

    /// Starting, stopping, watching and deleting at once must neither hang nor leave a process behind.
    #[test]
    fn concurrent_starts_and_stops_leave_at_most_one_process() {
        let t = Arc::new(Terminals::default());
        let jobs: Vec<_> = (0..6)
            .map(|i| {
                let t = t.clone();
                std::thread::spawn(move || {
                    for _ in 0..15 {
                        match i % 3 {
                            0 => {
                                match t.start(54, &sh("exec sleep 30"), (80, 24), |_| {}, |_| {}) {
                                    Ok(()) | Err(AppError::Conflict(_)) => {}
                                    Err(e) => panic!("{e}"),
                                }
                            }
                            1 => t.stop(54),
                            _ => {
                                if let Ok(n) = t.attach_as(54, Caller::Remote, None, |_| true) {
                                    let _ = t.resize_as(54, Caller::Remote, 60, 20);
                                    t.detach(54, Some(n));
                                }
                            }
                        }
                    }
                })
            })
            .collect();
        for j in jobs {
            j.join().unwrap();
        }
        assert!(t.running().len() <= 1);
        t.stop(54);
        wait_until("stopped", || t.running().is_empty());
        t.start(54, &sh("sleep 30"), (80, 24), |_| {}, |_| {})
            .unwrap();
        t.close_all();
        assert!(t.statuses().is_empty());
    }

    #[test]
    fn missing_program_is_reported_to_the_person() {
        let t = Terminals::default();
        let spec = Spec {
            program: "/nonexistent/agent-cli".into(),
            args: vec![],
            cwd: std::env::temp_dir(),
            env: vec![],
            own_screen: false,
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

    #[test]
    fn run_numbers_do_not_repeat_after_a_restart_and_fit_the_page() {
        let (a, b) = (next_epoch(), next_epoch());
        assert!(b > a && a > 1_600_000_000_000_000 && b < 1 << 53);
    }
}
