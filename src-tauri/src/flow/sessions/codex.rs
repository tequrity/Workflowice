//! Codex CLI sessions: "rollout" files `<CODEX_HOME>/sessions/YYYY/MM/DD/rollout-<time>-<id>.jsonl`, by date rather
//! than by project; the first record (`session_meta`) names the folder (`cwd`). Names given with `/rename` are in
//! `session_index.jsonl` (the last line for an id wins). Resumed with `codex resume <id>` (checked against 0.180).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::{Session, Store, head, home, iso_ms, modified_ms, same_dir, short_title, valid_id};
use crate::flow::transcripts::{Conversation, Media, Turn, Who};

pub struct Codex;

/// How much of a rollout's beginning is read for its folder and first message.
const HEAD: u64 = 256 * 1024;

fn codex_home(env: &HashMap<String, String>) -> Option<PathBuf> {
    if let Some(d) = env.get("CODEX_HOME").filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(d));
    }
    Some(home(env)?.join(".codex"))
}

/// All rollout files, newest folders first.
fn rollouts(root: &Path) -> Vec<PathBuf> {
    fn walk(d: &Path, depth: u8, out: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(d) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() && depth < 3 {
                walk(&p, depth + 1, out);
            } else if p.extension().is_some_and(|x| x == "jsonl")
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("rollout-"))
            {
                out.push(p);
            }
        }
    }
    let mut out = vec![];
    walk(&root.join("sessions"), 0, &mut out);
    out
}

/// The session's id and folder from its first record.
fn meta(text: &str) -> Option<(String, String, Option<i64>)> {
    let first: Value = serde_json::from_str(text.lines().next()?).ok()?;
    if first.get("type").and_then(Value::as_str) != Some("session_meta") {
        return None;
    }
    let p = first.get("payload")?;
    let id = p
        .get("id")
        .or_else(|| p.get("session_id"))
        .and_then(Value::as_str)?
        .to_string();
    let cwd = p.get("cwd").and_then(Value::as_str)?.to_string();
    Some((
        id,
        cwd,
        iso_ms(p.get("timestamp")).or(iso_ms(first.get("timestamp"))),
    ))
}

/// Text the person typed: Codex also sends its own context (environment, instructions) as user messages.
pub(crate) fn is_service(text: &str) -> bool {
    let t = text.trim_start();
    t.starts_with('<')
        && [
            "<environment_context",
            "<user_instructions",
            "<skills_in",
            "<turn_aborted",
            "<user_shell_command",
        ]
        .iter()
        .any(|p| t.starts_with(p))
}

/// Text blocks of a message (`input_text` from the person, `output_text` from the agent) and its pictures.
fn blocks(content: Option<&Value>) -> (String, Vec<Media>) {
    let mut text = vec![];
    let mut media = vec![];
    for b in content.and_then(Value::as_array).into_iter().flatten() {
        match b.get("type").and_then(Value::as_str) {
            Some("input_text" | "output_text" | "text") => {
                if let Some(t) = b.get("text").and_then(Value::as_str) {
                    text.push(t.to_string());
                }
            }
            Some("input_image") => {
                // `data:image/png;base64,…`
                if let Some(url) = b.get("image_url").and_then(Value::as_str)
                    && let Some((head, data)) = url
                        .strip_prefix("data:")
                        .and_then(|u| u.split_once(";base64,"))
                    && let Ok(bytes) = data_encoding::BASE64.decode(data.as_bytes())
                {
                    media.push(Media {
                        mime: head.to_string(),
                        bytes,
                    });
                }
            }
            _ => {}
        }
    }
    (text.join("\n\n").trim().to_string(), media)
}

fn first_message(text: &str) -> Option<String> {
    text.lines().skip(1).find_map(|l| {
        let v: Value = serde_json::from_str(l).ok()?;
        let p = v.get("payload")?;
        if v.get("type").and_then(Value::as_str) != Some("response_item")
            || p.get("type").and_then(Value::as_str) != Some("message")
            || p.get("role").and_then(Value::as_str) != Some("user")
        {
            return None;
        }
        let (t, _) = blocks(p.get("content"));
        (!t.is_empty() && !is_service(&t)).then_some(t)
    })
}

