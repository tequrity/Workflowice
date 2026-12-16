//! Notes: tree, editor, links, files, import and export.

use std::path::PathBuf;

use serde::Serialize;
use tauri::AppHandle;

use crate::error::{AppError, AppResult};
use crate::notes;
use crate::phone_open::PhoneOpen;
use crate::state::AppState;
use crate::store::{self, messages};

use super::S;
use super::attachments::{attachment_open, header};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotesView {
    nodes: Vec<notes::Node>,
    storage: notes::Storage,
}

/// The whole tree, including the trash. Also purges items that have been in the trash for more than 30 days.
#[tauri::command]
pub async fn notes_list(state: S<'_>) -> AppResult<NotesView> {
    let host = state.host.clone();
    state.with(|s| {
        let st = notes::open(&s.conn, &host)?;
        if notes::purge_old(st.as_ref(), store::now_ms()).unwrap_or(0) > 0 {
            let _ = notes_gc(&s.conn, &s.files, st.as_ref());
        }
        Ok(NotesView {
            nodes: st.list()?,
            storage: notes::storage(&s.conn),
        })
    })
}

fn with_notes<T>(
    state: &AppState,
    f: impl FnOnce(&dyn notes::NotesStore, i64) -> AppResult<T>,
) -> AppResult<T> {
    let host = state.host.clone();
    state.with(|s| f(notes::open(&s.conn, &host)?.as_ref(), store::now_ms()))
}

#[tauri::command]
pub async fn note_get(state: S<'_>, id: String) -> AppResult<notes::Note> {
    with_notes(&state, |n, _| n.get(&id))
}

#[tauri::command]
pub async fn note_create(
    state: S<'_>,
    parent: Option<String>,
    kind: String,
    title: String,
    body: Option<String>,
) -> AppResult<notes::Node> {
    with_notes(&state, |n, now| {
        n.create(
            parent.as_deref(),
            &kind,
            &title,
            body.as_deref().unwrap_or(""),
            now,
        )
    })
}

/// Editor autosave.
#[tauri::command]
pub async fn note_save(
    state: S<'_>,
    id: String,
    title: String,
    body: String,
) -> AppResult<notes::Node> {
    with_notes(&state, |n, now| {
        notes::save_with_history(n, &id, &title, &body, now)
    })
}

/// A note's version history, newest first.
#[tauri::command]
pub async fn note_versions(state: S<'_>, id: String) -> AppResult<Vec<notes::Version>> {
    with_notes(&state, |n, _| n.versions(&id))
}

/// Restore a version; the current text goes into the history.
#[tauri::command]
pub async fn note_version_restore(
    state: S<'_>,
    id: String,
    saved_at: i64,
) -> AppResult<notes::Node> {
    with_notes(&state, |n, now| {
        notes::restore_version(n, &id, saved_at, now)
    })
}

/// The note was renamed from `old`: `[[…]]` links in other notes now point to the new name. Separate from autosave,
/// otherwise links would go through every intermediate name while typing.
#[tauri::command]
pub async fn note_relink(state: S<'_>, id: String, old: String) -> AppResult<usize> {
    with_notes(&state, |n, now| {
        notes::links::rename_links(n, &id, &old, now)
    })
}

/// Notes that link to this one.
#[tauri::command]
pub async fn note_backlinks(state: S<'_>, id: String) -> AppResult<Vec<notes::Hit>> {
    with_notes(&state, |n, _| notes::links::backlinks(n, &id))
}

/// All tags with note counts.
#[tauri::command]
pub async fn notes_tags(state: S<'_>) -> AppResult<Vec<notes::links::TagCount>> {
    with_notes(&state, |n, _| notes::links::tags(n))
}

/// Notes with a tag (and nested tags).
#[tauri::command]
pub async fn notes_by_tag(state: S<'_>, tag: String) -> AppResult<Vec<notes::Hit>> {
    with_notes(&state, |n, _| notes::links::by_tag(n, &tag))
}

