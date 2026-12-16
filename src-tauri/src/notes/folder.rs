//! Notes in an open `.md` folder compatible with Obsidian. NOT encrypted — the user chooses this deliberately,
//! with a warning in the settings.
//!
//! On-disk layout:
//! - a note is `Name.md`; its child notes and folders live in a `Name/` folder next to it (like a Notion export);
//! - a folder is just a folder;
//! - service data (ids, icons, favorites, order, trash) lives in `.workflowice/meta.json`;
//! - trash is `.trash/<id>/…`; the lock against two PCs is `.workflowice.lock` (as in the data folder).
//!
//! Files added, changed or deleted by other programs are picked up on every access (sync with the
//! disk); hidden (dot) files and non-`.md` files are left alone.

use crate::tr;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

use super::{
    FOLDER, Hit, NOTE, Node, Note, NotesStore, check_body, check_move, clean_title, reorder,
    scan_search, sorted_children, validate_kind,
};
use crate::datadir;
use crate::error::{AppError, AppResult};
use crate::fsutil;

const META_DIR: &str = ".workflowice";
const META_FILE: &str = "meta.json";
const TRASH_DIR: &str = ".trash";
/// Version history: `.workflowice/versions/<id>/<time>.json` (Obsidian does not show hidden folders).
const VERSIONS_DIR: &str = "versions";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Entry {
    /// Path from the folder root joined with `/`, without `.md`.
    path: String,
    kind: String,
    title: String,
    icon: String,
    favorite: bool,
    position: i64,
    created_at: i64,
    updated_at: i64,
    deleted_at: Option<i64>,
    /// Only for a root in the trash: where it was deleted from (to put it back in place).
    parent_id: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Meta {
    version: u32,
    nodes: BTreeMap<String, Entry>,
}

pub struct FolderStore {
    root: PathBuf,
}

/// File name from a title: no characters forbidden on Windows and Linux, no leading dot (hidden file),
/// not reserved (CON, NUL…), up to 120 characters.
pub fn file_name(title: &str) -> String {
    let mut s: String = title
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                ' '
            } else {
                c
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    s = s
        .trim_start_matches('.')
        .trim_end_matches(['.', ' '])
        .chars()
        .take(120)
        .collect::<String>()
        .trim_end_matches(['.', ' '])
        .to_string();
    if s.is_empty() {
        s = tr!(Untitled).to_string();
    }
    let upper = s.to_uppercase();
    let reserved = ["CON", "PRN", "AUX", "NUL"].contains(&upper.as_str())
        || ((upper.starts_with("COM") || upper.starts_with("LPT"))
            && upper.len() == 4
            && upper.as_bytes()[3].is_ascii_digit());
    if reserved {
        s.push('_');
    }
    s
}

fn join(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        name.to_string()
    } else {
        format!("{parent}/{name}")
    }
}

fn parent_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(p, _)| p)
}

fn name_of(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, n)| n)
}

/// File modification time = time of saving in the app: the "once per 5 minutes" version-history rule counts from it,
/// and changes by other programs are still visible (they set their own time).
fn set_mtime(p: &Path, at: i64) {
    if at > 0
        && let Ok(f) = fs::File::options().write(true).open(p)
    {
        let _ = f.set_modified(UNIX_EPOCH + std::time::Duration::from_millis(at as u64));
    }
}

fn mtime_ms(p: &Path) -> Option<i64> {
    fs::metadata(p)
        .ok()?
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|d| d.as_millis() as i64)
}

fn in_subtree(path: &str, root: &str) -> bool {
    path == root || path.starts_with(&format!("{root}/"))
}

impl FolderStore {
    /// The folder must exist (a removable drive is not recreated, just like the data folder) and must not be open on
    /// another computer right now.
    pub fn open(root: PathBuf, host: &str) -> AppResult<Self> {
        if !root.is_dir() {
            return Err(AppError::NotFound(tr!(
                WhatNotesFolder,
                path = root.display()
            )));
        }
        let now = crate::store::now_ms();
        if let Some(l) = datadir::busy_by_other(&root, host, now) {
            return Err(AppError::Conflict(tr!(NotesFolderLocked, host = l.host)));
        }
        let _ = datadir::touch_lock(&root, host, now);
        // A notes folder from TimeTracker, the app's former name: its service folder `.timetracker` becomes
        // `.workflowice`.
        let (legacy, meta) = (
            root.join(crate::legacy::LEGACY_NOTES_META),
            root.join(META_DIR),
        );
        if legacy.is_dir() && !meta.exists() {
            fs::rename(&legacy, &meta)?;
        }
        Ok(Self { root })
    }

