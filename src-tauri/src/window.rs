//! Main window: shown and raised from the tray, on a repeated app launch, and before questions (quit).

use tauri::{AppHandle, Manager};

/// Unminimizes, shows and focuses the main window.
pub fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        #[cfg(desktop)]
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}
