//! "Notes": a tree of folders and notes of any depth, where a note can have child nodes too. Two stores sit behind one
//! [`NotesStore`] trait: encrypted tables in the profile database ([`db::DbStore`], the default) or an open `.md`
//! folder compatible with Obsidian ([`folder::FolderStore`]). The rest of the code (commands, store switching, trash,
//! duplication, "to notes" from chat) works only via the trait.

pub mod db;
pub mod folder;
pub mod links;
pub mod media;
#[cfg(test)]
mod tests;
pub mod transfer;

use std::collections::HashMap;
use std::path::PathBuf;

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{AppError, AppResult};
use crate::store::settings;

pub const FOLDER: &str = "folder";
pub const NOTE: &str = "note";
/// How many days deleted items stay in the trash.
pub const TRASH_DAYS: i64 = 30;
pub const MAX_TITLE: usize = 200;
pub const MAX_BODY: usize = 2_000_000;
/// Profile setting key holding the store choice.
pub const SETTING: &str = "notesStorage";

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Node {
    pub id: String,
    pub parent_id: Option<String>,
    pub kind: String,
    pub title: String,
    pub icon: String,
    pub favorite: bool,
    pub position: i64,
    pub created_at: i64,
    pub updated_at: i64,
    /// When it was put in the trash (None — not in the trash).
    pub deleted_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    #[serde(flatten)]
    pub node: Node,
    pub body: String,
}

/// A search hit: title, text snippet with the match, and folder path (as a hint of where it lives).
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Hit {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub icon: String,
    pub snippet: String,
    pub path: Vec<String>,
}

/// Notes store. Positions are the order among siblings (0, 1, 2…).
pub trait NotesStore {
    /// All nodes, including those in the trash.
    fn list(&self) -> AppResult<Vec<Node>>;
    fn get(&self, id: &str) -> AppResult<Note>;
    fn create(
        &self,
        parent: Option<&str>,
        kind: &str,
        title: &str,
        body: &str,
        now: i64,
    ) -> AppResult<Node>;
    /// Editor autosave: title and text.
    fn save(&self, id: &str, title: &str, body: &str, now: i64) -> AppResult<Node>;
    fn set_icon(&self, id: &str, icon: &str) -> AppResult<Node>;
    fn set_favorite(&self, id: &str, favorite: bool) -> AppResult<Node>;
    /// Move into `parent` (None — to the root) at position `index` among siblings.
    fn move_to(&self, id: &str, parent: Option<&str>, index: usize, now: i64) -> AppResult<()>;
    /// To the trash — together with everything nested.
    fn trash(&self, id: &str, now: i64) -> AppResult<()>;
    /// From the trash — back to its old place, or to the root if that place is gone.
    fn restore(&self, id: &str, now: i64) -> AppResult<()>;
    /// Delete permanently (together with everything nested).
    fn purge(&self, id: &str) -> AppResult<()>;
    fn search(&self, query: &str, limit: usize) -> AppResult<Vec<Hit>>;
    /// Add a version to the note's history (the oldest beyond [`MAX_VERSIONS`] are removed).
    fn add_version(&self, id: &str, title: &str, body: &str, saved_at: i64) -> AppResult<()>;
    /// Note history, newest first.
    fn versions(&self, id: &str) -> AppResult<Vec<Version>>;
}

/// A note version: the state saved at `saved_at` (which is also its identifier).
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Version {
    pub saved_at: i64,
    pub title: String,
    pub body: String,
}

/// As in the report: continuous editing with autosave yields one version every 5 minutes, not a hundred.
pub const VERSION_GAP_MS: i64 = 5 * 60_000;
pub const MAX_VERSIONS: usize = 100;

/// Save with history: the previous text goes into history if at least [`VERSION_GAP_MS`] has passed since
/// the previous save and the text changed.
pub fn save_with_history(
    store: &dyn NotesStore,
    id: &str,
    title: &str,
    body: &str,
    now: i64,
) -> AppResult<Node> {
    let cur = store.get(id)?;
    if cur.body != body
        && !cur.body.trim().is_empty()
        && now - cur.node.updated_at >= VERSION_GAP_MS
    {
        store.add_version(id, &cur.node.title, &cur.body, cur.node.updated_at)?;
    }
    store.save(id, title, body, now)
}

/// Restoring a version is an edit too: the current text always goes into history.
pub fn restore_version(
    store: &dyn NotesStore,
    id: &str,
    saved_at: i64,
    now: i64,
) -> AppResult<Node> {
    let v = store
        .versions(id)?
        .into_iter()
        .find(|v| v.saved_at == saved_at)
        .ok_or_else(|| AppError::NotFound(crate::tr!(WhatNoteVersion)))?;
    let cur = store.get(id)?;
    if cur.body != v.body || cur.node.title != v.title {
        store.add_version(id, &cur.node.title, &cur.body, cur.node.updated_at.max(1))?;
    }
    store.save(id, &v.title, &v.body, now)
}

