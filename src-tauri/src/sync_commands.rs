//! Commands of the "Settings → Sync" page and of the phone app update. The background loop is in `sync_runtime`.

use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use crate::error::{AppError, AppResult};
use crate::github_update::{self, Github};
use crate::phone_open::PhoneOpen;
use crate::state::AppState;
use crate::sync::engine::{self, Db, PairView};
use crate::sync::net::{AppRelease, Device};
use crate::sync::outbox;
use crate::sync_runtime::{AppDb, Status, runtime};
use crate::tr;

/// Settings page: what sync is linked to, how many changes are waiting to be sent, what's happening now.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncView {
    connected: bool,
    server: Option<String>,
    addresses: Vec<String>,
    device: Option<String>,
    pending: i64,
    /// Source: `hub` when this PC serves itself, `pc` when linked to another PC, `null` for a server (or not linked).
    source: Option<String>,
    /// The profile turned out to be a copy from another installation and was unlinked from sync.
    copied: bool,
    /// The direct path (iroh); `None` while not linked.
    direct: Option<crate::sync_direct::View>,
    #[serde(flatten)]
    status: Status,
}

fn db(app: &AppHandle) -> AppDb {
    AppDb(app.clone())
}

/// Whether this PC serves sync itself: "Add device" and "Disable" then go through the node.
#[cfg(desktop)]
fn is_hub(app: &AppHandle) -> bool {
    db(app)
        .with(|c, _, _| engine::source(c))
        .ok()
        .flatten()
        .as_deref()
        == Some(engine::SOURCE_HUB)
}

#[tauri::command]
pub async fn sync_status(app: AppHandle) -> AppResult<SyncView> {
    let (conf, name, pending, source, copied) = db(&app).with(|c, _, _| {
        Ok((
            engine::load(c)?,
            outbox::meta(c, "name")?,
            outbox::pending_count(c)?,
            engine::source(c)?,
            crate::sync::install::is_copied(c)?,
        ))
    })?;
    let status = runtime(&app).status();
    let direct = match conf {
        Some(_) => Some(crate::sync_direct::view(&db(&app)).await?),
        None => None,
    };
    Ok(SyncView {
        direct,
        connected: conf.is_some(),
        server: conf.as_ref().map(|c| c.server.h.clone()),
        addresses: conf
            .as_ref()
            .map(|c| c.server.a.clone())
            .unwrap_or_default(),
        device: name,
        pending,
        source,
        copied,
        status,
    })
}

/// Turn the direct path on or off on this device; the next round starts or stops it.
#[tauri::command]
pub async fn sync_direct_set(app: AppHandle, on: bool) -> AppResult<()> {
    db(&app).with(|c, _, _| crate::sync_direct::set_on(c, on))?;
    runtime(&app).poke();
    Ok(())
}

/// "Got it" under the explanation about the unlinked profile copy.
#[tauri::command]
pub async fn sync_copied_dismiss(app: AppHandle) -> AppResult<()> {
    db(&app).with(|c, _, _| crate::sync::install::dismiss(c))
}

/// The default device name: the computer's name, or "Phone" on Android.
#[tauri::command]
pub async fn sync_default_name() -> String {
    let host = std::env::var("COMPUTERNAME")
        .ok()
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok());
    engine::default_device_name(cfg!(target_os = "android"), host.as_deref())
}

/// Where a connection string or QR leads, before connecting: on Android 17+ private addresses need a permission.
#[tauri::command]
pub async fn sync_link_addresses(text: String) -> AppResult<Vec<String>> {
    crate::sync::link::addresses(&text)
}

/// Links the device with a string from the server or from a QR. `false` means the recovery key is still needed.
#[tauri::command]
pub async fn sync_connect(
    app: AppHandle,
    text: String,
    name: String,
    recovery: Option<String>,
) -> AppResult<bool> {
    let done = engine::connect(
        &db(&app),
        &text,
        &name,
        recovery.as_deref(),
        crate::store::now_ms(),
    )
    .await?;
    runtime(&app).poke();
    Ok(done)
}

/// "Scan the QR again" when the PC is unreachable: takes the new addresses and port without adding a device; after a
/// certificate reissue, does a full relink to the same vault.
#[tauri::command]
pub async fn sync_rescan(app: AppHandle, text: String, name: String) -> AppResult<engine::Rescan> {
    let r = engine::rescan(&db(&app), &text, &name, crate::store::now_ms()).await?;
    runtime(&app).poke();
    Ok(r)
}

