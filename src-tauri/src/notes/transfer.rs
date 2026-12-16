//! Moving notes together with their files: between stores, export to a `.md` folder, import from a folder and
//! the "Inbox". Files in the text are rewritten for the destination store: `att:ID` (profile) ↔ `![[name]]` (folder).

use crate::tr;
use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension};

use super::folder::file_name;
use super::media::{self, NewFile, mime_of};
use super::{FOLDER, NOTE, Node, NotesStore, sorted_children};
use crate::crypto::SecretKey;
use crate::error::AppResult;
use crate::files::FileStore;

/// Where to take note files from and where to put them.
pub trait Media {
    /// File name and bytes for a target from the text (`att:ID`, a name from `![[…]]` or a relative path). `None` — not
    /// found.
    fn read(&self, target: &str) -> Option<(String, Vec<u8>)>;
    /// Put a file into note `note_id`; returns the markup for the text.
    fn put(&self, note_id: &str, name: &str, bytes: &[u8]) -> AppResult<String>;
}

/// Files in the profile's encrypted store.
pub struct DbMedia<'a> {
    pub conn: &'a Connection,
    pub files: &'a FileStore,
    pub key: &'a SecretKey,
    pub day: String,
}

impl Media for DbMedia<'_> {
    fn read(&self, target: &str) -> Option<(String, Vec<u8>)> {
        let id = target.strip_prefix("att:")?;
        let name: String = self
            .conn
            .query_row("SELECT name FROM attachments WHERE id = ?1", [id], |r| {
                r.get(0)
            })
            .optional()
            .ok()??;
        Some((name, self.files.get(self.key, id).ok()?))
    }

    fn put(&self, note_id: &str, name: &str, bytes: &[u8]) -> AppResult<String> {
        media::put_db(
            self.conn,
            self.files,
            self.key,
            NewFile {
                note_id,
                name,
                mime: mime_of(name),
                bytes,
                day: &self.day,
            },
        )
    }
}

/// Files in a plain folder (as in Obsidian): read by name or path, stored in `assets/`.
pub struct DirMedia {
    pub root: PathBuf,
}

impl Media for DirMedia {
    fn read(&self, target: &str) -> Option<(String, Vec<u8>)> {
        if target.starts_with("att:") {
            return None;
        }
        let path = media::find_in_vault(&self.root, &crate::percent::decode(target))?;
        let name = path.file_name()?.to_string_lossy().to_string();
        Some((name, fs::read(&path).ok()?))
    }

    fn put(&self, _note_id: &str, name: &str, bytes: &[u8]) -> AppResult<String> {
        media::put_vault(&self.root, name, mime_of(name), bytes)
    }
}

/// A file link in the text: byte bounds and target.
struct Ref {
    start: usize,
    end: usize,
    target: String,
}

/// The target is a file, not a note or a website: it has an extension, and it is not `.md`.
fn is_file_target(t: &str) -> bool {
    let t = t.trim();
    if t.contains("://") || t.starts_with("mailto:") || t.starts_with('#') {
        return false;
    }
    match t.rsplit_once('.') {
        Some((stem, ext)) => {
            !stem.is_empty()
                && (1..=5).contains(&ext.len())
                && ext.chars().all(|c| c.is_ascii_alphanumeric())
                && !ext.eq_ignore_ascii_case("md")
        }
        None => false,
    }
}

/// All file links: `![…](att:ID)`, `[…](att:ID)`, `![[file.ext]]`, `[[file.ext]]`, `![…](path/file.ext)`.
fn file_refs(body: &str) -> Vec<Ref> {
    let mut out = vec![];
    let b = body.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let bang = b[i] == b'!';
        let at = if bang { i + 1 } else { i };
        if at < b.len() && b[at] == b'[' {
            // [[target|alias]]
            if body[at..].starts_with("[[") {
                if let Some(close) = body[at + 2..].find("]]") {
                    let inner = &body[at + 2..at + 2 + close];
                    let target = inner.split('|').next().unwrap_or("").trim();
                    if !inner.contains(['\n', '[', ']']) && is_file_target(target) {
                        out.push(Ref {
                            start: i,
                            end: at + 2 + close + 2,
                            target: target.to_string(),
                        });
                        i = at + 2 + close + 2;
                        continue;
                    }
                }
            } else if let Some(close) = body[at + 1..].find("](") {
                let label = &body[at + 1..at + 1 + close];
                let rest = at + 1 + close + 2;
                if !label.contains(['\n', '[', ']'])
                    && let Some(paren) = body[rest..].find(')')
                {
                    let target = body[rest..rest + paren].trim();
                    let target = target.trim_start_matches('<').trim_end_matches('>');
                    if !target.contains('\n')
                        && (target.starts_with("att:") || is_file_target(target))
                    {
                        out.push(Ref {
                            start: i,
                            end: rest + paren + 1,
                            target: target.to_string(),
                        });
                        i = rest + paren + 1;
                        continue;
                    }
                }
            }
        }
        i += body[i..].chars().next().map_or(1, char::len_utf8);
    }
    out
}

