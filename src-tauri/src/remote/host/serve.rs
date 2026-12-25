//! The doors: requests, events, terminals and uploads of admitted devices. Each one asks the gate first, and again
//! where time passes: before work begins on its thread, for every piece of input, before every frame that goes out.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tokio::sync::{OwnedSemaphorePermit, mpsc};
use workflowice_direct::remote::Peer;
use workflowice_direct::remote::frame::{FrameRx, FrameTx, MAX_EVENT, MAX_TERMINAL, UploadRx};
use workflowice_direct::remote::host::Handler;

use super::super::wire::{
    self, Answer, Attach, Code, Event, Fault, Happened, Need, Op, Reply, term,
};
use super::core::Core;
use super::dispatch;
use super::gate::{Moment, Seat, Who};
use crate::flow::caller::Caller;
use crate::flow::events::{EventSink, FlowEvent, StatusKind};
use crate::flow::pty::{Frame, Mark};
use crate::state::AppState;

/// How long a request waits for a place among the others of its device.
const QUEUE: Duration = Duration::from_secs(5);
/// Pieces of terminal output on their way to one viewer. While they wait, the channel keeps the rest for it.
const OUT_QUEUE: usize = 8;
const EVENT_QUEUE: usize = 256;
/// An agent's notification is a line; more isn't sent.
const NOTICE: usize = 2000;

pub struct Service(pub Arc<Core>);

/// How much an operation costs its device: those that start programs or read a lot cost more.
fn cost(op: &Op) -> f64 {
    match op {
        Op::Search { .. } => 10.0,
        Op::Git { remotes: true, .. } => 10.0,
        Op::Diff { .. } | Op::Git { .. } | Op::Usage { .. } | Op::Conversation { .. } => 3.0,
        _ => 1.0,
    }
}

fn reply(r: Result<Answer, Fault>) -> Vec<u8> {
    let b = wire::encode(&match r {
        Ok(a) => Reply::Ok(a),
        Err(f) => Reply::Fault(f),
    });
    if b.len() > workflowice_direct::remote::frame::MAX_ANSWER {
        return wire::encode(&Reply::Fault(Code::TooLarge.into()));
    }
    b
}

impl Service {
    fn check(&self, peer: &Peer, need: Need) -> Result<Who, Code> {
        self.0.gate.check(peer, need, Moment::now())
    }

