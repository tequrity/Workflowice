//! "This PC serves sync": commands for the "Settings → Sync" page and a watcher that starts the node when a profile
//! with serving enabled is opened and stops it gracefully when the profile closes. Desktop only: phones have no node.

use std::path::PathBuf;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::Notify;

use crate::error::AppResult;
use crate::hub::{self, Hub, HubStatus};
use crate::state::AppState;
use crate::sync::engine::PairView;
use crate::sync_runtime::{self, AppDb};

/// For the UI: serving state changed (started, stopped, port changed, error) — re-read `hub_status`.
pub const STATUS_EVENT: &str = "hub-status";
const TICK: Duration = Duration::from_secs(2);

#[derive(Default)]
pub struct HubRuntime {
    hub: Hub,
    wake: Notify,
}

pub fn start(app: AppHandle) {
    app.manage(HubRuntime::default());
    tauri::async_runtime::spawn(watch(app));
}

/// The app quits: the node lets go of its database before the process ends.
pub fn shutdown(app: &AppHandle) {
    let Some(rt) = app.try_state::<HubRuntime>() else {
        return;
    };
    let _ = tauri::async_runtime::block_on(async {
        tokio::time::timeout(Duration::from_secs(3), rt.hub.stop()).await
    });
}

fn rt(app: &AppHandle) -> tauri::State<'_, HubRuntime> {
    app.state::<HubRuntime>()
}

/// The open profile: database access and profile folder; `None` if it is locked.
fn profile(app: &AppHandle) -> Option<(AppDb, PathBuf)> {
    let dir = app.state::<AppState>().with(|s| Ok(s.dir.clone())).ok()?;
    Some((AppDb(app.clone()), dir))
}

fn open(app: &AppHandle) -> AppResult<(AppDb, PathBuf)> {
    profile(app).ok_or(crate::error::AppError::Locked)
}

async fn watch(app: AppHandle) {
    loop {
        let p = profile(&app);
        let changed = rt(&app)
            .hub
            .tick(p.as_ref().map(|(d, dir)| (d, dir.as_path())))
            .await;
        if changed {
            let _ = app.emit(STATUS_EVENT, ());
            // The PC itself is a client of its own node: sync right away instead of waiting for the next poll.
            sync_runtime::poke(&app);
        }
        let _ = tokio::time::timeout(TICK, rt(&app).wake.notified()).await;
    }
}

async fn done(app: &AppHandle) -> AppResult<HubStatus> {
    let _ = app.emit(STATUS_EVENT, ());
    sync_runtime::poke(app);
    hub_status(app.clone()).await
}

#[tauri::command]
pub async fn hub_status(app: AppHandle) -> AppResult<HubStatus> {
    let (d, dir) = open(&app)?;
    rt(&app).hub.status(&d, &dir).await
}

/// Enables serving (or changes the port if already enabled). `port` is a manual choice; `name` is this PC's name among
/// devices.
#[tauri::command]
pub async fn hub_enable(
    app: AppHandle,
    port: Option<u16>,
    name: Option<String>,
) -> AppResult<HubStatus> {
    let (d, dir) = open(&app)?;
    rt(&app).hub.enable(&d, &dir, port, name.as_deref()).await?;
    done(&app).await
}

#[tauri::command]
pub async fn hub_disable(app: AppHandle, wipe: bool) -> AppResult<HubStatus> {
    disable(&app, wipe).await?;
    done(&app).await
}

pub async fn disable(app: &AppHandle, wipe: bool) -> AppResult<()> {
    let (d, dir) = open(app)?;
    rt(app).hub.disable(&d, &dir, wipe).await
}

#[tauri::command]
pub async fn hub_reissue(app: AppHandle) -> AppResult<HubStatus> {
    let (d, dir) = open(&app)?;
    rt(&app).hub.reissue(&d, &dir).await?;
    done(&app).await
}

#[tauri::command]
pub async fn hub_set_addresses(app: AppHandle, addresses: Vec<String>) -> AppResult<HubStatus> {
    let (d, dir) = open(&app)?;
    rt(&app).hub.set_addresses(&d, &dir, &addresses).await?;
    done(&app).await
}

/// Manual port (`Some`) or automatic again (`None`).
#[tauri::command]
pub async fn hub_set_port(app: AppHandle, port: Option<u16>) -> AppResult<HubStatus> {
    let (d, dir) = open(&app)?;
    match port {
        Some(p) => rt(&app).hub.enable(&d, &dir, Some(p), None).await?,
        None => rt(&app).hub.set_port_auto(&d, &dir).await?,
    }
    done(&app).await
}

/// Serve the APK chosen by the user to phones: the core itself checks that it is Workflowice and takes the version
/// from the APK manifest.
#[tauri::command]
pub async fn hub_app_publish(app: AppHandle, path: PathBuf) -> AppResult<HubStatus> {
    let (d, dir) = open(&app)?;
    rt(&app).hub.publish_app(&d, &dir, &path).await?;
    done(&app).await
}

/// Stop serving the APK to phones.
#[tauri::command]
pub async fn hub_app_remove(app: AppHandle) -> AppResult<HubStatus> {
    let (_, dir) = open(&app)?;
    rt(&app).hub.remove_app(&dir).await?;
    done(&app).await
}

/// QR code (and the same string as text) for a new device, valid for 5 minutes.
#[tauri::command]
pub async fn hub_pair(app: AppHandle) -> AppResult<PairView> {
    pair(&app).await
}

pub async fn pair(app: &AppHandle) -> AppResult<PairView> {
    let (d, dir) = open(app)?;
    let (text, svg) = rt(app).hub.pair(&d, &dir).await?;
    let _ = app.emit(STATUS_EVENT, ());
    Ok(PairView { text, svg })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FirewallView {
    port: Option<u16>,
    #[serde(flatten)]
    hint: Option<hub::firewall::Hint>,
}

/// Firewall hint for the node port: what is running (ufw / firewalld / Windows) and commands to allow it only from
/// private networks and to undo that. The app changes nothing itself — the user runs the commands.
#[tauri::command]
pub async fn hub_firewall(app: AppHandle) -> AppResult<FirewallView> {
    let (d, dir) = open(&app)?;
    let port = rt(&app).hub.status(&d, &dir).await?.port;
    let hint = match port {
        Some(p) => Some(
            tauri::async_runtime::spawn_blocking(move || {
                hub::firewall::detect(p, hub::firewall::SYNC)
            })
            .await
            .map_err(|e| crate::error::AppError::Other(e.to_string().into()))?,
        ),
        None => None,
    };
    Ok(FirewallView { port, hint })
}
