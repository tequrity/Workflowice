//! Agent sessions of a Flow channel: the conversations an agent CLI keeps for the channel's folder, read from the
//! agent's own files, so the channel menu can start a new session, resume a chosen one, export or import one.
//!
//! The app only reads the agents' session files (and, for an import, adds a file next to them); it never changes an
//! existing one. Their formats are the agents' own and undocumented: each agent has its own [`Store`], and a store
//! that cannot read a file skips it, so a changed format hides the list but never breaks the channel — a new session
//! and "continue the last one" do not depend on it. A new agent is a new store, with no changes to the rest.

pub mod chats;
mod claude;
pub(crate) mod codex;
mod gemini;
pub(crate) mod gemini_cli;
pub mod local;
pub(crate) mod opencode;
pub mod pack;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::Serialize;

use super::feed::Item;
use super::transcripts::Conversation;

/// A session's chat, as of `stamp` (what the session's file looked like when it was read).
#[derive(Debug, Clone, PartialEq)]
pub struct Chat {
    pub stamp: String,
    /// `None` when the session hasn't changed since the `known` stamp the caller already has.
    pub items: Option<Vec<Item>>,
}

/// One session of the agent in the folder.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub id: String,
    /// The first words the user wrote, or the agent's own title for the session; empty if there is neither.
    pub title: String,
    /// Unix time, ms.
    pub started: Option<i64>,
    pub updated: Option<i64>,
    /// Size of the session file, bytes (a rough measure of how long the conversation is).
    pub bytes: u64,
}

/// What an agent CLI keeps about its sessions and how it resumes one.
pub trait Store: Sync {
    /// Sessions in the folder, the most recently updated first.
    fn list(&self, cwd: &Path, env: &HashMap<String, String>) -> Vec<Session>;
    /// Arguments that resume the session `id` (in the same folder).
    fn resume_args(&self, id: &str) -> Vec<String>;
    /// The conversation of session `id`, for an export, and the agent's own file of it if it keeps one (exported too,
    /// so the same agent can take the session back as is); `None` if it can't be read.
    fn export(
        &self,
        cwd: &Path,
        env: &HashMap<String, String>,
        id: &str,
    ) -> Option<(Conversation, Option<PathBuf>)>;
    /// How much of the model's context the session used at its last reply, tokens; `None` if unknown.
    fn context_tokens(
        &self,
        _cwd: &Path,
        _env: &HashMap<String, String>,
        _id: &str,
    ) -> Option<u64> {
        None
    }
    /// The session's conversation as a chat; `known` is the stamp of what the caller already has, so an unchanged
    /// session isn't read again. `None` if the app can't show this agent's sessions as a chat.
    fn chat(
        &self,
        _cwd: &Path,
        _env: &HashMap<String, String>,
        _id: &str,
        _known: Option<&str>,
    ) -> Option<Chat> {
        None
    }
    /// Adds a session file exported from this agent (e.g. on another computer) to the folder's sessions and returns its
    /// id; `Err("exists")` if it is already there.
    fn import(
        &self,
        _cwd: &Path,
        _env: &HashMap<String, String>,
        _file: &Path,
    ) -> Result<String, String> {
        Err("unsupported".into())
    }
}

/// The session store of an agent, `None` if the app doesn't know how the agent keeps its sessions.
pub fn store(agent: &str) -> Option<&'static dyn Store> {
    match agent {
        "claude" => Some(&claude::Claude),
        "codex" => Some(&codex::Codex),
        "gemini" => Some(&gemini_cli::GeminiCli),
        "opencode" => Some(&opencode::OpenCode),
        _ => None,
    }
}

/// The session the channel continues: the most recently updated one.
pub fn latest(agent: &str, cwd: &Path, env: &HashMap<String, String>) -> Option<Session> {
    store(agent)?.list(cwd, env).into_iter().next()
}

/// The chat of a session kept in one file, read with `parse` unless the file is as the caller last saw it.
fn file_chat(file: &Path, known: Option<&str>, parse: fn(&str) -> Vec<Item>) -> Option<Chat> {
    let meta = std::fs::metadata(file).ok()?;
    let stamp = format!("{}:{}", meta.len(), modified_ms(&meta).unwrap_or(0));
    if known == Some(stamp.as_str()) {
        return Some(Chat { stamp, items: None });
    }
    let text = std::fs::read_to_string(file).ok()?;
    Some(Chat {
        stamp,
        items: Some(parse(&text)),
    })
}

/// A session id the agent could have made: letters, digits, `-` and `_` only, starting with a letter or digit, so it never reaches the CLI or a path as
/// anything else (an option, `..`).
pub fn valid_id(id: &str) -> bool {
    id.len() <= 128
        && id.starts_with(|c: char| c.is_ascii_alphanumeric())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// The user's home folder from the agent's environment.
fn home(env: &HashMap<String, String>) -> Option<PathBuf> {
    env.get("HOME")
        .or_else(|| env.get("USERPROFILE"))
        .filter(|h| !h.is_empty())
        .map(PathBuf::from)
}

/// An RFC 3339 time as Unix ms.
fn iso_ms(v: Option<&serde_json::Value>) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(v?.as_str()?)
        .ok()
        .map(|d| d.timestamp_millis())
}

/// Two folder paths name the same folder (trailing separators and, on Windows, case aside).
fn same_dir(a: &str, b: &Path) -> bool {
    let norm = |s: &str| {
        let s = s.trim_end_matches(['/', '\\']).to_string();
        if cfg!(windows) {
            s.to_lowercase().replace('\\', "/")
        } else {
            s
        }
    };
    norm(a) == norm(&b.to_string_lossy())
}

/// Unix time in ms of a file's last change.
fn modified_ms(meta: &std::fs::Metadata) -> Option<i64> {
    let t = meta.modified().ok()?;
    let d = t.duration_since(std::time::UNIX_EPOCH).ok()?;
    i64::try_from(d.as_millis()).ok()
}

/// The first line of a text, at most `max` characters, for a session title.
fn short_title(text: &str, max: usize) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    if line.chars().count() <= max {
        return line.to_string();
    }
    let mut s: String = line.chars().take(max).collect();
    s.push('…');
    s
}

/// The first `limit` bytes of a file, cut at the last whole line (a session file may be many megabytes).
fn head(file: &Path, limit: u64) -> Option<String> {
    use std::io::Read;
    let mut buf = Vec::new();
    std::fs::File::open(file)
        .ok()?
        .take(limit)
        .read_to_end(&mut buf)
        .ok()?;
    if buf.len() as u64 == limit
        && let Some(end) = buf.iter().rposition(|&b| b == b'\n')
    {
        buf.truncate(end);
    }
    Some(String::from_utf8_lossy(&buf).into_owned())
}

/// The last `limit` bytes of a file, from the first whole line.
fn tail(file: &Path, limit: u64) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(file).ok()?;
    let len = f.metadata().ok()?.len();
    let from = len.saturating_sub(limit);
    f.seek(SeekFrom::Start(from)).ok()?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf).ok()?;
    if from > 0
        && let Some(start) = buf.iter().position(|&b| b == b'\n')
    {
        buf.drain(..=start);
    }
    Some(String::from_utf8_lossy(&buf).into_owned())
}

#[cfg(test)]
mod tests;