    fn file(&self, path: &str) -> PathBuf {
        let mut p = self.root.clone();
        for part in path.split('/') {
            p.push(part);
        }
        p.set_file_name(format!("{}.md", name_of(path)));
        p
    }

    fn dir(&self, path: &str) -> PathBuf {
        path.split('/')
            .fold(self.root.clone(), |p, part| p.join(part))
    }

    fn meta_path(&self) -> PathBuf {
        self.root.join(META_DIR).join(META_FILE)
    }

    fn write_meta(&self, m: &Meta) -> AppResult<()> {
        fs::create_dir_all(self.root.join(META_DIR))?;
        fsutil::write_atomic(&self.meta_path(), &serde_json::to_vec_pretty(m)?)
    }

    /// What is on disk right now: path → kind (folder or note).
    fn scan(&self) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        let mut stack = vec![String::new()];
        while let Some(rel) = stack.pop() {
            let Ok(rd) = fs::read_dir(if rel.is_empty() {
                self.root.clone()
            } else {
                self.dir(&rel)
            }) else {
                continue;
            };
            let entries: Vec<_> = rd.flatten().collect();
            let mut notes = std::collections::HashSet::new();
            for e in &entries {
                let name = e.file_name().to_string_lossy().to_string();
                if name.starts_with('.') {
                    continue;
                }
                if e.path().is_file() && name.to_lowercase().ends_with(".md") {
                    let stem = name[..name.len() - 3].to_string();
                    out.insert(join(&rel, &stem), NOTE.to_string());
                    notes.insert(stem);
                }
            }
            for e in &entries {
                let name = e.file_name().to_string_lossy().to_string();
                if name.starts_with('.') || !e.path().is_dir() {
                    continue;
                }
                let p = join(&rel, &name);
                if !notes.contains(&name) {
                    out.insert(p.clone(), FOLDER.to_string());
                }
                stack.push(p);
            }
        }
        out
    }

    /// Service data reconciled with the disk: new on-disk items appear, vanished ones are removed.
    fn load(&self) -> AppResult<Meta> {
        let mut m: Meta = fs::read(self.meta_path())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let disk = self.scan();
        let before = m.nodes.len();
        let mut changed = false;
        m.nodes.retain(|_, e| {
            let keep = if e.deleted_at.is_some() {
                true
            } else {
                disk.get(&e.path) == Some(&e.kind)
            };
            changed |= !keep;
            keep
        });
        let known: std::collections::HashSet<String> = m
            .nodes
            .values()
            .filter(|e| e.deleted_at.is_none())
            .map(|e| e.path.clone())
            .collect();
        for (path, kind) in &disk {
            if known.contains(path) {
                continue;
            }
            let at = mtime_ms(&if kind == NOTE {
                self.file(path)
            } else {
                self.dir(path)
            })
            .unwrap_or(0);
            let siblings = m
                .nodes
                .values()
                .filter(|e| e.deleted_at.is_none() && parent_of(&e.path) == parent_of(path))
                .count() as i64;
            m.nodes.insert(
                uuid::Uuid::new_v4().to_string(),
                Entry {
                    path: path.clone(),
                    kind: kind.clone(),
                    title: name_of(path).to_string(),
                    position: siblings,
                    created_at: at,
                    updated_at: at,
                    ..Default::default()
                },
            );
            changed = true;
        }
        if changed || before != m.nodes.len() || m.version == 0 {
            m.version = 1;
            self.write_meta(&m)?;
        }
        Ok(m)
    }

    fn live<'m>(m: &'m Meta, id: &str) -> AppResult<&'m Entry> {
        m.nodes
            .get(id)
            .filter(|e| e.deleted_at.is_none())
            .ok_or_else(|| AppError::NotFound(tr!(WhatFolderOrNote)))
    }

    fn id_by_path(m: &Meta, path: &str, deleted: bool) -> Option<String> {
        m.nodes
            .iter()
            .find(|(_, e)| e.path == path && e.deleted_at.is_some() == deleted)
            .map(|(id, _)| id.clone())
    }

    fn nodes(&self, m: &Meta) -> Vec<Node> {
        let by_path: HashMap<&str, &String> = m
            .nodes
            .iter()
            .map(|(id, e)| (e.path.as_str(), id))
            .collect();
        m.nodes
            .iter()
            .map(|(id, e)| {
                let p = parent_of(&e.path);
                let parent = if p.is_empty() {
                    None
                } else {
                    by_path.get(p).map(|s| s.to_string())
                };
                let parent = if e.deleted_at.is_some() && parent.is_none() {
                    e.parent_id.clone()
                } else {
                    parent
                };
                let updated = if e.kind == NOTE && e.deleted_at.is_none() {
                    mtime_ms(&self.file(&e.path)).unwrap_or(e.updated_at)
                } else {
                    e.updated_at
                };
                Node {
                    id: id.clone(),
                    parent_id: parent,
                    kind: e.kind.clone(),
                    title: e.title.clone(),
                    icon: e.icon.clone(),
                    favorite: e.favorite,
                    position: e.position,
                    created_at: e.created_at,
                    updated_at: updated,
                    deleted_at: e.deleted_at,
                }
            })
            .collect()
    }

    /// A free name among siblings in folder `parent` (neither `name.md` nor folder `name/`); `own` is the node's
    /// current path.
    fn free_name(&self, parent: &str, title: &str, own: Option<&str>) -> String {
        let base = file_name(title);
        let taken = |name: &str| {
            let p = join(parent, name);
            own != Some(p.as_str()) && (self.file(&p).exists() || self.dir(&p).exists())
        };
        if !taken(&base) {
            return base;
        }
        (2..)
            .map(|i| format!("{base} ({i})"))
            .find(|n| !taken(n))
            .unwrap_or(base)
    }

    /// Moves the node's file and folder to a new path and rewrites the paths of everything nested.
    fn relocate(&self, m: &mut Meta, from: &str, to: &str) -> AppResult<()> {
        if from == to {
            return Ok(());
        }
        if let Some(p) = self.dir(to).parent() {
            fs::create_dir_all(p)?;
        }
        if self.file(from).exists() {
            fs::rename(self.file(from), self.file(to))?;
        }
        if self.dir(from).is_dir() {
            fs::rename(self.dir(from), self.dir(to))?;
        }
        for e in m.nodes.values_mut() {
            if in_subtree(&e.path, from) {
                e.path = format!("{to}{}", &e.path[from.len()..]);
            }
        }
        Ok(())
    }

    /// Folder for child nodes: for a folder it is the folder itself, for a note it is the folder with its name next to
    /// it.
    fn children_dir(&self, m: &Meta, parent: Option<&str>) -> AppResult<String> {
        Ok(match parent {
            None => String::new(),
            Some(p) => {
                let path = Self::live(m, p)?.path.clone();
                fs::create_dir_all(self.dir(&path))?;
                path
            }
        })
    }

    fn renumber(m: &mut Meta, ids: &[String]) {
        for (i, id) in ids.iter().enumerate() {
            if let Some(e) = m.nodes.get_mut(id) {
                e.position = i as i64;
            }
        }
    }

    /// Remove a note's attachments folder once it is empty.
    fn tidy(&self, path: &str) {
        if path.is_empty() || self.dir(path) == self.root {
            return;
        }
        let d = self.dir(path);
        if self.file(path).exists()
            && d.is_dir()
            && fs::read_dir(&d)
                .map(|mut r| r.next().is_none())
                .unwrap_or(false)
        {
            let _ = fs::remove_dir(d);
        }
    }
}

