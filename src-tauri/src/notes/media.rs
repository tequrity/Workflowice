//! Photos, audio, video and files in notes.
//! - Encrypted store: the file is an encrypted profile attachment (`files.rs`) tagged with `note_id`; in the text —
//!   `![name](att:ID)` (media) or `[name](att:ID)` (other file).
//! - Open folder: a regular file in the notes folder's `assets/`; in the text — an Obsidian embed `![[name]]`
//!   (or a link `[[name]]`), which Obsidian finds by name in any folder.

use crate::tr;
use std::fs;
use std::path::{Component, Path, PathBuf};

use rusqlite::{Connection, params};

use crate::error::{AppError, AppResult};
use crate::files::FileStore;

/// Attachments folder inside the open notes folder.
pub const ASSETS: &str = "assets";
/// Largest file: encryption currently processes the whole file in memory.
pub const MAX_BYTES: usize = 200 * 1024 * 1024;

const IMAGE: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "avif"];
const AUDIO: &[&str] = &["mp3", "wav", "ogg", "oga", "m4a", "flac", "opus", "aac"];
const VIDEO: &[&str] = &["mp4", "webm", "mov", "mkv", "ogv", "m4v"];

fn ext(name: &str) -> String {
    Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase()
}

/// File kind: image | audio | video | file — by content type, or by extension if the type is unknown.
pub fn kind_of(mime: &str, name: &str) -> &'static str {
    let e = ext(name);
    if mime.starts_with("image/") || IMAGE.contains(&e.as_str()) {
        "image"
    } else if mime.starts_with("audio/") || AUDIO.contains(&e.as_str()) {
        "audio"
    } else if mime.starts_with("video/") || VIDEO.contains(&e.as_str()) {
        "video"
    } else {
        "file"
    }
}

/// Content type for serving a file from the folder (by extension).
pub fn mime_of(name: &str) -> &'static str {
    match ext(name).as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "bmp" => "image/bmp",
        "avif" => "image/avif",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "m4a" | "aac" => "audio/mp4",
        "flac" => "audio/flac",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "mkv" => "video/x-matroska",
        "ogv" => "video/ogg",
        "pdf" => "application/pdf",
        "txt" | "md" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

/// Brackets and line breaks in the name would break the link markup.
fn label(name: &str) -> String {
    name.chars()
        .map(|c| {
            if matches!(c, '[' | ']' | '|' | '\n' | '\r') {
                ' '
            } else {
                c
            }
        })
        .collect::<String>()
        .trim()
        .to_string()
}

/// Markup for the encrypted store.
pub fn db_ref(id: &str, name: &str, kind: &str) -> String {
    let bang = if kind == "file" { "" } else { "!" };
    format!("{bang}[{}](att:{id})", label(name))
}

/// Markup for the open folder (as in Obsidian).
pub fn vault_ref(name: &str, kind: &str) -> String {
    let bang = if kind == "file" { "" } else { "!" };
    format!("{bang}[[{name}]]")
}

/// A file from disk that the user dragged or pasted from a file manager: only a regular file
/// at an absolute path; the size is checked before reading so an oversized file isn't pulled into memory.
pub fn read_local(path: &Path) -> AppResult<(String, Vec<u8>)> {
    if !path.is_absolute() {
        return Err(AppError::Invalid(tr!(FullPathRequired)));
    }
    let meta = std::fs::metadata(path).map_err(|_| AppError::NotFound(tr!(WhatFile)))?;
    if !meta.is_file() {
        return Err(AppError::Invalid(tr!(NotAFile)));
    }
    if meta.len() > MAX_BYTES as u64 {
        return Err(AppError::Invalid(tr!(
            FileTooBigMax,
            mb = MAX_BYTES / 1024 / 1024
        )));
    }
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| tr!(WhatFile).to_string());
    Ok((name, std::fs::read(path)?))
}

/// A file the user adds to a note.
pub struct NewFile<'a> {
    pub note_id: &'a str,
    pub name: &'a str,
    pub mime: &'a str,
    pub bytes: &'a [u8],
    pub day: &'a str,
}

/// Save a file into the profile's encrypted store as a note attachment.
pub fn put_db(
    conn: &Connection,
    files: &FileStore,
    key: &crate::crypto::SecretKey,
    f: NewFile,
) -> AppResult<String> {
    let NewFile {
        note_id,
        name,
        mime,
        bytes,
        day,
    } = f;
    check_size(bytes)?;
    let kind = kind_of(mime, name);
    let id = files.put(key, bytes)?;
    let res = conn.execute(
        "INSERT INTO attachments(id, day, name, mime, size, kind, url, created_at, note_id) VALUES (?1,?2,?3,?4,?5,?6,NULL,?7,?8)",
        params![id, day, name, mime, bytes.len() as i64, kind, crate::store::now_ms(), note_id],
    );
    if let Err(e) = res {
        let _ = files.remove(&id);
        return Err(e.into());
    }
    Ok(db_ref(&id, name, kind))
}

