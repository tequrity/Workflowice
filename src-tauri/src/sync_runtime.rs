//! Background sync: the loop that runs the sync rounds, and what the rest of the app needs from it. The commands of the
//! "Settings → Sync" page are in `sync_commands`.
//!
//! The loop lives while the app runs and does nothing while the profile is locked or sync isn't linked. Local changes
//! are sent about 2 s after an edit; the server announces remote ones over a live connection, and the loop also polls
//! once a minute in case that connection silently dropped.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use rusqlite::Connection;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::Notify;

use crate::crypto::SecretKey;
use crate::error::{AppError, AppResult};
use crate::files::FileStore;
use crate::state::AppState;
use crate::sync::engine::{self, Db};
use crate::sync::net::Net;
use crate::sync::outbox;

/// For the UI: the sync state changed.
pub const STATUS_EVENT: &str = "sync-status";
/// For the UI: remote changes arrived — the list of tables, to refresh the matching screens.
pub const CHANGED_EVENT: &str = "sync-changed";

const IDLE: Duration = Duration::from_secs(2);
/// Remote attachments are fetched in the background only on a PC; the phone fetches a file when the user opens it —
/// no extra mobile traffic or phone storage.
const PREFETCH: bool = cfg!(desktop);
const REPOLL: Duration = Duration::from_secs(60);
/// Linked to another PC: how often to ask it for a fresh address list.
const ADDRS_EVERY: Duration = Duration::from_secs(600);
/// Phone, app in the background: no requests to the server, only a check every half minute whether anything is left
/// unsent (a local database query).
const BG_IDLE: Duration = Duration::from_secs(30);

/// What to do on this loop iteration.
#[derive(Debug, PartialEq)]
enum Step {
    Idle(Duration),
    Round { pull: bool },
}

/// In the background (phone, app minimized) only local changes are sent, without asking for new ones: each request
/// wakes the phone's radio, which is the main battery drain. New data is fetched as soon as the app is opened.
fn next_step(background: bool, pending: i64, pull: bool, files_left: usize) -> Step {
    if background {
        return if pending > 0 {
            Step::Round { pull: false }
        } else {
            Step::Idle(BG_IDLE)
        };
    }
    if pending == 0 && !pull && files_left == 0 {
        Step::Idle(IDLE)
    } else {
        Step::Round { pull }
    }
}

/// The open profile as the sync engine sees it.
#[derive(Clone)]
pub struct AppDb(pub AppHandle);

impl Db for AppDb {
    fn with<T>(
        &self,
        f: impl FnOnce(&Connection, &FileStore, &SecretKey) -> AppResult<T>,
    ) -> AppResult<T> {
        self.0
            .state::<AppState>()
            .with(|s| f(&s.conn, &s.files, &s.key))
    }
}

/// What's happening now, for the status line in the settings.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// off | needsKey | syncing | ok | offline | error
    pub state: String,
    /// Composed when the state is shown, in the currently selected language.
    pub message: Option<crate::i18n::Text>,
    pub last_ok: Option<i64>,
    pub files_left: usize,
}

#[derive(Default)]
pub struct Runtime {
    wake: Notify,
    pull_now: AtomicBool,
    background: AtomicBool,
    status: Mutex<Status>,
}

impl Runtime {
    pub fn poke(&self) {
        self.pull_now.store(true, Ordering::Relaxed);
        self.wake.notify_one();
    }

    pub fn status(&self) -> Status {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }

    fn set(&self, app: &AppHandle, f: impl FnOnce(&mut Status)) {
        let snapshot = {
            let Ok(mut g) = self.status.lock() else {
                return;
            };
            let before = g.clone();
            f(&mut g);
            (*g != before).then(|| g.clone())
        };
        if let Some(s) = snapshot {
            let _ = app.emit(STATUS_EVENT, s);
        }
    }

    async fn sleep(&self, d: Duration) {
        let _ = tokio::time::timeout(d, self.wake.notified()).await;
    }
}

/// Phone: the app was minimized (`true`) or reopened (`false`), from Android onPause / onResume events.
pub fn set_background(app: &AppHandle, background: bool) {
    let rt = runtime(app);
    rt.background.store(background, Ordering::Relaxed);
    if background {
        rt.wake.notify_one(); // close the live connection right away
    } else {
        rt.poke(); // fetch new data and reconnect right away
    }
}

pub fn start(app: AppHandle) {
    app.manage(Runtime::default());
    tauri::async_runtime::spawn(run(app));
}