impl FolderStore {
    fn versions_dir(&self, id: &str) -> PathBuf {
        // The id is a uuid, but path separators are stripped as a precaution.
        self.root
            .join(META_DIR)
            .join(VERSIONS_DIR)
            .join(id.replace(['/', '\\', '.'], "_"))
    }

    fn version_files(&self, id: &str) -> Vec<(i64, PathBuf)> {
        let Ok(rd) = fs::read_dir(self.versions_dir(id)) else {
            return vec![];
        };
        rd.flatten()
            .filter_map(|e| {
                let p = e.path();
                let at = p.file_stem()?.to_str()?.parse::<i64>().ok()?;
                (p.extension()? == "json").then_some((at, p))
            })
            .collect()
    }
}

impl NotesStore for FolderStore {
    fn list(&self) -> AppResult<Vec<Node>> {
        let m = self.load()?;
        Ok(self.nodes(&m))
    }

    fn get(&self, id: &str) -> AppResult<Note> {
        let m = self.load()?;
        let e = m
            .nodes
            .get(id)
            .ok_or_else(|| AppError::NotFound(tr!(WhatFolderOrNote)))?;
        let body = if e.kind == NOTE {
            fs::read(self.file(&e.path))
                .map(|b| String::from_utf8_lossy(&b).into_owned())
                .unwrap_or_default()
        } else {
            String::new()
        };
        let node = self
            .nodes(&m)
            .into_iter()
            .find(|n| n.id == id)
            .ok_or_else(|| AppError::NotFound(tr!(WhatFolderOrNote)))?;
        Ok(Note { node, body })
    }

