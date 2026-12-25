//! A terminal on another computer. The page gets raw bytes: the first says what the rest is (`wire::term`). Small
//! pieces of output are joined, because every message to the page costs about the same. After a break the terminal goes
//! on from where it was; what was typed meanwhile is dropped, so that nothing arrives late.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Weak};
use std::time::Duration;

use tokio::sync::mpsc;
use tokio::time::{Instant, sleep_until};
use workflowice_direct::remote::client::Session;
use workflowice_direct::remote::frame::{FrameRx, FrameTx, MAX_TERMINAL};

use super::super::wire::{self, Attach, Code, Seen, term};
use super::net::{Ended, Net, Shared, Terminal};
use super::stream::Patience;
use super::{RemoteClient, lock};
use crate::error::{AppError, AppResult};
use crate::i18n::Msg;

/// A piece for the page: this much, or what came within this time.
const JOIN_BYTES: usize = 16 << 10;
const JOIN_TIME: Duration = Duration::from_millis(16);
/// The screen's header, see `flow::pty::HEADER_BYTES`: a flag, the run and the end of the output, the size.
const HEADER: usize = 21;

static LAST: AtomicU64 = AtomicU64::new(0);

/// Where the page's bytes go; `false`: the page is gone.
pub type Sink = Box<dyn Fn(Vec<u8>) -> bool + Send + Sync>;

impl RemoteClient {
    /// Show a channel. Returns the number for input, size and [`Self::detach`].
    pub async fn attach(
        &self,
        computer: &str,
        channel: &str,
        seen: Option<Seen>,
        sink: Sink,
    ) -> AppResult<u64> {
        let net = self.net().await?;
        net.link(computer)?;
        let (input, typed) = mpsc::channel(64);
        let shared = Arc::new(Shared::default());
        let n = LAST.fetch_add(1, Ordering::Relaxed) + 1;
        let view = View {
            computer: computer.into(),
            channel: channel.into(),
            track: Track {
                mark: seen,
                left: 0,
            },
            sink,
            shared: shared.clone(),
        };
        let mut terminals = lock(&net.terminals);
        terminals.retain(|_, t| !t.task.is_finished());
        let task = self.0.rt.spawn(run(Arc::downgrade(&net), view, typed));
        terminals.insert(
            n,
            Terminal {
                computer: computer.into(),
                input,
                shared,
                task: task.abort_handle(),
            },
        );
        Ok(n)
    }

    pub fn detach(&self, terminal: u64) {
        if let Some(net) = lock(&self.0.net).clone()
            && let Some(t) = lock(&net.terminals).remove(&terminal)
        {
            t.stop();
        }
    }

    fn terminal(&self, n: u64) -> AppResult<(mpsc::Sender<Vec<u8>>, Arc<Shared>)> {
        let net = lock(&self.0.net).clone().ok_or(AppError::Locked)?;
        let t = lock(&net.terminals);
        t.get(&n)
            .map(|t| (t.input.clone(), t.shared.clone()))
            .ok_or_else(offline)
    }

    /// Input as a terminal sends it. `typed`: by the person, not an answer of the terminal itself. An error if there is no connection: it isn't kept for later.
    pub async fn input(&self, terminal: u64, data: &[u8], typed: bool) -> AppResult<()> {
        let (tx, shared) = self.terminal(terminal)?;
        let kind = if typed { term::INPUT } else { term::REPLY };
        for piece in data.chunks(MAX_TERMINAL - 1) {
            if !shared.is_live() {
                return Err(offline());
            }
            tx.send([&[kind], piece].concat())
                .await
                .map_err(|_| offline())?;
        }
        Ok(())
    }

    /// The page has drawn `bytes` of what it got (whole messages, the first byte included).
    pub fn drawn(&self, terminal: u64, bytes: usize) -> AppResult<()> {
        self.terminal(terminal)?.1.drawn(bytes);
        Ok(())
    }

    /// The size the page would like; the computer decides.
    pub fn resize(&self, terminal: u64, cols: u16, rows: u16) -> AppResult<()> {
        let (tx, shared) = self.terminal(terminal)?;
        shared.set_size((cols, rows));
        if shared.is_live() {
            let _ = tx.try_send(resize((cols, rows)));
        }
        Ok(())
    }
}

fn resize((c, r): (u16, u16)) -> Vec<u8> {
    [&[term::RESIZE], term::size(c, r).as_slice()].concat()
}

fn offline() -> AppError {
    AppError::Remote("remote_offline", Msg::RemoteOffline.into())
}

/// No terminal is larger than this (the same limit as `host::dispatch`). The page takes memory for every cell, so a size
/// made up by the other computer could bring the app down.
const LARGEST: (u16, u16) = (500, 200);

