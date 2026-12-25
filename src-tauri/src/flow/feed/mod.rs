//! A channel's conversation as a chat: what the person wrote, the agent's answers and the agent's actions (commands,
//! reads, edits with their diffs), read from the agent's own session file — the same file the CLI resumes from. The
//! agent keeps running as the unmodified CLI in its terminal (its own login, its own tmux session); the chat only shows
//! the conversation and types what the person writes into that terminal. Each agent has its own reader; a format it
//! can't read yields nothing, and the channel still has its terminal.

mod claude;
mod codex;
mod gemini;
mod opencode;
pub mod page;

use serde::Serialize;
use serde_json::Value;

/// What kind of action a tool call is, for its icon and wording.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Tool {
    Run,
    Read,
    Edit,
    Write,
    Search,
    Web,
    Task,
    Plan,
    Other,
}

/// One piece of the chat, in the order it happened.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Item {
    /// What the person wrote; pictures as `data:` URLs (small ones only).
    #[serde(rename_all = "camelCase")]
    Person {
        text: String,
        at: Option<i64>,
        images: Vec<String>,
    },
    /// The agent's answer, Markdown.
    #[serde(rename_all = "camelCase")]
    Agent { text: String, at: Option<i64> },
    /// The agent's reasoning, shown folded.
    Thinking { text: String },
    /// An action of the agent and what came of it.
    #[serde(rename_all = "camelCase")]
    Action {
        id: String,
        tool: Tool,
        /// The tool's own name, as the agent calls it.
        name: String,
        /// The main thing it acts on: a command, a file, a pattern, an address.
        detail: String,
        /// Its output, shortened; `None` while it still runs.
        output: Option<String>,
        /// A unified diff, for edits and new files.
        diff: Option<String>,
        failed: bool,
        at: Option<i64>,
    },
    /// The conversation was compacted, or the person interrupted the agent.
    Note { note: Note },
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Note {
    Compacted,
    Interrupted,
}

pub use claude::items as claude;
pub(in crate::flow) use claude::queued;
pub use codex::items as codex;
pub use gemini::items as gemini;
pub use opencode::items as opencode;

/// Output longer than this is cut in the chat (the terminal has it whole).
const OUTPUT_MAX: usize = 6000;
/// Pictures bigger than this aren't put into the chat.
const IMAGE_MAX: usize = 2 * 1024 * 1024;

/// `text` cut to [`OUTPUT_MAX`] characters, keeping the end (where errors and results usually are).
fn shorten(text: &str) -> String {
    let n = text.chars().count();
    if n <= OUTPUT_MAX {
        return text.trim_end().to_string();
    }
    let tail: String = text.chars().skip(n - OUTPUT_MAX).collect();
    format!("…\n{}", tail.trim_end())
}

/// A unified diff of an edit.
fn diff(before: &str, after: &str) -> String {
    similar::TextDiff::from_lines(before, after)
        .unified_diff()
        .context_radius(3)
        .to_string()
}

/// A diff from its line `--- …` on: the `Index:` and `===` lines some agents put first say nothing more.
fn file_diff(d: &str) -> String {
    let start = if d.starts_with("--- ") {
        Some(0)
    } else {
        d.find("\n--- ").map(|i| i + 1)
    };
    start.map_or(d, |i| &d[i..]).to_string()
}

/// A new file as a diff: every line added.
fn created(content: &str) -> String {
    diff("", content)
}

/// A base64 picture as a `data:` URL, if it is small enough.
fn data_url(mime: &str, base64: &str) -> Option<String> {
    (mime.starts_with("image/") && base64.len() <= IMAGE_MAX * 4 / 3)
        .then(|| format!("data:{mime};base64,{base64}"))
}

/// An RFC 3339 time as Unix ms.
fn ms(v: Option<&Value>) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(v?.as_str()?)
        .ok()
        .map(|d| d.timestamp_millis())
}

/// A string field of a JSON object.
fn s<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str)
}

/// The first line of `text`, at most 200 characters, with `…` if there was more.
fn first_line(text: &str) -> String {
    let line = text.lines().next().unwrap_or("").trim();
    let short: String = line.chars().take(200).collect();
    if short.len() < line.len() || text.trim().lines().count() > 1 {
        format!("{short}…")
    } else {
        short
    }
}

/// Places the result of a call (`id`) on its action.
fn finish(items: &mut [Item], id: &str, out: String, is_error: bool) {
    for it in items.iter_mut().rev() {
        if let Item::Action {
            id: i,
            output,
            failed,
            ..
        } = it
            && i == id
        {
            *output = Some(shorten(&out));
            *failed = is_error;
            return;
        }
    }
}

#[cfg(test)]
mod tests;