    fn create(
        &self,
        parent: Option<&str>,
        kind: &str,
        title: &str,
        body: &str,
        now: i64,
    ) -> AppResult<Node> {
        validate_kind(kind)?;
        check_body(body)?;
        let mut m = self.load()?;
        let dir = self.children_dir(&m, parent)?;
        let title = clean_title(title);
        let path = join(&dir, &self.free_name(&dir, &title, None));
        if kind == NOTE {
            fsutil::write_atomic(&self.file(&path), body.as_bytes())?;
            set_mtime(&self.file(&path), now);
        } else {
            fs::create_dir_all(self.dir(&path))?;
        }
        let position = m
            .nodes
            .values()
            .filter(|e| e.deleted_at.is_none() && parent_of(&e.path) == dir)
            .count() as i64;
        let id = uuid::Uuid::new_v4().to_string();
        m.nodes.insert(
            id.clone(),
            Entry {
                path,
                kind: kind.into(),
                title,
                position,
                created_at: now,
                updated_at: now,
                ..Default::default()
            },
        );
        self.write_meta(&m)?;
        Ok(self
            .nodes(&m)
            .into_iter()
            .find(|n| n.id == id)
            .expect("just added"))
    }

    fn save(&self, id: &str, title: &str, body: &str, now: i64) -> AppResult<Node> {
        check_body(body)?;
        let mut m = self.load()?;
        let e = Self::live(&m, id)?.clone();
        let title = clean_title(title);
        if title != e.title {
            let parent = parent_of(&e.path).to_string();
            let to = join(&parent, &self.free_name(&parent, &title, Some(&e.path)));
            self.relocate(&mut m, &e.path, &to)?;
        }
        let entry = m.nodes.get_mut(id).expect("checked above");
        entry.title = title;
        entry.updated_at = now;
        if entry.kind == NOTE {
            fsutil::write_atomic(&self.file(&entry.path), body.as_bytes())?;
            set_mtime(&self.file(&entry.path), now);
        }
        self.write_meta(&m)?;
        Ok(self
            .nodes(&m)
            .into_iter()
            .find(|n| n.id == id)
            .expect("exists"))
    }

    fn set_icon(&self, id: &str, icon: &str) -> AppResult<Node> {
        let mut m = self.load()?;
        Self::live(&m, id)?;
        m.nodes.get_mut(id).expect("exists").icon = icon.trim().to_string();
        self.write_meta(&m)?;
        Ok(self
            .nodes(&m)
            .into_iter()
            .find(|n| n.id == id)
            .expect("exists"))
    }

    fn set_favorite(&self, id: &str, favorite: bool) -> AppResult<Node> {
        let mut m = self.load()?;
        Self::live(&m, id)?;
        m.nodes.get_mut(id).expect("exists").favorite = favorite;
        self.write_meta(&m)?;
        Ok(self
            .nodes(&m)
            .into_iter()
            .find(|n| n.id == id)
            .expect("exists"))
    }

    fn move_to(&self, id: &str, parent: Option<&str>, index: usize, now: i64) -> AppResult<()> {
        let mut m = self.load()?;
        let e = Self::live(&m, id)?.clone();
        check_move(&self.nodes(&m), id, parent)?;
        let old_dir = parent_of(&e.path).to_string();
        let new_dir = self.children_dir(&m, parent)?;
        if new_dir != old_dir {
            let to = join(&new_dir, &self.free_name(&new_dir, &e.title, None));
            self.relocate(&mut m, &e.path, &to)?;
            m.nodes.get_mut(id).expect("exists").updated_at = now;
        }
        let nodes = self.nodes(&m);
        Self::renumber(
            &mut m,
            &reorder(&sorted_children(&nodes, parent), id, index),
        );
        if new_dir != old_dir {
            let old_parent = nodes
                .iter()
                .find(|n| n.id == id)
                .and(Self::id_by_path(&m, &old_dir, false));
            let rest: Vec<String> = sorted_children(&nodes, old_parent.as_deref())
                .into_iter()
                .filter(|n| n.id != id)
                .map(|n| n.id)
                .collect();
            Self::renumber(&mut m, &rest);
            self.tidy(&old_dir);
        }
        self.write_meta(&m)
    }

    fn trash(&self, id: &str, now: i64) -> AppResult<()> {
        let mut m = self.load()?;
        let e = Self::live(&m, id)?.clone();
        let parent_id = Self::id_by_path(&m, parent_of(&e.path), false);
        let to = format!("{TRASH_DIR}/{id}/{}", name_of(&e.path));
        // Only live nested items go to the trash with this date; relocate rewrites the paths.
        let ids: Vec<String> = m
            .nodes
            .iter()
            .filter(|(_, x)| x.deleted_at.is_none() && in_subtree(&x.path, &e.path))
            .map(|(i, _)| i.clone())
            .collect();
        self.relocate(&mut m, &e.path, &to)?;
        for nid in ids {
            let x = m.nodes.get_mut(&nid).expect("exists");
            x.deleted_at = Some(now);
        }
        m.nodes.get_mut(id).expect("exists").parent_id = parent_id;
        self.tidy(parent_of(&e.path));
        self.write_meta(&m)
    }