// ── Store selection ──────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "mode")]
pub enum Storage {
    /// Encrypted in the profile database.
    Db,
    /// Open `.md` folder (not encrypted — the user's choice, with a warning).
    Folder { path: String },
}

pub fn storage(conn: &Connection) -> Storage {
    settings::get(conn, SETTING)
        .ok()
        .flatten()
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or(Storage::Db)
}

pub fn set_storage(conn: &Connection, s: &Storage) -> AppResult<()> {
    settings::set(
        conn,
        SETTING,
        &serde_json::to_value(s).unwrap_or(Value::Null),
    )
}

/// The store selected in the profile. `host` is the computer name, used to guard the folder against two PCs at once.
pub fn open<'a>(conn: &'a Connection, host: &str) -> AppResult<Box<dyn NotesStore + 'a>> {
    Ok(match storage(conn) {
        Storage::Db => Box::new(db::DbStore::new(conn)),
        Storage::Folder { path } => Box::new(folder::FolderStore::open(PathBuf::from(path), host)?),
    })
}

// ── Shared rules ─────────────────────────────────────────────────────────

pub(crate) fn validate_kind(kind: &str) -> AppResult<()> {
    if kind == FOLDER || kind == NOTE {
        Ok(())
    } else {
        Err(AppError::Invalid(crate::tr!(UnknownNoteKind, kind = kind)))
    }
}

/// A title is a single line, not empty (empty becomes the localized "Untitled"), up to [`MAX_TITLE`] characters.
pub(crate) fn clean_title(title: &str) -> String {
    let t: String = title
        .split(['\n', '\r'])
        .next()
        .unwrap_or("")
        .trim()
        .chars()
        .take(MAX_TITLE)
        .collect();
    if t.is_empty() {
        crate::tr!(Untitled).to_string()
    } else {
        t
    }
}

pub(crate) fn check_body(body: &str) -> AppResult<()> {
    if body.len() > MAX_BODY {
        return Err(AppError::Invalid(crate::tr!(NoteTooBig)));
    }
    Ok(())
}

/// Whether `node` is a descendant of `ancestor` (or the node itself): a node cannot be nested into itself.
pub(crate) fn is_within(nodes: &[Node], node: &str, ancestor: &str) -> bool {
    let by_id: HashMap<&str, &Node> = nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let mut cur = Some(node);
    let mut guard = 0;
    while let Some(id) = cur {
        if id == ancestor {
            return true;
        }
        cur = by_id.get(id).and_then(|n| n.parent_id.as_deref());
        guard += 1;
        if guard > 10_000 {
            break;
        }
    }
    false
}

pub(crate) fn check_move(nodes: &[Node], id: &str, parent: Option<&str>) -> AppResult<()> {
    if let Some(p) = parent {
        if !nodes.iter().any(|n| n.id == p && n.deleted_at.is_none()) {
            return Err(AppError::NotFound(crate::tr!(WhatFolderOrNote)));
        }
        if is_within(nodes, p, id) {
            return Err(AppError::Invalid(crate::tr!(MoveIntoItself)));
        }
    }
    Ok(())
}

/// Ids of the node and everything nested in it.
pub(crate) fn subtree(nodes: &[Node], id: &str) -> Vec<String> {
    let mut out = vec![id.to_string()];
    let mut i = 0;
    while i < out.len() {
        let cur = out[i].clone();
        out.extend(
            nodes
                .iter()
                .filter(|n| n.parent_id.as_deref() == Some(cur.as_str()))
                .map(|n| n.id.clone()),
        );
        i += 1;
    }
    out
}

/// New sibling order after inserting `id` at position `index` (`id` itself is not counted among `siblings`).
pub(crate) fn reorder(siblings: &[Node], id: &str, index: usize) -> Vec<String> {
    let mut ids: Vec<String> = siblings
        .iter()
        .filter(|n| n.id != id)
        .map(|n| n.id.clone())
        .collect();
    ids.insert(index.min(ids.len()), id.to_string());
    ids
}

pub(crate) fn sorted_children(nodes: &[Node], parent: Option<&str>) -> Vec<Node> {
    let mut v: Vec<Node> = nodes
        .iter()
        .filter(|n| n.parent_id.as_deref() == parent && n.deleted_at.is_none())
        .cloned()
        .collect();
    v.sort_by(|a, b| {
        a.position
            .cmp(&b.position)
            .then(a.created_at.cmp(&b.created_at))
    });
    v
}

/// Query words in lowercase.
pub(crate) fn terms(query: &str) -> Vec<String> {
    query
        .split_whitespace()
        .map(|t| t.to_lowercase())
        .filter(|t| !t.is_empty())
        .take(8)
        .collect()
}