/// Rewrite the text's files from `src` into `dst` for note `note_id`. Anything not found stays as it was.
pub fn rewrite(body: &str, note_id: &str, src: &dyn Media, dst: &dyn Media) -> AppResult<String> {
    let refs = file_refs(body);
    if refs.is_empty() {
        return Ok(body.to_string());
    }
    let mut out = String::with_capacity(body.len());
    let mut last = 0;
    for r in refs {
        let Some((name, bytes)) = src.read(&r.target) else {
            continue;
        };
        out.push_str(&body[last..r.start]);
        out.push_str(&dst.put(note_id, &name, &bytes)?);
        last = r.end;
    }
    out.push_str(&body[last..]);
    Ok(out)
}

/// How files are moved: from where and to where.
pub type Files<'a> = Option<(&'a dyn Media, &'a dyn Media)>;

fn copy_node(
    from: &dyn NotesStore,
    to: &dyn NotesStore,
    nodes: &[Node],
    n: &Node,
    parent: Option<&str>,
    files: Files,
    now: i64,
) -> AppResult<usize> {
    let body = if n.kind == NOTE {
        from.get(&n.id)?.body
    } else {
        String::new()
    };
    let mut c = to.create(parent, &n.kind, &n.title, &body, now)?;
    if let Some((src, dst)) = files {
        let moved = rewrite(&body, &c.id, src, dst)?;
        if moved != body {
            to.save(&c.id, &c.title, &moved, now)?;
        }
    }
    if !n.icon.is_empty() {
        c = to.set_icon(&c.id, &n.icon)?;
    }
    if n.favorite {
        to.set_favorite(&c.id, true)?;
    }
    let mut count = 1;
    for child in sorted_children(nodes, Some(&n.id)) {
        count += copy_node(from, to, nodes, &child, Some(&c.id), files, now)?;
    }
    Ok(count)
}

/// Copy the whole tree (without the trash) into `to` under `parent`; with files if `files` is set. Returns the node
/// count.
pub fn copy_tree(
    from: &dyn NotesStore,
    to: &dyn NotesStore,
    parent: Option<&str>,
    files: Files,
    now: i64,
) -> AppResult<usize> {
    let nodes = from.list()?;
    let mut n = 0;
    for r in sorted_children(&nodes, None) {
        n += copy_node(from, to, &nodes, &r, parent, files, now)?;
    }
    Ok(n)
}

// ── Import from a folder ───────────────────────────────────────────────────

/// What was found in the folder for import.
#[derive(Debug, Default, PartialEq)]
pub struct Imported {
    pub notes: usize,
    pub folders: usize,
}

/// Whether the folder contains (at any depth) at least one `.md` note: folders with only images are `assets`, not
/// sections.
fn has_md(dir: &Path, depth: usize) -> bool {
    let Ok(rd) = fs::read_dir(dir) else {
        return false;
    };
    rd.flatten().any(|e| {
        let name = e.file_name().to_string_lossy().to_string();
        let p = e.path();
        !name.starts_with('.')
            && ((p.is_file() && name.to_lowercase().ends_with(".md"))
                || (p.is_dir() && depth < 12 && has_md(&p, depth + 1)))
    })
}

fn sorted_entries(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut v: Vec<(String, PathBuf)> = fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| (e.file_name().to_string_lossy().to_string(), e.path()))
                .filter(|(n, _)| !n.starts_with('.'))
                .collect()
        })
        .unwrap_or_default();
    v.sort_by_key(|(n, _)| n.to_lowercase());
    v
}