    fn restore(&self, id: &str, now: i64) -> AppResult<()> {
        let mut m = self.load()?;
        let e = m
            .nodes
            .get(id)
            .cloned()
            .ok_or_else(|| AppError::NotFound(tr!(WhatFolderOrNote)))?;
        let Some(at) = e.deleted_at else {
            return Ok(());
        };
        let parent = e
            .parent_id
            .clone()
            .filter(|p| m.nodes.get(p).is_some_and(|x| x.deleted_at.is_none()));
        let dir = self.children_dir(&m, parent.as_deref())?;
        let to = join(&dir, &self.free_name(&dir, &e.title, None));
        let ids: Vec<String> = m
            .nodes
            .iter()
            .filter(|(_, x)| x.deleted_at == Some(at) && in_subtree(&x.path, &e.path))
            .map(|(i, _)| i.clone())
            .collect();
        let trash_root = format!("{TRASH_DIR}/{id}");
        self.relocate(&mut m, &e.path, &to)?;
        for nid in ids {
            let x = m.nodes.get_mut(&nid).expect("exists");
            x.deleted_at = None;
        }
        let position = m
            .nodes
            .values()
            .filter(|x| x.deleted_at.is_none() && parent_of(&x.path) == dir)
            .count() as i64
            - 1;
        let x = m.nodes.get_mut(id).expect("exists");
        x.parent_id = None;
        x.position = position;
        x.updated_at = now;
        let _ = fs::remove_dir_all(self.dir(&trash_root));
        self.write_meta(&m)
    }

    fn purge(&self, id: &str) -> AppResult<()> {
        let mut m = self.load()?;
        let e = m
            .nodes
            .get(id)
            .cloned()
            .ok_or_else(|| AppError::NotFound(tr!(WhatFolderOrNote)))?;
        if e.deleted_at.is_some() && e.path.starts_with(&format!("{TRASH_DIR}/{id}/")) {
            let _ = fs::remove_dir_all(self.dir(&format!("{TRASH_DIR}/{id}")));
        } else {
            let _ = fs::remove_file(self.file(&e.path));
            let _ = fs::remove_dir_all(self.dir(&e.path));
        }
        let gone: Vec<String> = m
            .nodes
            .iter()
            .filter(|(_, x)| x.deleted_at == e.deleted_at && in_subtree(&x.path, &e.path))
            .map(|(k, _)| k.clone())
            .collect();
        for nid in &gone {
            let _ = fs::remove_dir_all(self.versions_dir(nid));
        }
        m.nodes.retain(|k, _| !gone.contains(k));
        self.write_meta(&m)
    }

    fn add_version(&self, id: &str, title: &str, body: &str, saved_at: i64) -> AppResult<()> {
        let dir = self.versions_dir(id);
        fs::create_dir_all(&dir)?;
        let v = super::Version {
            saved_at,
            title: title.to_string(),
            body: body.to_string(),
        };
        fsutil::write_atomic(
            &dir.join(format!("{saved_at}.json")),
            &serde_json::to_vec(&v).map_err(|e| AppError::Other(e.to_string().into()))?,
        )?;
        let mut all = self.version_files(id);
        all.sort_by_key(|x| std::cmp::Reverse(x.0));
        for (_, p) in all.into_iter().skip(super::MAX_VERSIONS) {
            let _ = fs::remove_file(p);
        }
        Ok(())
    }

    fn versions(&self, id: &str) -> AppResult<Vec<super::Version>> {
        let mut out: Vec<super::Version> = vec![];
        for (at, p) in self.version_files(id) {
            #[derive(Deserialize)]
            struct V {
                title: String,
                body: String,
            }
            if let Some(v) = fs::read(&p)
                .ok()
                .and_then(|b| serde_json::from_slice::<V>(&b).ok())
            {
                out.push(super::Version {
                    saved_at: at,
                    title: v.title,
                    body: v.body,
                });
            }
        }
        out.sort_by_key(|v| std::cmp::Reverse(v.saved_at));
        Ok(out)
    }

    fn search(&self, query: &str, limit: usize) -> AppResult<Vec<Hit>> {
        scan_search(self, query, limit)
    }
}
