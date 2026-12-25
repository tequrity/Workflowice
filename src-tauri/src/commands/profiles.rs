//! Profiles: sign-in, passwords, storage folder and profile settings.

use std::path::PathBuf;

use serde::Serialize;
use serde_json::Value;
use tauri::AppHandle;

use crate::datadir;
use crate::error::{AppError, AppResult};
use crate::profiles::ProfileMeta;
use crate::store::settings;

use super::S;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfilesView {
    profiles: Vec<ProfileMeta>,
    last_profile: Option<String>,
    unlocked: Option<String>,
    /// The data folder is unavailable: the UI shows recovery options instead of the sign-in screen.
    problem: Option<datadir::Problem>,
}

#[tauri::command]
pub async fn profiles_list(state: S<'_>) -> AppResult<ProfilesView> {
    if let Some(problem) = state.problem() {
        return Ok(ProfilesView {
            profiles: vec![],
            last_profile: None,
            unlocked: None,
            problem: Some(problem),
        });
    }
    let idx = state.profiles.load()?;
    Ok(ProfilesView {
        profiles: idx.profiles,
        last_profile: idx.last_profile,
        unlocked: state.unlocked_id(),
        problem: None,
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Created {
    profile: ProfileMeta,
    recovery_key: String,
}

#[tauri::command]
pub async fn profile_create(
    state: S<'_>,
    login: String,
    name: String,
    password: String,
) -> AppResult<Created> {
    state.ready()?;
    state.lock();
    let (meta, nv) = state
        .profiles
        .create(login.trim(), &name, &password, state.kdf)?;
    let recovery_key = nv.recovery_key.to_string();
    state.open_session(meta.clone(), nv.data_key)?;
    Ok(Created {
        profile: meta,
        recovery_key,
    })
}

#[tauri::command]
pub async fn profile_unlock(
    app: AppHandle,
    state: S<'_>,
    id: String,
    password: String,
) -> AppResult<ProfileMeta> {
    state.ready()?;
    let meta = state.profiles.get(&id)?;
    let key = state
        .profiles
        .vault_of(&meta)?
        .unlock_with_password(&password)?;
    state.unlock(meta.clone(), key)?;
    restore_channels(&app);
    Ok(meta)
}

/// Restores the Flow channels that were running before the app quit or the computer shut down. Runs in the background,
/// so sign-in doesn't wait for the agents.
pub(crate) fn restore_channels(app: &AppHandle) {
    #[cfg(desktop)]
    {
        use tauri::Manager;
        let flow = app.state::<crate::flow_service::Flow>().inner().clone();
        std::thread::spawn(move || flow.restore());
    }
    // The phone has no Flow.
    #[cfg(mobile)]
    let _ = app;
}

/// The window was reloaded (F5) but the profile is still open in the core: return to it without a password, since it
/// was never locked and the agents are still running. `None` means the profile is closed and sign-in is needed.
#[tauri::command]
pub async fn profile_resume(state: S<'_>) -> AppResult<Option<ProfileMeta>> {
    Ok(state.with(|s| Ok(s.meta.clone())).ok())
}

/// "Forgot password?": sign in with the recovery key and set a new password.
#[tauri::command]
pub async fn profile_recover(
    app: AppHandle,
    state: S<'_>,
    id: String,
    recovery_key: String,
    new_password: String,
) -> AppResult<ProfileMeta> {
    state.ready()?;
    let meta = state.profiles.get(&id)?;
    let path = state
        .profiles
        .dir_of(&meta)
        .join(crate::profiles::VAULT_FILE);
    let mut vault = crate::vault::Vault::load(&path)?;
    let key = vault.unlock_with_recovery(&recovery_key)?;
    vault.set_password(&key, &new_password)?;
    vault.save(&path)?;
    state.lock();
    state.open_session(meta.clone(), key)?;
    restore_channels(&app);
    Ok(meta)
}

#[tauri::command]
pub async fn profile_lock(state: S<'_>) -> AppResult<()> {
    state.lock();
    Ok(())
}

#[tauri::command]
pub async fn profile_rename(state: S<'_>, id: String, name: String) -> AppResult<ProfileMeta> {
    let meta = state.profiles.rename(&id, &name)?;
    if let Ok(mut g) = state.session.lock()
        && let Some(s) = g.as_mut()
        && s.meta.id == id
    {
        s.meta = meta.clone();
    }
    Ok(meta)
}

#[tauri::command]
pub async fn profile_delete(
    app: AppHandle,
    state: S<'_>,
    id: String,
    password: String,
) -> AppResult<()> {
    state.delete_profile(&id, &password)?;
    // The phone's hardware key goes with its profile.
    #[cfg(target_os = "android")]
    {
        use crate::remote::presence::{Keys, Phone};
        use tauri::Manager;
        app.state::<Phone>().forget(&id).await;
    }
    #[cfg(not(target_os = "android"))]
    let _ = app;
    Ok(())
}

#[tauri::command]
pub async fn profile_change_password(
    state: S<'_>,
    old_password: String,
    new_password: String,
) -> AppResult<()> {
    let (meta, key) = state.with(|s| Ok((s.meta.clone(), s.key.clone())))?;
    let path = state
        .profiles
        .dir_of(&meta)
        .join(crate::profiles::VAULT_FILE);
    let mut vault = crate::vault::Vault::load(&path)?;
    vault.unlock_with_password(&old_password)?;
    vault.set_password(&key, &new_password)?;
    vault.save(&path)
}

/// Check the open profile's password without changing anything (before enabling fingerprint sign-in).
#[tauri::command]
pub async fn profile_check_password(state: S<'_>, password: String) -> AppResult<()> {
    let meta = state.with(|s| Ok(s.meta.clone()))?;
    let path = state
        .profiles
        .dir_of(&meta)
        .join(crate::profiles::VAULT_FILE);
    crate::vault::Vault::load(&path)?
        .unlock_with_password(&password)
        .map(|_| ())
}

#[tauri::command]
pub async fn profile_move_storage(state: S<'_>, new_parent: String) -> AppResult<ProfileMeta> {
    state.move_storage(&PathBuf::from(new_parent))
}

#[tauri::command]
pub async fn profile_storage_dir(state: S<'_>) -> AppResult<String> {
    state.with(|s| Ok(s.dir.display().to_string()))
}

#[tauri::command]
pub async fn settings_get(state: S<'_>) -> AppResult<serde_json::Map<String, Value>> {
    state.with(|s| settings::all(&s.conn))
}

#[tauri::command]
pub async fn settings_set(state: S<'_>, key: String, value: Value) -> AppResult<()> {
    if key.is_empty() || key.len() > 64 {
        return Err(AppError::Invalid(crate::tr!(BadSettingKey)));
    }
    state.with(|s| {
        settings::set(&s.conn, &key, &value)?;
        #[cfg(desktop)]
        if key == crate::flow_claude::SETTING {
            crate::flow_claude::apply(&s.conn)?;
        }
        Ok(())
    })
}
