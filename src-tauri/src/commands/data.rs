//! The data folder: where it lives, export and import of all profiles.

use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::AppHandle;

use crate::datadir;
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::store;

use super::S;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DataInfo {
    dir: String,
    portable: bool,
    /// Whether the folder can be changed (not in the portable version or a dev run).
    changeable: bool,
    /// The user chose the folder (it is not the OS default).
    custom: bool,
}

#[tauri::command]
pub async fn data_info(state: S<'_>) -> AppResult<DataInfo> {
    let custom = state
        .config_dir
        .as_deref()
        .and_then(datadir::read_pointer)
        .is_some();
    Ok(DataInfo {
        dir: state.data_dir.display().to_string(),
        portable: state.portable,
        changeable: state.config_dir.is_some(),
        custom,
    })
}

#[tauri::command]
pub async fn data_inspect_dir(path: String) -> AppResult<datadir::DirInfo> {
    datadir::inspect_dir(Path::new(&path))
}

fn restart(app: &AppHandle, state: &AppState) -> ! {
    state.lock();
    state.release_data_dir();
    app.restart()
}

/// New data folder: move all data there (`connect = false`) or connect to data that is already there (`connect = true`,
/// e.g. a folder on a shared disk). The app restarts afterwards.
#[tauri::command]
pub async fn data_set_dir(
    app: AppHandle,
    state: S<'_>,
    target: String,
    connect: bool,
) -> AppResult<()> {
    let config = state
        .config_dir
        .clone()
        .ok_or_else(|| AppError::Invalid(crate::tr!(DataDirFixed)))?;
    let target = PathBuf::from(target);
    if connect {
        if !datadir::has_data(&target) {
            return Err(AppError::NotFound(crate::tr!(
                WhatWorkflowiceData,
                path = target.display()
            )));
        }
    } else {
        state.ready()?;
        state.checkpoint();
        state.lock();
        datadir::copy_to(&state.data_dir, &target)?;
    }
    datadir::write_pointer(&config, Some(&target))?;
    restart(&app, &state)
}

/// Go back to the OS default folder (from the "Data folder unavailable" screen).
#[tauri::command]
pub async fn data_use_default(app: AppHandle, state: S<'_>) -> AppResult<()> {
    let config = state
        .config_dir
        .clone()
        .ok_or_else(|| AppError::Invalid(crate::tr!(DataDirFixed)))?;
    datadir::write_pointer(&config, None)?;
    restart(&app, &state)
}

/// "Try again", e.g. after connecting the disk.
#[tauri::command]
pub async fn data_restart(app: AppHandle, state: S<'_>) -> AppResult<()> {
    restart(&app, &state)
}

/// Open the data folder in the file manager.
#[tauri::command]
pub async fn data_open_dir(app: AppHandle, state: S<'_>) -> AppResult<()> {
    use tauri_plugin_opener::OpenerExt;
    app.opener()
        .open_path(state.data_dir.display().to_string(), None::<&str>)
        .map_err(crate::error::open_failed)
}

#[tauri::command]
pub async fn data_take_over(state: S<'_>) -> AppResult<()> {
    state.take_over()
}

/// Open data already used by a newer version (the user accepted the risk).
#[tauri::command]
pub async fn data_accept_older(state: S<'_>) -> AppResult<()> {
    state.accept_older()
}

/// Export all profiles into one `.wfbackup` file; returns the number of profiles.
#[tauri::command]
pub async fn data_export(state: S<'_>, path: String) -> AppResult<usize> {
    state.ready()?;
    state.checkpoint();
    let mut dest = PathBuf::from(path);
    if dest.extension().is_none() {
        dest.set_extension(datadir::BACKUP_EXT);
    }
    datadir::export(
        &state.data_dir,
        &state.profiles,
        &dest,
        crate::APP_VERSION,
        store::now_ms(),
    )
}

/// What an import source (a `.wfbackup` file or a data folder) contains and which of its profiles already exist here.
#[tauri::command]
pub async fn data_import_inspect(state: S<'_>, path: String) -> AppResult<Vec<datadir::Candidate>> {
    state.ready()?;
    let src = datadir::open_source(Path::new(&path), &state.import_scratch())?;
    let c = datadir::inspect(&src, &state.profiles)?;
    *state
        .import_src
        .lock()
        .map_err(|_| AppError::Other(crate::tr!(StateUnavailable)))? = Some(src);
    Ok(c)
}

/// Imports the chosen profiles. The open profile is closed first, so the user signs in again afterwards.
#[tauri::command]
pub async fn data_import(state: S<'_>, take: Vec<String>) -> AppResult<datadir::ImportReport> {
    state.ready()?;
    let src = state
        .import_src
        .lock()
        .map_err(|_| AppError::Other(crate::tr!(StateUnavailable)))?
        .take()
        .ok_or_else(|| AppError::Invalid(crate::tr!(ImportSourceFirst)))?;
    state.lock();
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let report = datadir::import(&src, &state.profiles, &take, &stamp);
    let _ = std::fs::remove_dir_all(state.import_scratch());
    report
}
