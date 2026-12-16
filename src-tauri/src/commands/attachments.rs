//! Attachments: storing, saving and opening files.

use std::path::{Path, PathBuf};

use tauri::AppHandle;

use crate::error::{AppError, AppResult};
use crate::phone_open::PhoneOpen;
use crate::store::attachments;

use super::S;

pub(super) fn header(req: &tauri::ipc::Request<'_>, name: &str) -> AppResult<String> {
    let raw = req
        .headers()
        .get(name)
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| AppError::Invalid(crate::tr!(MissingHeader, name = name)))?;
    Ok(crate::percent::decode(raw))
}

/// Stores a file (the body is the bytes, see `upload`). Headers: `x-name`, `x-mime`, `x-kind`, `x-day` (URI-encoded).
#[tauri::command]
pub async fn attachment_put(
    state: S<'_>,
    request: tauri::ipc::Request<'_>,
) -> AppResult<attachments::Attachment> {
    let bytes = &*crate::upload::request_bytes(&request)?;
    let name = header(&request, "x-name")?;
    let mime = header(&request, "x-mime")?;
    let kind = header(&request, "x-kind")?;
    let day = header(&request, "x-day")?;
    state.with(|s| {
        let id = s.files.put(&s.key, bytes)?;
        attachments::insert(
            &s.conn,
            attachments::NewAttachment {
                id: &id,
                day: &day,
                name: &name,
                mime: &mime,
                size: bytes.len() as i64,
                kind: &kind,
                url: None,
            },
        )
        .inspect_err(|_| {
            let _ = s.files.remove(&id);
        })
    })
}

#[tauri::command]
pub async fn attachment_add_link(
    state: S<'_>,
    day: String,
    url: String,
    name: Option<String>,
) -> AppResult<attachments::Attachment> {
    let url = url.trim().to_string();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err(AppError::Invalid(crate::tr!(LinkMustBeHttp)));
    }
    let id = uuid::Uuid::new_v4().to_string();
    let label = name
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| url.clone());
    state.with(|s| {
        attachments::insert(
            &s.conn,
            attachments::NewAttachment {
                id: &id,
                day: &day,
                name: &label,
                mime: "text/uri-list",
                size: 0,
                kind: "link",
                url: Some(&url),
            },
        )
    })
}

#[tauri::command]
pub async fn attachments_day(state: S<'_>, day: String) -> AppResult<Vec<attachments::Attachment>> {
    state.with(|s| attachments::for_day(&s.conn, &day))
}

#[tauri::command]
pub async fn attachment_delete(state: S<'_>, id: String) -> AppResult<()> {
    state.with(|s| {
        attachments::delete(&s.conn, &id)?;
        s.files.remove(&id)
    })
}

/// "Save as…": writes a decrypted copy to a path the user chose.
#[tauri::command]
pub async fn attachment_save_as(
    app: AppHandle,
    state: S<'_>,
    id: String,
    path: String,
) -> AppResult<()> {
    crate::sync_runtime::ensure_local(&app, &id).await;
    let bytes = state.with(|s| s.files.get(&s.key, &id))?;
    crate::fsutil::write_atomic(&PathBuf::from(path), &bytes)
}

/// "Open": opens a temporary decrypted copy with the default application. Copies are deleted when the profile is locked
/// and when the app quits. On the phone only the path is returned and the page opens the copy itself, because Tauri
/// can't open files through the system on Android.
#[tauri::command]
pub async fn attachment_open(
    app: AppHandle,
    state: S<'_>,
    id: String,
) -> AppResult<Option<PhoneOpen>> {
    crate::sync_runtime::ensure_local(&app, &id).await;
    let (att, bytes) = state.with(|s| {
        let a = attachments::get(&s.conn, &id)?;
        let b = if a.kind == "link" {
            vec![]
        } else {
            s.files.get(&s.key, &id)?
        };
        Ok((a, b))
    })?;
    use tauri_plugin_opener::OpenerExt;
    if att.kind == "link" {
        let url = att.url.unwrap_or_default();
        return app
            .opener()
            .open_url(url, None::<&str>)
            .map(|_| None)
            .map_err(crate::error::open_failed);
    }
    let path = write_open_copy(&state.temp_dir, &id, &att.name, &bytes)?;
    if cfg!(mobile) {
        return Ok(Some(PhoneOpen {
            path: path.to_string_lossy().into_owned(),
            mime: att.mime,
        }));
    }
    app.opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map(|_| None)
        .map_err(crate::error::open_failed)
}

/// The decrypted copy for another application: only this OS user may list the folder and read the file.
fn write_open_copy(temp_dir: &Path, id: &str, name: &str, bytes: &[u8]) -> AppResult<PathBuf> {
    let dir = temp_dir.join(id);
    crate::fsutil::private_dir(temp_dir)?;
    crate::fsutil::private_dir(&dir)?;
    let path = dir.join(compose_safe_name(name));
    crate::fsutil::write_private(&path, bytes)?;
    Ok(path)
}

fn compose_safe_name(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if "/\\:*?\"<>|".contains(c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    if s.trim_matches('.').is_empty() {
        "file".into()
    } else {
        s
    }
}

#[cfg(all(test, unix))]
mod open_copy_tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn mode(p: &Path) -> u32 {
        std::fs::metadata(p).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn the_decrypted_copy_is_closed_to_other_users_of_the_computer() {
        let t = tempfile::tempdir().unwrap();
        let open = t.path().join("cache/open");
        // A folder left by an earlier version with ordinary permissions.
        std::fs::create_dir_all(open.join("id")).unwrap();
        std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o755)).unwrap();
        let p = write_open_copy(&open, "id", "a/b.pdf", b"decrypted").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"decrypted");
        assert_eq!(p, open.join("id/a_b.pdf"));
        assert_eq!(mode(&open), 0o700);
        assert_eq!(mode(p.parent().unwrap()), 0o700);
        assert_eq!(mode(&p), 0o600);
    }
}