#[tauri::command]
pub async fn note_icon(state: S<'_>, id: String, icon: String) -> AppResult<notes::Node> {
    with_notes(&state, |n, _| n.set_icon(&id, &icon))
}

#[tauri::command]
pub async fn note_favorite(state: S<'_>, id: String, favorite: bool) -> AppResult<notes::Node> {
    with_notes(&state, |n, _| n.set_favorite(&id, favorite))
}

#[tauri::command]
pub async fn note_move(
    state: S<'_>,
    id: String,
    parent: Option<String>,
    index: usize,
) -> AppResult<()> {
    with_notes(&state, |n, now| {
        n.move_to(&id, parent.as_deref(), index, now)
    })
}

#[tauri::command]
pub async fn note_duplicate(state: S<'_>, id: String) -> AppResult<notes::Node> {
    with_notes(&state, |n, now| notes::duplicate(n, &id, now))
}

#[tauri::command]
pub async fn note_trash(state: S<'_>, id: String) -> AppResult<()> {
    with_notes(&state, |n, now| n.trash(&id, now))
}

#[tauri::command]
pub async fn note_restore(state: S<'_>, id: String) -> AppResult<()> {
    with_notes(&state, |n, now| n.restore(&id, now))
}

#[tauri::command]
pub async fn note_purge(state: S<'_>, id: String) -> AppResult<()> {
    let host = state.host.clone();
    state.with(|s| {
        let st = notes::open(&s.conn, &host)?;
        st.purge(&id)?;
        notes_gc(&s.conn, &s.files, st.as_ref())
    })
}

/// Where the note files for store `st` live.
fn store_media<'a>(
    s: &'a crate::state::Session,
    st: &notes::Storage,
) -> Box<dyn notes::transfer::Media + 'a> {
    match st {
        notes::Storage::Db => Box::new(notes::transfer::DbMedia {
            conn: &s.conn,
            files: &s.files,
            key: &s.key,
            day: store::today(),
        }),
        notes::Storage::Folder { path } => Box::new(notes::transfer::DirMedia {
            root: PathBuf::from(path),
        }),
    }
}

/// "Export to folder…": all notes as `.md`, with files in `assets/`, in a new subfolder of the chosen one (nothing is
/// overwritten). Returns the path of the created folder.
#[tauri::command]
pub async fn notes_export(state: S<'_>, dir: String) -> AppResult<String> {
    let host = state.host.clone();
    state.with(|s| {
        let picked = PathBuf::from(&dir);
        if !picked.is_dir() {
            return Err(AppError::NotFound(crate::tr!(WhatFolder, path = dir)));
        }
        let out = notes::transfer::export_dir(&picked, &store::today());
        std::fs::create_dir_all(&out)?;
        let from = notes::open(&s.conn, &host)?;
        let to = notes::folder::FolderStore::open(out.clone(), &host)?;
        let src = store_media(s, &notes::storage(&s.conn));
        let dst = notes::transfer::DirMedia { root: out.clone() };
        let r = notes::transfer::copy_tree(
            from.as_ref(),
            &to,
            None,
            Some((src.as_ref(), &dst)),
            store::now_ms(),
        );
        crate::datadir::release_lock(&out, &host);
        r?;
        Ok(out.to_string_lossy().into_owned())
    })
}