/// "Why unreachable": each link address separately.
#[tauri::command]
pub async fn sync_diagnose(app: AppHandle) -> AppResult<Vec<engine::Checked>> {
    engine::diagnose(&db(&app), Duration::from_secs(4)).await
}

#[tauri::command]
pub async fn sync_set_recovery(app: AppHandle, key: String) -> AppResult<()> {
    engine::set_recovery(&db(&app), &key).await?;
    runtime(&app).poke();
    Ok(())
}

/// "Add device": a QR (and the same string as text) for 5 minutes.
#[tauri::command]
pub async fn sync_pair(app: AppHandle) -> AppResult<PairView> {
    #[cfg(desktop)]
    if is_hub(&app) {
        return crate::hub_commands::pair(&app).await;
    }
    let (text, svg) = engine::pair(&db(&app)).await?;
    Ok(PairView { text, svg })
}

#[derive(Serialize)]
pub struct DevicesView {
    me: String,
    devices: Vec<Device>,
}

#[tauri::command]
pub async fn sync_devices(app: AppHandle) -> AppResult<DevicesView> {
    let (me, devices) = engine::devices(&db(&app)).await?;
    Ok(DevicesView { me, devices })
}

#[tauri::command]
pub async fn sync_revoke(app: AppHandle, id: String) -> AppResult<()> {
    engine::revoke(&db(&app), &id).await
}

#[tauri::command]
pub async fn sync_recovery_key(app: AppHandle) -> AppResult<String> {
    engine::recovery(&db(&app))
}

/// Disables sync on this device; `wipe` also wipes the data on the server for all devices.
#[tauri::command]
pub async fn sync_disconnect(app: AppHandle, wipe: bool) -> AppResult<()> {
    #[cfg(desktop)]
    if is_hub(&app) {
        crate::hub_commands::disable(&app, wipe).await?;
        runtime(&app).poke();
        return Ok(());
    }
    engine::disconnect(&db(&app), wipe).await?;
    runtime(&app).poke();
    Ok(())
}

#[tauri::command]
pub async fn sync_now(app: AppHandle) -> AppResult<()> {
    runtime(&app).poke();
    Ok(())
}

/// Phone: a newer app and where it is: on the sync server, or on GitHub if the server has nothing newer or doesn't
/// answer and the user allowed GitHub.
async fn find_apk(app: &AppHandle) -> AppResult<Option<(AppRelease, Option<Github>)>> {
    let current = app.package_info().version.to_string();
    let db = AppDb(app.clone());
    let own = engine::android_update(&db, &current).await;
    if let Ok(Some(rel)) = own {
        return Ok(Some((rel, None)));
    }
    let Some(g) = db.with(|c, _, _| github_update::source(c))? else {
        return own.map(|_| None);
    };
    let rel = g.android(&current).await?;
    Ok(rel.map(|r| (r, Some(g))))
}

#[tauri::command]
pub async fn app_update_check(app: AppHandle) -> AppResult<Option<engine::AppReleaseView>> {
    Ok(find_apk(&app).await?.map(|(rel, _)| rel.into()))
}

#[derive(Clone, Serialize)]
struct Progress {
    done: u64,
    total: Option<u64>,
}

/// Downloads the newer app (verified by SHA-256); the page hands it to the installer (`SelfUpdate.kt`). The descriptor
/// is re-read right here, so the page can't slip in another file or an older version.
#[tauri::command]
pub async fn app_update_download(
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<PhoneOpen> {
    let (rel, github) = find_apk(&app)
        .await?
        .ok_or_else(|| AppError::NotFound(tr!(WhatNewerVersion)))?;
    let dir = state.temp_dir.join("update");
    let progress = |done, total| {
        let _ = app.emit("app-update-progress", Progress { done, total });
    };
    let path = match github {
        Some(g) => g.download_android(&rel, &dir, progress).await?,
        None => engine::download_android(&AppDb(app.clone()), &rel, &dir, progress).await?,
    };
    Ok(PhoneOpen::new(
        &path,
        "application/vnd.android.package-archive",
    ))
}