/// Cut a size inside a frame down to [`LARGEST`].
fn limit(size: &mut [u8]) -> Result<(), Code> {
    let (c, r) = term::parse_size(size).ok_or(Code::Malformed)?;
    size.copy_from_slice(&term::size(c.min(LARGEST.0), r.min(LARGEST.1)));
    Ok(())
}

struct View {
    computer: String,
    channel: String,
    track: Track,
    sink: Sink,
    shared: Arc<Shared>,
}

/// How much of the output the page has.
#[derive(Default)]
struct Track {
    mark: Option<Seen>,
    /// Bytes of a screen still to come; until then `mark` is ahead of what the page has.
    left: usize,
}

impl Track {
    /// Where to go on after a break; `None`: from the whole screen.
    fn seen(&self) -> Option<Seen> {
        self.mark.filter(|_| self.left == 0)
    }

    /// Takes a frame from the computer into account and returns it as the page gets it.
    fn take(&mut self, mut frame: Vec<u8>) -> Result<Vec<u8>, Code> {
        let (kind, rest) = frame.split_first().ok_or(Code::Malformed)?;
        match *kind {
            term::SCREEN => {
                let (len, body) = rest.split_first_chunk::<4>().ok_or(Code::Malformed)?;
                let head = body.get(1..17).ok_or(Code::Malformed)?;
                let (epoch, end) = head.split_at(8);
                let number = |b: &[u8]| b.try_into().map(u64::from_le_bytes);
                self.mark = Some(Seen {
                    epoch: number(epoch).map_err(|_| Code::Malformed)?,
                    end: number(end).map_err(|_| Code::Malformed)?,
                });
                self.left = (u32::from_le_bytes(*len) as usize)
                    .checked_sub(body.len())
                    .ok_or(Code::Malformed)?;
                if body.len() < HEADER {
                    return Err(Code::Malformed);
                }
                frame.drain(1..5);
                // Now: the kind, then the header with the size at its end.
                limit(&mut frame[HEADER - 3..=HEADER])?;
                Ok(frame)
            }
            term::OUTPUT => {
                let n = rest.len();
                if self.left > 0 {
                    self.left = self.left.checked_sub(n).ok_or(Code::Malformed)?;
                } else if let Some(m) = &mut self.mark {
                    m.end = m.end.saturating_add(n as u64);
                }
                Ok(frame)
            }
            term::SIZE => {
                limit(&mut frame[1..])?;
                Ok(frame)
            }
            term::REFUSED | term::END => Ok(frame),
            // The kinds the app itself sends to the page.
            _ => Err(Code::Malformed),
        }
    }
}

async fn run(net: Weak<Net>, mut view: View, mut typed: mpsc::Receiver<Vec<u8>>) {
    let mut patience = Patience::new();
    let mut said = None;
    loop {
        let end = {
            let Some(n) = net.upgrade() else { return };
            show(&n, &mut view, &mut typed, &mut patience, &mut said).await
        };
        let Some(end) = end else { return };
        let state = match end {
            Ended::Cut => term::WAITING,
            Ended::Confirm => term::CONFIRM,
            Ended::Closed => term::CLOSED,
        };
        if said != Some(state) {
            said = Some(state);
            if !(view.sink)(vec![state]) {
                return;
            }
        }
        if matches!(end, Ended::Closed) || !patience.wait(&net).await {
            return;
        }
    }
}

/// One stream. `None`: the terminal is over, for the computer or for the page.
async fn show(
    net: &Net,
    view: &mut View,
    typed: &mut mpsc::Receiver<Vec<u8>>,
    patience: &mut Patience,
    said: &mut Option<u8>,
) -> Option<Ended> {
    let session: Session = match net.ready(&view.computer).await {
        Ok(s) => s,
        Err(e) => return Some(e),
    };
    let open = wire::encode(&Attach {
        channel: view.channel.clone(),
        seen: view.track.seen(),
    });
    let Ok((mut tx, mut rx)) = session.terminal(&open).await else {
        return Some(net.why_ended(&view.computer, &session).await);
    };
    // Typed while there was no connection, for a screen the person may not have seen.
    while typed.try_recv().is_ok() {}
    let size = view.shared.size();
    if let Some(s) = size {
        let _ = tx.send(&resize(s)).await;
    }
    let (shared, track) = (&view.shared, &mut view.track);
    let sink = |b: Vec<u8>| {
        shared.given(b.len());
        (view.sink)(b)
    };
    let stream = async {
        tokio::select! {
            s = output(&mut rx, track, &sink, shared, patience, said) => s,
            () = keyboard(typed, &mut tx) => Shown::Cut,
        }
    };
    let shown = shared.while_live(stream).await;
    match shown {
        Shown::Over => None,
        Shown::Broken => Some(Ended::Closed),
        Shown::Cut => Some(net.why_ended(&view.computer, &session).await),
    }
}

