//! Gemini CLI: `~/.gemini/tmp/<project>/chats/session-…jsonl`, an append-only log re-applied by id: a message record
//! (`{id, type: user|gemini, …}`) replaces an earlier one with the same id, `$patch` updates content and tool
//! results, removes records and reorders them, `$rewindTo` drops a record and all after it, `$set` only touches the
//! session's metadata. The log is folded into the final list of messages first, then read as a chat.
//!
//! A compression writes its summary, the model's "Got it", copies of the turns it keeps, and then removes everything
//! before. The chat keeps what the person saw instead: the old messages stay, and the compression's own records
//! become one note.

use serde_json::Value;

use super::claude::any_string;
use super::{Item, Note, Tool, created, data_url, diff, file_diff, finish, first_line, ms, s};
use crate::flow::sessions::gemini_cli::is_person_text;

/// What the model answers to a compression's summary.
const COMPRESSED: &str = "Got it. Thanks for the additional context";
/// What the CLI records for a response cut short (written when the session is resumed).
const INTERRUPTED: &str = "[The previous response was interrupted before it completed.]";

enum Rec {
    Msg(String, Value),
    Compacted,
}

impl Rec {
    fn id(&self) -> Option<&str> {
        match self {
            Rec::Msg(id, _) => Some(id),
            Rec::Compacted => None,
        }
    }
}

pub fn items(text: &str) -> Vec<Item> {
    let recs = fold(text);
    let mut out = Vec::new();
    for r in &recs {
        match r {
            Rec::Compacted => out.push(Item::Note {
                note: Note::Compacted,
            }),
            Rec::Msg(_, v) => match s(v, "type") {
                Some("user") => person(&mut out, v),
                Some("gemini") => agent(&mut out, v),
                _ => {}
            },
        }
    }
    out
}

/// The log applied: the messages as they are now, in order.
fn fold(text: &str) -> Vec<Rec> {
    let mut recs: Vec<Rec> = Vec::new();
    let pos = |recs: &[Rec], id: &str| recs.iter().position(|r| r.id() == Some(id));
    for line in text.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if let Some(p) = v.get("$patch") {
            patch(&mut recs, p);
        } else if let Some(id) = s(&v, "$rewindTo") {
            if let Some(i) = pos(&recs, id) {
                recs.truncate(i);
            }
        } else if let (Some(id), Some(_)) = (s(&v, "id"), s(&v, "type")) {
            let id = id.to_string();
            match pos(&recs, &id) {
                Some(i) => recs[i] = Rec::Msg(id, v),
                None => recs.push(Rec::Msg(id, v)),
            }
        }
        // `$set` and the session header: metadata, not messages.
    }
    recs
}

fn patch(recs: &mut Vec<Rec>, p: &Value) {
    for u in p
        .get("updates")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(id) = s(u, "id") else { continue };
        let Some(Rec::Msg(_, msg)) = recs.iter_mut().find(|r| r.id() == Some(id)) else {
            continue;
        };
        if let Some(c) = u.get("content") {
            msg["content"] = c.clone();
        }
        for tc in u
            .get("toolCalls")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let Some(tid) = s(tc, "id") else { continue };
            let Some(calls) = msg.get_mut("toolCalls").and_then(Value::as_array_mut) else {
                continue;
            };
            if let Some(call) = calls.iter_mut().find(|c| s(c, "id") == Some(tid))
                && let (Some(call), Some(fields)) = (call.as_object_mut(), tc.as_object())
            {
                for (k, val) in fields {
                    call.insert(k.clone(), val.clone());
                }
            }
        }
    }
    if let Some(ids) = p.get("removeIds").and_then(Value::as_array) {
        let ids: Vec<&str> = ids.iter().filter_map(Value::as_str).collect();
        remove(recs, &ids);
    }
    if let Some(order) = p.get("orderIds").and_then(Value::as_array) {
        let order: Vec<&str> = order.iter().filter_map(Value::as_str).collect();
        let rank = |r: &Rec| r.id().and_then(|id| order.iter().position(|o| *o == id));
        let slots: Vec<usize> = (0..recs.len())
            .filter(|&i| rank(&recs[i]).is_some())
            .collect();
        let mut moved: Vec<Rec> = Vec::new();
        for &i in slots.iter().rev() {
            moved.push(recs.remove(i));
        }
        moved.sort_by_key(|r| rank(r));
        for (&i, r) in slots.iter().zip(moved) {
            recs.insert(i, r);
        }
    }
}

