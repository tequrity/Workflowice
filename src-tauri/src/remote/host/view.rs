//! The computer's own types as a device gets them: paths relative to the projects folder, long things in parts.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::super::wire::{self, Code, PART, Part, fitting};
use super::fault::tidy;
use crate::flow::projects::Projects;
use crate::flow::screen::Snapshot;
use crate::flow::{agents, feed, git, search, sessions, usage};
use crate::flow_service::ChannelView;
use crate::store::channels::Channel;

/// A path a device sent: names joined with `/`, nothing else. Whether it stays inside the projects folder is decided
/// again by [`Projects`].
pub fn local_path(s: &str) -> Result<PathBuf, Code> {
    let mut out = PathBuf::new();
    if s.is_empty() {
        return Ok(out);
    }
    for name in s.split('/') {
        // On Windows a name may hide a drive, a stream or a separator.
        let odd = name.contains('\0') || cfg!(windows) && name.contains(['\\', ':']);
        let one = matches!(
            Path::new(name).components().collect::<Vec<_>>()[..],
            [Component::Normal(_)]
        );
        if odd || !one {
            return Err(Code::Invalid);
        }
        out.push(name);
    }
    Ok(out)
}

/// A local path below `root` as a device gets it.
pub fn wire_path(rel: &Path) -> String {
    let names: Vec<_> = rel.iter().map(|n| n.to_string_lossy()).collect();
    names.join("/")
}

/// Where something is in the projects folder.
pub struct Root {
    projects: Projects,
    real: PathBuf,
}

impl Root {
    pub fn new(projects: Projects) -> Option<Self> {
        let real = projects.confine(Path::new("")).ok()?;
        Some(Self { projects, real })
    }

    /// `None`: outside of it.
    pub fn relative(&self, full: &str) -> Option<String> {
        let p = Path::new(full);
        if !p.is_absolute() {
            return None;
        }
        let real = self.projects.confine(p).ok()?;
        Some(wire_path(real.strip_prefix(&self.real).ok()?))
    }
}

/// Which of the app's agents runs in a channel.
fn agent(ch: &Channel) -> Option<String> {
    (ch.agent != agents::CUSTOM).then(|| ch.agent.clone())
}

pub fn has_own_command(ch: &Channel) -> bool {
    ch.agent == agents::CUSTOM && !ch.command.trim().is_empty()
}

pub fn channel(ch: &Channel, root: Option<&Root>) -> wire::Channel {
    wire::Channel {
        uid: ch.uid.clone(),
        name: ch.name.clone(),
        agent: agent(ch),
        own_command: has_own_command(ch),
        folder: root.and_then(|r| r.relative(&ch.dir)),
        running: false,
        unread: false,
        waiting: false,
        exit: None,
    }
}

pub fn channel_view(v: &ChannelView, root: Option<&Root>) -> wire::Channel {
    wire::Channel {
        running: v.running,
        unread: v.unread,
        waiting: v.waiting,
        exit: v.exit,
        ..channel(&v.channel, root)
    }
}

pub fn session(s: sessions::Session) -> wire::Session {
    wire::Session {
        id: s.id,
        title: s.title,
        started: s.started,
        updated: s.updated,
        bytes: s.bytes,
    }
}

/// The name an enum value has for the page.
fn name(v: impl Serialize) -> String {
    match serde_json::to_value(v) {
        Ok(Value::String(s)) => s,
        _ => String::new(),
    }
}

pub fn feed_item(i: feed::Item) -> wire::FeedItem {
    match i {
        feed::Item::Person { text, at, images } => wire::FeedItem::Person { text, at, images },
        feed::Item::Agent { text, at } => wire::FeedItem::Agent { text, at },
        feed::Item::Thinking { text } => wire::FeedItem::Thinking { text },
        feed::Item::Action {
            id,
            tool,
            name: tool_name,
            detail,
            output,
            diff,
            failed,
            at,
        } => wire::FeedItem::Action {
            id,
            tool: name(tool),
            name: tool_name,
            detail,
            output,
            diff,
            failed,
            at,
        },
        feed::Item::Note { note } => wire::FeedItem::Note { note: name(note) },
    }
}

pub fn screen(s: Snapshot) -> wire::Answer {
    wire::Answer::Screen {
        asks: s.asks(""),
        cols: s.cols,
        rows: s.rows,
        cursor: s.cursor,
        lines: s.lines,
        hash: s.hash,
    }
}

pub fn git_state(g: git::GitState) -> wire::Answer {
    wire::Answer::Git {
        local: g.local.map(|l| wire::GitLocal {
            branch: l.branch,
            head: l.head,
            changed: l.changed,
            untracked: l.untracked,
            tags: l.tags,
        }),
        remotes: g
            .remotes
            .map(|list| list.into_iter().map(git_remote).collect()),
    }
}

fn git_remote(r: git::Remote) -> wire::GitRemote {
    let none = wire::GitRemote {
        name: r.name,
        // A repository in a folder of this computer.
        url: tidy(r.url.strip_prefix("file://").unwrap_or(&r.url)),
        reachable: false,
        missing_branch: false,
        ahead: None,
        behind: None,
        newer_unknown: false,
        missing_tags: vec![],
    };
    match r.state {
        git::RemoteState::Ok {
            missing_branch,
            ahead,
            behind,
            newer_unknown,
            missing_tags,
        } => wire::GitRemote {
            reachable: true,
            missing_branch,
            ahead,
            behind,
            newer_unknown,
            missing_tags,
            ..none
        },
        // Why is git's own text, with this computer's paths in it.
        git::RemoteState::Unreachable { .. } => none,
    }
}

