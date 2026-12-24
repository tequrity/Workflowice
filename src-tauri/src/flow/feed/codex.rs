//! Codex CLI: `~/.codex/sessions/YYYY/MM/DD/rollout-…-<thread>.jsonl`, one `{timestamp, type, payload}` per line.
//! The chat is read from the `response_item` records (the model's own history, the stable part of the format): newer
//! builds mirror every item as `event_msg` / `item_completed` too, and those are left alone so nothing shows twice.
//! A call (`function_call`, `custom_tool_call`) and its output (`…_output`) are linked by `call_id`.

use serde_json::Value;

use super::claude::any_string;
use super::{Item, Note, Tool, created, data_url, finish, first_line, ms, s};
use crate::flow::sessions::codex::is_service;

pub fn items(text: &str) -> Vec<Item> {
    let mut out = Vec::new();
    for line in text.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let at = ms(v.get("timestamp"));
        let Some(p) = v.get("payload") else { continue };
        match s(&v, "type") {
            Some("response_item") => item(&mut out, p, at),
            Some("compacted") => compacted(&mut out, p),
            _ => {}
        }
    }
    out
}

fn item(out: &mut Vec<Item>, p: &Value, at: Option<i64>) {
    match s(p, "type") {
        Some("message") => match s(p, "role") {
            Some("user") => person(out, p, at),
            Some("assistant") => {
                // The summary a compaction asks the model for is not an answer; the `compacted` record marks it.
                if p.pointer("/metadata/compaction_output")
                    .and_then(Value::as_bool)
                    == Some(true)
                {
                    return;
                }
                let t = texts(p.get("content"), &["output_text", "text"]);
                if !t.is_empty() {
                    out.push(Item::Agent { text: t, at });
                }
            }
            _ => {} // developer and system instructions
        },
        Some("reasoning") => {
            let t = p
                .get("summary")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|b| s(b, "text"))
                .collect::<Vec<_>>()
                .join("\n\n");
            let t = t.trim();
            if !t.is_empty() {
                out.push(Item::Thinking {
                    text: t.to_string(),
                });
            }
        }
        Some("function_call" | "custom_tool_call" | "local_shell_call") => out.push(action(p, at)),
        Some("web_search_call") => out.push(Item::Action {
            id: s(p, "id").unwrap_or("").to_string(),
            tool: Tool::Web,
            name: "web_search".into(),
            detail: first_line(
                p.pointer("/action/query")
                    .and_then(Value::as_str)
                    .unwrap_or(""),
            ),
            output: Some(String::new()),
            diff: None,
            failed: false,
            at,
        }),
        Some("function_call_output" | "custom_tool_call_output" | "local_shell_call_output") => {
            let id = s(p, "call_id").unwrap_or("");
            let raw = match p.get("output") {
                Some(Value::String(t)) => t.clone(),
                // Older rollouts: `{output, metadata: {exit_code}}`.
                Some(o) => s(o, "output").unwrap_or("").to_string(),
                None => String::new(),
            };
            let (text, failed) = output(&raw);
            finish(out, id, text, failed);
        }
        _ => {}
    }
}