enum Shown {
    /// The channel ended, or the page is gone.
    Over,
    Cut,
    /// Not what this version understands.
    Broken,
}

async fn keyboard(typed: &mut mpsc::Receiver<Vec<u8>>, tx: &mut FrameTx) {
    while let Some(b) = typed.recv().await {
        if tx.send(&b).await.is_err() {
            return;
        }
    }
    std::future::pending().await
}

async fn output(
    rx: &mut FrameRx,
    track: &mut Track,
    sink: &(dyn Fn(Vec<u8>) -> bool + Sync),
    shared: &Shared,
    patience: &mut Patience,
    said: &mut Option<u8>,
) -> Shown {
    let mut piece: Vec<u8> = Vec::new();
    let mut due = Instant::now();
    loop {
        let next = tokio::select! {
            // Nothing is read while the page is behind, so the computer stops sending.
            f = async { shared.room().await; rx.next().await } => Some(f),
            () = sleep_until(due), if !piece.is_empty() => None,
        };
        let frame = match next {
            None => {
                if !sink(std::mem::take(&mut piece)) {
                    return Shown::Over;
                }
                continue;
            }
            Some(Ok(Some(f))) => f,
            Some(_) => {
                if !piece.is_empty() {
                    sink(piece);
                }
                return Shown::Cut;
            }
        };
        let Ok(frame) = track.take(frame) else {
            return Shown::Broken;
        };
        patience.reset();
        *said = None;
        let joins = frame[0] == term::OUTPUT
            && matches!(piece.first(), Some(&(term::SCREEN | term::OUTPUT)));
        if joins {
            piece.extend_from_slice(&frame[1..]);
        } else {
            if !piece.is_empty() && !sink(std::mem::take(&mut piece)) {
                return Shown::Over;
            }
            due = Instant::now() + JOIN_TIME;
            piece = frame;
        }
        let over = piece[0] == term::END;
        // Only output is worth waiting for more of.
        let whole = piece.len() >= JOIN_BYTES || !matches!(piece[0], term::SCREEN | term::OUTPUT);
        if whole && (!sink(std::mem::take(&mut piece)) || over) {
            return Shown::Over;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(len: u32, end: u64, body: &[u8]) -> Vec<u8> {
        let mut f = vec![term::SCREEN];
        f.extend((len + HEADER as u32).to_le_bytes());
        f.push(0);
        f.extend(7u64.to_le_bytes());
        f.extend(end.to_le_bytes());
        f.extend([80, 0, 24, 0]);
        f.extend(body);
        f
    }

    fn output(b: &[u8]) -> Vec<u8> {
        [&[term::OUTPUT], b].concat()
    }

    #[test]
    fn the_mark_follows_what_the_page_really_has() {
        let mut t = Track::default();
        let got = t.take(screen(6, 100, b"abc")).unwrap();
        assert_eq!((got[0], got.len()), (term::SCREEN, 1 + HEADER + 3));
        assert_eq!(t.seen(), None, "half a screen");
        t.take(output(b"def")).unwrap();
        assert_eq!(t.seen(), Some(Seen { epoch: 7, end: 100 }));
        t.take(output(b"12345")).unwrap();
        t.take(vec![term::SIZE, 80, 0, 24, 0]).unwrap();
        assert_eq!(t.seen().unwrap().end, 105);
    }

    #[test]
    fn a_huge_size_is_cut_down() {
        let mut t = Track::default();
        let mut f = screen(0, 1, b"");
        let at = f.len() - 4;
        f[at..].copy_from_slice(&[0xFF; 4]);
        let got = t.take(f).unwrap();
        assert_eq!(term::parse_size(&got[18..22]), Some(LARGEST));
        let got = t.take(vec![term::SIZE, 0xFF, 0xFF, 24, 0]).unwrap();
        assert_eq!(term::parse_size(&got[1..]), Some((LARGEST.0, 24)));
        assert!(t.take(vec![term::SIZE, 1]).is_err());
    }

    #[test]
    fn frames_that_make_no_sense_end_the_stream() {
        for bad in [
            vec![],
            vec![term::SCREEN],
            vec![term::SCREEN, 1, 0, 0, 0],
            screen(0, 1, b"more than said"),
            vec![term::WAITING],
            vec![term::CLOSED],
            vec![99],
        ] {
            assert!(Track::default().take(bad.clone()).is_err(), "{bad:?}");
        }
        let mut t = Track::default();
        t.take(screen(2, 1, b"")).unwrap();
        assert!(t.take(output(b"abc")).is_err());
    }
}
