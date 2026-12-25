//! Claude Code: `~/.claude/projects/<folder>/<session>.jsonl`, one record per line. The agent's records hold text,
//! thinking and `tool_use` blocks; the results come back in the next "user" record as `tool_result` blocks with the
//! call's id.

use serde_json::Value;

use super::{Item, Note, Tool, created, data_url, diff, finish, first_line, ms, s};
use crate::flow::transcripts::clean_person_text;

pub fn items(jsonl: &str) -> Vec<Item> {
    let mut out = Vec::new();
    let mut waiting = Waiting::default();
    for line in jsonl.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let kind = s(&v, "type").unwrap_or("");
        waiting.follow(kind, &v);
        let flag = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
        if flag("isSidechain") || flag("isMeta") {
            continue;
        }
        if let Some((prompt, human)) = queued(&v) {
            person(&mut out, Some(prompt), ms(v.get("timestamp")), human);
            continue;
        }
        if kind == "system" {
            notice(&mut out, &v);
            continue;
        }
        if kind != "user" && kind != "assistant" {
            continue;
        }
        // The summary is also marked `isVisibleInTranscriptOnly`: check it before skipping those.
        if flag("isCompactSummary") {
            out.push(Item::Note {
                note: Note::Compacted,
            });
            continue;
        }
        if flag("isVisibleInTranscriptOnly") {
            continue;
        }
        let at = ms(v.get("timestamp"));
        let content = v.pointer("/message/content");
        if kind == "user" {
            // Background notices Claude Code writes on the person's behalf aren't the person's words; tool results in
            // them still belong to their calls.
            person(&mut out, content, at, by_person(&v));
        } else {
            agent(&mut out, content, at);
        }
    }
    // Background notices wait in the same queue.
    waiting
        .0
        .retain(|(t, _)| !t.trim_start().starts_with("<task-notification"));
    for (text, at) in waiting.0 {
        person(&mut out, Some(&Value::String(text)), at, true);
    }
    out
}

/// What Claude Code itself prints between the messages: a command such as `/cost` with its answer, and its notices.
fn notice(out: &mut Vec<Item>, v: &Value) {
    let text = s(v, "content").unwrap_or("");
    let at = ms(v.get("timestamp"));
    match s(v, "subtype") {
        Some("local_command") if text.contains("<command-name>") => {
            person(out, v.get("content"), at, true);
        }
        Some("local_command") => {
            let mut text = text.to_string();
            for tag in ["local-command-stdout", "local-command-stderr"] {
                text = text
                    .replace(&format!("<{tag}>"), "")
                    .replace(&format!("</{tag}>"), "");
            }
            let text = text.trim();
            if !text.is_empty() {
                // Its columns are made of spaces, so it is shown as printed.
                let text = format!("~~~~\n{text}\n~~~~");
                out.push(Item::Agent { text, at });
            }
        }
        Some("informational") if !text.trim().is_empty() => out.push(Item::Agent {
            text: text.trim().to_string(),
            at,
        }),
        _ => {}
    }
}

fn by_person(v: &Value) -> bool {
    v.pointer("/origin/kind")
        .and_then(Value::as_str)
        .is_none_or(|k| k == "human")
}

/// What was written while the agent worked and reached it in the middle of its turn. It is recorded only as an
/// attachment, and so are background notices; the flag tells whether these are the person's words.
pub(in crate::flow) fn queued(v: &Value) -> Option<(&Value, bool)> {
    let a = v.get("attachment")?;
    if s(a, "type") != Some("queued_command") {
        return None;
    }
    let meta = a.get("isMeta").and_then(Value::as_bool).unwrap_or(false);
    let human = !meta && s(a, "commandMode").is_none_or(|m| m == "prompt") && by_person(a);
    Some((a.get("prompt")?, human))
}

/// Messages the agent hasn't taken yet, so that the person sees theirs at once and not when the agent gets to it.
#[derive(Default)]
struct Waiting(std::collections::VecDeque<(String, Option<i64>)>);

impl Waiting {
    fn follow(&mut self, kind: &str, v: &Value) {
        if kind == "system" && s(v, "subtype") == Some("turn_duration") {
            // The turn is over, so whatever waited is taken now, or was left by a run that was closed.
            self.0.clear();
        }
        if kind != "queue-operation" {
            return;
        }
        let text = s(v, "content");
        match s(v, "operation") {
            Some("enqueue") => {
                if let Some(t) = text {
                    self.0.push_back((t.to_string(), ms(v.get("timestamp"))));
                }
            }
            Some("dequeue") => {
                self.0.pop_front();
            }
            Some("remove") => {
                if let Some(i) = self.0.iter().position(|(t, _)| Some(t.as_str()) == text) {
                    self.0.remove(i);
                }
            }
            _ => self.0.clear(),
        }
    }
}