/// Import folder `dir` as laid out (`Name.md` + a `Name/` folder next to it holding child notes, as in Obsidian and in
/// a Workflowice folder) under `parent`. Files from `![[…]]` and `![](path)` are looked up across the whole `root`
/// folder and stored in `dst`.
/// Standalone non-`.md` files in the root of `dir` (`loose`) become notes containing that file.
pub fn import_dir(
    to: &dyn NotesStore,
    root: &Path,
    dir: &Path,
    parent: Option<&str>,
    dst: &dyn Media,
    loose: bool,
    now: i64,
) -> AppResult<Imported> {
    let src = DirMedia {
        root: root.to_path_buf(),
    };
    let mut out = Imported::default();
    let entries = sorted_entries(dir);
    let mut used_dirs: Vec<String> = vec![];
    // Files referenced by notes go along with them — they don't become separate notes.
    let referenced: Vec<String> = if loose {
        entries
            .iter()
            .filter(|(n, p)| p.is_file() && n.to_lowercase().ends_with(".md"))
            .filter_map(|(_, p)| fs::read(p).ok())
            .flat_map(|b| {
                file_refs(&String::from_utf8_lossy(&b))
                    .into_iter()
                    .map(|r| r.target.rsplit('/').next().unwrap_or("").to_lowercase())
                    .collect::<Vec<_>>()
            })
            .collect()
    } else {
        vec![]
    };
    for (name, path) in &entries {
        if !path.is_file() {
            continue;
        }
        let lower = name.to_lowercase();
        if lower.ends_with(".md") {
            let stem = &name[..name.len() - 3];
            let body = String::from_utf8_lossy(&fs::read(path)?).into_owned();
            let n = to.create(parent, NOTE, stem, &body, now)?;
            let moved = rewrite(&body, &n.id, &src, dst)?;
            if moved != body {
                to.save(&n.id, &n.title, &moved, now)?;
            }
            out.notes += 1;
            let sub = dir.join(stem);
            if sub.is_dir() && has_md(&sub, 0) {
                used_dirs.push(stem.to_string());
                let r = import_dir(to, root, &sub, Some(&n.id), dst, false, now)?;
                out.notes += r.notes;
                out.folders += r.folders;
            }
        } else if loose && !referenced.contains(&lower) {
            let bytes = fs::read(path)?;
            let n = to.create(parent, NOTE, name, "", now)?;
            let link = dst.put(&n.id, name, &bytes)?;
            to.save(&n.id, &n.title, &link, now)?;
            out.notes += 1;
        }
    }
    for (name, path) in &entries {
        if !path.is_dir() || used_dirs.contains(name) || !has_md(path, 0) {
            continue;
        }
        let f = to.create(parent, FOLDER, name, "", now)?;
        out.folders += 1;
        let r = import_dir(to, root, path, Some(&f.id), dst, false, now)?;
        out.notes += r.notes;
        out.folders += r.folders;
    }
    Ok(out)
}

// ── "Inbox" ─────────────────────────────────────────────────────────────

/// The "Inbox" folder in the profile: whatever is put there, the app takes into notes (encrypted store only).
pub const INBOX_DIR: &str = "Вхідні";
/// A file modified within the last seconds is probably still being copied — it will be picked up next time.
pub const INBOX_SETTLE_MS: i64 = 10_000;

fn newest_mtime(p: &Path, depth: usize) -> i64 {
    let own = fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as i64);
    if !p.is_dir() || depth > 12 {
        return own;
    }
    sorted_entries(p)
        .iter()
        .map(|(_, c)| newest_mtime(c, depth + 1))
        .fold(own, i64::max)
}

/// Take the Inbox contents into the root notes folder `folder_title` and remove the originals. Settled items (unchanged
/// for the last [`INBOX_SETTLE_MS`]) are first moved into a service subfolder: if the import fails, everything is put
/// back. Returns the number of new notes.
pub fn take_inbox(
    to: &dyn NotesStore,
    inbox: &Path,
    folder_title: &str,
    dst: &dyn Media,
    now: i64,
) -> AppResult<usize> {
    let ready: Vec<PathBuf> = sorted_entries(inbox)
        .into_iter()
        .map(|(_, p)| p)
        .filter(|p| now - newest_mtime(p, 0) >= INBOX_SETTLE_MS)
        .collect();
    if ready.is_empty() {
        return Ok(0);
    }
    let stage = inbox.join(".taking");
    if stage.exists() {
        // Leftovers from an interrupted run: put them back into the Inbox so nothing is lost.
        for (_, p) in sorted_entries(&stage) {
            let _ = fs::rename(&p, inbox.join(p.file_name().expect("has a file name")));
        }
        let _ = fs::remove_dir_all(&stage);
        return Ok(0);
    }
    fs::create_dir_all(&stage)?;
    for p in &ready {
        fs::rename(p, stage.join(p.file_name().expect("has a file name")))?;
    }
    let folder = super::root_folder(to, folder_title, now)?;
    match import_dir(to, &stage, &stage, Some(&folder.id), dst, true, now) {
        Ok(r) => {
            fs::remove_dir_all(&stage)?;
            Ok(r.notes)
        }
        Err(e) => {
            for p in &ready {
                let _ = fs::rename(stage.join(p.file_name().expect("has a file name")), p);
            }
            let _ = fs::remove_dir_all(&stage);
            Err(e)
        }
    }
}

