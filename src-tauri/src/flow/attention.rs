//! "The agent is waiting for you": when an agent finishes or asks for permission, the channel is marked separately
//! from "new output" and the user gets a notification. Works for any agent with no changes to its settings:
//! - a terminal signal, BEL (outside control sequences) or an OSC 9 / OSC 777 notification, fires immediately;
//! - or the agent was working (produced output for longer than [`WORK`] after the user's last input) and then went
//!   quiet for [`QUIET`].
//!
//! Echo from the user typing doesn't count as work: it ends together with the typing.

use std::time::{Duration, Instant};

/// How much silence after work means "waiting".
pub const QUIET: Duration = Duration::from_secs(10);
/// How long the agent must produce output after user input for it to count as work rather than typing echo.
pub const WORK: Duration = Duration::from_secs(3);
/// Minimum output per work period (bytes): a cursor or a clock in the status line isn't work.
pub const WORK_BYTES: usize = 2048;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Parse {
    Text,
    /// After ESC.
    Escape,
    /// Inside an OSC (`ESC ]` … BEL or `ESC \`).
    Osc,
    /// ESC inside an OSC (possibly the end of `ESC \`).
    OscEscape,
}

#[derive(Debug)]
pub struct Attention {
    esc: Parse,
    osc: Vec<u8>,
    last_input: Instant,
    first_output: Option<Instant>,
    last_output: Instant,
    bytes: usize,
    waiting: bool,
    /// Notification text from the agent (OSC 9 / 777), if any.
    message: Option<String>,
}

/// What happened after a chunk of output or a time check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Signal {
    /// The agent is waiting for the user; `Some` carries the text of its own notification.
    Waiting(Option<String>),
}

impl Attention {
    pub fn new(now: Instant) -> Self {
        Self {
            esc: Parse::Text,
            osc: Vec::new(),
            last_input: now,
            first_output: None,
            last_output: now,
            bytes: 0,
            waiting: false,
            message: None,
        }
    }

    pub fn waiting(&self) -> bool {
        self.waiting
    }

    /// The user typed something or looked at the channel: the wait is over and the work count starts from zero.
    pub fn input(&mut self, now: Instant) {
        self.last_input = now;
        self.first_output = None;
        self.bytes = 0;
        self.waiting = false;
        self.message = None;
    }

    pub fn seen(&mut self) {
        self.waiting = false;
    }

    /// A chunk of agent output. Returns a signal if the agent explicitly called the user.
    /// `redraw`: the app has just asked for the whole screen again, so only an explicit call counts, not the output.
    pub fn output(&mut self, data: &[u8], now: Instant, redraw: bool) -> Option<Signal> {
        let mut bell = false;
        for &b in data {
            match (self.esc, b) {
                (Parse::Text, 0x1b) => self.esc = Parse::Escape,
                (Parse::Text, 0x07) => bell = true,
                (Parse::Text, _) => {}
                (Parse::Escape, b']') => {
                    self.esc = Parse::Osc;
                    self.osc.clear();
                }
                (Parse::Escape, 0x1b) => {}
                (Parse::Escape, _) => self.esc = Parse::Text,
                (Parse::Osc, 0x07) => {
                    self.esc = Parse::Text;
                    bell |= self.end_osc();
                }
                (Parse::Osc, 0x1b) => self.esc = Parse::OscEscape,
                (Parse::Osc, b) => {
                    if self.osc.len() < 1024 {
                        self.osc.push(b);
                    }
                }
                (Parse::OscEscape, b'\\') => {
                    self.esc = Parse::Text;
                    bell |= self.end_osc();
                }
                (Parse::OscEscape, _) => self.esc = Parse::Osc,
            }
        }
        if redraw {
            if bell && !self.waiting {
                self.waiting = true;
                return Some(Signal::Waiting(self.message.take()));
            }
            return None;
        }
        // Work is a continuous stream: output after a long silence (a redraw after viewing, a status line) restarts the
        // count.
        if now.saturating_duration_since(self.last_output) >= QUIET {
            self.first_output = None;
            self.bytes = 0;
        }
        self.first_output.get_or_insert(now);
        self.last_output = now;
        self.bytes = self.bytes.saturating_add(data.len());
        // The agent is writing again, so it's no longer waiting (e.g. the user answered elsewhere).
        if self.waiting && data.len() > 256 && !bell {
            self.waiting = false;
        }
        if bell && !self.waiting {
            self.waiting = true;
            return Some(Signal::Waiting(self.message.take()));
        }
        None
    }

    /// End of an OSC: `9;text` (iTerm2) or `777;notify;title;text` is a notification.
    fn end_osc(&mut self) -> bool {
        let s = String::from_utf8_lossy(&self.osc).into_owned();
        let msg = if let Some(t) = s.strip_prefix("9;") {
            // `9;4;…` is a progress indicator (ConEmu/Windows Terminal), not a notification.
            (!t.starts_with("4;")).then(|| t.to_string())
        } else {
            s.strip_prefix("777;notify;").map(|t| {
                t.split_once(';')
                    .map(|(a, b)| if b.is_empty() { a } else { b })
                    .unwrap_or(t)
                    .to_string()
            })
        };
        self.osc.clear();
        match msg {
            Some(m) => {
                let m = m.trim().chars().take(200).collect::<String>();
                self.message = (!m.is_empty()).then_some(m);
                true
            }
            None => false,
        }
    }