async fn run(app: AppHandle) {
    let db = AppDb(app.clone());
    let rt = || app.state::<Runtime>();
    let mut last_pull: Option<Instant> = None;
    let mut live: Option<(String, tauri::async_runtime::JoinHandle<()>)> = None;
    let mut fails: u32 = 0;
    let mut files_left = 0usize;
    let mut last_addrs: Option<Instant> = None;
    loop {
        let conf = db.with(|c, _, _| engine::load(c)).ok().flatten();
        let Some(conf) = conf else {
            if let Some((_, h)) = live.take() {
                h.abort();
            }
            last_pull = None;
            rt().set(&app, |s| {
                *s = Status {
                    state: "off".into(),
                    ..Default::default()
                }
            });
            rt().sleep(Duration::from_secs(5)).await;
            continue;
        };
        if conf.key.is_none() {
            rt().set(&app, |s| {
                s.state = "needsKey".into();
                s.message = None;
            });
            rt().sleep(Duration::from_secs(5)).await;
            continue;
        }
        // Live connection: the server says when something new appears. Not used in the background.
        let background = rt().background.load(Ordering::Relaxed);
        // If the source address or root changed (PC node port, reissue), the live connection reconnects.
        let tag = format!(
            "{}/{}/{}/{}",
            conf.vault,
            conf.token,
            conf.server.h,
            conf.server.a.join(","),
        ) + &crate::sync_direct::address(&conf.vault)
            .map(|a| a.to_string())
            .unwrap_or_default();
        if background {
            if let Some((_, h)) = live.take() {
                h.abort();
            }
        } else if live.as_ref().map(|l| &l.0) != Some(&tag) {
            if let Some((_, h)) = live.take() {
                h.abort();
            }
            if let Ok(n) = engine::net(&conf) {
                let a = app.clone();
                live = Some((
                    tag,
                    tauri::async_runtime::spawn(async move {
                        loop {
                            let _ = n.events(|_| a.state::<Runtime>().poke()).await;
                            tokio::time::sleep(Duration::from_secs(15)).await;
                        }
                    }),
                ));
            }
        }
        let pending = db.with(|c, _, _| outbox::pending_count(c)).unwrap_or(0);
        let pull = !background
            && (rt().pull_now.swap(false, Ordering::Relaxed)
                || last_pull.is_none_or(|t| t.elapsed() > REPOLL)
                || fails > 0);
        let pull = match next_step(background, pending, pull, files_left) {
            Step::Idle(d) => {
                rt().sleep(d).await;
                continue;
            }
            Step::Round { pull } => pull,
        };
        rt().set(&app, |s| s.state = "syncing".into());
        if let Ok(n) = Net::new(&conf.server, Some(conf.token.clone())) {
            crate::sync_direct::ensure(&db, &conf, &n).await;
        }
        match engine::round(&db, &conf, pull, PREFETCH).await {
            Ok(r) => {
                fails = 0;
                files_left = r.files_left;
                if pull {
                    last_pull = Some(Instant::now());
                }
                if !r.tables.is_empty() {
                    let _ = app.emit(CHANGED_EVENT, r.tables.iter().collect::<Vec<_>>());
                }
                if !background && last_addrs.is_none_or(|t| t.elapsed() > ADDRS_EVERY) {
                    last_addrs = Some(Instant::now());
                    if let Err(e) = engine::refresh_addresses(&db, &conf).await {
                        log::info!("sync: PC addresses not updated: {}", e.log_line());
                    }
                }
                rt().set(&app, |s| {
                    *s = Status {
                        state: "ok".into(),
                        message: None,
                        last_ok: Some(crate::store::now_ms()),
                        files_left: r.files_left,
                    };
                });
                rt().sleep(if files_left > 0 { REPOLL } else { IDLE }).await;
            }
            Err(e) => {
                fails = fails.saturating_add(1);
                let offline = matches!(e, AppError::Offline(_));
                if !offline
                    && !(matches!(e, AppError::Conflict(_))
                        && e.is(crate::i18n::Msg::SyncReconnected))
                {
                    log::warn!("sync: {}", e.log_line());
                }
                rt().set(&app, |s| {
                    s.state = if offline { "offline" } else { "error" }.into();
                    s.message = Some(e.to_text());
                });
                // The longer it fails, the less often it retries: 5 s, 10, 20, 40, then every minute.
                let wait = Duration::from_secs(5u64.saturating_mul(1 << fails.min(4)).min(60));
                rt().sleep(wait).await;
            }
        }
    }
}

pub fn runtime<'a>(app: &'a AppHandle) -> State<'a, Runtime> {
    app.state::<Runtime>()
}

/// Sync now (the PC node just started or changed its port).
pub fn poke(app: &AppHandle) {
    if let Some(r) = app.try_state::<Runtime>() {
        r.poke();
    }
}

/// The attachment is needed now: if it isn't on this device yet, fetch it from the sync server. Without sync or network
/// this silently does nothing (the caller then reports a missing file).
pub async fn ensure_local(app: &AppHandle, id: &str) {
    if let Err(e) = engine::ensure_file(&AppDb(app.clone()), id).await
        && !matches!(e, AppError::Offline(_) | AppError::Locked)
    {
        log::warn!("attachment {id} not downloaded: {}", e.log_line());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_the_foreground_sync_runs_when_there_is_something_to_send_or_to_fetch() {
        assert_eq!(next_step(false, 0, false, 0), Step::Idle(IDLE));
        assert_eq!(next_step(false, 3, false, 0), Step::Round { pull: false });
        assert_eq!(next_step(false, 0, true, 0), Step::Round { pull: true });
        assert_eq!(next_step(false, 0, false, 2), Step::Round { pull: false });
    }

    #[test]
    fn in_the_background_the_phone_only_sends_its_own_and_never_asks_the_server() {
        assert_eq!(
            next_step(true, 2, true, 0),
            Step::Round { pull: false },
            "push what was typed before minimizing"
        );
        assert_eq!(
            next_step(true, 0, true, 5),
            Step::Idle(BG_IDLE),
            "nothing of our own — stay quiet until reopened"
        );
        assert!(BG_IDLE >= Duration::from_secs(30));
    }
}