/// Removes records — unless it is a compression's clean-up, which keeps the old messages and turns the compression's
/// own records (summary, "Got it", copies of the kept turns) into one note.
fn remove(recs: &mut Vec<Rec>, ids: &[&str]) {
    let last = recs
        .iter()
        .rposition(|r| r.id().is_some_and(|id| ids.contains(&id)));
    if let Some(last) = last
        && let (Some(Rec::Msg(_, a)), Some(Rec::Msg(_, b))) =
            (recs.get(last + 1), recs.get(last + 2))
        && s(a, "type") == Some("user")
        && s(b, "type") == Some("gemini")
        && text_of(b.get("content")).starts_with(COMPRESSED)
    {
        recs.truncate(last + 1);
        recs.push(Rec::Compacted);
        return;
    }
    recs.retain(|r| r.id().is_none_or(|id| !ids.contains(&id)));
}

/// The text parts of a content (a string or a part list), thoughts left out.
fn text_of(content: Option<&Value>) -> String {
    match content {
        Some(Value::String(t)) => t.trim().to_string(),
        Some(Value::Array(parts)) => parts
            .iter()
            .filter(|p| p.get("thought").and_then(Value::as_bool) != Some(true))
            .filter_map(|p| s(p, "text"))
            .collect::<Vec<_>>()
            .join("")
            .trim()
            .to_string(),
        _ => String::new(),
    }
}

fn person(out: &mut Vec<Item>, v: &Value) {
    let parts = v.get("content").and_then(Value::as_array);
    // Tool results come back as user records too; the tool call usually has them already.
    for r in parts
        .into_iter()
        .flatten()
        .filter_map(|p| p.get("functionResponse"))
    {
        let id = s(r, "id").unwrap_or("");
        let unfinished = out
            .iter()
            .any(|i| matches!(i, Item::Action { id: i, output: None, .. } if i == id));
        if unfinished {
            let (text, failed) = response(r.get("response"), "");
            finish(out, id, text, failed);
        }
    }
    // `displayContent` is what the person typed; `content` also has the text of the `@files` they referred to.
    let text = text_of(v.get("displayContent").or(v.get("content")));
    let images: Vec<String> = parts
        .into_iter()
        .flatten()
        .filter_map(|p| p.get("inlineData"))
        .filter_map(|d| data_url(s(d, "mimeType")?, s(d, "data")?))
        .collect();
    if is_person_text(&text) || (!images.is_empty() && !text.starts_with('<')) {
        out.push(Item::Person {
            text,
            at: ms(v.get("timestamp")),
            images,
        });
    }
}

fn agent(out: &mut Vec<Item>, v: &Value) {
    let at = ms(v.get("timestamp"));
    let content = v.get("content");
    let text = text_of(content);
    if text == INTERRUPTED {
        out.push(Item::Note {
            note: Note::Interrupted,
        });
        return;
    }
    let thoughts: Vec<String> = v
        .get("thoughts")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|t| {
            let (sub, desc) = (
                s(t, "subject").unwrap_or(""),
                s(t, "description").unwrap_or(""),
            );
            if sub.is_empty() {
                desc.to_string()
            } else {
                format!("**{sub}**\n\n{desc}")
            }
        })
        .collect();
    // After a `$patch` the thoughts may only be in the content, as parts marked `thought`.
    let thoughts = if thoughts.is_empty() {
        content
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|p| p.get("thought").and_then(Value::as_bool) == Some(true))
            .filter_map(|p| s(p, "text").map(str::to_string))
            .collect()
    } else {
        thoughts
    };
    let thinking = thoughts.join("\n\n");
    if !thinking.trim().is_empty() {
        out.push(Item::Thinking {
            text: thinking.trim().to_string(),
        });
    }
    if !text.is_empty() {
        out.push(Item::Agent { text, at });
    }
    match v.get("toolCalls").and_then(Value::as_array) {
        Some(calls) => {
            for c in calls {
                out.push(action(c, at));
            }
        }
        // A record rewritten from the model's parts only: its calls are `functionCall` parts.
        None => {
            for f in content
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|p| p.get("functionCall"))
            {
                out.push(action(f, at));
            }
        }
    }
}

