//! Windows pseudo-console (ConPTY) startup handshake. Before it shows anything, ConPTY asks the terminal "where is the
//! cursor?" (`ESC[6n`; newer versions also "who are you?", `ESC[c`) and holds back the program's output until it gets
//! an answer. The UI terminal can't be relied on: the channel may start with nobody viewing it, and replies to a
//! replayed screen are deliberately dropped (`src/lib/replayGate.ts`), which left the channel black forever. So the
//! core answers itself, and the questions never reach the screen buffer.

/// Question and answer: the cursor is in the top left corner; a VT220-class terminal.
const QUESTIONS: [(&[u8], &[u8]); 2] = [(b"\x1b[6n", b"\x1b[1;1R"), (b"\x1b[c", b"\x1b[?62c")];

/// Answers each startup question once; later identical bytes pass through untouched.
#[derive(Default)]
pub struct Handshake {
    answered: [bool; QUESTIONS.len()],
    /// The end of the previous chunk that may be the beginning of a question.
    tail: Vec<u8>,
}

impl Handshake {
    /// Output for the screen (without the questions) and what to write back to the console.
    pub fn feed(&mut self, chunk: &[u8]) -> (Vec<u8>, Vec<u8>) {
        let mut out = std::mem::take(&mut self.tail);
        out.extend_from_slice(chunk);
        let mut reply = Vec::new();
        for (done, (question, answer)) in self.answered.iter_mut().zip(QUESTIONS) {
            if *done {
                continue;
            }
            if let Some(at) = out.windows(question.len()).position(|w| w == question) {
                out.drain(at..at + question.len());
                reply.extend_from_slice(answer);
                *done = true;
            }
        }
        let keep = self
            .answered
            .iter()
            .zip(QUESTIONS)
            .filter(|(done, _)| !**done)
            .flat_map(|(_, (q, _))| (1..q.len()).filter(|n| out.ends_with(&q[..*n])))
            .max()
            .unwrap_or(0);
        self.tail = out.split_off(out.len() - keep);
        (out, reply)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cursor_question_is_answered_and_not_shown() {
        let mut h = Handshake::default();
        let (out, reply) = h.feed(b"\x1b[1t\x1b[6nPS C:\\>");
        assert_eq!(out, b"\x1b[1tPS C:\\>");
        assert_eq!(reply, b"\x1b[1;1R");
    }

    #[test]
    fn a_question_split_between_chunks_is_still_recognized() {
        let mut h = Handshake::default();
        assert_eq!(h.feed(b"a\x1b["), (b"a".to_vec(), vec![]));
        assert_eq!(h.feed(b"6nb"), (b"b".to_vec(), b"\x1b[1;1R".to_vec()));
    }

    #[test]
    fn an_unfinished_sequence_that_is_not_a_question_is_not_lost() {
        let mut h = Handshake::default();
        assert_eq!(h.feed(b"\x1b[").0, b"");
        assert_eq!(h.feed(b"31mred").0, b"\x1b[31mred");
    }

    #[test]
    fn each_question_is_answered_once() {
        let mut h = Handshake::default();
        assert_eq!(h.feed(b"\x1b[c\x1b[6n").1, b"\x1b[1;1R\x1b[?62c");
        assert_eq!(h.feed(b"\x1b[6n"), (b"\x1b[6n".to_vec(), vec![]));
    }
}
