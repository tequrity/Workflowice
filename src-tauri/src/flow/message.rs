//! A message to an agent as terminal input: pasted whole, the way a terminal pastes text.

const PASTE_START: &str = "\x1b[200~";
const PASTE_END: &str = "\x1b[201~";

/// The text without escape sequences and control characters (line breaks and tabs stay). No escape character is left,
/// so the text can neither end the paste early nor press keys.
pub fn clean(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut out = String::with_capacity(text.len());
    let mut it = text.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '\u{1b}' => {
                match it.next_if(|c| matches!(c, '[' | ']' | 'P' | 'X' | '^' | '_' | 'O')) {
                    Some('[') => skip_csi(&mut it),
                    Some('O') => {
                        it.next_if(|c| c.is_ascii_graphic());
                    }
                    Some(_) => skip_string(&mut it),
                    None => {}
                }
            }
            // The same introducers as single characters (C1).
            '\u{9b}' => skip_csi(&mut it),
            '\n' | '\t' => out.push(c),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

type Chars<'a> = std::iter::Peekable<std::str::Chars<'a>>;

/// Parameters and the final byte of `ESC [ … m`.
fn skip_csi(it: &mut Chars) {
    while it.next_if(|c| (' '..='?').contains(c)).is_some() {}
    it.next_if(|c| ('@'..='~').contains(c));
}

/// `ESC ] …` up to BEL or `ESC \`. Without an end only the introducer goes, so an unfinished one doesn't swallow the
/// rest of the message.
fn skip_string(it: &mut Chars) {
    let mut ahead = it.clone();
    while let Some(c) = ahead.next() {
        match c {
            '\u{7}' | '\u{9c}' => {
                *it = ahead;
                return;
            }
            '\u{1b}' => {
                if ahead.next_if_eq(&'\\').is_some() {
                    *it = ahead;
                }
                return;
            }
            '\n' => return,
            _ => {}
        }
    }
}

/// Input that pastes an already [`clean`] text. `bracketed`: the program asked for paste marks (mode 2004).
pub fn paste(clean: &str, bracketed: bool) -> Vec<u8> {
    let text = clean.replace('\n', "\r");
    if bracketed {
        [PASTE_START, &text, PASTE_END].concat().into_bytes()
    } else {
        text.into_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_with_line_breaks_tabs_and_any_language_stays_as_it_is() {
        let t = "Привіт\n\tрядок 2 — 日本 👩‍💻 [31m ~";
        assert_eq!(clean(t), t);
        assert_eq!(clean("a\r\nb\rc"), "a\nb\nc");
    }

    #[test]
    fn a_text_cannot_end_the_paste_or_press_keys() {
        for evil in [
            "a\x1b[201~\rb",
            "a\x1b[20\x1b[201~1~\rb",
            "a\u{9b}201~\rb",
            "a\x1b\x1b[201~\rb",
            "a\x03\x04\x1a\x7f\rb",
            "a\x1bOA\x1b[A\rb",
            "a\x1b]52;c;eA==\x07\rb",
            "a\x1bP1$q\x1b\\\rb",
        ] {
            let c = clean(evil);
            assert!(
                c.chars().all(|c| c == '\n' || !c.is_control()),
                "{evil:?} → {c:?}"
            );
            assert!(c.starts_with('a') && c.ends_with("\nb"), "{evil:?} → {c:?}");
            let p = String::from_utf8(paste(&c, true)).unwrap();
            assert_eq!(p.matches(PASTE_END).count(), 1);
            assert!(p.ends_with(PASTE_END));
        }
        assert_eq!(clean("\x1b[31mred\x1b[0m"), "red");
    }

    #[test]
    fn an_unfinished_sequence_does_not_swallow_the_message() {
        assert_eq!(clean("a\x1b]0;title and more"), "a0;title and more");
        assert_eq!(clean("a\x1b"), "a");
        assert_eq!(clean("a\x1b["), "a");
    }

    #[test]
    fn paste_marks_are_sent_only_to_a_program_that_asked_for_them() {
        assert_eq!(paste("a\nb", true), b"\x1b[200~a\rb\x1b[201~");
        assert_eq!(paste("a\nb", false), b"a\rb");
    }
}