    /// Time check (once a second): the agent was working and went quiet.
    pub fn tick(&mut self, now: Instant) -> Option<Signal> {
        let first = self.first_output?;
        let worked = self
            .last_output
            .saturating_duration_since(first.max(self.last_input))
            >= WORK
            && self.bytes >= WORK_BYTES;
        if !self.waiting && worked && now.saturating_duration_since(self.last_output) >= QUIET {
            self.waiting = true;
            // The next "waiting" only after new work.
            self.first_output = None;
            self.bytes = 0;
            return Some(Signal::Waiting(None));
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(t0: Instant, ms: u64) -> Instant {
        t0 + Duration::from_millis(ms)
    }

    /// The agent outputs 1 KB every 500 ms for `secs` seconds, starting at `from` ms.
    fn work(a: &mut Attention, t0: Instant, from: u64, secs: u64) -> u64 {
        let mut t = from;
        while t < from + secs * 1000 {
            assert_eq!(a.output(&[b'x'; 1024], at(t0, t), false), None);
            t += 500;
        }
        t
    }

    #[test]
    fn work_then_silence_means_waiting_once() {
        let t0 = Instant::now();
        let mut a = Attention::new(t0);
        let end = work(&mut a, t0, 100, 6);
        assert_eq!(
            a.tick(at(t0, end + 5_000)),
            None,
            "5 s of silence: still working"
        );
        assert_eq!(a.tick(at(t0, end + 10_500)), Some(Signal::Waiting(None)));
        assert!(a.waiting());
        assert_eq!(
            a.tick(at(t0, end + 30_000)),
            None,
            "one notification per pause"
        );
    }

    #[test]
    fn typing_echo_is_not_work() {
        let t0 = Instant::now();
        let mut a = Attention::new(t0);
        // The user types for 10 s: every letter is input plus echo.
        for i in 0..50 {
            a.input(at(t0, i * 200));
            a.output(&[b'x'; 300], at(t0, i * 200 + 5), false);
        }
        assert_eq!(a.tick(at(t0, 30_000)), None);
        assert!(!a.waiting());
    }

    #[test]
    fn small_status_line_updates_are_not_work() {
        let t0 = Instant::now();
        let mut a = Attention::new(t0);
        for i in 0..20 {
            a.output(b"\x1b[s12:01\x1b[u", at(t0, i * 1000), false);
        }
        assert_eq!(a.tick(at(t0, 40_000)), None);
    }

    #[test]
    fn bell_calls_at_once_but_not_inside_osc() {
        let t0 = Instant::now();
        let mut a = Attention::new(t0);
        assert_eq!(
            a.output(b"\x1b]0;title\x07", t0, false),
            None,
            "BEL ending a window title is not a bell"
        );
        assert_eq!(
            a.output(b"Allow this command?\x07", t0, false),
            Some(Signal::Waiting(None))
        );
        assert_eq!(a.output(b"\x07", t0, false), None, "already waiting");
        a.input(t0);
        assert!(!a.waiting());
    }

    #[test]
    fn osc_notifications_carry_the_agents_text() {
        let t0 = Instant::now();
        let mut a = Attention::new(t0);
        assert_eq!(
            a.output(b"\x1b]9;Claude needs your permission\x1b\\", t0, false),
            Some(Signal::Waiting(Some("Claude needs your permission".into())))
        );
        a.input(t0);
        // The sequence is split across output chunks.
        assert_eq!(a.output(b"\x1b]777;notify;Codex;Done", t0, false), None);
        assert_eq!(
            a.output(b"\x07", t0, false),
            Some(Signal::Waiting(Some("Done".into())))
        );
        a.input(t0);
        assert_eq!(
            a.output(b"\x1b]9;4;1;50\x07", t0, false),
            None,
            "progress is not a notification"
        );
    }

    #[test]
    fn scattered_redraws_are_not_work() {
        let t0 = Instant::now();
        let mut a = Attention::new(t0);
        // A screen redraw after viewing, then another one 15 s later.
        a.output(&[b'x'; 8000], at(t0, 0), false);
        assert_eq!(a.tick(at(t0, 12_000)), None);
        a.output(&[b'x'; 8000], at(t0, 15_000), false);
        assert_eq!(a.tick(at(t0, 30_000)), None);
    }

    #[test]
    fn new_output_after_waiting_clears_it() {
        let t0 = Instant::now();
        let mut a = Attention::new(t0);
        a.output(b"\x07", t0, false);
        assert!(a.waiting());
        a.output(&[b'x'; 4096], at(t0, 1000), false);
        assert!(!a.waiting());
    }

    /// Somebody who keeps opening the terminal must neither end the waiting nor hide that the agent has finished.
    #[test]
    fn redraws_asked_for_by_the_app_are_neither_work_nor_an_answer() {
        let t0 = Instant::now();
        let mut a = Attention::new(t0);
        let end = work(&mut a, t0, 100, 6);
        let screen = [b'x'; 4000];
        for i in 1..=5 {
            assert_eq!(a.output(&screen, at(t0, end + i * 2000), true), None);
        }
        assert_eq!(a.tick(at(t0, end + 10_500)), Some(Signal::Waiting(None)));
        a.output(&screen, at(t0, end + 12_000), true);
        assert!(a.waiting());
        a.seen();
        assert_eq!(
            a.output(b"\x07", at(t0, end + 13_000), true),
            Some(Signal::Waiting(None)),
            "a call of the agent itself"
        );
    }
}