pub fn diff_file(f: git::DiffFile) -> wire::DiffFile {
    wire::DiffFile {
        path: f.path,
        added: f.added,
        removed: f.removed,
        untracked: f.untracked,
    }
}

pub fn usage_row(u: usage::Usage) -> wire::UsageRow {
    wire::UsageRow {
        day: u.day,
        model: u.model,
        requests: u.requests,
        input: u.input,
        output: u.output,
        cache_write_5m: u.cache_write_5m,
        cache_write_1h: u.cache_write_1h,
        cache_read: u.cache_read,
    }
}

pub fn hit(h: search::Hit, id: String, root: &Root) -> wire::Hit {
    wire::Hit {
        id,
        project: root.relative(&h.project).unwrap_or_default(),
        started: h.started,
        at: h.at,
        person: h.person,
        turn: h.turn as u32,
        snippet: h.snippet,
        mark: (h.mark.0 as u32, h.mark.1 as u32),
    }
}

pub fn turn(t: search::TurnView) -> wire::Turn {
    let cut = |s: String| fitting(&s, PART / 4).to_string();
    let mut left = PART / 4;
    wire::Turn {
        person: t.person,
        at: t.at,
        text: cut(t.text),
        actions: t
            .actions
            .into_iter()
            .map(cut)
            .take_while(|a| {
                let fits = a.len() <= left;
                left = left.saturating_sub(a.len());
                fits
            })
            .collect(),
    }
}

/// The part of `text` from `offset` on. An offset inside a character or past the end is refused: the text has changed.
pub fn part(text: &str, offset: u64) -> Result<Part, Code> {
    let from = usize::try_from(offset).map_err(|_| Code::Conflict)?;
    let rest = text.get(from..).ok_or(Code::Conflict)?;
    let now = fitting(rest, PART);
    let end = from + now.len();
    Ok(Part {
        text: now.to_string(),
        next: (end < text.len()).then_some(end as u64),
        hash: hash(text),
    })
}

pub fn hash(text: &str) -> String {
    data_encoding::HEXLOWER.encode(&Sha256::digest(text.as_bytes()))
}

/// As many of `items` as fit into one part; the first always goes.
pub fn fill<T: Serialize>(items: impl IntoIterator<Item = T>) -> Vec<T> {
    let mut left = PART;
    let mut out = vec![];
    for i in items {
        let n = serde_json::to_string(&i).map_or(0, |s| s.len()) + 1;
        if n > left && !out.is_empty() {
            break;
        }
        left = left.saturating_sub(n);
        out.push(i);
    }
    out
}

/// A message of the own agent with its long texts (whole files a tool has read) cut.
pub fn cut_texts(v: Value) -> Value {
    fn cut(v: Value, left: &mut usize) -> Value {
        match v {
            Value::String(s) => {
                let now = fitting(&s, (*left).min(64 << 10));
                *left -= now.len().min(*left);
                match now.len() == s.len() {
                    true => Value::String(s),
                    false => Value::String(format!("{now}…")),
                }
            }
            Value::Array(a) => Value::Array(a.into_iter().map(|v| cut(v, left)).collect()),
            Value::Object(o) => {
                Value::Object(o.into_iter().map(|(k, v)| (k, cut(v, left))).collect())
            }
            v => v,
        }
    }
    cut(v, &mut (PART / 2))
}

/// Channel numbers of this computer → the names devices know.
pub fn uids(list: &[Channel]) -> HashMap<i64, String> {
    list.iter().map(|c| (c.id, c.uid.clone())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_relative_paths_are_taken() {
        assert_eq!(local_path("").unwrap(), PathBuf::new());
        assert_eq!(local_path("a/б в/c.md").unwrap(), Path::new("a/б в/c.md"));
        for bad in [
            "/",
            "/etc/passwd",
            "..",
            "a/..",
            "a/../b",
            ".",
            "a/./b",
            "a//b",
            "a/",
            "a/\0",
        ] {
            assert_eq!(local_path(bad), Err(Code::Invalid), "{bad:?}");
        }
        assert_eq!(wire_path(Path::new("a/b")), "a/b");
    }

    #[test]
    fn a_long_text_comes_in_parts_that_fit_and_join_into_the_same_text() {
        // Every character of the middle takes six bytes in JSON.
        let text = format!(
            "початок{}{}",
            "\u{1}".repeat(PART / 3),
            "ї".repeat(PART / 2)
        );
        let (mut got, mut at, mut parts) = (String::new(), 0, 0);
        loop {
            let p = part(&text, at).unwrap();
            assert!(serde_json::to_string(&p).unwrap().len() < PART + 200);
            assert_eq!(p.hash, hash(&text));
            got += &p.text;
            parts += 1;
            match p.next {
                Some(n) => at = n,
                None => break,
            }
        }
        assert!(got == text && parts > 2);
        assert_eq!(part("ї", 1), Err(Code::Conflict), "inside a character");
        assert_eq!(part("a", 9), Err(Code::Conflict));
        assert_eq!(part("a", u64::MAX), Err(Code::Conflict));
        assert_eq!(part("", 0).unwrap().next, None);
    }

    #[test]
    fn a_huge_message_of_the_own_agent_still_fits() {
        let v =
            serde_json::json!({"role": "tool", "content": "\u{1}".repeat(2 << 20), "x": [1, "y"]});
        let c = cut_texts(v);
        assert!(serde_json::to_string(&c).unwrap().len() < PART);
        assert_eq!(c["role"], "tool");
        assert_eq!(c["x"], serde_json::json!([1, "y"]));
        assert_eq!(fill(vec!["a".repeat(PART), "b".into()]).len(), 1);
        assert_eq!(fill(vec!["a", "b"]).len(), 2);
    }
}