/// "Import from folder…": a `.md` tree with nested folders and files goes into folder `parent`, or into a new root
/// folder `folder_title`. The source folder is not changed. Returns the number of notes.
#[tauri::command]
pub async fn notes_import(
    state: S<'_>,
    dir: String,
    parent: Option<String>,
    folder_title: String,
) -> AppResult<usize> {
    let host = state.host.clone();
    state.with(|s| {
        let src = PathBuf::from(&dir);
        if !src.is_dir() {
            return Err(AppError::NotFound(crate::tr!(WhatFolder, path = dir)));
        }
        let st = notes::storage(&s.conn);
        if let notes::Storage::Folder { path } = &st {
            let vault = PathBuf::from(path);
            if src.starts_with(&vault) || vault.starts_with(&src) {
                return Err(AppError::Invalid(crate::tr!(FolderIsYourNotes)));
            }
        }
        let store_ = notes::open(&s.conn, &host)?;
        let now = store::now_ms();
        let parent = match parent {
            Some(p) => p,
            None => {
                store_
                    .create(None, notes::FOLDER, &folder_title, "", now)?
                    .id
            }
        };
        let dst = store_media(s, &st);
        let r = notes::transfer::import_dir(
            store_.as_ref(),
            &src,
            &src,
            Some(&parent),
            dst.as_ref(),
            false,
            now,
        )?;
        Ok(r.notes)
    })
}

fn inbox_dir(s: &crate::state::Session) -> PathBuf {
    s.dir.join(notes::transfer::INBOX_DIR)
}

/// "Inbox" (encrypted store only): imports whatever was dropped there into the notes folder `folder_title`. Returns the
/// number of new notes.
#[tauri::command]
pub async fn notes_inbox_take(state: S<'_>, folder_title: String) -> AppResult<usize> {
    let host = state.host.clone();
    state.with(|s| {
        let st = notes::storage(&s.conn);
        let inbox = inbox_dir(s);
        if st != notes::Storage::Db || !inbox.is_dir() {
            return Ok(0);
        }
        let store_ = notes::open(&s.conn, &host)?;
        let dst = store_media(s, &st);
        notes::transfer::take_inbox(
            store_.as_ref(),
            &inbox,
            &folder_title,
            dst.as_ref(),
            store::now_ms(),
        )
    })
}

/// "Open Inbox folder" in the file manager (created if it doesn't exist yet).
#[tauri::command]
pub async fn notes_inbox_open(app: AppHandle, state: S<'_>) -> AppResult<()> {
    let dir = state.with(|s| {
        let d = inbox_dir(s);
        std::fs::create_dir_all(&d)?;
        Ok(d)
    })?;
    use tauri_plugin_opener::OpenerExt;
    app.opener()
        .open_path(dir.to_string_lossy(), None::<&str>)
        .map_err(crate::error::open_failed)
}

/// Removes note files that no note links to any more.
fn notes_gc(
    conn: &rusqlite::Connection,
    files: &crate::files::FileStore,
    st: &dyn notes::NotesStore,
) -> AppResult<()> {
    let bodies: Vec<String> = st
        .list()?
        .iter()
        .filter(|n| n.kind == notes::NOTE)
        .filter_map(|n| st.get(&n.id).ok().map(|x| x.body))
        .collect();
    notes::media::gc(conn, files, &bodies)?;
    Ok(())
}

/// Adds a photo, audio, video or other file to a note; returns the markup to insert into the text.
#[tauri::command]
pub async fn note_media_put(state: S<'_>, request: tauri::ipc::Request<'_>) -> AppResult<String> {
    let bytes = &*crate::upload::request_bytes(&request)?;
    let name = header(&request, "x-name")?;
    let mime = header(&request, "x-mime")?;
    let note = header(&request, "x-note")?;
    let day = header(&request, "x-day")?;
    put_note_media(&state, &name, &mime, bytes, &note, &day)
}

fn put_note_media(
    state: &S<'_>,
    name: &str,
    mime: &str,
    bytes: &[u8],
    note: &str,
    day: &str,
) -> AppResult<String> {
    state.with(|s| match notes::storage(&s.conn) {
        notes::Storage::Db => notes::media::put_db(
            &s.conn,
            &s.files,
            &s.key,
            notes::media::NewFile {
                note_id: note,
                name,
                mime,
                bytes,
                day,
            },
        ),
        notes::Storage::Folder { path } => {
            notes::media::put_vault(std::path::Path::new(&path), name, mime, bytes)
        }
    })
}

