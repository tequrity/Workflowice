//! The app itself: version, logs, app-level settings, fonts, windows and quitting.

use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::AppHandle;

use crate::error::{AppError, AppResult};
use crate::phone_open::PhoneOpen;
use crate::state::AppSettings;

use super::S;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    version: &'static str,
    data_dir: String,
    portable: bool,
}

#[tauri::command]
pub async fn app_info(state: S<'_>) -> AppResult<AppInfo> {
    Ok(AppInfo {
        version: crate::APP_VERSION,
        data_dir: state.data_dir.display().to_string(),
        portable: state.portable,
    })
}

/// "Open logs folder" (the app's error and warning log).
#[tauri::command]
pub async fn logs_open(app: AppHandle) -> AppResult<()> {
    let dir = crate::log_dir(&app)?;
    std::fs::create_dir_all(&dir)?;
    use tauri_plugin_opener::OpenerExt;
    app.opener()
        .open_path(dir.to_string_lossy(), None::<&str>)
        .map_err(crate::error::open_failed)
}

/// "Share log" on the phone. Other apps can't open the logs folder there, so all log files (oldest first) are joined
/// into one in a temporary folder, and the page hands that file to "Share".
#[tauri::command]
pub async fn logs_share(app: AppHandle, state: S<'_>) -> AppResult<PhoneOpen> {
    let dir = crate::log_dir(&app)?;
    let path = state.temp_dir.join("logs").join("workflowice.log");
    join_logs(&dir, &path)?;
    Ok(PhoneOpen::new(&path, "text/plain"))
}

/// Joins all `*.log` files of `dir` into `out`, oldest first.
fn join_logs(dir: &Path, out: &Path) -> AppResult<()> {
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "log"))
                .map(|p| {
                    (
                        p.metadata()
                            .and_then(|m| m.modified())
                            .unwrap_or(std::time::UNIX_EPOCH),
                        p,
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    let mut all = Vec::new();
    for (_, p) in files {
        all.extend(std::fs::read(&p)?);
    }
    crate::fsutil::write_atomic(out, &all)?;
    Ok(())
}

/// UI crashes (from the error boundary) go to the app log. The UI sends only the error name and the component stack,
/// not the error text, which may contain user data; both are trimmed and sanitized again here.
#[tauri::command]
pub async fn ui_error(name: String, stack: String) -> AppResult<()> {
    log::error!("{}", ui_error_line(&name, &stack));
    Ok(())
}

fn ui_error_line(name: &str, stack: &str) -> String {
    let name: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .take(80)
        .collect();
    let name = if name.is_empty() {
        "Error".to_string()
    } else {
        name
    };
    let stack: String = stack
        .chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .take(4000)
        .collect();
    format!(
        "interface: page failed to render ({name}){}",
        if stack.is_empty() {
            String::new()
        } else {
            format!("\n{stack}")
        }
    )
}

#[tauri::command]
pub async fn app_settings_get(state: S<'_>) -> AppResult<AppSettings> {
    Ok(state.app_settings())
}

#[tauri::command]
pub async fn app_settings_set(
    #[cfg_attr(mobile, allow(unused_variables))] app: AppHandle,
    state: S<'_>,
    value: AppSettings,
) -> AppResult<AppSettings> {
    state.save_app_settings(&value)?;
    // Core messages use the new language from here on.
    crate::i18n::set_current_code(&value.ui_lang, crate::system_locale().as_deref());
    #[cfg(desktop)]
    crate::tray::refresh_labels(&app);
    Ok(value)
}

/// Fonts installed in the system.
#[tauri::command]
pub async fn list_fonts() -> AppResult<Vec<String>> {
    let mut db = fontdb::Database::new();
    db.load_system_fonts();
    let mut names: Vec<String> = db
        .faces()
        .flat_map(|f| f.families.iter().map(|(n, _)| n.clone()))
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup();
    Ok(names)
}

/// Quit the app (like "Quit" in the tray) — from a screen where work can't continue.
#[tauri::command]
pub fn app_quit(app: AppHandle, state: S<'_>) {
    state.lock();
    app.exit(0);
}

#[tauri::command]
pub async fn open_url(app: AppHandle, url: String) -> AppResult<()> {
    if !(url.starts_with("http://") || url.starts_with("https://") || url.starts_with("mailto:")) {
        return Err(AppError::Invalid(crate::tr!(OnlyWebLinks)));
    }
    use tauri_plugin_opener::OpenerExt;
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(crate::error::open_failed)
}

/// The user changed their mind about quitting.
#[tauri::command]
pub fn app_quit_cancel() {
    crate::quit::cancel();
}

#[tauri::command]
pub async fn show_main(app: AppHandle) -> AppResult<()> {
    crate::window::show_main(&app);
    Ok(())
}

/// Saves text to a file the user chose in a dialog (e.g. the recovery key).
#[tauri::command]
pub async fn write_text_file(path: String, content: String) -> AppResult<()> {
    if path.trim().is_empty() {
        return Err(AppError::Invalid(crate::tr!(NoFileGiven)));
    }
    crate::fsutil::write_atomic(&PathBuf::from(path), content.as_bytes())
}

#[cfg(test)]
mod logs_share_tests {
    use super::*;

    #[test]
    fn log_files_are_joined_oldest_first_and_other_files_skipped() {
        let t = tempfile::tempdir().unwrap();
        let logs = t.path().join("logs");
        std::fs::create_dir_all(&logs).unwrap();
        std::fs::write(logs.join("workflowice_old.log"), "old\n").unwrap();
        let old = std::fs::File::options()
            .write(true)
            .open(logs.join("workflowice_old.log"))
            .unwrap();
        old.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1))
            .unwrap();
        std::fs::write(logs.join("workflowice.log"), "new\n").unwrap();
        std::fs::write(logs.join("notes.txt"), "x").unwrap();
        let out = t.path().join("open/logs/workflowice.log");
        join_logs(&logs, &out).unwrap();
        assert_eq!(std::fs::read_to_string(&out).unwrap(), "old\nnew\n");
    }

    #[test]
    fn missing_log_folder_gives_an_empty_file_not_an_error() {
        let t = tempfile::tempdir().unwrap();
        let out = t.path().join("out.log");
        join_logs(&t.path().join("none"), &out).unwrap();
        assert_eq!(std::fs::read(&out).unwrap(), b"");
    }
}

#[cfg(test)]
mod ui_error_tests {
    use super::ui_error_line;

    #[test]
    fn line_keeps_only_safe_name_and_clips_stack() {
        let line = ui_error_line("Type<Error>\u{1b}[31m", &"x".repeat(5000));
        assert!(line.starts_with("interface: page failed to render (TypeError31m)"));
        assert_eq!(line.chars().filter(|c| *c == 'x').count(), 4000);
    }

    #[test]
    fn empty_name_becomes_error() {
        assert_eq!(
            ui_error_line("", ""),
            "interface: page failed to render (Error)"
        );
    }
}
