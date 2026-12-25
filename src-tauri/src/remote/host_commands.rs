//! "Settings → Remote access" on the computer that lets others in. Whatever gives access answers a request the host
//! itself holds, by the host's own number; no command takes a device's key.

use tauri::State;

use super::host::{HostState, RemoteHost};
use crate::error::AppResult;
use crate::store::remote::{Level, LogRow};

/// UI event without a payload: read [`remote_host_state`] again.
pub const CHANGED_EVENT: &str = "remote-host-changed";

type H<'a> = State<'a, RemoteHost>;

#[tauri::command]
pub async fn remote_host_state(host: H<'_>) -> AppResult<HostState> {
    host.state()
}

#[tauri::command]
pub async fn remote_host_switch(host: H<'_>, on: bool) -> AppResult<()> {
    host.switch(on).await
}

/// `phone`: a QR for a phone; otherwise an address and a code for a computer.
#[tauri::command]
pub async fn remote_host_pair(host: H<'_>, phone: bool) -> AppResult<()> {
    host.pair(phone).await
}

#[tauri::command]
pub async fn remote_host_pair_cancel(host: H<'_>) -> AppResult<()> {
    host.pair_cancel();
    Ok(())
}

#[tauri::command]
pub async fn remote_host_approve(host: H<'_>, request: String, level: Level) -> AppResult<()> {
    host.pair_answer(&request, Some(level))
}

#[tauri::command]
pub async fn remote_host_refuse(host: H<'_>, request: String) -> AppResult<()> {
    host.pair_answer(&request, None)
}

#[tauri::command]
pub async fn remote_host_set_level(host: H<'_>, device: i64, level: Level) -> AppResult<()> {
    host.set_level(device, level)
}

#[tauri::command]
pub async fn remote_host_revoke(host: H<'_>, device: i64) -> AppResult<()> {
    host.revoke(device)
}

#[tauri::command]
pub async fn remote_host_disconnect_all(host: H<'_>) -> AppResult<usize> {
    Ok(host.disconnect_all())
}

#[tauri::command]
pub async fn remote_host_log(host: H<'_>) -> AppResult<Vec<LogRow>> {
    host.log()
}