/// Text snippet around the first match (up to ~140 characters), without line breaks.
pub fn snippet(body: &str, query: &str) -> String {
    // List and quote markers at line starts are just markup; after joining lines they can't be told apart from dashes.
    let flat: String = body
        .lines()
        .map(|l| {
            let l = l.trim_start().trim_start_matches(['#', '>']).trim_start();
            let rest = l.trim_start_matches(|c: char| c.is_ascii_digit());
            match rest.strip_prefix(". ") {
                Some(r) if rest.len() < l.len() => r,
                _ => l
                    .strip_prefix("- ")
                    .or_else(|| l.strip_prefix("* "))
                    .or_else(|| l.strip_prefix("+ "))
                    .unwrap_or(l),
            }
        })
        // Task list checkboxes `[ ]` / `[x]` are markup too.
        .map(|l| {
            ["[ ] ", "[x] ", "[X] "]
                .iter()
                .find_map(|m| l.strip_prefix(m))
                .unwrap_or(l)
        })
        .flat_map(str::split_whitespace)
        .collect::<Vec<_>>()
        .join(" ");
    let chars: Vec<char> = flat.chars().collect();
    // Lowercase char by char — the length stays the same, so positions match the original.
    let lower: Vec<char> = chars
        .iter()
        .map(|c| c.to_lowercase().next().unwrap_or(*c))
        .collect();
    let pos = terms(query)
        .iter()
        .filter_map(|t| {
            let tc: Vec<char> = t.chars().collect();
            (0..lower.len()).find(|&i| lower[i..].starts_with(&tc))
        })
        .min();
    let from = pos.map_or(0, |p| p.saturating_sub(40));
    let to = (from + 140).min(chars.len());
    format!(
        "{}{}{}",
        if from > 0 { "…" } else { "" },
        chars[from..to].iter().collect::<String>(),
        if to < chars.len() { "…" } else { "" }
    )
}

/// Folder path to the node (ancestor titles from the root).
pub(crate) fn path_of(nodes: &[Node], id: &str) -> Vec<String> {
    let by_id: HashMap<&str, &Node> = nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let mut out = vec![];
    let mut cur = by_id.get(id).and_then(|n| n.parent_id.as_deref());
    while let Some(p) = cur {
        let Some(n) = by_id.get(p) else { break };
        out.push(n.title.clone());
        cur = n.parent_id.as_deref();
        if out.len() > 100 {
            break;
        }
    }
    out.reverse();
    out
}

/// Search without an index: the title or text contains all query words. Title matches rank higher.
pub(crate) fn scan_search(
    store: &dyn NotesStore,
    query: &str,
    limit: usize,
) -> AppResult<Vec<Hit>> {
    let words = terms(query);
    if words.is_empty() {
        return Ok(vec![]);
    }
    let nodes = store.list()?;
    let mut hits: Vec<(bool, Hit)> = vec![];
    for n in nodes.iter().filter(|n| n.deleted_at.is_none()) {
        let body = if n.kind == NOTE {
            store.get(&n.id)?.body
        } else {
            String::new()
        };
        let title_l = n.title.to_lowercase();
        let all_l = format!("{title_l}\n{}", body.to_lowercase());
        if words.iter().all(|w| all_l.contains(w.as_str())) {
            let in_title = words.iter().all(|w| title_l.contains(w.as_str()));
            hits.push((in_title, hit(&nodes, n, &body, query)));
        }
    }
    hits.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then(a.1.title.to_lowercase().cmp(&b.1.title.to_lowercase()))
    });
    Ok(hits.into_iter().take(limit).map(|(_, h)| h).collect())
}

pub(crate) fn hit(nodes: &[Node], n: &Node, body: &str, query: &str) -> Hit {
    Hit {
        id: n.id.clone(),
        kind: n.kind.clone(),
        title: n.title.clone(),
        icon: n.icon.clone(),
        snippet: snippet(body, query),
        path: path_of(nodes, &n.id),
    }
}

// ── Actions on top of any store ───────────────────────────────────────────

/// Trash roots: deleted nodes whose parent is not in the trash along with them.
pub fn trash_roots(nodes: &[Node]) -> Vec<Node> {
    let by_id: HashMap<&str, &Node> = nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let mut v: Vec<Node> = nodes
        .iter()
        .filter(|n| {
            n.deleted_at.is_some()
                && n.parent_id
                    .as_deref()
                    .and_then(|p| by_id.get(p))
                    .is_none_or(|p| p.deleted_at != n.deleted_at)
        })
        .cloned()
        .collect();
    v.sort_by_key(|n| std::cmp::Reverse(n.deleted_at));
    v
}