fn check_size(bytes: &[u8]) -> AppResult<()> {
    if bytes.len() > MAX_BYTES {
        return Err(AppError::Invalid(tr!(
            FileTooBigMax,
            mb = MAX_BYTES / 1024 / 1024
        )));
    }
    Ok(())
}

/// Save a file into the open folder's `assets/`; the name is the user's, and if it already exists — "name (2).ext".
pub fn put_vault(root: &Path, name: &str, mime: &str, bytes: &[u8]) -> AppResult<String> {
    check_size(bytes)?;
    let dir = root.join(ASSETS);
    fs::create_dir_all(&dir)?;
    let clean = super::folder::file_name(name);
    let (stem, e) = match clean.rfind('.') {
        Some(i) if i > 0 => (clean[..i].trim_end().to_string(), clean[i..].to_string()),
        _ => (clean.clone(), String::new()),
    };
    let mut n = 1;
    let mut file = format!("{stem}{e}");
    // Obsidian looks up embeds by name across the whole folder — the name must be unique beyond assets/ too.
    while dir.join(&file).exists() || find_in_vault(root, &file).is_some() {
        n += 1;
        file = format!("{stem} ({n}){e}");
    }
    crate::fsutil::write_atomic(&dir.join(&file), bytes)?;
    Ok(vault_ref(&file, kind_of(mime, &file)))
}

/// A safe relative path inside the folder: no `..`, root or drive letters.
fn safe_rel(name: &str) -> Option<PathBuf> {
    let p = Path::new(name.trim().trim_start_matches('/'));
    if name.is_empty() || p.components().any(|c| !matches!(c, Component::Normal(_))) {
        return None;
    }
    Some(p.to_path_buf())
}

/// The file `![[name]]` points to: first a path from the folder root, then `assets/`, then by name anywhere
/// (like Obsidian), skipping service and hidden folders.
pub fn find_in_vault(root: &Path, name: &str) -> Option<PathBuf> {
    let rel = safe_rel(name)?;
    for p in [root.join(&rel), root.join(ASSETS).join(&rel)] {
        if p.is_file() {
            return Some(p);
        }
    }
    let file = rel.file_name()?.to_os_string();
    let mut stack = vec![(root.to_path_buf(), 0)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(rd) = fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            let hidden = e.file_name().to_string_lossy().starts_with('.');
            if p.is_dir() && !hidden && depth < 12 {
                stack.push((p, depth + 1));
            } else if p.is_file() && e.file_name() == file {
                return Some(p);
            }
        }
    }
    None
}

