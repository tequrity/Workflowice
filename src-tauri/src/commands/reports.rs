//! The daily report: editing, versions, copy and export.

use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::compose::{self, Lang};
use crate::error::{AppError, AppResult};
use crate::store::{self, events, messages, reports, settings};

use super::S;

#[tauri::command]
pub async fn report_get(state: S<'_>, day: String) -> AppResult<reports::Report> {
    state.with(|s| reports::get(&s.conn, &day))
}

#[tauri::command]
pub async fn report_save(
    state: S<'_>,
    day: String,
    content: String,
    base: Option<String>,
) -> AppResult<reports::Report> {
    // Changed entry names (`- name`) propagate to the chat and tasks. Compared against what the editor loaded (`base`),
    // not the current report: otherwise a stale editor would revert a rename made in the chat.
    state.with(|s| {
        let old = match base {
            Some(b) => b,
            None => reports::get(&s.conn, &day)?.content,
        };
        let r = reports::save(&s.conn, &day, &content, store::now_ms())?;
        messages::sync_titles_from_report(&s.conn, &day, &old, &r.content)?;
        Ok(r)
    })
}

#[tauri::command]
pub async fn report_versions(state: S<'_>, day: String) -> AppResult<Vec<reports::ReportVersion>> {
    state.with(|s| reports::versions(&s.conn, &day))
}

#[tauri::command]
pub async fn report_restore(state: S<'_>, version_id: i64) -> AppResult<reports::Report> {
    state.with(|s| reports::restore(&s.conn, version_id, store::now_ms()))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MonthMarks {
    report_days: Vec<String>,
    event_days: Vec<String>,
}

#[tauri::command]
pub async fn calendar_marks(state: S<'_>, from: String, to: String) -> AppResult<MonthMarks> {
    state.with(|s| {
        let mut event_days: Vec<String> = events::list_range(&s.conn, &from, &to)?
            .into_iter()
            .map(|e| e.day)
            .collect();
        event_days.dedup();
        Ok(MonthMarks {
            report_days: reports::days_with_content(&s.conn, &from, &to)?,
            event_days,
        })
    })
}

#[tauri::command]
pub async fn report_compose(
    state: S<'_>,
    day: String,
    details: bool,
    lang: String,
) -> AppResult<String> {
    state.with(|s| {
        compose::compose_view(&s.conn, &day, details, Lang::parse(&lang), store::now_ms())
    })
}

/// Expands or collapses a topic (`message`) or sub-item (`step`) in the report.
#[tauri::command]
pub async fn report_toggle(state: S<'_>, kind: String, id: i64, open: bool) -> AppResult<()> {
    state.with(|s| match kind.as_str() {
        "message" => store::messages::set_report_open(&s.conn, id, Some(open)),
        "step" => store::processes::set_report_open(&s.conn, id, Some(open)),
        _ => Err(AppError::Invalid(crate::tr!(
            UnknownReportItem,
            kind = kind
        ))),
    })
}

/// "Expand all" / "Collapse all" for the day's report.
#[tauri::command]
pub async fn report_open_all(state: S<'_>, day: String, open: bool) -> AppResult<()> {
    state.with(|s| compose::set_all_open(&s.conn, &day, open))
}

#[tauri::command]
pub async fn report_clipboard(
    state: S<'_>,
    day: String,
    details: bool,
    lang: String,
) -> AppResult<String> {
    state.with(|s| {
        compose::for_clipboard(&s.conn, &day, details, Lang::parse(&lang), store::now_ms())
    })
}

/// Temporary export folder on the phone: `<cache>/open/export/<login>`. The Android bridge (`OpenFile.kt`) accepts only
/// the `export` folder, and the folder inside it becomes a folder in "Downloads".
fn export_staging(temp_dir: &Path, login: &str) -> PathBuf {
    temp_dir.join("export").join(login)
}

/// Export to `.md`: into the folder from the settings (`exportDir`) or, if not set, into
/// "Documents/Workflowice/<login>"; on the phone, see [`export_staging`].
#[tauri::command]
pub async fn report_export(
    app: AppHandle,
    state: S<'_>,
    day: String,
    details: bool,
    lang: String,
) -> AppResult<String> {
    let docs = app
        .path()
        .document_dir()
        .unwrap_or_else(|_| state.data_dir.join("export"));
    state.with(|s| {
        let dir = if cfg!(mobile) {
            // Phone: the Files app can't see the app's own folder, and Tauri has no folder picker there. The report is
            // written to a temporary folder, and the page copies it to "Downloads/Workflowice/<login>" (MediaStore) or
            // hands it to "Share". The folder is emptied each time, so only this report is copied.
            let d = export_staging(&state.temp_dir, &s.meta.login);
            let _ = std::fs::remove_dir_all(&d);
            d
        } else {
            settings::get(&s.conn, "exportDir")?
                .and_then(|v| v.as_str().map(PathBuf::from))
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or_else(|| docs.join("Workflowice").join(&s.meta.login))
        };
        let p = compose::export(
            &s.conn,
            &s.files,
            &s.key,
            &dir,
            &day,
            details,
            Lang::parse(&lang),
            store::now_ms(),
        )?;
        Ok(p.display().to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phone_export_goes_to_a_per_login_folder_inside_the_shared_cache() {
        let p = export_staging(Path::new("/c/open"), "ann");
        assert_eq!(p, Path::new("/c/open/export/ann"));
    }
}