/// What the person wrote: the text blocks Codex marks as theirs (`user.text`), without the context it injects and
/// the `<image …>` wrappers around pictures. An aborted turn's marker is the interruption.
fn person(out: &mut Vec<Item>, p: &Value, at: Option<i64>) {
    let kinds: Vec<&str> = p
        .pointer("/internal_chat_message_metadata_passthrough/content_item_kinds")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    if kinds.contains(&"generic.turn_aborted") {
        out.push(Item::Note {
            note: Note::Interrupted,
        });
        return;
    }
    let blocks = p.get("content").and_then(Value::as_array);
    let mut text = Vec::new();
    let mut images = Vec::new();
    for (i, b) in blocks.into_iter().flatten().enumerate() {
        let kind = kinds.get(i).copied();
        match s(b, "type") {
            Some("input_text") => {
                let t = s(b, "text").unwrap_or("");
                let theirs = match kind {
                    Some(k) => k == "user.text",
                    None => !t.starts_with("<image") && !t.starts_with("</image>"),
                };
                if theirs {
                    text.push(t);
                }
            }
            Some("input_image") => {
                if let Some((mime, data)) = s(b, "image_url")
                    .and_then(|u| u.strip_prefix("data:"))
                    .and_then(|u| u.split_once(";base64,"))
                {
                    images.extend(data_url(mime, data));
                }
            }
            _ => {}
        }
    }
    let text = text.join("\n\n").trim().to_string();
    if text.starts_with("<turn_aborted") {
        out.push(Item::Note {
            note: Note::Interrupted,
        });
        return;
    }
    if is_service(&text) || (text.is_empty() && images.is_empty()) {
        return;
    }
    out.push(Item::Person { text, at, images });
}

/// The compaction: its summary came as an ordinary answer just before (in builds that don't mark it), so that answer
/// gives way to the note.
fn compacted(out: &mut Vec<Item>, p: &Value) {
    let summary = s(p, "message").unwrap_or("").trim_end();
    if let Some(Item::Agent { text, .. }) = out.last()
        && !text.is_empty()
        && summary.ends_with(text.as_str())
    {
        out.pop();
    }
    out.push(Item::Note {
        note: Note::Compacted,
    });
}

fn texts(content: Option<&Value>, kinds: &[&str]) -> String {
    content
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|b| s(b, "type").is_some_and(|k| kinds.contains(&k)))
        .filter_map(|b| s(b, "text"))
        .collect::<Vec<_>>()
        .join("\n\n")
        .trim()
        .to_string()
}

/// A call as an action: a command, a patch with its diff, the plan, or another tool by its main parameter.
fn action(p: &Value, at: Option<i64>) -> Item {
    let name = s(p, "name").unwrap_or("shell").to_string();
    // `arguments` is a JSON string; `local_shell_call` has `action` instead.
    let args: Value = match p.get("arguments") {
        Some(Value::String(a)) => serde_json::from_str(a).unwrap_or(Value::Null),
        Some(a) => a.clone(),
        None => p.get("action").cloned().unwrap_or(Value::Null),
    };
    let (tool, detail, diff_text, output) = if name == "apply_patch" {
        let patch = match p.get("input") {
            Some(Value::String(t)) => t.clone(),
            _ => s(&args, "input").unwrap_or("").to_string(),
        };
        let (tool, file, d) = patch_diff(&patch);
        (tool, file, Some(d), None)
    } else if let Some(cmd) = command(&args) {
        (Tool::Run, cmd, None, None)
    } else if name == "update_plan" {
        (Tool::Plan, String::new(), None, Some(plan(&args)))
    } else {
        (Tool::Other, any_string(&args), None, None)
    };
    Item::Action {
        id: s(p, "call_id")
            .or_else(|| s(p, "id"))
            .unwrap_or("")
            .to_string(),
        tool,
        name,
        detail: first_line(&detail),
        output,
        diff: diff_text.filter(|d| !d.is_empty()),
        failed: false,
        at,
    }
}

/// The command of a shell call: `exec_command {cmd}`, `shell_command {command}`, or the older `shell {command: [..]}`
/// whose `["bash", "-lc", "…"]` is shown as the script itself.
fn command(args: &Value) -> Option<String> {
    let c = args.get("cmd").or_else(|| args.get("command"))?;
    match c {
        Value::String(t) => Some(t.clone()),
        Value::Array(parts) => {
            let parts: Vec<&str> = parts.iter().filter_map(Value::as_str).collect();
            match parts.as_slice() {
                [sh, flag, script]
                    if flag.starts_with('-') && flag.ends_with('c') && !sh.is_empty() =>
                {
                    Some(script.to_string())
                }
                _ => Some(parts.join(" ")),
            }
        }
        _ => None,
    }
}

