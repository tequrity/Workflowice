//! Workflowice core: storage, encryption, reminders, tray. The UI is in `src/` (React).

pub mod commands;
pub mod compose;
pub mod crypto;
pub mod datadir;
pub mod db;
#[cfg(desktop)]
pub mod desktop_update;
pub mod error;
mod fetch;
pub mod files;
pub mod flow;
#[cfg(desktop)]
pub mod flow_claude;
#[cfg(desktop)]
pub mod flow_commands;
#[cfg(desktop)]
pub mod flow_logs;
#[cfg(desktop)]
pub mod flow_service;
#[cfg(desktop)]
mod flow_sessions;
#[cfg(desktop)]
pub mod flow_worklog;
pub mod fsutil;
pub mod github_update;
#[cfg(desktop)]
pub mod hub;
#[cfg(desktop)]
mod hub_commands;
pub mod i18n;
pub mod legacy;
#[cfg(desktop)]
pub mod local;
#[cfg(desktop)]
pub mod local_commands;
#[cfg(desktop)]
pub mod local_peers;
pub mod notes;
mod paths;
pub mod percent;
mod phone_open;
#[cfg(desktop)]
mod primary;
pub mod profiles;
mod quit;
#[cfg(desktop)]
pub mod relaunch;
mod reminders;
pub mod remote;
pub mod revocations;
pub mod state;
mod stay;
pub mod store;
pub mod sync;
pub mod sync_commands;
pub mod sync_direct;
pub mod sync_runtime;
#[cfg(desktop)]
mod tray;
pub mod upload;
pub mod vault;
pub mod window;

use std::path::PathBuf;

use tauri::http::{Response, StatusCode};
use tauri::{Manager, WindowEvent};

use crate::state::AppState;

/// App version. Comes from Cargo.toml, where `./Workflowice.sh sync-version` writes it from the VERSION file.
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Autostart argument: start minimized to the tray.
pub const MINIMIZED_ARG: &str = "--minimized";

/// Where to look for the data folder.
struct Location {
    dir: PathBuf,
    portable: bool,
    /// Folder with the pointer; `None` if the data folder can't be changed (dev run, portable version).
    config_dir: Option<PathBuf>,
    /// The user chose the folder (pointer); it may be missing if the disk isn't connected.
    from_pointer: bool,
}

/// Remote Flow lives with the open profile: it hears when one opens and closes. Before anything opens a profile.
fn start_remote(app: &tauri::AppHandle) {
    let rt = tauri::async_runtime::handle().inner().clone();
    let client =
        remote::client::RemoteClient::new(remote::client_commands::App(app.clone()), rt.clone());
    app.manage(client.clone());
    #[cfg(desktop)]
    let host = {
        use tauri::Emitter;
        let page = app.clone();
        let host = remote::host::RemoteHost::new(
            app.state::<flow_service::Flow>().inner().clone(),
            std::sync::Arc::new(remote::host::own_agent::AppAgent(app.clone())),
            Default::default(),
            rt,
            std::sync::Arc::new(move || {
                let _ = page.emit(remote::host_commands::CHANGED_EVENT, ());
            }),
            std::sync::Arc::new(remote::host::Spread),
        );
        app.manage(host.clone());
        // A device revoked on another computer is cut off here as soon as the news arrives.
        let told = host.clone();
        tauri::async_runtime::spawn(async move {
            let mut news = revocations::watch();
            while news.changed().await.is_ok() {
                let host = told.clone();
                let read = tauri::async_runtime::spawn_blocking(move || host.list_changed()).await;
                if let Ok(Err(e)) = read {
                    log::warn!("remote: reading the list of revoked devices: {e}");
                }
            }
        });
        host
    };
    let _ = app
        .state::<AppState>()
        .on_session
        .set(Box::new(move |open| {
            #[cfg(desktop)]
            host.session(open);
            client.session(open);
        }));
}

