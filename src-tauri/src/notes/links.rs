//! Links between notes: Obsidian-style `[[…]]` links, backlinks ("linked here"), updating links
//! on rename, and `#tag` tags. Works on top of any [`NotesStore`] — only through the note text.

use std::collections::BTreeMap;

use serde::Serialize;

use super::folder::file_name;
use super::{Hit, NOTE, Node, NotesStore, hit};
use crate::error::AppResult;

/// Text chunks outside code (``` blocks and `inline code`) — inside code `[[…]]` and `#…` are not links or tags.
/// Returns (start, end) in bytes.
fn prose_ranges(body: &str) -> Vec<(usize, usize)> {
    let mut out = vec![];
    let mut in_fence = false;
    let mut pos = 0;
    for line in body.split_inclusive('\n') {
        let start = pos;
        pos += line.len();
        let t = line.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        // Inline code: everything between pairs of backticks.
        let mut seg = start;
        let mut open: Option<usize> = None;
        for (i, c) in line.char_indices() {
            if c == '`' {
                match open {
                    None => {
                        out.push((seg, start + i));
                        open = Some(start + i);
                    }
                    Some(_) => {
                        open = None;
                        seg = start + i + 1;
                    }
                }
            }
        }
        if open.is_none() {
            out.push((seg, pos));
        } else {
            // An unpaired backtick is not code; return the rest of the line.
            out.push((open.unwrap_or(seg), pos));
        }
    }
    out.retain(|(a, b)| b > a);
    out
}

/// `[[…]]` links in the text: (full match in bytes, target without the `|…` alias).
fn link_spans(body: &str) -> Vec<(usize, usize, String)> {
    let mut out = vec![];
    for (a, b) in prose_ranges(body) {
        let s = &body[a..b];
        let mut i = 0;
        while let Some(open) = s[i..].find("[[") {
            let from = i + open;
            let Some(close) = s[from + 2..].find("]]") else {
                break;
            };
            let inner = &s[from + 2..from + 2 + close];
            if !inner.is_empty() && !inner.contains(['[', ']', '\n']) {
                out.push((
                    a + from,
                    a + from + 2 + close + 2,
                    inner.split('|').next().unwrap_or("").to_string(),
                ));
            }
            i = from + 2 + close + 2;
        }
    }
    out
}

/// Link targets without aliases and headings: `[[Bread#Crust|here]]` → `Bread`.
pub fn parse_links(body: &str) -> Vec<String> {
    link_spans(body)
        .into_iter()
        .map(|(_, _, t)| strip_heading(&t).trim().to_string())
        .filter(|t| !t.is_empty())
        .collect()
}

fn strip_heading(target: &str) -> &str {
    target.split('#').next().unwrap_or("")
}

fn norm(s: &str) -> String {
    let s = s.trim();
    s.strip_suffix(".md").unwrap_or(s).trim().to_lowercase()
}

/// The note a link target points to: by title or file name (case-insensitive), or by path `Folder/Title`.
/// Several identical titles — prefer the one whose path matches, then the first in the tree.
pub fn resolve<'a>(nodes: &'a [Node], target: &str) -> Option<&'a Node> {
    let target = strip_heading(target);
    let parts: Vec<String> = target
        .split('/')
        .map(norm)
        .filter(|p| !p.is_empty())
        .collect();
    let name = parts.last()?;
    let live: Vec<&Node> = nodes
        .iter()
        .filter(|n| n.deleted_at.is_none() && n.kind == NOTE)
        .collect();
    let named = |n: &&Node| norm(&n.title) == *name || norm(&file_name(&n.title)) == *name;
    let candidates: Vec<&Node> = live.into_iter().filter(named).collect();
    if parts.len() > 1 {
        let want = &parts[..parts.len() - 1];
        if let Some(n) = candidates.iter().find(|n| {
            let p: Vec<String> = super::path_of(nodes, &n.id)
                .iter()
                .map(|t| norm(t))
                .collect();
            p.ends_with(want)
        }) {
            return Some(n);
        }
    }
    let mut c = candidates;
    c.sort_by_key(|n| (super::path_of(nodes, &n.id).len(), n.created_at));
    c.into_iter().next()
}

/// Texts of all live notes (id, text).
fn bodies(store: &dyn NotesStore, nodes: &[Node]) -> AppResult<Vec<(String, String)>> {
    nodes
        .iter()
        .filter(|n| n.deleted_at.is_none() && n.kind == NOTE)
        .map(|n| Ok((n.id.clone(), store.get(&n.id)?.body)))
        .collect()
}

/// Notes linking to `id`, with a snippet around the link.
pub fn backlinks(store: &dyn NotesStore, id: &str) -> AppResult<Vec<Hit>> {
    let nodes = store.list()?;
    let mut out = vec![];
    for (nid, body) in bodies(store, &nodes)? {
        if nid == id {
            continue;
        }
        let Some(target) = parse_links(&body)
            .into_iter()
            .find(|t| resolve(&nodes, t).is_some_and(|n| n.id == id))
        else {
            continue;
        };
        if let Some(n) = nodes.iter().find(|n| n.id == nid) {
            out.push(hit(&nodes, n, &body, &format!("[[{target}")));
        }
    }
    out.sort_by_key(|h| h.title.to_lowercase());
    Ok(out)
}