/// `update_plan {plan: [{step, status}]}` as a to-do list (the same marks as Claude's).
fn plan(args: &Value) -> String {
    args.get("plan")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|t| {
            let mark = match s(t, "status") {
                Some("completed") => "[x]",
                Some("in_progress") => "[~]",
                _ => "[ ]",
            };
            format!("{mark} {}", s(t, "step").unwrap_or(""))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// A tool's output without Codex's header (`Chunk ID`, `Wall time`, `Process exited with code N`, `Exit code: N`,
/// `Original token count`, `Output:`), and whether it failed: a non-zero exit code, or a run the person aborted.
fn output(raw: &str) -> (String, bool) {
    let mut code = None;
    let mut body = None;
    let mut rest = Vec::new();
    for (i, l) in raw.lines().enumerate() {
        if let Some(c) = l
            .strip_prefix("Process exited with code ")
            .or_else(|| l.strip_prefix("Exit code: "))
        {
            code = c.trim().parse::<i64>().ok();
        } else if l == "Output:" {
            body = Some(raw.lines().skip(i + 1).collect::<Vec<_>>().join("\n"));
            break;
        } else if !l.starts_with("Chunk ID: ")
            && !l.starts_with("Wall time: ")
            && !l.starts_with("Original token count: ")
        {
            rest.push(l);
        }
    }
    let text = body.unwrap_or_else(|| rest.join("\n"));
    let aborted = code.is_none() && text.trim_end().ends_with("aborted by user");
    (text, code.is_some_and(|c| c != 0) || aborted)
}

/// A Codex patch (`*** Begin Patch` … `*** End Patch`) as a unified diff, the kind of action it is (only new files →
/// `Write`) and the file it changes (the first one).
fn patch_diff(patch: &str) -> (Tool, String, String) {
    let mut out = String::new();
    let mut first = None;
    let mut only_new = true;
    let mut added: Option<String> = None; // the content of an `Add File` being read
    let flush = |out: &mut String, added: &mut Option<String>| {
        if let Some(content) = added.take() {
            // `created` writes header lines without names; the chat hides those.
            out.push_str(&created(&content));
        }
    };
    for l in patch.lines() {
        if l == "*** Begin Patch" || l == "*** End Patch" || l == "*** End of File" {
            continue;
        }
        if let Some(path) = l.strip_prefix("*** Add File: ") {
            flush(&mut out, &mut added);
            first.get_or_insert_with(|| path.to_string());
            added = Some(String::new());
        } else if let Some(path) = l.strip_prefix("*** Update File: ") {
            flush(&mut out, &mut added);
            first.get_or_insert_with(|| path.to_string());
            only_new = false;
            out.push_str(&format!("--- a/{path}\n+++ b/{path}\n"));
        } else if let Some(path) = l.strip_prefix("*** Delete File: ") {
            flush(&mut out, &mut added);
            first.get_or_insert_with(|| path.to_string());
            only_new = false;
            out.push_str(&format!("--- a/{path}\n+++ /dev/null\n"));
        } else if let Some(path) = l.strip_prefix("*** Move to: ") {
            // A rename: the new name goes on the `+++` line of the file's header.
            if let Some(a) = out.rfind("+++ b/") {
                let end = out[a..].find('\n').map_or(out.len(), |b| a + b);
                out.replace_range(a..end, &format!("+++ b/{path}"));
            }
        } else if let Some(content) = added.as_mut() {
            content.push_str(l.strip_prefix('+').unwrap_or(l));
            content.push('\n');
        } else {
            out.push_str(l);
            out.push('\n');
        }
    }
    flush(&mut out, &mut added);
    let tool = if only_new && first.is_some() {
        Tool::Write
    } else {
        Tool::Edit
    };
    (tool, first.unwrap_or_default(), out)
}