/// Data folder: `WORKFLOWICE_DATA_DIR` → portable mode (`data/` + `portable.txt` next to the app or the AppImage file)
/// → the folder chosen by the user → the OS user folder.
fn resolve_data_dir(app: &tauri::App) -> Location {
    let env = std::env::var_os(paths::DATA_DIR_ENV).map(PathBuf::from);
    if let Some(dir) = env.filter(|d| !d.as_os_str().is_empty()) {
        return Location {
            dir,
            portable: false,
            config_dir: None,
            from_pointer: false,
        };
    }
    let base = paths::portable_base(
        std::env::var_os("APPIMAGE").map(PathBuf::from),
        std::env::current_exe().ok(),
    );
    if let Some(dir) = base.as_deref().and_then(paths::portable_data_dir) {
        return Location {
            dir,
            portable: true,
            config_dir: None,
            from_pointer: false,
        };
    }
    let os_default = app
        .path()
        .app_data_dir()
        .unwrap_or_else(|_| PathBuf::from("Workflowice-data"));
    let config_dir = app
        .path()
        .app_config_dir()
        .unwrap_or_else(|_| os_default.clone());
    // First launch after TimeTracker, the app's former name: take over its data. A failure doesn't block startup:
    // TimeTracker's data stays in place and can be imported manually.
    if let (Some(old_data), Some(old_cfg)) =
        (legacy::sibling(&os_default), legacy::sibling(&config_dir))
    {
        match legacy::take_over(&os_default, &config_dir, &old_data, &old_cfg) {
            Ok(legacy::Moved::Nothing) => {}
            Ok(m) => log::info!("TimeTracker data migrated: {m:?}"),
            Err(e) => log::error!("TimeTracker data not migrated: {}", e.log_line()),
        }
    }
    match datadir::read_pointer(&config_dir) {
        Some(dir) => Location {
            dir,
            portable: false,
            config_dir: Some(config_dir),
            from_pointer: true,
        },
        None => Location {
            dir: paths::resolve_data_dir(None, os_default),
            portable: false,
            config_dir: Some(config_dir),
            from_pointer: false,
        },
    }
}

/// App log: up to [`LOG_FILES`] files of [`LOG_FILE_BYTES`], the oldest is deleted. The installed version writes to the
/// OS logs folder, the portable one to `logs/` next to itself.
pub const LOG_FILE_BYTES: u128 = 2 * 1024 * 1024;
pub const LOG_FILES: usize = 5;

fn log_dir_portable() -> Option<PathBuf> {
    let base = paths::portable_base(
        std::env::var_os("APPIMAGE").map(PathBuf::from),
        std::env::current_exe().ok(),
    )?;
    paths::portable_data_dir(&base).map(|_| base.join("logs"))
}

/// App logs folder (the same one [`log_plugin`] writes to).
pub fn log_dir<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> error::AppResult<PathBuf> {
    match log_dir_portable() {
        Some(d) => Ok(d),
        None => app
            .path()
            .app_log_dir()
            .map_err(|e| error::AppError::Other(e.to_string().into())),
    }
}

fn log_plugin<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    use tauri_plugin_log::{RotationStrategy, Target, TargetKind};
    let target = match log_dir_portable() {
        Some(path) => TargetKind::Folder {
            path,
            file_name: Some("workflowice".into()),
        },
        None => TargetKind::LogDir {
            file_name: Some("workflowice".into()),
        },
    };
    tauri_plugin_log::Builder::new()
        .clear_targets()
        .target(Target::new(target))
        .level(log::LevelFilter::Warn)
        .level_for("workflowice_lib", log::LevelFilter::Info)
        .max_file_size(LOG_FILE_BYTES)
        .rotation_strategy(RotationStrategy::KeepSome(LOG_FILES))
        .build()
}

/// `wffile://localhost/<id>`: decrypted attachment content for display in the UI (photo, avatar, sound).
fn serve_file(app: &tauri::AppHandle, path: &str) -> Response<Vec<u8>> {
    let id = path.trim_start_matches('/');
    let state = app.state::<AppState>();
    // `vault/<name>`: a file from the open notes folder (`![[…]]`).
    let decoded = percent::decode(id);
    if let Some(name) = decoded.strip_prefix("vault/") {
        let res = state.with(|s| match notes::storage(&s.conn) {
            notes::Storage::Folder { path } => {
                let p = notes::media::find_in_vault(std::path::Path::new(&path), name)
                    .ok_or_else(|| error::AppError::NotFound(tr!(WhatFile)))?;
                Ok((notes::media::mime_of(name).to_string(), std::fs::read(p)?))
            }
            notes::Storage::Db => Err(error::AppError::NotFound(tr!(WhatFile))),
        });
        return respond(res);
    }
    let res = state.with(|s| {
        let a = store::attachments::get(&s.conn, id)?;
        Ok((a.mime, s.files.get(&s.key, id)?))
    });
    respond(res)
}