/// Names given with `/rename`: the last line for an id wins.
fn names(root: &Path) -> HashMap<String, String> {
    let mut m = HashMap::new();
    let Ok(text) = std::fs::read_to_string(root.join("session_index.jsonl")) else {
        return m;
    };
    for l in text.lines() {
        let Ok(v) = serde_json::from_str::<Value>(l) else {
            continue;
        };
        if let (Some(id), Some(n)) = (
            v.get("id").and_then(Value::as_str),
            v.get("thread_name")
                .and_then(Value::as_str)
                .filter(|n| !n.trim().is_empty()),
        ) {
            m.insert(id.to_string(), n.to_string());
        }
    }
    m
}

/// [`find`], remembered: a session's file doesn't move, and finding it reads the heads of all the agent's files (the
/// chat asks every second).
fn found(cwd: &Path, env: &HashMap<String, String>, id: &str) -> Option<PathBuf> {
    use std::sync::{LazyLock, Mutex};
    static FOUND: LazyLock<Mutex<HashMap<(PathBuf, String), PathBuf>>> =
        LazyLock::new(Default::default);
    let key = (cwd.to_path_buf(), id.to_string());
    let mut memo = FOUND.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(p) = memo.get(&key).filter(|p| p.is_file()) {
        return Some(p.clone());
    }
    let p = find(cwd, env, id)?;
    memo.insert(key, p.clone());
    Some(p)
}

fn find(cwd: &Path, env: &HashMap<String, String>, id: &str) -> Option<PathBuf> {
    if !valid_id(id) {
        return None;
    }
    let root = codex_home(env)?;
    rollouts(&root).into_iter().find(|p| {
        p.file_stem()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.ends_with(id))
            && head(p, HEAD)
                .and_then(|t| meta(&t))
                .is_some_and(|(i, c, _)| i == id && same_dir(&c, cwd))
    })
}