/// Removes from the trash whatever has been there longer than [`TRASH_DAYS`]. Returns how many roots were removed.
pub fn purge_old(store: &dyn NotesStore, now: i64) -> AppResult<usize> {
    let cutoff = now - TRASH_DAYS * 24 * 3_600_000;
    let old: Vec<String> = trash_roots(&store.list()?)
        .into_iter()
        .filter(|n| n.deleted_at.is_some_and(|d| d < cutoff))
        .map(|n| n.id)
        .collect();
    for id in &old {
        store.purge(id)?;
    }
    Ok(old.len())
}

/// A copy of the node with everything nested — next to the original.
pub fn duplicate(store: &dyn NotesStore, id: &str, now: i64) -> AppResult<Node> {
    let nodes = store.list()?;
    let src = nodes
        .iter()
        .find(|n| n.id == id && n.deleted_at.is_none())
        .ok_or_else(|| AppError::NotFound(crate::tr!(WhatNote)))?;
    let copy = copy_node(
        store,
        store,
        &nodes,
        src,
        src.parent_id.as_deref(),
        &crate::tr!(NoteCopyTitle, title = src.title).to_string(),
        now,
    )?;
    let siblings = sorted_children(&store.list()?, src.parent_id.as_deref());
    let index = siblings
        .iter()
        .position(|n| n.id == src.id)
        .map_or(siblings.len(), |i| i + 1);
    store.move_to(&copy.id, src.parent_id.as_deref(), index, now)?;
    Ok(copy)
}

fn copy_node(
    from: &dyn NotesStore,
    to: &dyn NotesStore,
    nodes: &[Node],
    n: &Node,
    parent: Option<&str>,
    title: &str,
    now: i64,
) -> AppResult<Node> {
    let body = if n.kind == NOTE {
        from.get(&n.id)?.body
    } else {
        String::new()
    };
    let mut c = to.create(parent, &n.kind, title, &body, now)?;
    if !n.icon.is_empty() {
        c = to.set_icon(&c.id, &n.icon)?;
    }
    if n.favorite {
        c = to.set_favorite(&c.id, true)?;
    }
    for child in sorted_children(nodes, Some(&n.id)) {
        copy_node(from, to, nodes, &child, Some(&c.id), &child.title, now)?;
    }
    Ok(c)
}

/// Moves all notes from one store to another (switching in settings). If the target already has
/// something, the moved items go into a separate folder `into_folder` so nothing gets mixed up or lost.
/// The trash is not moved. Returns the number of moved nodes.
/// Note files move along with them (`files` — from where to where).
pub fn copy_all(
    from: &dyn NotesStore,
    to: &dyn NotesStore,
    into_folder: &str,
    files: transfer::Files,
    now: i64,
) -> AppResult<usize> {
    let nodes = from.list()?;
    let roots = sorted_children(&nodes, None);
    let target_has_data = to.list()?.iter().any(|n| n.deleted_at.is_none());
    let parent = if target_has_data && !roots.is_empty() {
        Some(to.create(None, FOLDER, into_folder, "", now)?.id)
    } else {
        None
    };
    transfer::copy_tree(from, to, parent.as_deref(), files, now)
}

/// Note title and text from a chat entry: the title is the first line (without heading markup), the text is the
/// whole entry plus links to attachments (images as images). Files stay in the profile store (`att:ID`).
pub fn from_message(
    body: &str,
    attachments: &[crate::store::attachments::Attachment],
) -> (String, String) {
    let first = body
        .lines()
        .map(|l| l.trim().trim_start_matches(['#', '-', '*', '>', ' ']))
        .find(|l| !l.is_empty())
        .unwrap_or("");
    let first = first.replace("**", "").replace("__", "").replace('`', "");
    let mut text = body.trim_end().to_string();
    for a in attachments {
        let link = match (a.kind.as_str(), a.url.as_deref()) {
            ("link", Some(u)) => format!("[{}]({u})", a.name),
            ("image", _) => format!("![{}](att:{})", a.name, a.id),
            _ => format!("[{}](att:{})", a.name, a.id),
        };
        if !text.is_empty() {
            text.push_str("\n\n");
        }
        text.push_str(&link);
    }
    let title = if first.trim().is_empty() {
        attachments
            .first()
            .map(|a| a.name.clone())
            .unwrap_or_default()
    } else {
        first
    };
    (clean_title(&title), text)
}

/// A root folder with this name (created if missing) — e.g. "From chat".
pub fn root_folder(store: &dyn NotesStore, title: &str, now: i64) -> AppResult<Node> {
    if let Some(n) = sorted_children(&store.list()?, None)
        .into_iter()
        .find(|n| n.kind == FOLDER && n.title == title)
    {
        return Ok(n);
    }
    store.create(None, FOLDER, title, "", now)
}