fn respond(res: error::AppResult<(String, Vec<u8>)>) -> Response<Vec<u8>> {
    match res {
        Ok((mime, bytes)) => Response::builder()
            .header("Content-Type", mime)
            .header("Cache-Control", "no-store")
            .body(bytes)
            .unwrap_or_default(),
        Err(_) => Response::builder()
            .status(StatusCode::NOT_FOUND)
            .body(Vec::new())
            .unwrap_or_default(),
    }
}

/// Message shown on Windows when WebView2 is missing (the app window can't open without it). The language comes from
/// the app settings or, if there are none yet, from the system.
pub fn webview_missing_text(lang: i18n::Lang) -> String {
    i18n::fmt(
        lang,
        i18n::Msg::WebviewMissing,
        &[(
            "url",
            "https://developer.microsoft.com/microsoft-edge/webview2/",
        )],
    )
}

/// System locale, used until a language is chosen in the app: from the environment (`LC_ALL`, `LC_MESSAGES`, `LANG`),
/// and on Windows, where these are rarely set, from the user's regional settings.
pub fn system_locale() -> Option<String> {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|k| std::env::var(k).ok())
        .find(|v| !v.trim().is_empty())
        .or_else(os_locale)
}

/// Locale name such as `uk-UA` from Windows.
#[cfg(windows)]
fn os_locale() -> Option<String> {
    let mut buf = [0u16; 85]; // LOCALE_NAME_MAX_LENGTH
    // SAFETY: the buffer is valid for the length passed; the function writes at most that many UTF-16 units.
    let n = unsafe {
        windows_sys::Win32::Globalization::GetUserDefaultLocaleName(
            buf.as_mut_ptr(),
            buf.len() as i32,
        )
    };
    // The returned length includes the terminating zero; 0 means failure.
    let len = usize::try_from(n).ok()?.checked_sub(1)?;
    String::from_utf16(buf.get(..len)?).ok()
}

#[cfg(not(windows))]
fn os_locale() -> Option<String> {
    None
}

#[cfg(windows)]
fn ensure_webview() -> bool {
    if tauri::webview_version().is_ok() {
        return true;
    }
    // No window and no settings yet: the system language, or English if it isn't supported.
    let lang = system_locale()
        .and_then(|l| i18n::Lang::from_locale(&l))
        .unwrap_or(i18n::Lang::En);
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("Workflowice")
        .set_description(webview_missing_text(lang))
        .set_buttons(rfd::MessageButtons::Ok)
        .show();
    false
}

#[cfg(not(windows))]
fn ensure_webview() -> bool {
    true
}