/// Adds a file from disk to a note by path, for files dragged or pasted from a file manager when the webview only gives
/// a `file://` address.
#[tauri::command]
pub async fn note_media_put_path(
    state: S<'_>,
    path: String,
    note: String,
    day: String,
) -> AppResult<String> {
    let (name, bytes) = notes::media::read_local(std::path::Path::new(&path))?;
    put_note_media(
        &state,
        &name,
        notes::media::mime_of(&name),
        &bytes,
        &note,
        &day,
    )
}

/// Opens a file from a note with the default application: `att:ID` is an attachment, anything else a file in the notes
/// folder.
#[tauri::command]
pub async fn note_file_open(
    app: AppHandle,
    state: S<'_>,
    target: String,
) -> AppResult<Option<PhoneOpen>> {
    if let Some(id) = target.strip_prefix("att:") {
        return attachment_open(app, state, id.to_string()).await;
    }
    let path = state.with(|s| match notes::storage(&s.conn) {
        notes::Storage::Folder { path } => {
            notes::media::find_in_vault(std::path::Path::new(&path), &target)
                .ok_or_else(|| AppError::NotFound(crate::tr!(WhatFile)))
        }
        notes::Storage::Db => Err(AppError::NotFound(crate::tr!(WhatFile))),
    })?;
    use tauri_plugin_opener::OpenerExt;
    app.opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map(|_| None)
        .map_err(crate::error::open_failed)
}

#[tauri::command]
pub async fn notes_search(state: S<'_>, query: String) -> AppResult<Vec<notes::Hit>> {
    with_notes(&state, |n, _| n.search(&query, 20))
}

/// "To notes" in the chat: a new note from the entry (into folder `parent` or into "From chat"). The entry is not
/// changed.
#[tauri::command]
pub async fn note_from_message(
    state: S<'_>,
    message_id: i64,
    parent: Option<String>,
    folder_title: String,
) -> AppResult<notes::Node> {
    let host = state.host.clone();
    state.with(|s| {
        let m = messages::get(&s.conn, message_id)?;
        let (title, body) = notes::from_message(&m.body, &m.attachments);
        let st = notes::open(&s.conn, &host)?;
        let now = store::now_ms();
        let parent = match parent {
            Some(p) => p,
            None => notes::root_folder(st.as_ref(), &folder_title, now)?.id,
        };
        st.create(Some(&parent), notes::NOTE, &title, &body, now)
    })
}

/// Switches the notes store: everything is copied into the new one, and the profile is switched only after a successful
/// copy. The old store stays as a backup. Returns the number of copied notes and folders.
#[tauri::command]
pub async fn notes_set_storage(
    state: S<'_>,
    storage: notes::Storage,
    into_folder: String,
) -> AppResult<usize> {
    let host = state.host.clone();
    state.with(|s| {
        if notes::storage(&s.conn) == storage {
            return Ok(0);
        }
        let from = notes::open(&s.conn, &host)?;
        let to: Box<dyn notes::NotesStore + '_> = match &storage {
            notes::Storage::Db => Box::new(notes::db::DbStore::new(&s.conn)),
            notes::Storage::Folder { path } => Box::new(notes::folder::FolderStore::open(
                PathBuf::from(path),
                &host,
            )?),
        };
        // Note files are copied too: from the profile into the folder's `assets/` and back.
        let (src, dst) = (
            store_media(s, &notes::storage(&s.conn)),
            store_media(s, &storage),
        );
        let n = notes::copy_all(
            from.as_ref(),
            to.as_ref(),
            &into_folder,
            Some((src.as_ref(), dst.as_ref())),
            store::now_ms(),
        )?;
        drop((from, to));
        notes::set_storage(&s.conn, &storage)?;
        Ok(n)
    })
}
