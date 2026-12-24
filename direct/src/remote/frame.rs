//! Framing inside a stream: the first byte names the kind of the stream, then come frames — a length (4 bytes, big
//! endian) and that many bytes. Every kind has its own small limits, so a length is refused before anything is
//! allocated for it.

use super::{Error, Result, reset};
use iroh::endpoint::{RecvStream, SendStream};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::time::{Instant, timeout, timeout_at};

/// The opening frame of events, a terminal and an upload: what is being opened.
pub const MAX_OPEN: usize = 16 << 10;
pub const MAX_REQUEST: usize = 256 << 10;
/// An answer to a request or an upload. Longer things are read in pages.
pub const MAX_ANSWER: usize = 1 << 20;
pub const MAX_EVENT: usize = 64 << 10;
/// A piece of terminal output or input.
pub const MAX_TERMINAL: usize = 32 << 10;
/// A piece of an uploaded file.
pub const MAX_CHUNK: usize = 64 << 10;

const HEADER: usize = 4;
const READ: usize = 8 << 10;

/// What a stream is for. Streams are opened only by the client.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    /// Answered by the transport itself: the host is there and lets this device in.
    Ping = 0,
    /// One request, one answer.
    Request = 1,
    /// An opening frame, then frames from the host for as long as both want.
    Events = 2,
    /// An opening frame, then output one way and input the other.
    Terminal = 3,
    /// The declared size with an opening frame, then the pieces, then one answer.
    Upload = 4,
}

impl Kind {
    pub fn parse(b: u8) -> Result<Self> {
        Ok(match b {
            0 => Self::Ping,
            1 => Self::Request,
            2 => Self::Events,
            3 => Self::Terminal,
            4 => Self::Upload,
            _ => return Err(Error::Protocol("unknown kind of stream")),
        })
    }

    /// The largest first frame.
    pub fn max_first(self) -> usize {
        match self {
            Self::Ping => 0,
            Self::Request => MAX_REQUEST,
            Self::Events | Self::Terminal => MAX_OPEN,
            Self::Upload => MAX_OPEN + 8,
        }
    }

    /// The largest later frame from the client.
    pub fn max_in(self) -> usize {
        match self {
            Self::Ping | Self::Request | Self::Events => 0,
            Self::Terminal => MAX_TERMINAL,
            Self::Upload => MAX_CHUNK,
        }
    }

    /// The largest frame from the host.
    pub fn max_out(self) -> usize {
        match self {
            Self::Ping => 0,
            Self::Request | Self::Upload => MAX_ANSWER,
            Self::Events => MAX_EVENT,
            Self::Terminal => MAX_TERMINAL,
        }
    }
}

/// The frame at the start of `buf`: `None` — not all of it is there yet. The frame takes `4 + len` bytes of `buf`.
pub fn decode(buf: &[u8], max: usize) -> Result<Option<&[u8]>> {
    let Some((head, rest)) = buf.split_first_chunk::<HEADER>() else {
        return Ok(None);
    };
    let len = u32::from_be_bytes(*head) as usize;
    if len > max {
        return Err(Error::TooLarge);
    }
    Ok(rest.get(..len))
}

/// A frame ready to be sent.
pub fn encode(payload: &[u8], max: usize) -> Result<Vec<u8>> {
    if payload.len() > max {
        return Err(Error::TooLarge);
    }
    let len = u32::try_from(payload.len()).map_err(|_| Error::TooLarge)?;
    Ok([len.to_be_bytes().as_slice(), payload].concat())
}

/// The first frame of an upload: the declared size and what the caller says about the file.
pub fn parse_upload(first: &[u8]) -> Result<(u64, &[u8])> {
    let (size, open) = first
        .split_first_chunk::<8>()
        .ok_or(Error::Protocol("an upload without a size"))?;
    Ok((u64::from_be_bytes(*size), open))
}

/// Set once a device is removed: frames that had already arrived are not handed out any more.
pub(crate) type Cut = Arc<AtomicBool>;

/// Reads frames. `next` is cancel safe: it may be one branch of a `select!`.
pub struct FrameRx {
    recv: RecvStream,
    buf: Vec<u8>,
    max: usize,
    /// How long one frame may take from its first byte to its last.
    whole: Duration,
    /// How long the stream may be silent between frames; `None` — for as long as the connection lives.
    pub(crate) gap: Option<Duration>,
    waiting_since: Option<Instant>,
    failed: Option<Error>,
    cut: Cut,
}

impl FrameRx {
    pub(crate) fn new(recv: RecvStream, max: usize, whole: Duration, cut: Cut) -> Self {
        Self {
            recv,
            buf: Vec::new(),
            max,
            whole,
            gap: None,
            waiting_since: None,
            failed: None,
            cut,
        }
    }

    pub(crate) fn set_max(&mut self, max: usize) {
        self.max = max;
    }

    /// The first byte of a stream.
    pub(crate) async fn kind(&mut self) -> Result<Kind> {
        let mut b = [0u8; 1];
        match self.recv.read(&mut b).await {
            Ok(Some(_)) => Kind::parse(b[0]),
            Ok(None) => Err(Error::Truncated),
            Err(_) => Err(Error::Closed),
        }
    }

    /// Tell the other side to stop sending.
    pub(crate) fn stop(&mut self, code: u32) {
        let _ = self.recv.stop(code.into());
    }