    /// Work on a blocking thread. `seat` is given back when the work is over, not when the device leaves. The device
    /// is checked once more right before.
    async fn work<T: Send + 'static>(
        &self,
        peer: &Peer,
        need: Need,
        seat: Option<Arc<OwnedSemaphorePermit>>,
        f: impl FnOnce(&Core) -> Result<T, Fault> + Send + 'static,
    ) -> Result<T, Fault> {
        let (core, peer) = (self.0.clone(), peer.clone());
        tokio::task::spawn_blocking(move || {
            let _seat = seat;
            let _work = core.begin().ok_or(Code::Locked)?;
            core.gate.check(&peer, need, Moment::now())?;
            // Long work may outlast the lock of the profile and must not meet the next one.
            AppState::only_for(&core.profile, || f(&core))
        })
        .await
        .unwrap_or(Err(Code::Failed.into()))
    }

    /// Refusals are worth a line in the log: a device tries what it may not.
    fn refused(&self, peer: &Peer, code: Code) -> Fault {
        if code == Code::NotAllowed
            && let Ok(who) = self.check(peer, Need::Session)
        {
            self.0.log(who.id, &who.name, "refused");
        }
        code.into()
    }

    async fn answer(&self, peer: &Peer, request: &[u8]) -> Result<Answer, Fault> {
        let op = wire::parse_op(request)?;
        let now = Moment::now();
        if !self.0.gate.pay(&peer.key, cost(&op), now) {
            // No access and too many requests look the same to the bucket.
            self.check(peer, Need::Session)?;
            return Err(Code::Busy.into());
        }
        let need = op.needs();
        let who = self.check(peer, need).map_err(|c| self.refused(peer, c))?;
        match &op {
            Op::Status {} => {
                let confirmed = self.check(peer, Need::View).is_ok();
                return Ok(Answer::Status {
                    level: who.level,
                    confirm: !confirmed,
                    addrs: if confirmed { (self.0.addrs)() } else { vec![] },
                });
            }
            Op::Challenge {} => {
                let nonce = self.0.gate.challenge(peer, now)?;
                return Ok(Answer::Challenge {
                    nonce: data_encoding::BASE64.encode(&nonce),
                });
            }
            Op::Confirm { signature } => {
                let sig = data_encoding::BASE64
                    .decode(signature.as_bytes())
                    .map_err(|_| Code::BadConfirmation)?;
                let r = self.0.gate.confirm(peer, &self.0.me, &sig, now);
                let what = if r.is_ok() {
                    "confirmed"
                } else {
                    "notConfirmed"
                };
                self.0.log(who.id, &who.name, what);
                return r.map(|()| Answer::Done {}).map_err(Fault::from);
            }
            _ => {}
        }
        let seat = self.seat(peer).await?;
        if op.by_person() {
            self.0.gate.acted(peer, now);
        }
        if let Some(what) = dispatch::log_word(&op) {
            self.0.log(who.id, &who.name, what);
        }
        let of = peer.clone();
        self.work(peer, need, Some(seat), move |core| {
            dispatch::run(core, op, &|| {
                core.gate.check(&of, need, Moment::now()).map(|_| ())
            })
        })
        .await
    }

    async fn seat(&self, peer: &Peer) -> Result<Arc<OwnedSemaphorePermit>, Code> {
        let until = tokio::time::Instant::now() + QUEUE;
        loop {
            match self.0.gate.seat(&peer.key, Seat::Op) {
                Err(Code::Busy) if tokio::time::Instant::now() < until => {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
                r => return r.map(Arc::new),
            }
        }
    }

    async fn take(&self, peer: &Peer, open: &[u8], mut body: UploadRx) -> Result<Answer, Fault> {
        let up = wire::parse_upload(open)?;
        let now = Moment::now();
        if !self.0.gate.pay(&peer.key, 5.0, now) {
            self.check(peer, Need::Session)?;
            return Err(Code::Busy.into());
        }
        let who = self
            .check(peer, Need::Control)
            .map_err(|c| self.refused(peer, c))?;
        let seat = Arc::new(self.0.gate.seat(&peer.key, Seat::Upload)?);
        self.0.gate.acted(peer, now);
        self.0.log(who.id, &who.name, "upload");
        let size = body.size();
        let (first, seat2) = (up.clone(), seat.clone());
        self.work(peer, Need::Control, Some(seat2), move |core| {
            dispatch::may_upload(core, &first, size)
        })
        .await?;
        let read = async {
            let mut bytes = Vec::new();
            loop {
                match body.next().await {
                    Ok(Some(piece)) => bytes.extend_from_slice(&piece),
                    Ok(None) => return Ok(bytes),
                    Err(_) => return Err(Code::Failed),
                }
            }
        };
        let bytes = tokio::select! {
            biased;
            () = self.0.gate.lost(peer, Need::Control) => {
                return Err(self.check(peer, Need::Control).err().unwrap_or(Code::NoAccess).into());
            }
            b = read => b?,
        };
        self.work(peer, Need::Control, Some(seat), move |core| {
            dispatch::take_upload(core, up, bytes)
        })
        .await
    }

    /// Output of a channel to one viewer, and the viewer's input. Ends as soon as the device may no longer look.
    async fn show(
        &self,
        peer: &Peer,
        open: &[u8],
        mut input: FrameRx,
        out: &mut FrameTx,
    ) -> Result<(), Code> {
        let Attach { channel, seen } = wire::parse_attach(open)?;
        if !self.0.gate.pay(&peer.key, 2.0, Moment::now()) {
            return Err(Code::Busy);
        }
        let who = self.check(peer, Need::View)?;
        let seat = Arc::new(self.0.gate.seat(&peer.key, Seat::Terminal)?);
        self.0.log(who.id, &who.name, "terminal");
        let (tx, mut rx) = mpsc::channel::<Vec<u8>>(OUT_QUEUE);
        let refusals = tx.clone();
        let uid = channel.clone();
        let attached = self
            .work(peer, Need::View, Some(seat.clone()), move |core| {
                let id = core.flow.channel_by_uid(&uid)?.id;
                let seen = seen.map(|s| Mark {
                    epoch: s.epoch,
                    end: s.end,
                });
                let n = core.flow.attach_remote(id, seen, move |f| {
                    frames(f, |b| tx.blocking_send(b).is_ok())
                })?;
                Ok(Attached {
                    core: core.flow.clone(),
                    id,
                    n,
                })
            })
            .await
            .map_err(|f| f.code)?;

        let output = async {
            while let Some(b) = rx.recv().await {
                if self.check(peer, Need::View).is_err() || out.send(&b).await.is_err() {
                    return;
                }
                if b.first() == Some(&term::END) {
                    return;
                }
            }
        };
        let typed = async {
            // An error or the end of the stream: the viewer has left.
            while let Ok(Some(frame)) = input.next().await {
                match self.typed(peer, &channel, attached.id, &seat, frame).await {
                    Ok(()) => {}
                    Err(Code::NotAllowed) => {
                        let _ = refusals.try_send(vec![term::REFUSED]);
                    }
                    Err(_) => return,
                }
            }
        };
        tokio::select! {
            biased;
            () = self.0.gate.lost(peer, Need::View) => {}
            () = output => {}
            () = typed => {}
        }
        Ok(())
    }

    /// One piece of input. The channel is looked up again: its number may belong to another one by now.
    async fn typed(
        &self,
        peer: &Peer,
        uid: &str,
        id: i64,
        seat: &Arc<OwnedSemaphorePermit>,
        frame: Vec<u8>,
    ) -> Result<(), Code> {
        self.check(peer, Need::Control)?;
        // Too fast: it waits instead of being lost.
        while !self.0.gate.pay(&peer.key, 0.25, Moment::now()) {
            self.check(peer, Need::Control)?;
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let (kind, rest) = frame.split_first().ok_or(Code::Malformed)?;
        let new_size = match *kind {
            term::INPUT => {
                self.0.gate.acted(peer, Moment::now());
                None
            }
            // Not a sign that anybody is there.
            term::REPLY => None,
            term::RESIZE => Some(term::parse_size(rest).ok_or(Code::Malformed)?),
            _ => return Err(Code::Malformed),
        };
        let (uid, bytes) = (uid.to_string(), rest.to_vec());
        self.work(peer, Need::Control, Some(seat.clone()), move |core| {
            if core.flow.channel_by_uid(&uid)?.id != id {
                return Err(Code::NotFound.into());
            }
            // The program may have ended: its last screen can still be looked at.
            let _ = match new_size {
                Some((c, r)) => {
                    let (c, r) = dispatch::size(c, r);
                    core.flow.resize(id, Caller::Remote, c, r).map(|_| ())
                }
                None => core.flow.input(id, Caller::Remote, &bytes),
            };
            Ok(())
        })
        .await
        .map_err(|f| f.code)
    }

    async fn watch(&self, peer: &Peer, open: &[u8], out: &mut FrameTx) -> Result<(), Code> {
        wire::parse_watch(open)?;
        if !self.0.gate.pay(&peer.key, 2.0, Moment::now()) {
            return Err(Code::Busy);
        }
        let mut level = self.check(peer, Need::View)?.level;
        let mut changed = self.0.gate.subscribe();
        let (tx, mut rx) = mpsc::channel(EVENT_QUEUE);
        let outbox = Arc::new(Outbox {
            tx,
            lost: AtomicBool::new(false),
        });
        let _subscribed = Subscribed {
            n: self.0.flow.events().subscribe(outbox.clone()),
            core: self.0.clone(),
        };
        let send = async {
            // Whatever happened until now wasn't heard.
            push(out, &Event::Reload {}).await?;
            loop {
                let event = tokio::select! {
                    e = rx.recv() => e,
                    _ = changed.changed() => None,
                };
                let now = self.check(peer, Need::View)?.level;
                if now != level {
                    level = now;
                    push(out, &Event::Level { level }).await?;
                }
                if outbox.lost.swap(false, Ordering::AcqRel) {
                    push(out, &Event::Reload {}).await?;
                }
                if let Some(e) = event {
                    push(out, &e).await?;
                }
            }
        };
        tokio::select! {
            biased;
            () = self.0.gate.lost(peer, Need::View) => Err(Code::NoAccess),
            r = send => r,
        }
    }
}

async fn push(out: &mut FrameTx, e: &Event) -> Result<(), Code> {
    let mut b = wire::encode(e);
    if b.len() > MAX_EVENT {
        b = wire::encode(&match e {
            Event::OwnAgent {
                channel,
                conversation,
                ..
            } => Event::OwnAgent {
                channel: channel.clone(),
                conversation: conversation.clone(),
                event: None,
            },
            _ => Event::Reload {},
        });
    }
    out.send(&b).await.map_err(|_| Code::Failed)
}

/// Pieces of a frame as they go over the wire; `false` once one could not be sent.
fn frames(f: Frame, mut send: impl FnMut(Vec<u8>) -> bool) -> bool {
    let (mut head, bytes) = match f {
        Frame::Screen(b) => {
            let len = u32::try_from(b.len()).unwrap_or(u32::MAX).to_le_bytes();
            ([&[term::SCREEN], len.as_slice()].concat(), b)
        }
        Frame::Output(b) => (vec![term::OUTPUT], b),
        Frame::Size(c, r) => {
            return send([&[term::SIZE], term::size(c, r).as_slice()].concat());
        }
        Frame::End => return send(vec![term::END]),
    };
    bytes.chunks(MAX_TERMINAL - 8).all(|c| {
        let ok = send([head.as_slice(), c].concat());
        // Only the first piece begins the screen.
        head = vec![term::OUTPUT];
        ok
    })
}

/// A viewer of a channel; it leaves when this is dropped, however the stream ends.
struct Attached {
    core: crate::flow_service::Flow,
    id: i64,
    n: u64,
}

impl Drop for Attached {
    fn drop(&mut self) {
        self.core.detach(self.id, Some(self.n));
    }
}

struct Subscribed {
    n: u64,
    core: Arc<Core>,
}

impl Drop for Subscribed {
    fn drop(&mut self) {
        self.core.flow.events().unsubscribe(self.n);
    }
}

/// Events on their way to one device. A slow device loses some and is told to read everything again.
struct Outbox {
    tx: mpsc::Sender<Event>,
    lost: AtomicBool,
}

impl EventSink for Outbox {
    fn emit(&self, event: &FlowEvent) {
        let e = match event {
            FlowEvent::Status(s) => Event::Channel {
                channel: s.uid.clone(),
                what: match s.kind {
                    StatusKind::Start => Happened::Start,
                    StatusKind::Exit => Happened::Exit,
                    StatusKind::Unread => Happened::Unread,
                    StatusKind::Waiting => Happened::Waiting,
                    StatusKind::Seen => Happened::Seen,
                },
                code: s.code,
                message: s
                    .message
                    .as_deref()
                    .map(|m| wire::fitting(m, NOTICE).to_string()),
            },
            FlowEvent::Channels(_) => Event::Channels {},
            FlowEvent::OwnAgent(e) => Event::OwnAgent {
                channel: e.uid.clone(),
                conversation: e.conversation.clone(),
                event: Some(e.event.clone()),
            },
        };
        if self.tx.try_send(e).is_err() {
            self.lost.store(true, Ordering::Release);
        }
    }
}

impl Handler for Service {
    async fn request(&self, peer: Peer, request: Vec<u8>) -> Vec<u8> {
        reply(self.answer(&peer, &request).await)
    }

    async fn events(&self, peer: Peer, open: Vec<u8>, mut out: FrameTx) {
        let _ = self.watch(&peer, &open, &mut out).await;
    }

    async fn terminal(&self, peer: Peer, open: Vec<u8>, input: FrameRx, mut out: FrameTx) {
        if let Err(Code::NotFound) = self.show(&peer, &open, input, &mut out).await {
            let _ = out.send(&[term::END]).await;
        }
    }

    async fn upload(&self, peer: Peer, open: Vec<u8>, body: UploadRx) -> Vec<u8> {
        reply(self.take(&peer, &open, body).await)
    }

    fn connected(&self, peer: &Peer) {
        self.0.gate.connected(peer);
        if let Ok(who) = self.check(peer, Need::Session) {
            self.0.log(who.id, &who.name, "connected");
        }
        (self.0.tell)();
    }

    fn disconnected(&self, peer: &Peer) {
        self.0.gate.disconnected(peer.conn);
        (self.0.tell)();
    }
}
