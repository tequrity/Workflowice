//! Letting a device in. The person opens a window, a device knocks, both screens show the same four words, and the
//! person chooses a level. The page answers a request by the number the host gave it; it can't name a key, so it can't
//! let in anybody who hasn't knocked.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use tokio::sync::oneshot;
use workflowice_direct::remote::pairing::{
    Invitation, Mode, PairRequest, PairingOptions, PairingWindow, WINDOW,
};

use super::super::pair::{self, Intro};
use super::Running;
use super::core::lock;
use super::revoked;
use crate::error::{AppError, AppResult};
use crate::store::remote::{self as trust, Kind, Level};
use crate::tr;

/// What the page shows while a window is open.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PairingView {
    /// For the phone's camera.
    pub svg: Option<String>,
    /// The text of the QR, for a phone without a camera.
    pub text: Option<String>,
    /// For another computer: the address and the code to type there.
    pub address: Option<String>,
    pub code: Option<String>,
    /// When the window closes, Unix ms.
    pub until: i64,
    pub request: Option<RequestView>,
    /// Why nobody was let in: `expired`, `tooManyAttempts`, `refused`, `gone`, `kindChanged`, `revokedKey` (it now makes
    /// new keys: open a window again), `failed`.
    pub ended: Option<&'static str>,
}

/// A device that knows the secret and waits for the person's answer.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RequestView {
    pub id: String,
    /// What the device calls itself; nobody has checked it.
    pub name: String,
    pub kind: Kind,
    pub words: [&'static str; 4],
    /// The device has access already; the answer replaces it.
    pub known: bool,
}

struct Window {
    n: u64,
    view: PairingView,
    /// Takes the answer: the level, or `None` for "no".
    decide: Option<oneshot::Sender<Option<Level>>>,
    /// Dropped to close the window.
    _open: oneshot::Sender<()>,
}

#[derive(Default)]
pub struct Pairing {
    window: Mutex<(u64, Option<Window>)>,
}

impl Pairing {
    pub fn view(&self) -> Option<PairingView> {
        lock(&self.window).1.as_ref().map(|w| w.view.clone())
    }

    pub fn close(&self) {
        lock(&self.window).1 = None;
    }

    fn change(&self, n: u64, f: impl FnOnce(&mut Window)) {
        if let Some(w) = lock(&self.window).1.as_mut().filter(|w| w.n == n) {
            f(w);
        }
    }

    /// The person's answer to the request `id`. Good for one answer.
    pub fn answer(&self, id: &str, level: Option<Level>) -> AppResult<()> {
        let gone = || AppError::NotFound(tr!(WhatPairRequest));
        if level == Some(Level::None) {
            return Err(AppError::Invalid(tr!(RemoteNotAllowed)));
        }
        let mut w = lock(&self.window);
        let w = w.1.as_mut().ok_or_else(gone)?;
        if w.view.request.as_ref().is_none_or(|r| r.id != id) {
            return Err(gone());
        }
        let decide = w.decide.take().ok_or_else(gone)?;
        decide.send(level).map_err(|_| gone())
    }
}

/// Open a window; one that was open before is closed.
pub async fn open(run: &Arc<Running>, phone: bool, name: &str) -> AppResult<()> {
    let mode = if phone { Mode::Qr } else { Mode::Code };
    // This computer introduces itself, too.
    let me = Intro {
        kind: Kind::Computer,
        name: name.into(),
        confirm_key: None,
    };
    let addrs = (run.core.addrs)();
    let first = *addrs
        .first()
        .ok_or_else(|| AppError::Invalid(tr!(RemoteNoAddress)))?;
    let window = run
        .host
        .open_pairing(PairingOptions::new(mode, me.encode()))
        .await
        .map_err(|e| AppError::Other(e.to_string().into()))?;
    let mut view = PairingView {
        svg: None,
        text: None,
        address: None,
        code: None,
        until: crate::store::now_ms() + WINDOW.as_millis() as i64,
        request: None,
        ended: None,
    };
    match window.invitation() {
        // The transport names every address of this computer, those of its containers too; only some lead here.
        Invitation::Qr { host, secret, .. } => {
            let mine = Invitation::Qr {
                host: *host,
                addrs,
                secret: *secret,
            };
            let text = mine.qr_text().unwrap_or_default();
            view.svg = Some(crate::sync::link::qr_svg(&text)?);
            view.text = Some(text);
        }
        Invitation::Code { addr, code } => {
            view.address = Some(std::net::SocketAddr::new(first.ip(), addr.port()).to_string());
            view.code = Some(code.to_string());
        }
    }
    let (open, closed) = oneshot::channel();
    let n = {
        let mut w = lock(&run.pairing.window);
        w.0 += 1;
        w.1 = Some(Window {
            n: w.0,
            view,
            decide: None,
            _open: open,
        });
        w.0
    };
    (run.core.tell)();
    let run = Arc::downgrade(run);
    tokio::spawn(async move {
        let ended = tokio::select! {
            _ = closed => return,
            e = knock(&run, n, window, phone) => e,
        };
        if let Some(run) = run.upgrade() {
            match ended {
                Ok(()) => {
                    let mut w = lock(&run.pairing.window);
                    if w.1.as_ref().is_some_and(|w| w.n == n) {
                        w.1 = None;
                    }
                }
                Err(why) => run.pairing.change(n, |w| {
                    w.view.request = None;
                    w.decide = None;
                    w.view.ended = Some(why);
                }),
            }
            (run.core.tell)();
        }
    });
    Ok(())
}

