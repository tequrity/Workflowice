//! What a channel's screen shows now, as text, for a client that has no terminal of its own, and the keys such a client
//! may press. A key comes with the hash of the screen the person was looking at, so a late "Yes" can't answer another
//! question.

use std::num::NonZeroU16;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// A terminal without a window, fed with the channel's output.
pub struct Emulator(vt100::Parser);

fn cells(n: u16) -> NonZeroU16 {
    NonZeroU16::new(n).unwrap_or(NonZeroU16::MIN)
}

impl Emulator {
    pub fn new((cols, rows): (u16, u16)) -> Self {
        Self(vt100::Parser::new(cells(rows), cells(cols), 0))
    }

    pub fn feed(&mut self, data: &[u8]) {
        self.0.process(data);
    }

    pub fn resize(&mut self, (cols, rows): (u16, u16)) {
        self.0.set_size(cells(rows), cells(cols));
    }

    pub fn snapshot(&self) -> Snapshot {
        let s = self.0.screen();
        let (rows, cols) = (s.size().0.get(), s.size().1.get());
        let lines: Vec<String> = s.rows(0, cols).map(|l| l.trim_end().to_string()).collect();
        let mut h = Sha256::new();
        for (y, line) in (0..rows).zip(&lines) {
            if is_progress(line) {
                continue;
            }
            h.update(line.as_bytes());
            // Some menus show the chosen option only by its background.
            for x in 0..cols {
                if let Some(c) = s.cell(y, x)
                    && (c.inverse() || c.bgcolor() != vt100::Color::Default)
                {
                    h.update(format!("\0{x}{:?}{}", c.bgcolor(), c.inverse()));
                }
            }
            h.update(b"\n");
        }
        Snapshot {
            cols,
            rows,
            cursor: (!s.hide_cursor()).then(|| s.cursor_position()),
            lines,
            hash: data_encoding::HEXLOWER.encode(&h.finalize()),
        }
    }
}

/// The agent's line with a running clock ("✻ Thinking… (12s · esc to interrupt)"): it changes every second and asks
/// nothing, so it isn't part of the hash.
fn is_progress(line: &str) -> bool {
    line.to_lowercase().contains("esc to interrupt")
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub cols: u16,
    pub rows: u16,
    /// Row and column from zero; `None` while the program hides the cursor.
    pub cursor: Option<(u16, u16)>,
    /// All the rows of the screen, without spaces at the end.
    pub lines: Vec<String>,
    /// Changes whenever the screen shows something else; comes back with a key ([`Key`]).
    pub hash: String,
}

/// The only keys a client may press this way: what agents ask with (menus with numbers and arrows, yes or no).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Key {
    #[serde(rename = "1")]
    One,
    #[serde(rename = "2")]
    Two,
    #[serde(rename = "3")]
    Three,
    #[serde(rename = "4")]
    Four,
    #[serde(rename = "5")]
    Five,
    #[serde(rename = "6")]
    Six,
    #[serde(rename = "7")]
    Seven,
    #[serde(rename = "8")]
    Eight,
    #[serde(rename = "9")]
    Nine,
    Y,
    N,
    Up,
    Down,
    Left,
    Right,
    Enter,
    Space,
    Tab,
    ShiftTab,
    Backspace,
    PageUp,
    PageDown,
    Esc,
    CtrlC,
}