fn parse(text: &str) -> Conversation {
    let mut turns: Vec<Turn> = vec![];
    let mut session = String::new();
    let mut started = None;
    for l in text.lines() {
        let Ok(v) = serde_json::from_str::<Value>(l) else {
            continue;
        };
        let Some(p) = v.get("payload") else { continue };
        let at = iso_ms(v.get("timestamp")).and_then(|ms| {
            use chrono::TimeZone;
            chrono::Local.timestamp_millis_opt(ms).single()
        });
        match (
            v.get("type").and_then(Value::as_str),
            p.get("type").and_then(Value::as_str),
        ) {
            (Some("session_meta"), _) => {
                session = p
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                started = at;
            }
            (Some("response_item"), Some("message")) => {
                let who = match p.get("role").and_then(Value::as_str) {
                    Some("user") => Who::Person,
                    Some("assistant") => Who::Agent,
                    _ => continue, // developer and system instructions
                };
                let (text, media) = blocks(p.get("content"));
                if (text.is_empty() && media.is_empty())
                    || (who == Who::Person && is_service(&text))
                {
                    continue;
                }
                match turns.last_mut() {
                    Some(last) if last.who == Who::Agent && who == Who::Agent => {
                        if !text.is_empty() {
                            if !last.text.is_empty() {
                                last.text.push_str("\n\n");
                            }
                            last.text.push_str(&text);
                        }
                        last.media.extend(media);
                    }
                    _ => turns.push(Turn {
                        who,
                        at,
                        text,
                        actions: vec![],
                        media,
                    }),
                }
            }
            (
                Some("response_item"),
                Some("function_call" | "custom_tool_call" | "local_shell_call"),
            ) => {
                let name = p.get("name").and_then(Value::as_str).unwrap_or("tool");
                let args = p
                    .get("arguments")
                    .or_else(|| p.get("input"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let short: String = args.chars().take(120).collect();
                let action = if short.is_empty() {
                    name.to_string()
                } else {
                    format!("{name} {short}")
                };
                match turns.last_mut() {
                    Some(last) if last.who == Who::Agent => last.actions.push(action),
                    _ => turns.push(Turn {
                        who: Who::Agent,
                        at,
                        text: String::new(),
                        actions: vec![action],
                        media: vec![],
                    }),
                }
            }
            _ => {}
        }
    }
    Conversation {
        session,
        started,
        turns,
    }
}

impl Store for Codex {
    fn list(&self, cwd: &Path, env: &HashMap<String, String>) -> Vec<Session> {
        let Some(root) = codex_home(env) else {
            return vec![];
        };
        let given = names(&root);
        let mut out: Vec<Session> = rollouts(&root)
            .into_iter()
            .filter_map(|p| {
                let text = head(&p, HEAD)?;
                let (id, dir, started) = meta(&text)?;
                if !same_dir(&dir, cwd) || !valid_id(&id) {
                    return None;
                }
                let first = first_message(&text)?;
                let m = std::fs::metadata(&p).ok()?;
                let title = given.get(&id).cloned().unwrap_or(first);
                Some(Session {
                    id,
                    title: short_title(&title, 90),
                    started,
                    updated: modified_ms(&m),
                    bytes: m.len(),
                })
            })
            .collect();
        out.sort_by_key(|s| std::cmp::Reverse(s.updated));
        out
    }

    fn chat(
        &self,
        cwd: &Path,
        env: &HashMap<String, String>,
        id: &str,
        known: Option<&str>,
    ) -> Option<super::Chat> {
        super::file_chat(&found(cwd, env, id)?, known, crate::flow::feed::codex)
    }
    fn resume_args(&self, id: &str) -> Vec<String> {
        vec!["resume".into(), id.into()]
    }

    fn export(
        &self,
        cwd: &Path,
        env: &HashMap<String, String>,
        id: &str,
    ) -> Option<(Conversation, Option<PathBuf>)> {
        let f = find(cwd, env, id)?;
        let c = parse(&std::fs::read_to_string(&f).ok()?);
        (!c.turns.is_empty()).then_some((c, Some(f)))
    }

    /// The copy keeps its id and file name and gets this folder as its `cwd`; Codex adds it to its index the first
    /// time it is resumed by id (it doesn't show up in "continue the last one" before that).
    fn import(
        &self,
        cwd: &Path,
        env: &HashMap<String, String>,
        file: &Path,
    ) -> Result<String, String> {
        let text = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
        let (id, _, started) = meta(&text).ok_or("not a Codex session")?;
        if !valid_id(&id) {
            return Err("bad id".into());
        }
        let root = codex_home(env).ok_or("no Codex folder")?;
        if rollouts(&root).iter().any(|p| {
            p.file_stem()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.ends_with(&id))
        }) {
            return Err("exists".into());
        }
        let mut lines = text.lines();
        let mut first: Value =
            serde_json::from_str(lines.next().unwrap_or("")).map_err(|e| e.to_string())?;
        first["payload"]["cwd"] = Value::String(cwd.to_string_lossy().into_owned());
        let body: String = std::iter::once(first.to_string())
            .chain(lines.map(str::to_string))
            .collect::<Vec<_>>()
            .join("\n");
        let when = started
            .and_then(|ms| {
                use chrono::TimeZone;
                chrono::Local.timestamp_millis_opt(ms).single()
            })
            .unwrap_or_else(chrono::Local::now);
        let dir = root
            .join("sessions")
            .join(when.format("%Y/%m/%d").to_string());
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let name = file
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|n| n.starts_with("rollout-") && n.ends_with(".jsonl"))
            .map(str::to_string)
            .unwrap_or_else(|| format!("rollout-{}-{id}.jsonl", when.format("%Y-%m-%dT%H-%M-%S")));
        std::fs::write(dir.join(name), body + "\n").map_err(|e| e.to_string())?;
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rollout(id: &str, cwd: &str, text: &str) -> String {
        [
            serde_json::json!({"timestamp":"2026-12-24T12:57:15.554Z","type":"session_meta",
                "payload":{"id":id,"session_id":id,"timestamp":"2026-12-24T12:57:15.554Z","cwd":cwd}}),
            serde_json::json!({"type":"response_item","payload":{"type":"message","role":"developer",
                "content":[{"type":"input_text","text":"<skills_instructions>"}]}}),
            serde_json::json!({"type":"response_item","payload":{"type":"message","role":"user",
                "content":[{"type":"input_text","text":"<environment_context>x</environment_context>"}]}}),
            serde_json::json!({"type":"response_item","payload":{"type":"message","role":"user",
                "content":[{"type":"input_text","text":text}]}}),
            serde_json::json!({"type":"response_item","payload":{"type":"function_call","name":"shell","arguments":"{\"cmd\":\"ls\"}"}}),
            serde_json::json!({"type":"response_item","payload":{"type":"message","role":"assistant",
                "content":[{"type":"output_text","text":"Done"}]}}),
        ]
        .iter()
        .map(Value::to_string)
        .collect::<Vec<_>>()
        .join("\n")
    }

    #[test]
    fn sessions_of_this_folder_are_listed_by_their_first_words_or_given_name() {
        let home = tempfile::tempdir().unwrap();
        let (cwd, other) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let day = home.path().join("sessions/2026/12/24");
        std::fs::create_dir_all(&day).unwrap();
        let c = cwd.path().to_str().unwrap();
        std::fs::write(
            day.join("rollout-2026-12-24T12-57-15-a1.jsonl"),
            rollout("a1", c, "Fix the parser"),
        )
        .unwrap();
        std::fs::write(
            day.join("rollout-2026-12-24T13-00-00-b2.jsonl"),
            rollout("b2", c, "Second"),
        )
        .unwrap();
        std::fs::write(
            day.join("rollout-2026-12-24T13-00-00-c3.jsonl"),
            rollout("c3", other.path().to_str().unwrap(), "elsewhere"),
        )
        .unwrap();
        std::fs::write(home.path().join("session_index.jsonl"), "{\"id\":\"b2\",\"thread_name\":\"Old\"}\n{\"id\":\"b2\",\"thread_name\":\"Renamed\"}\n").unwrap();
        let env = HashMap::from([(
            "CODEX_HOME".to_string(),
            home.path().to_string_lossy().into_owned(),
        )]);
        let mut got: Vec<(String, String)> = Codex
            .list(cwd.path(), &env)
            .into_iter()
            .map(|s| (s.id, s.title))
            .collect();
        got.sort();
        assert_eq!(
            got,
            [
                ("a1".into(), "Fix the parser".into()),
                ("b2".into(), "Renamed".into())
            ]
        );
        let (conv, file) = Codex.export(cwd.path(), &env, "a1").unwrap();
        assert!(file.is_some());
        assert_eq!(
            conv.turns.len(),
            2,
            "context records are not the person's words"
        );
        assert_eq!(conv.turns[1].text, "Done");
        assert_eq!(conv.turns[1].actions.len(), 1);
        assert_eq!(Codex.resume_args("a1"), ["resume", "a1"]);
    }

    #[test]
    fn an_imported_rollout_belongs_to_this_folder_and_is_not_imported_twice() {
        let (home, cwd, src) = (
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
        );
        let f = src.path().join("rollout-2026-12-24T12-57-15-z9.jsonl");
        std::fs::write(&f, rollout("z9", "/elsewhere/on/another/pc", "Hello")).unwrap();
        let env = HashMap::from([(
            "CODEX_HOME".to_string(),
            home.path().to_string_lossy().into_owned(),
        )]);
        assert_eq!(Codex.import(cwd.path(), &env, &f).unwrap(), "z9");
        assert_eq!(Codex.list(cwd.path(), &env)[0].id, "z9");
        assert_eq!(Codex.import(cwd.path(), &env, &f).unwrap_err(), "exists");
    }
}