fn person(out: &mut Vec<Item>, content: Option<&Value>, at: Option<i64>, human: bool) {
    let mut text = Vec::new();
    let mut images = Vec::new();
    match content {
        Some(Value::String(t)) => text.push(t.clone()),
        Some(Value::Array(blocks)) => {
            for b in blocks {
                match s(b, "type") {
                    Some("text") => text.extend(s(b, "text").map(str::to_string)),
                    Some("image") => images.extend(image(b)),
                    Some("tool_result") => {
                        let id = s(b, "tool_use_id").unwrap_or("");
                        let failed = b.get("is_error").and_then(Value::as_bool).unwrap_or(false);
                        finish(out, id, result_text(b.get("content")), failed);
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }
    if !human {
        return;
    }
    let text = clean_person_text(&text.join("\n\n"));
    if text.starts_with("[Request interrupted by user") {
        out.push(Item::Note {
            note: Note::Interrupted,
        });
        return;
    }
    if !text.is_empty() || !images.is_empty() {
        out.push(Item::Person { text, at, images });
    }
}

fn agent(out: &mut Vec<Item>, content: Option<&Value>, at: Option<i64>) {
    let Some(Value::Array(blocks)) = content else {
        if let Some(Value::String(t)) = content
            && !t.trim().is_empty()
        {
            out.push(Item::Agent {
                text: t.trim().to_string(),
                at,
            });
        }
        return;
    };
    for b in blocks {
        match s(b, "type") {
            Some("text") => {
                let t = s(b, "text").unwrap_or("").trim();
                if !t.is_empty() {
                    out.push(Item::Agent {
                        text: t.to_string(),
                        at,
                    });
                }
            }
            Some("thinking") => {
                let t = s(b, "thinking").unwrap_or("").trim();
                if !t.is_empty() {
                    out.push(Item::Thinking {
                        text: t.to_string(),
                    });
                }
            }
            Some("tool_use") => {
                // The question is what the person has to read, so it doesn't hide inside a folded action.
                if s(b, "name") == Some("AskUserQuestion") {
                    let text = questions(b.get("input"));
                    if !text.is_empty() {
                        out.push(Item::Agent { text, at });
                    }
                }
                out.push(action(b, at));
            }
            _ => {}
        }
    }
}

/// A `tool_use` block as an action, with the diff of an edit right away (its result only says it worked).
fn action(b: &Value, at: Option<i64>) -> Item {
    let name = s(b, "name").unwrap_or("?").to_string();
    let input = b.get("input").cloned().unwrap_or(Value::Null);
    let get = |k: &str| s(&input, k).unwrap_or("").to_string();
    let (tool, detail, diff_text, output) = match name.as_str() {
        "Bash" | "BashOutput" | "KillShell" => (Tool::Run, get("command"), None, None),
        "Read" | "NotebookRead" => (Tool::Read, get("file_path"), None, None),
        "LS" => (Tool::Read, get("path"), None, None),
        "Edit" => (
            Tool::Edit,
            get("file_path"),
            Some(diff(&get("old_string"), &get("new_string"))),
            None,
        ),
        "MultiEdit" => {
            let edits = input.get("edits").and_then(Value::as_array);
            let d = edits
                .into_iter()
                .flatten()
                .map(|e| {
                    diff(
                        s(e, "old_string").unwrap_or(""),
                        s(e, "new_string").unwrap_or(""),
                    )
                })
                .collect::<Vec<_>>()
                .join("");
            (Tool::Edit, get("file_path"), Some(d), None)
        }
        "NotebookEdit" => (Tool::Edit, get("notebook_path"), None, None),
        "Write" => (
            Tool::Write,
            get("file_path"),
            Some(created(&get("content"))),
            None,
        ),
        "Grep" | "Glob" => (Tool::Search, get("pattern"), None, None),
        "WebFetch" => (Tool::Web, get("url"), None, None),
        "WebSearch" => (Tool::Web, get("query"), None, None),
        "Task" | "Agent" => (Tool::Task, get("description"), None, None),
        "AskUserQuestion" => {
            let first = input
                .pointer("/questions/0/question")
                .and_then(Value::as_str);
            (Tool::Other, first.unwrap_or("").to_string(), None, None)
        }
        "TodoWrite" => (Tool::Plan, String::new(), None, Some(todos(&input))),
        "ExitPlanMode" => (Tool::Plan, String::new(), None, Some(get("plan"))),
        _ => (Tool::Other, any_string(&input), None, None),
    };
    Item::Action {
        id: s(b, "id").unwrap_or("").to_string(),
        tool,
        name,
        detail: first_line(&detail),
        output,
        diff: diff_text.filter(|d| !d.is_empty()),
        failed: false,
        at,
    }
}

/// The questions of a call with their options, Markdown.
fn questions(input: Option<&Value>) -> String {
    let list = |v: Option<&Value>, k: &str| {
        v.and_then(|v| v.get(k))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    list(input, "questions")
        .iter()
        .filter_map(|q| {
            let options: Vec<String> = list(Some(q), "options")
                .iter()
                .filter_map(|o| {
                    let label = s(o, "label")?;
                    Some(match s(o, "description").filter(|d| !d.is_empty()) {
                        Some(d) => format!("- **{label}**: {d}"),
                        None => format!("- **{label}**"),
                    })
                })
                .collect();
            Some(format!(
                "**{}**\n\n{}",
                s(q, "question")?,
                options.join("\n")
            ))
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// The agent's to-do list as text: `[x]` done, `[~]` in progress, `[ ]` to do.
pub(super) fn todos(input: &Value) -> String {
    input
        .get("todos")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|t| {
            let mark = match s(t, "status") {
                Some("completed") => "[x]",
                Some("in_progress") => "[~]",
                _ => "[ ]",
            };
            format!("{mark} {}", s(t, "content").unwrap_or(""))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The first string value of an object (an unknown tool's main parameter).
pub(super) fn any_string(input: &Value) -> String {
    input
        .as_object()
        .and_then(|o| o.values().find_map(Value::as_str))
        .unwrap_or("")
        .to_string()
}

/// A tool result's text: a string, or the text blocks of an array (pictures are left out).
fn result_text(content: Option<&Value>) -> String {
    match content {
        Some(Value::String(t)) => t.clone(),
        Some(Value::Array(blocks)) => blocks
            .iter()
            .filter_map(|b| s(b, "text"))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

fn image(b: &Value) -> Option<String> {
    let src = b.get("source")?;
    (s(src, "type")? == "base64").then_some(())?;
    data_url(s(src, "media_type")?, s(src, "data")?)
}
