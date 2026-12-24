//! OpenCode: rows of its SQLite database — messages, and their parts (`text`, `reasoning`, `tool`, `file`,
//! `compaction`, step markers). A tool call and its result are one part: `state {status, input, output, metadata}`.
//! The parts come without their message's own fields, so a compaction is known by its `compaction` part (the next
//! agent message is its summary) and an aborted turn by what its tool says.

use serde_json::Value;

use super::claude::{any_string, todos};
use super::{Item, Note, Tool, created, data_url, diff, file_diff, first_line, s, shorten};

/// The chat from the session's parts: `(role of their message, message time, part)`, oldest first.
pub fn items(parts: &[(String, Option<i64>, Value)]) -> Vec<Item> {
    let mut out = Vec::new();
    // After a compaction, the agent's next message is the summary it wrote: not an answer.
    let mut summary_next = false;
    let mut i = 0;
    while i < parts.len() {
        // One message: the parts with the same role and time.
        let (role, at) = (&parts[i].0, parts[i].1);
        let end = parts[i..]
            .iter()
            .position(|(r, t, _)| r != role || *t != at)
            .map_or(parts.len(), |n| i + n);
        let group = parts[i..end].iter().map(|(_, _, p)| p);
        if role == "user" {
            summary_next |= person(&mut out, group, at);
        } else if summary_next {
            summary_next = false;
        } else {
            agent(&mut out, group, at);
        }
        i = end;
    }
    out
}

/// A message of the person; says whether it asked for a compaction.
fn person<'a>(
    out: &mut Vec<Item>,
    parts: impl Iterator<Item = &'a Value>,
    at: Option<i64>,
) -> bool {
    let mut text = Vec::new();
    let mut images = Vec::new();
    let mut compaction = false;
    for p in parts {
        match s(p, "type") {
            // `synthetic` text is the CLI's own (what a read of an attached file said).
            Some("text") if p.get("synthetic").and_then(Value::as_bool) != Some(true) => {
                text.extend(s(p, "text").map(str::trim).filter(|t| !t.is_empty()));
            }
            Some("file") => {
                if let Some((mime, data)) = s(p, "url")
                    .and_then(|u| u.strip_prefix("data:"))
                    .and_then(|u| u.split_once(";base64,"))
                {
                    images.extend(data_url(mime, data));
                }
            }
            Some("compaction") => compaction = true,
            _ => {}
        }
    }
    let text = text.join("\n\n");
    if !text.is_empty() || !images.is_empty() {
        out.push(Item::Person { text, at, images });
    }
    if compaction {
        out.push(Item::Note {
            note: Note::Compacted,
        });
    }
    compaction
}

fn agent<'a>(out: &mut Vec<Item>, parts: impl Iterator<Item = &'a Value>, at: Option<i64>) {
    let mut aborted = false;
    for p in parts {
        match s(p, "type") {
            Some("text") => {
                let t = s(p, "text").unwrap_or("").trim();
                if !t.is_empty() {
                    out.push(Item::Agent {
                        text: t.to_string(),
                        at,
                    });
                }
            }
            Some("reasoning") => {
                let t = s(p, "text").unwrap_or("").trim();
                if !t.is_empty() {
                    out.push(Item::Thinking {
                        text: t.to_string(),
                    });
                }
            }
            Some("tool") => {
                let (item, stopped) = action(p, at);
                out.push(item);
                aborted |= stopped;
            }
            _ => {} // step markers, snapshots, patches
        }
    }
    if aborted {
        out.push(Item::Note {
            note: Note::Interrupted,
        });
    }
}

/// A tool part as an action; also says whether the person aborted it.
fn action(p: &Value, at: Option<i64>) -> (Item, bool) {
    let name = s(p, "tool").unwrap_or("?").to_string();
    let state = p.get("state").cloned().unwrap_or(Value::Null);
    let input = state.get("input").cloned().unwrap_or(Value::Null);
    let meta = state.get("metadata").cloned().unwrap_or(Value::Null);
    let get = |k: &str| s(&input, k).unwrap_or("").to_string();
    let recorded = s(&meta, "diff")
        .or_else(|| meta.pointer("/filediff/patch").and_then(Value::as_str))
        .map(file_diff);
    let (tool, detail, d, plan) = match name.as_str() {
        "bash" => (Tool::Run, get("command"), None, None),
        "read" => (Tool::Read, get("filePath"), None, None),
        "list" | "ls" => (Tool::Read, get("path"), None, None),
        "edit" => (
            Tool::Edit,
            get("filePath"),
            recorded.or_else(|| Some(diff(&get("oldString"), &get("newString")))),
            None,
        ),
        "multiedit" | "patch" | "apply_patch" => (Tool::Edit, get("filePath"), recorded, None),
        "write" => (
            Tool::Write,
            get("filePath"),
            recorded.or_else(|| Some(created(&get("content")))),
            None,
        ),
        "grep" | "glob" | "codesearch" => (Tool::Search, get("pattern"), None, None),
        "webfetch" => (Tool::Web, get("url"), None, None),
        "websearch" => (Tool::Web, get("query"), None, None),
        "task" => (Tool::Task, get("description"), None, None),
        "todowrite" => (Tool::Plan, String::new(), None, Some(todos(&input))),
        _ => (Tool::Other, any_string(&input), None, None),
    };
    let status = s(&state, "status").unwrap_or("");
    let error = s(&state, "error");
    let raw = s(&state, "output").or(error).unwrap_or("");
    let stopped = raw.contains("User aborted the command")
        || meta.get("interrupted").and_then(Value::as_bool) == Some(true)
        || error.is_some_and(|e| e.to_lowercase().contains("aborted"));
    // `status` stays "completed" for a command that exited non-zero: the code is in `metadata.exit`.
    let exit = meta.get("exit").and_then(Value::as_i64);
    let failed = status == "error" || exit.is_some_and(|c| c != 0) || stopped;
    let output = match status {
        "completed" | "error" => {
            Some(plan.unwrap_or_else(|| shorten(&without_shell_metadata(raw))))
        }
        _ => None, // pending, running
    };
    let item = Item::Action {
        id: s(p, "callID").unwrap_or("").to_string(),
        tool,
        name,
        detail: first_line(&detail),
        output,
        diff: d.filter(|d| !d.is_empty()),
        failed,
        at,
    };
    (item, stopped)
}

/// A command's output without the `<shell_metadata>` block OpenCode adds for the model.
fn without_shell_metadata(text: &str) -> String {
    match text.find("<shell_metadata>") {
        Some(a) => {
            let end = text[a..]
                .find("</shell_metadata>")
                .map_or(text.len(), |b| a + b + "</shell_metadata>".len());
            format!("{}{}", &text[..a], &text[end..]).trim().to_string()
        }
        None => text.to_string(),
    }
}
