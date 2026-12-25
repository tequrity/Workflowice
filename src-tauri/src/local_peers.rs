//! The app side of syncing the own agent's conversations between the person's own computers (`local::peers`): the
//! service for the open profile, its loop, and the commands of Settings → Own agent → Conversation sync.

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::Notify;

use crate::error::AppResult;
use crate::local::peers::{Hooks, Peers, View};
use crate::local_commands::LocalState;
use crate::sync_runtime::AppDb;

/// The window reloads the conversations it shows.
const CHANGED_EVENT: &str = "local-sync";
/// How often to look for the other computers and compare conversations.
const EVERY: Duration = Duration::from_secs(5);

static PEERS: OnceLock<Peers<AppDb>> = OnceLock::new();
static WAKE: OnceLock<Arc<Notify>> = OnceLock::new();

fn wake() -> &'static Arc<Notify> {
    WAKE.get_or_init(Default::default)
}

fn peers() -> Option<&'static Peers<AppDb>> {
    PEERS.get()
}

/// Start the service and its loop (once, at app start). It does nothing while the setting is off or no profile is open.
pub fn start(app: &AppHandle) {
    let a = app.clone();
    let b = app.clone();
    let hooks = Hooks {
        busy: Arc::new(move || a.state::<LocalState>().busy_conversations()),
        changed: Arc::new(move || {
            let _ = b.emit(CHANGED_EVENT, ());
        }),
        name: crate::datadir::hostname(),
    };
    let p = Peers::new(AppDb(app.clone()), hooks);
    if PEERS.set(p.clone()).is_err() {
        return;
    }
    tauri::async_runtime::spawn(async move {
        loop {
            p.tick().await;
            let _ = tokio::time::timeout(EVERY, wake().notified()).await;
        }
    });
}

/// Something changed here (a turn ended, a conversation was deleted): compare with the other computers now.
pub fn nudge() {
    wake().notify_one();
}

/// Conversations with a turn running on another of the person's computers.
pub fn busy_elsewhere() -> std::collections::HashSet<String> {
    peers().map(|p| p.busy_elsewhere()).unwrap_or_default()
}

fn service() -> AppResult<&'static Peers<AppDb>> {
    peers().ok_or_else(|| crate::error::AppError::Other("conversation sync is not started".into()))
}

#[tauri::command]
pub async fn local_peers() -> AppResult<View> {
    service()?.view().await
}

#[tauri::command]
pub async fn local_peers_on(on: bool) -> AppResult<View> {
    let p = service()?;
    p.set_on(on)?;
    p.tick().await;
    p.view().await
}

#[tauri::command]
pub async fn local_pair_start() -> AppResult<String> {
    service()?.pair_start().await
}

#[tauri::command]
pub async fn local_pair_cancel() -> AppResult<()> {
    service()?.pair_cancel();
    Ok(())
}

#[tauri::command]
pub async fn local_pair_join(code: String, address: Option<String>) -> AppResult<String> {
    let name = service()?.pair_join(&code, address.as_deref()).await?;
    nudge();
    Ok(name)
}

#[tauri::command]
pub async fn local_peer_forget(id: String) -> AppResult<()> {
    service()?.forget(&id).await
}

#[tauri::command]
pub async fn local_peer_allow(id: String) -> AppResult<()> {
    service()?.allow(&id).await?;
    nudge();
    Ok(())
}

#[tauri::command]
pub async fn local_peer_refuse(id: String) -> AppResult<()> {
    service()?.refuse(&id)
}

#[tauri::command]
pub async fn local_peer_address(id: String, address: String) -> AppResult<()> {
    service()?.set_addr(&id, &address)?;
    nudge();
    Ok(())
}
