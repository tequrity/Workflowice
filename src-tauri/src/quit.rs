//! Quitting with unfinished work: if the user has a task timer running, the app first asks "really quit?", so leaving a
//! timer running is a deliberate choice. A repeated "Quit" while the question is open quits immediately: the app can
//! always be closed, even if the window is unresponsive.

use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{AppHandle, Emitter, Manager};

use crate::state::AppState;
use crate::store::tasks;

static ASKING: AtomicBool = AtomicBool::new(false);

/// Tasks (id, title) worth asking about. If the profile is locked, there are none.
fn running(app: &AppHandle) -> Vec<serde_json::Value> {
    app.state::<AppState>()
        .with(|s| tasks::running_person(&s.conn))
        .map(|v| {
            v.into_iter()
                .map(|t| serde_json::json!({ "id": t.id, "title": t.title }))
                .collect()
        })
        .unwrap_or_default()
}

/// "Quit" from the tray or closing the window (when it does not hide to the tray).
pub fn request(app: &AppHandle) {
    let titles = running(app);
    if titles.is_empty() || ASKING.swap(true, Ordering::SeqCst) {
        now(app);
        return;
    }
    crate::window::show_main(app);
    if app.emit("quit-requested", titles).is_err() {
        now(app);
    }
}

pub fn now(app: &AppHandle) {
    app.state::<AppState>().lock();
    app.exit(0);
}

pub fn cancel() {
    ASKING.store(false, Ordering::SeqCst);
}