impl Key {
    /// What the terminal sends. `application`: the program switched the arrows to application mode.
    pub fn bytes(self, application: bool) -> &'static [u8] {
        match self {
            Key::One => b"1",
            Key::Two => b"2",
            Key::Three => b"3",
            Key::Four => b"4",
            Key::Five => b"5",
            Key::Six => b"6",
            Key::Seven => b"7",
            Key::Eight => b"8",
            Key::Nine => b"9",
            Key::Y => b"y",
            Key::N => b"n",
            Key::Up if application => b"\x1bOA",
            Key::Up => b"\x1b[A",
            Key::Down if application => b"\x1bOB",
            Key::Down => b"\x1b[B",
            Key::Right if application => b"\x1bOC",
            Key::Right => b"\x1b[C",
            Key::Left if application => b"\x1bOD",
            Key::Left => b"\x1b[D",
            Key::Enter => b"\r",
            Key::Space => b" ",
            Key::Tab => b"\t",
            Key::ShiftTab => b"\x1b[Z",
            Key::Backspace => b"\x7f",
            Key::PageUp => b"\x1b[5~",
            Key::PageDown => b"\x1b[6~",
            Key::Esc => b"\x1b",
            Key::CtrlC => b"\x03",
        }
    }

    /// Keys that only stop or refuse. They can be pressed without a hash: a working agent redraws its screen all the
    /// time, and it must be possible to interrupt it.
    pub fn interrupts(self) -> bool {
        matches!(self, Key::Esc | Key::CtrlC)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(out: &str) -> Snapshot {
        let mut e = Emulator::new((40, 6));
        e.feed(out.as_bytes());
        e.snapshot()
    }

    #[test]
    fn the_snapshot_is_the_screen_as_text() {
        let s = shown("old\x1b[2J\x1b[HВидалити файл?\r\n❯ 1. Так\r\n  2. Ні");
        assert_eq!(&s.lines[..4], ["Видалити файл?", "❯ 1. Так", "  2. Ні", ""]);
        assert_eq!((s.cols, s.rows, s.lines.len()), (40, 6, 6));
        assert_eq!(s.cursor, Some((2, 7)));
        assert_eq!(shown("x\x1b[?25l").cursor, None);
    }

    #[test]
    fn the_hash_changes_with_the_question_and_with_the_chosen_option() {
        let ask = "rm a.txt?\r\n> Yes\r\n  No";
        assert_eq!(shown(ask).hash, shown(ask).hash);
        assert_ne!(
            shown(ask).hash,
            shown("rm b.txt?\r\n> Yes\r\n  No").hash,
            "another file"
        );
        assert_ne!(shown(ask).hash, shown("rm a.txt?\r\n  Yes\r\n> No").hash);
        assert_ne!(
            shown("\x1b[7mYes\x1b[0m No").hash,
            shown("Yes \x1b[7mNo\x1b[0m").hash,
            "chosen by inverse colors"
        );
        assert_ne!(
            shown("\x1b[44mYes\x1b[0m No").hash,
            shown("Yes \x1b[44mNo\x1b[0m").hash,
            "chosen by the background"
        );
    }

    #[test]
    fn a_running_clock_does_not_change_the_hash() {
        assert_eq!(
            shown("ok?\r\n* Working (3s · esc to interrupt)").hash,
            shown("ok?\r\n* Working (4s · esc to interrupt)").hash
        );
    }

    #[test]
    fn keys_outside_the_set_are_refused() {
        let key = |s: &str| serde_json::from_value::<Key>(serde_json::json!(s));
        assert_eq!(key("1").unwrap(), Key::One);
        assert_eq!(key("shiftTab").unwrap(), Key::ShiftTab);
        assert_eq!(key("ctrlC").unwrap(), Key::CtrlC);
        for bad in ["0", "10", "a", "\r", "\u{1b}[A", "ctrlD", ""] {
            assert!(key(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn arrows_follow_the_mode_the_program_asked_for() {
        assert_eq!(Key::Up.bytes(false), b"\x1b[A");
        assert_eq!(Key::Up.bytes(true), b"\x1bOA");
        assert_eq!(Key::Enter.bytes(true), b"\r");
    }

    /// The app is built with `panic = "abort"`: no output, however broken, may crash the emulator.
    #[test]
    fn random_output_and_sizes_do_not_crash_the_emulator() {
        let mut x: u64 = 0x9e37_79b9_7f4a_7c15;
        let mut next = move || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        let parts: [&[u8]; 16] = [
            b"\x1b[",
            b"\x1b]",
            b"\x1b",
            b";",
            b"999",
            b"65535",
            b"0",
            b"\r\n",
            "日本👩‍💻".as_bytes(),
            b"\x1b[?1049h",
            b"\x1b[?1049l",
            b"\x1b[2;3r",
            b"\x1b[?6h",
            b"\xff\xfe",
            b"\t",
            b"\x08",
        ];
        for _ in 0..300 {
            let mut e = Emulator::new((20 + (next() % 60) as u16, 5 + (next() % 20) as u16));
            for _ in 0..200 {
                match next() % 8 {
                    0 => e.resize(((next() % 100) as u16, (next() % 40) as u16)),
                    1 => e.feed(&next().to_le_bytes()),
                    2 => e.feed(&[b'@' + (next() % 63) as u8]),
                    _ => e.feed(parts[(next() % 16) as usize]),
                }
            }
            e.snapshot();
        }
    }
}