    /// The next frame; `None` — the other side ended the stream between two frames. An error is final.
    pub async fn next(&mut self) -> Result<Option<Vec<u8>>> {
        if let Some(e) = &self.failed {
            return Err(e.clone());
        }
        let r = self.read().await;
        if let Err(e) = &r {
            self.failed = Some(e.clone());
            let code = match e {
                Error::TooLarge => reset::TOO_LARGE,
                Error::Timeout => reset::STALLED,
                _ => reset::CUT,
            };
            let _ = self.recv.stop(code.into());
        }
        r
    }

    async fn read(&mut self) -> Result<Option<Vec<u8>>> {
        loop {
            if self.cut.load(Ordering::Acquire) {
                return Err(Error::Closed);
            }
            if let Some(frame) = decode(&self.buf, self.max)? {
                let frame = frame.to_vec();
                self.buf.drain(..HEADER + frame.len());
                self.waiting_since = None;
                return Ok(Some(frame));
            }
            let limit = if self.buf.is_empty() {
                self.gap
            } else {
                Some(self.whole)
            };
            let since = *self.waiting_since.get_or_insert_with(Instant::now);
            let mut piece = [0u8; READ];
            // `read` is cancel safe and `buf` grows only after it, so nothing is lost if `next` is dropped here.
            let read = self.recv.read(&mut piece);
            let n = match limit {
                Some(l) => timeout_at(since + l, read)
                    .await
                    .map_err(|_| Error::Timeout)?,
                None => read.await,
            };
            match n.map_err(|_| Error::Closed)? {
                Some(n) => {
                    if self.buf.is_empty() {
                        // The clock of a frame starts with its first byte, not with the silence before it.
                        self.waiting_since = None;
                    }
                    self.buf.extend_from_slice(&piece[..n]);
                }
                None if self.buf.is_empty() => return Ok(None),
                None => return Err(Error::Truncated),
            }
        }
    }
}

/// Writes frames. `send` waits until the other side takes the bytes: nothing piles up here for a slow reader, and one
/// that takes nothing for too long loses the stream. If `send` is dropped halfway, the stream is cut, not continued
/// from the middle of a frame.
pub struct FrameTx {
    send: SendStream,
    max: usize,
    stall: Duration,
    broken: bool,
    cut: Cut,
}

impl FrameTx {
    pub(crate) fn new(send: SendStream, max: usize, stall: Duration, cut: Cut) -> Self {
        Self {
            send,
            max,
            stall,
            broken: false,
            cut,
        }
    }

    pub(crate) fn set_max(&mut self, max: usize) {
        self.max = max;
    }

    /// The largest payload of one frame on this stream.
    pub fn max(&self) -> usize {
        self.max
    }

    pub async fn send(&mut self, payload: &[u8]) -> Result<()> {
        let frame = encode(payload, self.max)?;
        self.raw(&frame).await
    }

    pub(crate) async fn raw(&mut self, mut bytes: &[u8]) -> Result<()> {
        if self.broken || self.cut.load(Ordering::Acquire) {
            return Err(Error::Closed);
        }
        self.broken = true;
        while !bytes.is_empty() {
            match timeout(self.stall, self.send.write(bytes)).await {
                Ok(Ok(n)) => bytes = &bytes[n..],
                Ok(Err(_)) => return Err(Error::Closed),
                Err(_) => {
                    let _ = self.send.reset(reset::STALLED.into());
                    return Err(Error::Timeout);
                }
            }
        }
        self.broken = false;
        Ok(())
    }

    /// Resolves when the other side no longer reads this stream or is gone.
    pub async fn closed(&self) {
        let _ = self.send.stopped().await;
    }

    /// No more frames. Dropping does the same.
    pub fn finish(mut self) {
        let _ = self.send.finish();
    }

    pub(crate) fn refuse(mut self, code: u32) {
        let _ = self.send.reset(code.into());
    }
}

impl Drop for FrameTx {
    fn drop(&mut self) {
        if self.broken {
            let _ = self.send.reset(reset::CUT.into());
        }
    }
}

/// The body of an upload. Only `Ok(None)` means that the whole file has arrived: a caller that writes to a temporary
/// file puts it in place after that and never before.
pub struct UploadRx {
    rx: FrameRx,
    size: u64,
    left: u64,
}

impl UploadRx {
    pub(crate) fn new(rx: FrameRx, size: u64) -> Self {
        Self {
            rx,
            size,
            left: size,
        }
    }

    /// The size the client declared; no more than this is ever handed out.
    pub fn size(&self) -> u64 {
        self.size
    }

    pub async fn next(&mut self) -> Result<Option<Vec<u8>>> {
        match self.rx.next().await? {
            Some(piece) => {
                let n = piece.len() as u64;
                if n == 0 {
                    // Free of charge for the sender, work for us: an endless row of nothing is not an upload.
                    self.rx.failed = Some(Error::Protocol("an empty piece of an upload"));
                    return Err(Error::Protocol("an empty piece of an upload"));
                }
                if n > self.left {
                    self.rx.failed = Some(Error::TooLarge);
                    return Err(Error::TooLarge);
                }
                self.left -= n;
                Ok(Some(piece))
            }
            None if self.left == 0 => Ok(None),
            None => Err(Error::Truncated),
        }
    }
}