/// The autostart entry contains the app path. After an update that renamed the executable, or after moving the
/// AppImage, the old path leads nowhere, so the entry is rewritten with the current one.
#[cfg(desktop)]
fn refresh_autostart(app: &tauri::AppHandle) {
    use tauri_plugin_autostart::ManagerExt;
    let al = app.autolaunch();
    if legacy::take_over_autostart() || al.is_enabled().unwrap_or(false) {
        let _ = al.enable();
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    if !ensure_webview() {
        return;
    }
    // Launched by the old version after an update: the profile key comes through the pipe; wait for the old version to
    // exit.
    #[cfg(desktop)]
    relaunch::take_from_stdin(std::time::Duration::from_secs(15));
    let builder = tauri::Builder::default();
    // Desktop only: single instance and autostart (on Android the system manages the app).
    #[cfg(desktop)]
    let builder = builder
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            window::show_main(app)
        }))
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![MINIMIZED_ARG]),
        ))
        // Desktop app updates via the server; the public signing key is in tauri.conf.json.
        .plugin(tauri_plugin_updater::Builder::new().build());
    // Phone only: fingerprint unlock.
    #[cfg(mobile)]
    let builder = builder.plugin(tauri_plugin_biometric::init());
    // Phone only: the hardware key that confirms the person's presence to a computer.
    #[cfg(target_os = "android")]
    let builder = builder.plugin(remote::presence::plugin());
    builder
        .plugin(stay::plugin())
        .plugin(log_plugin())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        // Asynchronous: an attachment that is not yet on the phone is first fetched from the server.
        .register_asynchronous_uri_scheme_protocol("wffile", |ctx, req, responder| {
            let app = ctx.app_handle().clone();
            let path = req.uri().path().to_string();
            tauri::async_runtime::spawn(async move {
                let id = path.trim_start_matches('/');
                if !id.is_empty() && !id.contains('/') && !percent::decode(id).starts_with("vault/")
                {
                    sync_runtime::ensure_local(&app, id).await;
                }
                responder.respond(serve_file(&app, &path));
            });
        })
        .setup(|app| {
            let loc = resolve_data_dir(app);
            let temp_dir = app
                .path()
                .app_cache_dir()
                .unwrap_or_else(|_| std::env::temp_dir().join("Workflowice"))
                .join("open");
            let problem = if loc.from_pointer {
                datadir::check_available(&loc.dir)
            } else {
                None
            };
            let state = AppState::with_location(
                loc.dir,
                loc.portable,
                temp_dir,
                loc.config_dir,
                problem,
                store::now_ms(),
            )?;
            // The "folder is open" marker is refreshed every minute, so another PC sees that the app is still running.
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                loop {
                    std::thread::sleep(std::time::Duration::from_secs(datadir::HEARTBEAT_SECS));
                    handle.state::<AppState>().heartbeat();
                }
            });
            // This installation's own sync identity. Kept in the OS config folder for the portable version too: a
            // portable folder moved to another PC must also be recognized as a copy.
            let mut state = state;
            state.install_id = app
                .path()
                .app_config_dir()
                .map_err(|e| error::AppError::Other(e.to_string().into()))
                .and_then(|d| sync::install::id(&d))
                .map_err(|e| log::error!("install-id not read: {}", e.log_line()))
                .ok();
            state.clear_temp();
            let lang = state.app_settings().ui_lang;
            // Core messages use the app language from the very first error.
            i18n::set_current_code(&lang, system_locale().as_deref());
            app.manage(state);
            #[cfg(desktop)]
            app.manage(flow_commands::service(app.handle()));
            #[cfg(desktop)]
            app.manage(local_commands::LocalState::default());
            start_remote(app.handle());
            #[cfg(desktop)]
            local_peers::start(app.handle());
            // Restart after an update: the same profile opens without a password.
            #[cfg(desktop)]
            if let Some(h) = relaunch::pending() {
                match app.state::<AppState>().resume(&h.profile, h.key) {
                    Ok(_) => commands::restore_channels(app.handle()),
                    Err(e) => log::warn!(
                        "relaunch: profile not opened ({}) — password sign-in",
                        e.log_line()
                    ),
                }
            }
            #[cfg(desktop)]
            tray::setup(app.handle())?;
            reminders::start(app.handle().clone());
            sync_runtime::start(app.handle().clone());
            // Desktop sync node: starts by itself when a profile with serving enabled is opened.
            #[cfg(desktop)]
            hub_commands::start(app.handle().clone());
            #[cfg(desktop)]
            flow_logs::start(app.handle().clone());
            #[cfg(desktop)]
            flow_worklog::start(app.handle().clone());
            #[cfg(desktop)]
            refresh_autostart(app.handle());
            // The user's shell variables for Flow agents are read ahead of time, so the first channel launch doesn't
            // wait.
            #[cfg(desktop)]
            std::thread::spawn(|| {
                flow::agents::refresh_shell_env();
            });
            let minimized = std::env::args().any(|a| a == MINIMIZED_ARG);
            if !minimized && let Some(w) = app.get_webview_window("main") {
                w.show()?;
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            if let WindowEvent::CloseRequested { api, .. } = event {
                let state = window.app_handle().state::<AppState>();
                if state.app_settings().close_to_tray {
                    api.prevent_close();
                    let _ = window.hide();
                } else {
                    api.prevent_close();
                    quit::request(window.app_handle());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::app_settings_get,
            commands::app_settings_set,
            commands::list_fonts,
            commands::profiles_list,
            commands::data_info,
            commands::data_inspect_dir,
            commands::data_set_dir,
            commands::data_use_default,
            commands::data_restart,
            commands::data_take_over,
            commands::data_accept_older,
            commands::app_quit,
            commands::data_open_dir,
            commands::data_export,
            commands::data_import_inspect,
            commands::data_import,
            commands::profile_create,
            commands::profile_unlock,
            commands::profile_resume,
            commands::profile_recover,
            commands::profile_lock,
            commands::profile_rename,
            commands::profile_delete,
            commands::profile_change_password,
            commands::profile_check_password,
            sync_commands::app_update_check,
            sync_commands::app_update_download,
            commands::profile_move_storage,
            commands::profile_storage_dir,
            commands::settings_get,
            commands::settings_set,
            commands::attachment_put,
            upload::upload_chunk,
            upload::upload_cancel,
            commands::attachment_add_link,
            commands::attachments_day,
            commands::attachment_delete,
            commands::attachment_save_as,
            commands::attachment_open,
            commands::open_url,
            commands::messages_day,
            commands::message_rename,
            commands::message_mark,
            commands::notes_list,
            commands::note_get,
            commands::note_create,
            commands::note_save,
            commands::note_relink,
            commands::note_versions,
            commands::logs_open,
            commands::logs_share,
            commands::ui_error,
            commands::notes_export,
            commands::notes_import,
            commands::notes_inbox_take,
            commands::notes_inbox_open,
            commands::note_version_restore,
            commands::reminder_open_note,
            commands::note_media_put,
            commands::note_media_put_path,
            commands::note_file_open,
            commands::note_backlinks,
            commands::notes_tags,
            commands::notes_by_tag,
            commands::note_icon,
            commands::note_favorite,
            commands::note_move,
            commands::note_duplicate,
            commands::note_trash,
            commands::note_restore,
            commands::note_purge,
            commands::notes_search,
            commands::note_from_message,
            commands::notes_set_storage,
            commands::chat_processes,
            commands::chat_step,
            commands::message_send,
            commands::message_edit,
            commands::message_delete,
            commands::tasks_active,
            commands::task_start_for_message,
            commands::task_action,
            commands::task_rename,
            commands::task_delete,
            commands::tasks_overnight,
            commands::tasks_overnight_resolve,
            commands::app_quit_cancel,
            commands::report_get,
            commands::report_save,
            commands::report_versions,
            commands::report_restore,
            commands::calendar_marks,
            commands::report_compose,
            commands::report_clipboard,
            commands::report_toggle,
            commands::report_open_all,
            commands::report_export,
            commands::events_range,
            commands::event_create,
            commands::event_countdown,
            commands::event_get,
            commands::event_update,
            commands::event_set_status,
            commands::event_delete,
            commands::event_comment,
            commands::event_snooze,
            commands::process_items,
            commands::process_cancel,
            commands::process_steps,
            commands::process_step_descendants,
            commands::process_step,
            commands::stats_days,
            commands::stats_agents,
            commands::stats_day_tasks,
            commands::reminder_payload,
            commands::reminder_close,
            commands::reminder_open,
            commands::show_main,
            commands::write_text_file,
            #[cfg(desktop)]
            local_commands::local_info,
            #[cfg(desktop)]
            local_commands::local_config_save,
            #[cfg(desktop)]
            local_commands::local_key_set,
            #[cfg(desktop)]
            local_commands::local_models,
            #[cfg(desktop)]
            local_commands::local_start,
            #[cfg(desktop)]
            local_commands::local_stop,
            #[cfg(desktop)]
            local_commands::local_remote_models,
            #[cfg(desktop)]
            local_commands::local_history,
            #[cfg(desktop)]
            local_commands::local_conversations,
            #[cfg(desktop)]
            local_commands::local_project_set,
            #[cfg(desktop)]
            local_commands::local_delete,
            #[cfg(desktop)]
            local_peers::local_peers,
            #[cfg(desktop)]
            local_peers::local_peers_on,
            #[cfg(desktop)]
            local_peers::local_pair_start,
            #[cfg(desktop)]
            local_peers::local_pair_cancel,
            #[cfg(desktop)]
            local_peers::local_pair_join,
            #[cfg(desktop)]
            local_peers::local_peer_forget,
            #[cfg(desktop)]
            local_peers::local_peer_allow,
            #[cfg(desktop)]
            local_peers::local_peer_refuse,
            #[cfg(desktop)]
            local_peers::local_peer_address,
            #[cfg(desktop)]
            local_commands::local_busy,
            #[cfg(desktop)]
            local_commands::local_send,
            #[cfg(desktop)]
            local_commands::local_turn_stop,
            #[cfg(desktop)]
            local_commands::local_answer,
            #[cfg(desktop)]
            flow_commands::flow_agents,
            #[cfg(desktop)]
            flow_commands::flow_claude_dir,
            #[cfg(desktop)]
            flow_commands::flow_channels,
            #[cfg(desktop)]
            flow_commands::flow_channel_save,
            #[cfg(desktop)]
            flow_commands::flow_channel_rename,
            #[cfg(desktop)]
            flow_commands::flow_channel_delete,
            #[cfg(desktop)]
            flow_commands::flow_terminal_create,
            #[cfg(desktop)]
            flow_commands::flow_channel_reorder,
            #[cfg(desktop)]
            flow_commands::flow_start,
            #[cfg(desktop)]
            flow_commands::flow_stop,
            #[cfg(desktop)]
            flow_commands::flow_attach,
            #[cfg(desktop)]
            flow_commands::flow_detach,
            #[cfg(desktop)]
            flow_commands::flow_input,
            #[cfg(desktop)]
            flow_commands::flow_resize,
            #[cfg(desktop)]
            flow_commands::flow_ls,
            #[cfg(desktop)]
            flow_commands::flow_mkdir,
            #[cfg(desktop)]
            flow_commands::flow_new_md,
            #[cfg(desktop)]
            flow_commands::flow_rename,
            #[cfg(desktop)]
            flow_commands::flow_trash,
            #[cfg(desktop)]
            flow_commands::flow_read,
            #[cfg(desktop)]
            flow_commands::flow_save,
            #[cfg(desktop)]
            flow_commands::flow_logs_open,
            #[cfg(desktop)]
            flow_sessions::flow_sessions,
            #[cfg(desktop)]
            flow_sessions::flow_feed,
            #[cfg(desktop)]
            flow_sessions::flow_session_export,
            #[cfg(desktop)]
            flow_sessions::flow_session_import,
            #[cfg(desktop)]
            flow_sessions::flow_chat_take,
            #[cfg(desktop)]
            flow_sessions::flow_file_save,
            #[cfg(desktop)]
            flow_sessions::flow_open_dir,
            #[cfg(desktop)]
            flow_sessions::flow_clipboard_paste,
            #[cfg(desktop)]
            flow_commands::flow_git,
            #[cfg(desktop)]
            flow_commands::flow_tmux_available,
            #[cfg(desktop)]
            flow_commands::flow_shells,
            #[cfg(desktop)]
            flow_commands::flow_text,
            #[cfg(desktop)]
            flow_commands::flow_split,
            #[cfg(desktop)]
            flow_commands::flow_diff,
            #[cfg(desktop)]
            flow_commands::flow_clipboard,
            #[cfg(desktop)]
            flow_commands::flow_primary,
            #[cfg(desktop)]
            flow_commands::flow_paste_blocked,
            #[cfg(desktop)]
            flow_commands::flow_usage,
            #[cfg(desktop)]
            flow_commands::flow_search,
            #[cfg(desktop)]
            flow_commands::flow_search_warm,
            #[cfg(desktop)]
            flow_commands::flow_conversation,
            #[cfg(desktop)]
            flow_commands::flow_agents_status,
            #[cfg(desktop)]
            flow_commands::flow_agent_key_set,
            #[cfg(desktop)]
            flow_commands::flow_agent_install,
            #[cfg(desktop)]
            remote::host_commands::remote_host_state,
            #[cfg(desktop)]
            remote::host_commands::remote_host_switch,
            #[cfg(desktop)]
            remote::host_commands::remote_host_pair,
            #[cfg(desktop)]
            remote::host_commands::remote_host_pair_cancel,
            #[cfg(desktop)]
            remote::host_commands::remote_host_approve,
            #[cfg(desktop)]
            remote::host_commands::remote_host_refuse,
            #[cfg(desktop)]
            remote::host_commands::remote_host_set_level,
            #[cfg(desktop)]
            remote::host_commands::remote_host_revoke,
            #[cfg(desktop)]
            remote::host_commands::remote_host_disconnect_all,
            #[cfg(desktop)]
            remote::host_commands::remote_host_firewall,
            #[cfg(desktop)]
            remote::host_commands::remote_host_log,
            remote::client_commands::remote_computers,
            remote::client_commands::remote_probe,
            remote::client_commands::remote_pair_start,
            remote::client_commands::remote_pair_confirm,
            remote::client_commands::remote_pair_cancel,
            remote::client_commands::remote_call,
            remote::client_commands::remote_presence_state,
            remote::client_commands::remote_presence,
            remote::client_commands::remote_attach,
            remote::client_commands::remote_input,
            remote::client_commands::remote_resize,
            remote::client_commands::remote_drawn,
            remote::client_commands::remote_detach,
            remote::client_commands::remote_watch,
            remote::client_commands::remote_unwatch,
            remote::client_commands::remote_upload,
            remote::client_commands::remote_save_text,
            remote::client_commands::remote_wake,
            remote::client_commands::remote_disconnect,
            remote::client_commands::remote_forget,
            sync_commands::sync_status,
            sync_commands::sync_direct_set,
            sync_commands::sync_copied_dismiss,
            sync_commands::sync_default_name,
            sync_commands::sync_link_addresses,
            sync_commands::sync_connect,
            sync_commands::sync_rescan,
            sync_commands::sync_diagnose,
            sync_commands::sync_set_recovery,
            sync_commands::sync_pair,
            sync_commands::sync_devices,
            sync_commands::sync_revoke,
            sync_commands::sync_recovery_key,
            sync_commands::sync_disconnect,
            sync_commands::sync_now,
            #[cfg(desktop)]
            desktop_update::desktop_update_check,
            #[cfg(desktop)]
            desktop_update::desktop_update_install,
            #[cfg(desktop)]
            hub_commands::hub_status,
            #[cfg(desktop)]
            hub_commands::hub_enable,
            #[cfg(desktop)]
            hub_commands::hub_disable,
            #[cfg(desktop)]
            hub_commands::hub_reissue,
            #[cfg(desktop)]
            hub_commands::hub_set_addresses,
            #[cfg(desktop)]
            hub_commands::hub_set_port,
            #[cfg(desktop)]
            hub_commands::hub_pair,
            #[cfg(desktop)]
            hub_commands::hub_firewall,
            #[cfg(desktop)]
            hub_commands::hub_app_publish,
            #[cfg(desktop)]
            hub_commands::hub_app_remove,
        ])
        .build(tauri::generate_context!())
        .expect("failed to start Workflowice")
        .run(|app, event| match event {
            tauri::RunEvent::Exit => {
                // The model's memory is freed even if the user never pressed Stop.
                #[cfg(desktop)]
                app.state::<local_commands::LocalState>().shutdown();
                let state = app.state::<AppState>();
                state.lock();
                #[cfg(desktop)]
                hub_commands::shutdown(app);
                state.release_data_dir();
            }
            // Phone: sync sleeps while the app is minimized and fetches new data as soon as it is opened.
            #[cfg(mobile)]
            tauri::RunEvent::WindowEvent {
                event: tauri::WindowEvent::Suspended,
                ..
            } => sync_runtime::set_background(app, true),
            #[cfg(mobile)]
            tauri::RunEvent::WindowEvent {
                event: tauri::WindowEvent::Resumed,
                ..
            } => {
                sync_runtime::set_background(app, false);
                let client = app.state::<remote::client::RemoteClient>().inner().clone();
                tauri::async_runtime::spawn(async move { client.wake().await });
            }
            _ => {}
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_is_semver() {
        let parts: Vec<&str> = APP_VERSION.split('.').collect();
        assert_eq!(parts.len(), 3, "expected semver, got {APP_VERSION}");
        assert!(parts.iter().all(|p| p.parse::<u32>().is_ok()));
    }

    /// On Wayland the window icon comes from `<app_id>.desktop`. The app_id is the executable name and the shortcut
    /// file is named after productName, so they must match or the window has no icon.
    #[test]
    fn binary_name_matches_desktop_file_name() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(conf["mainBinaryName"], conf["productName"]);
    }

    #[test]
    fn version_matches_version_file() {
        let file = include_str!("../../VERSION").trim();
        assert_eq!(APP_VERSION, file, "run ./Workflowice.sh sync-version");
    }

    #[test]
    fn webview_message_explains_both_ways_in_every_language() {
        for l in crate::i18n::ALL {
            let t = super::webview_missing_text(l);
            assert!(
                t.contains(".msi") && t.contains("WebView2") && t.contains("https://"),
                "{l:?}"
            );
        }
    }
}