/// Replaces link target `old` with `new` (`|…` aliases and `#…` headings are kept). `None` means no changes.
pub fn rename_in(body: &str, old: &str, new: &str) -> Option<String> {
    let old_n = norm(old);
    let mut out = String::with_capacity(body.len());
    let mut last = 0;
    let mut changed = false;
    for (a, b, target) in link_spans(body) {
        let (path, rest) = match target.find('#') {
            Some(i) => (&target[..i], &target[i..]),
            None => (target.as_str(), ""),
        };
        // Keep the `Folder/Title` path, change only the last part.
        let (dir, name) = match path.rfind('/') {
            Some(i) => (&path[..=i], &path[i + 1..]),
            None => ("", path),
        };
        if norm(name) != old_n {
            continue;
        }
        let inner = &body[a + 2..b - 2];
        let alias = inner.find('|').map(|i| &inner[i..]).unwrap_or("");
        out.push_str(&body[last..a]);
        out.push_str(&format!("[[{dir}{new}{rest}{alias}]]"));
        last = b;
        changed = true;
    }
    if !changed {
        return None;
    }
    out.push_str(&body[last..]);
    Some(out)
}

/// After note `id` is renamed from `old`, updates links to it in other notes.
/// If several notes had the old title, the links are ambiguous — leave them alone. Returns how many notes changed.
pub fn rename_links(store: &dyn NotesStore, id: &str, old: &str, now: i64) -> AppResult<usize> {
    let nodes = store.list()?;
    let Some(me) = nodes.iter().find(|n| n.id == id) else {
        return Ok(0);
    };
    if norm(old) == norm(&me.title) {
        return Ok(0);
    }
    let same_old = nodes
        .iter()
        .filter(|n| {
            n.deleted_at.is_none() && n.kind == NOTE && n.id != id && norm(&n.title) == norm(old)
        })
        .count();
    if same_old > 0 {
        return Ok(0);
    }
    let mut changed = 0;
    for (nid, body) in bodies(store, &nodes)? {
        if let Some(new_body) = rename_in(&body, old, &me.title) {
            let title = nodes
                .iter()
                .find(|n| n.id == nid)
                .map(|n| n.title.clone())
                .unwrap_or_default();
            store.save(&nid, &title, &new_body, now)?;
            changed += 1;
        }
    }
    Ok(changed)
}

// ── Tags ──────────────────────────────────────────────────────────────────

/// `#tag` tags (as in Obsidian: letters, digits, `_`, `-`, `/` for nesting; not digits only, not a `# ` heading).
/// Returned lowercase without `#`, without duplicates, in order of appearance.
pub fn parse_tags(body: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for (a, b) in prose_ranges(body) {
        let s = &body[a..b];
        let chars: Vec<(usize, char)> = s.char_indices().collect();
        for (k, &(i, c)) in chars.iter().enumerate() {
            if c != '#' {
                continue;
            }
            // Before # there must be the start or a space/bracket (otherwise it is "C#", a heading link or a colour in
            // text).
            let prev = if k == 0 { None } else { Some(chars[k - 1].1) };
            if prev.is_some_and(|p| !(p.is_whitespace() || "([{,;".contains(p))) {
                continue;
            }
            let tag: String = s[i + 1..]
                .chars()
                .take_while(|c| c.is_alphanumeric() || "_-/".contains(*c))
                .collect();
            let tag = tag.trim_end_matches('/').to_lowercase();
            if tag.is_empty() || tag.chars().all(|c| c.is_ascii_digit()) {
                continue;
            }
            if !out.contains(&tag) {
                out.push(tag);
            }
        }
    }
    out
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct TagCount {
    pub tag: String,
    pub count: usize,
}

/// All tags with note counts, alphabetically.
pub fn tags(store: &dyn NotesStore) -> AppResult<Vec<TagCount>> {
    let nodes = store.list()?;
    let mut m: BTreeMap<String, usize> = BTreeMap::new();
    for (_, body) in bodies(store, &nodes)? {
        for t in parse_tags(&body) {
            *m.entry(t).or_default() += 1;
        }
    }
    Ok(m.into_iter()
        .map(|(tag, count)| TagCount { tag, count })
        .collect())
}

/// Notes with a tag (including nested ones: `#work` finds `#work/bread`).
pub fn by_tag(store: &dyn NotesStore, tag: &str) -> AppResult<Vec<Hit>> {
    let want = tag.trim().trim_start_matches('#').to_lowercase();
    let nodes = store.list()?;
    let mut out = vec![];
    for (nid, body) in bodies(store, &nodes)? {
        let tagged = parse_tags(&body)
            .iter()
            .any(|t| *t == want || t.starts_with(&format!("{want}/")));
        if let Some(n) = nodes.iter().find(|n| n.id == nid).filter(|_| tagged) {
            out.push(hit(&nodes, n, &body, &format!("#{want}")));
        }
    }
    out.sort_by_key(|h| h.title.to_lowercase());
    Ok(out)
}