/// A tool call with what came of it: its diff from `resultDisplay.fileDiff` (or built from the arguments), its output
/// from `result`, failed if it errored or a command exited non-zero (`status` says success either way).
fn action(c: &Value, at: Option<i64>) -> Item {
    let name = s(c, "name").unwrap_or("?").to_string();
    let args = c.get("args").cloned().unwrap_or(Value::Null);
    let get = |k: &str| s(&args, k).unwrap_or("").to_string();
    let shown = c
        .pointer("/resultDisplay/fileDiff")
        .and_then(Value::as_str)
        .map(file_diff);
    let (tool, detail, d) = match name.as_str() {
        "run_shell_command" => (Tool::Run, get("command"), None),
        "read_file" => (Tool::Read, get("file_path"), None),
        "read_many_files" => (Tool::Read, any_string(&args), None),
        "list_directory" => {
            let dir = get("dir_path");
            (
                Tool::Read,
                if dir.is_empty() { get("path") } else { dir },
                None,
            )
        }
        "replace" | "edit" => (
            Tool::Edit,
            get("file_path"),
            shown.or_else(|| Some(diff(&get("old_string"), &get("new_string")))),
        ),
        "write_file" => (
            Tool::Write,
            get("file_path"),
            shown.or_else(|| Some(created(&get("content")))),
        ),
        "glob" | "search_file_content" | "grep" | "grep_search" => {
            (Tool::Search, get("pattern"), None)
        }
        "web_fetch" => (Tool::Web, get("prompt"), None),
        "google_web_search" | "web_search" => (Tool::Web, get("query"), None),
        "write_todos" => (Tool::Plan, String::new(), None),
        _ => (Tool::Other, any_string(&args), None),
    };
    let status = s(c, "status").unwrap_or("");
    let result = c
        .get("result")
        .and_then(Value::as_array)
        .and_then(|r| r.iter().find_map(|p| p.get("functionResponse")));
    let (output, failed) = match result {
        Some(r) => {
            let (text, failed) = response(r.get("response"), status);
            (Some(super::shorten(&text)), failed)
        }
        None if matches!(status, "error" | "cancelled") => (Some(String::new()), true),
        None => (None, false),
    };
    Item::Action {
        id: s(c, "id").unwrap_or("").to_string(),
        tool,
        name,
        detail: first_line(&detail),
        output,
        diff: d.filter(|d| !d.is_empty()),
        failed,
        at,
    }
}

/// A tool's response as text, and whether it failed: an `error`, the status, or a shell's non-zero `Exit Code:`.
/// A shell's output is unwrapped from `<untrusted_context>` and its `Output:` / `Exit Code:` / `Process Group PGID:`
/// lines.
fn response(r: Option<&Value>, status: &str) -> (String, bool) {
    let r = r.unwrap_or(&Value::Null);
    let error = s(r, "error");
    let raw = s(r, "output").or(error).unwrap_or("");
    let mut code = None;
    let mut lines = Vec::new();
    for l in raw.lines() {
        if l == "<untrusted_context>"
            || l == "</untrusted_context>"
            || l.starts_with("Process Group PGID:")
        {
            continue;
        }
        if let Some(c) = l.strip_prefix("Exit Code: ") {
            code = c.trim().parse::<i64>().ok();
            continue;
        }
        lines.push(l.strip_prefix("Output: ").unwrap_or(l));
    }
    let failed =
        error.is_some() || matches!(status, "error" | "cancelled") || code.is_some_and(|c| c != 0);
    (lines.join("\n"), failed)
}