/// Wait for a device and for the person, and let the device in.
async fn knock(
    run: &std::sync::Weak<Running>,
    n: u64,
    mut window: PairingWindow,
    phone: bool,
) -> Result<(), &'static str> {
    use workflowice_direct::remote::Error;
    let request = window.wait().await.map_err(|e| match e {
        Error::Expired => "expired",
        Error::TooManyAttempts => "tooManyAttempts",
        _ => "failed",
    })?;
    let core = run.upgrade().ok_or("failed")?.core.clone();
    let key = request.key().to_string();
    let intro = match Intro::parse(request.info()) {
        // The QR is for phones: a computer that got hold of one would skip confirming presence.
        Some(i) if !phone || i.kind == Kind::Phone => i,
        _ => {
            request.refuse();
            return Err("failed");
        }
    };
    let (known, out) = core
        .with(|s| {
            revoked::take(&*core.list, &s.conn, &core.flow.state().host)?;
            let confirm = intro.confirm_key.as_ref().map(|k| k.as_slice());
            Ok((
                trust::by_key(&s.conn, &key)?,
                trust::is_revoked(&s.conn, &key, confirm)?,
            ))
        })
        .map_err(|_| "failed")?;
    if out {
        // Nothing is granted: the device only learns that it needs new keys, and has to pair again with them.
        let told = async {
            request
                .approve()
                .await?
                .done(&pair::grant(Level::None))
                .await
        };
        let _ = tokio::time::timeout(WINDOW, told).await;
        return Err("revokedKey");
    }
    if known.as_ref().is_some_and(|d| d.kind != intro.kind) {
        request.refuse();
        return Err("kindChanged");
    }
    let (decide, decision) = oneshot::channel();
    let view = RequestView {
        id: uuid::Uuid::new_v4().simple().to_string(),
        name: intro.name.clone(),
        kind: intro.kind,
        words: request.words().list(),
        known: known.is_some(),
    };
    {
        let run = run.upgrade().ok_or("failed")?;
        run.pairing.change(n, |w| {
            w.view.request = Some(view);
            w.decide = Some(decide);
        });
    }
    (core.tell)();
    let level = tokio::select! {
        d = decision => d.ok().flatten(),
        () = request.gone() => return Err("gone"),
        () = tokio::time::sleep(WINDOW) => return Err("expired"),
    };
    let Some(level) = level else {
        request.refuse();
        return Err("refused");
    };
    admit(run, request, intro, level).await
}

async fn admit(
    run: &std::sync::Weak<Running>,
    request: PairRequest,
    intro: Intro,
    level: Level,
) -> Result<(), &'static str> {
    let approved = tokio::time::timeout(WINDOW, request.approve())
        .await
        .map_err(|_| "expired")?
        .map_err(|_| "gone")?;
    let run = run.upgrade().ok_or("failed")?;
    let key = approved.key;
    let stored = tokio::task::spawn_blocking(move || {
        let core = &run.core;
        let _work = core.begin().ok_or(AppError::Locked)?;
        let _access = lock(&core.access);
        let now = crate::store::now_ms();
        // Stored first: what isn't in the database has no access.
        let device = core.with(|s| {
            // It may have been revoked while the person was deciding.
            revoked::take(&*core.list, &s.conn, &core.flow.state().host)?;
            let d = trust::admit(
                &s.conn,
                &key.to_string(),
                &intro.name,
                intro.kind,
                level,
                intro.confirm_key.as_ref().map(|k| k.as_slice()),
                now,
            )?;
            trust::log(&s.conn, Some(d.id), &d.name, "paired", now)?;
            Ok(d)
        })?;
        // A session from before the new grant ends.
        run.host.remove(&key);
        core.gate.remove(&key);
        core.gate.set(key, device);
        run.host.add(key);
        AppResult::Ok(())
    })
    .await;
    match stored {
        Ok(Ok(())) => {}
        Ok(Err(e)) => {
            log::warn!("remote: a device was not let in: {}", e.log_line());
            return Err("failed");
        }
        Err(_) => return Err("failed"),
    }
    // The device may not hear it; then it pairs again.
    let _ = tokio::time::timeout(Duration::from_secs(15), approved.done(&pair::grant(level))).await;
    Ok(())
}