/// Export folder inside the chosen one: "Workflowice — notes <date>" (localized), or with a number if it already exists.
pub fn export_dir(picked: &Path, stamp: &str) -> PathBuf {
    let base = tr!(ExportFolderName, stamp = stamp).to_string();
    let mut p = picked.join(file_name(&base));
    let mut n = 1;
    while p.exists() {
        n += 1;
        p = picked.join(file_name(&format!("{base} ({n})")));
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notes::db::DbStore;
    use crate::notes::folder::FolderStore;

    const PNG: &[u8] = b"\x89PNG fake";

    fn body_of(s: &dyn NotesStore, title: &str) -> String {
        let n = s
            .list()
            .unwrap()
            .into_iter()
            .find(|n| n.title == title)
            .unwrap_or_else(|| panic!("no «{title}»"));
        s.get(&n.id).unwrap().body
    }

    #[test]
    fn finds_file_links_but_not_notes_or_sites() {
        let b = "![фото](att:abc) [звіт](att:d1) ![[кіт.png]] [[рецепт.pdf|рецепт]] [[Нотатка]] [[v1.2 план.md]] ![](assets/a%20b.jpg) [сайт](https://x.ua/a.png) `![[код.png]]`";
        let t: Vec<String> = file_refs(b).into_iter().map(|r| r.target).collect();
        assert_eq!(
            t,
            vec![
                "att:abc",
                "att:d1",
                "кіт.png",
                "рецепт.pdf",
                "assets/a%20b.jpg",
                "код.png"
            ]
        );
    }

    #[test]
    fn switching_from_profile_to_folder_and_back_moves_files_too() {
        let c = crate::db::open_memory_for_tests();
        let d = tempfile::tempdir().unwrap();
        let files = FileStore::new(d.path().join("files"));
        let key = crate::crypto::random_key();
        let db = DbStore::new(&c);
        let dbm = DbMedia {
            conn: &c,
            files: &files,
            key: &key,
            day: "2026-12-02".into(),
        };
        let n = db.create(None, NOTE, "Фото", "", 1).unwrap();
        let link = dbm.put(&n.id, "кіт.png", PNG).unwrap();
        db.save(&n.id, "Фото", &format!("Ось:\n\n{link}"), 2)
            .unwrap();

        let vault = d.path().join("vault");
        fs::create_dir_all(&vault).unwrap();
        let folder = FolderStore::open(vault.clone(), "pc").unwrap();
        let vm = DirMedia {
            root: vault.clone(),
        };
        assert_eq!(
            copy_tree(&db, &folder, None, Some((&dbm, &vm)), 3).unwrap(),
            1
        );
        assert_eq!(body_of(&folder, "Фото"), "Ось:\n\n![[кіт.png]]");
        assert_eq!(
            fs::read(vault.join("assets/кіт.png")).unwrap(),
            PNG,
            "the file is a plain file nearby, visible to Obsidian"
        );

        let c2 = crate::db::open_memory_for_tests();
        let db2 = DbStore::new(&c2);
        let dbm2 = DbMedia {
            conn: &c2,
            files: &files,
            key: &key,
            day: "2026-12-02".into(),
        };
        copy_tree(&folder, &db2, None, Some((&vm, &dbm2)), 4).unwrap();
        let back = body_of(&db2, "Фото");
        let id = back.split("att:").nth(1).unwrap().trim_end_matches(')');
        assert!(back.starts_with("Ось:\n\n![кіт.png](att:"));
        assert_eq!(
            dbm2.read(&format!("att:{id}")).unwrap(),
            ("кіт.png".to_string(), PNG.to_vec())
        );
    }

    fn write(p: &Path, s: &[u8]) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, s).unwrap();
    }

    /// An Obsidian-style folder: a note with children, a folder with a note, assets with an image, a hidden service
    /// folder.
    fn obsidian_like(root: &Path) {
        write(
            &root.join("Мак.md"),
            "Рецепти ![[кіт.png]] і ![](assets/кіт.png)".as_bytes(),
        );
        write(&root.join("Мак/Рулети.md"), b"rye");
        write(&root.join("Робота/Випічка.md"), b"- [ ] 1");
        write(&root.join("assets/kit.txt"), b"x");
        write(&root.join("assets/кіт.png"), PNG);
        write(&root.join(".obsidian/app.json"), b"{}");
    }

    #[test]
    fn import_keeps_nesting_and_files_and_skips_service_folders() {
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("src");
        obsidian_like(&src);
        let c = crate::db::open_memory_for_tests();
        let files = FileStore::new(d.path().join("files"));
        let key = crate::crypto::random_key();
        let db = DbStore::new(&c);
        let dbm = DbMedia {
            conn: &c,
            files: &files,
            key: &key,
            day: "2026-12-02".into(),
        };
        let into = db.create(None, FOLDER, "Імпорт", "", 1).unwrap();
        let r = import_dir(&db, &src, &src, Some(&into.id), &dbm, false, 2).unwrap();
        assert_eq!(
            r,
            Imported {
                notes: 3,
                folders: 1
            }
        );
        let nodes = db.list().unwrap();
        let path = |t: &str| {
            super::super::path_of(&nodes, &nodes.iter().find(|n| n.title == t).unwrap().id)
        };
        assert_eq!(path("Рулети"), vec!["Імпорт", "Мак"]);
        assert_eq!(path("Випічка"), vec!["Імпорт", "Робота"]);
        assert!(
            !nodes
                .iter()
                .any(|n| n.title == "assets" || n.title == ".obsidian")
        );
        let body = body_of(&db, "Мак");
        assert_eq!(
            body.matches("](att:").count(),
            2,
            "both image references point to the encrypted store: {body}"
        );
        assert!(
            fs::read(src.join("assets/кіт.png")).is_ok(),
            "import changes nothing in the source folder"
        );
    }

    #[test]
    fn inbox_takes_settled_items_and_removes_originals() {
        let d = tempfile::tempdir().unwrap();
        let inbox = d.path().join(INBOX_DIR);
        write(&inbox.join("Ідея.md"), "Дивись ![[схема.png]]".as_bytes());
        write(&inbox.join("схема.png"), PNG);
        write(&inbox.join("меню.pdf"), b"%PDF");
        write(&inbox.join("Проєкт/План.md"), b"1. ...");
        let c = crate::db::open_memory_for_tests();
        let files = FileStore::new(d.path().join("files"));
        let key = crate::crypto::random_key();
        let db = DbStore::new(&c);
        let dbm = DbMedia {
            conn: &c,
            files: &files,
            key: &key,
            day: "2026-12-02".into(),
        };
        let now = crate::store::now_ms();
        assert_eq!(
            take_inbox(&db, &inbox, "Вхідні", &dbm, now).unwrap(),
            0,
            "a just-added item may still be copying"
        );
        assert!(inbox.join("Ідея.md").exists());

        let later = now + INBOX_SETTLE_MS + 1_000;
        assert_eq!(take_inbox(&db, &inbox, "Вхідні", &dbm, later).unwrap(), 3);
        let titles: Vec<String> = db.list().unwrap().into_iter().map(|n| n.title).collect();
        assert!(
            titles.contains(&"Вхідні".into())
                && titles.contains(&"Ідея".into())
                && titles.contains(&"План".into())
                && titles.contains(&"меню.pdf".into())
        );
        assert!(
            !titles.contains(&"схема.png".into()),
            "an image from a note stays in the note, not separate"
        );
        assert!(body_of(&db, "меню.pdf").starts_with("[меню.pdf](att:"));
        assert_eq!(
            fs::read_dir(&inbox).unwrap().count(),
            0,
            "originals removed"
        );
        assert_eq!(take_inbox(&db, &inbox, "Вхідні", &dbm, later).unwrap(), 0);
    }

    #[test]
    fn export_folder_never_overwrites() {
        let d = tempfile::tempdir().unwrap();
        let a = export_dir(d.path(), "2026-12-02");
        assert!(a.ends_with("Workflowice — нотатки 2026-12-02"));
        fs::create_dir_all(&a).unwrap();
        assert!(
            export_dir(d.path(), "2026-12-02").ends_with("Workflowice — нотатки 2026-12-02 (2)")
        );
    }
}