/// Remove note attachments no note links to anymore (after "delete permanently").
/// `bodies` are the texts of all notes in the current store (including the trash: they can still be restored);
/// the function reads version history from the database itself.
pub fn gc(conn: &Connection, files: &FileStore, bodies: &[String]) -> AppResult<usize> {
    let ids: Vec<String> = conn
        .prepare("SELECT id FROM attachments WHERE note_id IS NOT NULL")?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    // Note texts in the profile database count too (a fallback copy after moving to a folder), and old versions: a
    // photo removed from the text comes back together with a restored version.
    let db_bodies: Vec<String> = conn
        .prepare("SELECT body FROM notes UNION ALL SELECT body FROM note_versions")?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let mut removed = 0;
    for id in ids {
        let needle = format!("att:{id}");
        if bodies
            .iter()
            .chain(db_bodies.iter())
            .any(|b| b.contains(&needle))
        {
            continue;
        }
        conn.execute("DELETE FROM attachments WHERE id = ?1", [&id])?;
        let _ = files.remove(&id);
        removed += 1;
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    /// A file dragged from a file manager is read from disk together with its name; a folder, a relative path
    /// and a missing file are rejected with a reason.
    #[test]
    fn a_dropped_local_file_is_read_with_its_name_and_bad_paths_are_refused() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("кіт.png");
        std::fs::write(&f, b"png").unwrap();
        let (name, bytes) = read_local(&f).unwrap();
        assert_eq!((name.as_str(), bytes.as_slice()), ("кіт.png", &b"png"[..]));
        assert!(matches!(read_local(d.path()), Err(AppError::Invalid(_))));
        assert!(matches!(
            read_local(Path::new("кіт.png")),
            Err(AppError::Invalid(_))
        ));
        assert!(matches!(
            read_local(&d.path().join("нема.png")),
            Err(AppError::NotFound(_))
        ));
    }

    use super::*;

    #[test]
    fn kind_by_type_or_extension() {
        assert_eq!(kind_of("image/png", "x"), "image");
        assert_eq!(kind_of("", "Запис.MP3"), "audio");
        assert_eq!(kind_of("application/octet-stream", "відео.mp4"), "video");
        assert_eq!(kind_of("application/pdf", "рецепт.pdf"), "file");
    }

    #[test]
    fn markup_is_markdown_in_profile_and_obsidian_embed_in_folder() {
        assert_eq!(
            db_ref("ab-1", "фото [1].png", "image"),
            "![фото  1 .png](att:ab-1)"
        );
        assert_eq!(
            db_ref("ab-1", "рецепт.pdf", "file"),
            "[рецепт.pdf](att:ab-1)"
        );
        assert_eq!(vault_ref("фото.png", "image"), "![[фото.png]]");
        assert_eq!(vault_ref("рецепт.pdf", "file"), "[[рецепт.pdf]]");
    }

    #[test]
    fn folder_files_go_to_assets_with_unique_names() {
        let d = tempfile::tempdir().unwrap();
        fs::create_dir_all(d.path().join("Робота")).unwrap();
        fs::write(d.path().join("Робота/скан.png"), b"old").unwrap();
        assert_eq!(
            put_vault(d.path(), "скан.png", "image/png", b"new").unwrap(),
            "![[скан (2).png]]",
            "the name already exists elsewhere in the folder — Obsidian would mix them up"
        );
        assert_eq!(
            put_vault(d.path(), "звіт?.pdf", "application/pdf", b"pdf").unwrap(),
            "[[звіт.pdf]]"
        );
        assert_eq!(
            fs::read(d.path().join("assets/скан (2).png")).unwrap(),
            b"new"
        );
    }

    #[test]
    fn embed_is_found_by_path_assets_or_name_but_never_outside_the_folder() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("vault");
        fs::create_dir_all(root.join("a/b")).unwrap();
        fs::create_dir_all(root.join(".trash/x")).unwrap();
        fs::write(root.join("a/b/фото.png"), b"1").unwrap();
        fs::write(root.join(".trash/x/сховане.png"), b"2").unwrap();
        fs::write(d.path().join("секрет.txt"), b"3").unwrap();
        assert_eq!(
            find_in_vault(&root, "фото.png").unwrap(),
            root.join("a/b/фото.png")
        );
        assert_eq!(
            find_in_vault(&root, "a/b/фото.png").unwrap(),
            root.join("a/b/фото.png")
        );
        assert!(
            find_in_vault(&root, "сховане.png").is_none(),
            "not from the trash or service folders"
        );
        assert!(find_in_vault(&root, "../секрет.txt").is_none());
        assert!(find_in_vault(&root, "/etc/passwd").is_none() || !root.join("etc/passwd").exists());
        assert!(find_in_vault(&root, "").is_none());
    }

    #[test]
    fn gc_removes_only_note_files_nobody_links_to() {
        let c = crate::db::open_memory_for_tests();
        let d = tempfile::tempdir().unwrap();
        let files = FileStore::new(d.path());
        let key = crate::crypto::random_key();
        let used = put_db(
            &c,
            &files,
            &key,
            NewFile {
                note_id: "n1",
                name: "a.png",
                mime: "image/png",
                bytes: b"a",
                day: "2026-12-02",
            },
        )
        .unwrap();
        let gone = put_db(
            &c,
            &files,
            &key,
            NewFile {
                note_id: "n2",
                name: "b.png",
                mime: "image/png",
                bytes: b"b",
                day: "2026-12-02",
            },
        )
        .unwrap();
        let chat = files.put(&key, b"c").unwrap();
        crate::store::attachments::insert(
            &c,
            crate::store::attachments::NewAttachment {
                id: &chat,
                day: "2026-12-02",
                name: "c.png",
                mime: "image/png",
                size: 1,
                kind: "image",
                url: None,
            },
        )
        .unwrap();
        let id = |r: &str| r[r.find("att:").unwrap() + 4..r.len() - 1].to_string();
        // A photo that remains only in an old version of the note (removed from the text) must not be deleted: the
        // version can be restored.
        let in_version = put_db(
            &c,
            &files,
            &key,
            NewFile {
                note_id: "n1",
                name: "v.png",
                mime: "image/png",
                bytes: b"v",
                day: "2026-12-02",
            },
        )
        .unwrap();
        c.execute(
            "INSERT INTO note_versions(note_id, title, body, saved_at) VALUES ('n1', 'стара', ?1, 1)",
            [format!("було {in_version}")],
        )
        .unwrap();
        assert_eq!(gc(&c, &files, &[format!("текст {used}")]).unwrap(), 1);
        assert!(
            crate::store::attachments::get(&c, &id(&in_version)).is_ok(),
            "the photo from the old version is kept"
        );
        assert!(crate::store::attachments::get(&c, &id(&used)).is_ok());
        assert!(crate::store::attachments::get(&c, &id(&gone)).is_err());
        assert!(
            files.get(&key, &id(&gone)).is_err(),
            "the encrypted file itself is removed too"
        );
        assert!(
            crate::store::attachments::get(&c, &chat).is_ok(),
            "chat attachments are left alone"
        );
        assert!(
            crate::store::attachments::for_day(&c, "2026-12-02")
                .unwrap()
                .iter()
                .all(|a| a.id == chat),
            "note files do not show up in the day's attachments"
        );
    }

    #[test]
    fn too_big_file_is_refused() {
        let d = tempfile::tempdir().unwrap();
        assert!(matches!(
            put_vault(d.path(), "x.bin", "", &vec![0u8; MAX_BYTES + 1]),
            Err(AppError::Invalid(_))
        ));
    }
}
