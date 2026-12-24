//! Gemini CLI sessions: `<home>/.gemini/tmp/<project slug>/chats/session-<time>-<id prefix>.jsonl`. Which slug a
//! folder has is in `projects.json` (`{"projects": {"<path>": "<slug>"}}`), and each slug folder holds the path in
//! `.project_root`. The first line is the session's metadata, then messages (`type` `user` / `gemini`) and patches
//! (`{"$set": {...}}`, e.g. a `summary`). Resumed with `--resume <id>` in the same folder (checked against 0.74).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::{
    Session, Store, head, home, iso_ms, modified_ms, same_dir, short_title, tail, valid_id,
};
use crate::flow::transcripts::{Conversation, Turn, Who};

pub struct GeminiCli;

const HEAD: u64 = 256 * 1024;
const TAIL: u64 = 256 * 1024;

fn gemini_dir(env: &HashMap<String, String>) -> Option<PathBuf> {
    let base = env
        .get("GEMINI_CLI_HOME")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .or_else(|| home(env))?;
    Some(base.join(".gemini"))
}

/// The chats folder of the project at `cwd`, from the registry or the `.project_root` markers.
fn chats_dir(cwd: &Path, env: &HashMap<String, String>) -> Option<PathBuf> {
    let root = gemini_dir(env)?;
    let tmp = root.join("tmp");
    if let Ok(text) = std::fs::read_to_string(root.join("projects.json"))
        && let Ok(v) = serde_json::from_str::<Value>(&text)
        && let Some(map) = v.get("projects").and_then(Value::as_object)
        && let Some(slug) = map
            .iter()
            .find(|(k, _)| same_dir(k, cwd))
            .and_then(|(_, s)| s.as_str())
        && !slug.contains(['/', '\\', '.'])
    {
        return Some(tmp.join(slug).join("chats"));
    }
    std::fs::read_dir(&tmp).ok()?.flatten().find_map(|e| {
        let marker = std::fs::read_to_string(e.path().join(".project_root")).ok()?;
        same_dir(marker.trim(), cwd).then(|| e.path().join("chats"))
    })
}

fn files(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.extension().is_some_and(|x| x == "jsonl")
                        && p.file_name()
                            .and_then(|n| n.to_str())
                            .is_some_and(|n| n.starts_with("session-"))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The session's id and start, `None` for subagents' sessions (the CLI hides them too).
fn meta(text: &str) -> Option<(String, Option<i64>)> {
    let v: Value = serde_json::from_str(text.lines().next()?).ok()?;
    if v.get("kind")
        .and_then(Value::as_str)
        .is_some_and(|k| k != "main")
    {
        return None;
    }
    Some((
        v.get("sessionId").and_then(Value::as_str)?.to_string(),
        iso_ms(v.get("startTime")),
    ))
}

fn text_of(content: Option<&Value>) -> String {
    match content {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Array(parts)) => parts
            .iter()
            .filter_map(|p| p.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n\n")
            .trim()
            .to_string(),
        _ => String::new(),
    }
}

/// What the person typed: the CLI's own context and its commands (`/…`, `?`) are not.
pub(crate) fn is_person_text(t: &str) -> bool {
    !t.is_empty()
        && !t.starts_with("<session_context>")
        && !t.starts_with('/')
        && !t.starts_with('?')
}

/// The latest `summary` the CLI patched into the session.
fn summary(text: &str) -> Option<String> {
    text.lines().rev().find_map(|l| {
        if !l.contains("\"summary\"") {
            return None;
        }
        let v: Value = serde_json::from_str(l).ok()?;
        v.pointer("/$set/summary")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string)
    })
}

fn first_message(text: &str) -> Option<String> {
    text.lines().skip(1).find_map(|l| {
        let v: Value = serde_json::from_str(l).ok()?;
        if v.get("type").and_then(Value::as_str) != Some("user") {
            return None;
        }
        let t = text_of(v.get("content"));
        is_person_text(&t).then_some(t)
    })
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
    files(&chats_dir(cwd, env)?).into_iter().find(|p| {
        head(p, HEAD)
            .and_then(|t| meta(&t))
            .is_some_and(|(i, _)| i == id)
    })
}

fn parse(text: &str) -> Conversation {
    let mut turns: Vec<Turn> = vec![];
    let (session, started) = meta(text).unwrap_or_default();
    for l in text.lines().skip(1) {
        let Ok(v) = serde_json::from_str::<Value>(l) else {
            continue;
        };
        let who = match v.get("type").and_then(Value::as_str) {
            Some("user") => Who::Person,
            Some("gemini") => Who::Agent,
            _ => continue,
        };
        let text = text_of(v.get("content"));
        if who == Who::Person && !is_person_text(&text) {
            continue;
        }
        let actions: Vec<String> = v
            .get("toolCalls")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|c| c.get("name").and_then(Value::as_str).map(str::to_string))
            .collect();
        if text.is_empty() && actions.is_empty() {
            continue;
        }
        let at = iso_ms(v.get("timestamp")).and_then(|ms| {
            use chrono::TimeZone;
            chrono::Local.timestamp_millis_opt(ms).single()
        });
        turns.push(Turn {
            who,
            at,
            text,
            actions,
            media: vec![],
        });
    }
    let started = started.and_then(|ms| {
        use chrono::TimeZone;
        chrono::Local.timestamp_millis_opt(ms).single()
    });
    Conversation {
        session,
        started,
        turns,
    }
}

impl Store for GeminiCli {
    fn list(&self, cwd: &Path, env: &HashMap<String, String>) -> Vec<Session> {
        let Some(dir) = chats_dir(cwd, env) else {
            return vec![];
        };
        let mut out: Vec<Session> = files(&dir)
            .into_iter()
            .filter_map(|p| {
                let start = head(&p, HEAD)?;
                let (id, started) = meta(&start)?;
                if !valid_id(&id) {
                    return None;
                }
                let first = first_message(&start)?;
                let m = std::fs::metadata(&p).ok()?;
                let end = if m.len() > HEAD {
                    tail(&p, TAIL).unwrap_or_default()
                } else {
                    start.clone()
                };
                let title = summary(&end).unwrap_or(first);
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
        super::file_chat(&found(cwd, env, id)?, known, crate::flow::feed::gemini)
    }
    fn resume_args(&self, id: &str) -> Vec<String> {
        vec!["--resume".into(), id.into()]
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

    fn context_tokens(&self, cwd: &Path, env: &HashMap<String, String>, id: &str) -> Option<u64> {
        let text = tail(&find(cwd, env, id)?, TAIL)?;
        text.lines().rev().find_map(|l| {
            let v: Value = serde_json::from_str(l).ok()?;
            (v.get("type").and_then(Value::as_str) == Some("gemini"))
                .then(|| v.pointer("/tokens/input").and_then(Value::as_u64))
                .flatten()
        })
    }

    /// Only into a folder Gemini CLI already knows (it names its project folders itself). The copy gets this folder's
    /// `projectHash` (SHA-256 of the path), as the CLI's own import does.
    fn import(
        &self,
        cwd: &Path,
        env: &HashMap<String, String>,
        file: &Path,
    ) -> Result<String, String> {
        use sha2::{Digest, Sha256};
        let text = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
        let (id, _) = meta(&text).ok_or("not a Gemini CLI session")?;
        if !valid_id(&id) {
            return Err("bad id".into());
        }
        let dir = chats_dir(cwd, env).ok_or("folder unknown to Gemini CLI")?;
        if find(cwd, env, &id).is_some() {
            return Err("exists".into());
        }
        let mut lines = text.lines();
        let mut first: Value =
            serde_json::from_str(lines.next().unwrap_or("")).map_err(|e| e.to_string())?;
        let hash = Sha256::digest(cwd.to_string_lossy().as_bytes());
        first["projectHash"] = Value::String(hash.iter().map(|b| format!("{b:02x}")).collect());
        let body: Vec<String> = std::iter::once(first.to_string())
            .chain(lines.map(str::to_string))
            .collect();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let name = file
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|n| n.starts_with("session-") && n.ends_with(".jsonl"))
            .map(str::to_string)
            .unwrap_or_else(|| format!("session-{id}.jsonl"));
        std::fs::write(dir.join(name), body.join("\n") + "\n").map_err(|e| e.to_string())?;
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(id: &str, prompt: &str) -> String {
        [
            serde_json::json!({"sessionId":id,"projectHash":"x","startTime":"2026-12-24T13:00:58.420Z","kind":"main"}),
            serde_json::json!({"id":"1","type":"user","content":[{"text":"<session_context>\nsetup"}]}),
            serde_json::json!({"id":"2","type":"user","timestamp":"2026-12-24T13:01:28.557Z","content":[{"text":prompt}]}),
            serde_json::json!({"id":"3","type":"gemini","content":"Sure.","tokens":{"input":4200}}),
        ]
        .iter()
        .map(Value::to_string)
        .collect::<Vec<_>>()
        .join("\n")
    }

    #[test]
    fn the_project_is_found_from_the_registry_and_sessions_listed() {
        let (home, cwd) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let g = home.path().join(".gemini");
        let chats = g.join("tmp/my-proj/chats");
        std::fs::create_dir_all(&chats).unwrap();
        std::fs::write(
            g.join("projects.json"),
            serde_json::json!({"projects":{cwd.path().to_string_lossy():"my-proj"}}).to_string(),
        )
        .unwrap();
        std::fs::write(
            chats.join("session-2026-12-24T13-00-eb5bae66.jsonl"),
            session("eb5bae66-5f9d", "Hello gemini"),
        )
        .unwrap();
        let sub = session("sub-1", "x").replace("\"main\"", "\"subagent\"");
        std::fs::write(chats.join("session-2026-12-24T13-01-sub1.jsonl"), sub).unwrap();
        let env = HashMap::from([(
            "HOME".to_string(),
            home.path().to_string_lossy().into_owned(),
        )]);
        let got = GeminiCli.list(cwd.path(), &env);
        assert_eq!(got.len(), 1);
        assert_eq!(
            (got[0].id.as_str(), got[0].title.as_str()),
            ("eb5bae66-5f9d", "Hello gemini")
        );
        assert_eq!(
            GeminiCli.context_tokens(cwd.path(), &env, "eb5bae66-5f9d"),
            Some(4200)
        );
        let (c, _) = GeminiCli.export(cwd.path(), &env, "eb5bae66-5f9d").unwrap();
        assert_eq!(
            c.turns.iter().map(|t| t.text.as_str()).collect::<Vec<_>>(),
            ["Hello gemini", "Sure."]
        );
    }

    #[test]
    fn a_marker_file_finds_an_unregistered_project() {
        let (home, cwd) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let slug = home.path().join(".gemini/tmp/abc");
        std::fs::create_dir_all(slug.join("chats")).unwrap();
        std::fs::write(
            slug.join(".project_root"),
            cwd.path().to_string_lossy().as_bytes(),
        )
        .unwrap();
        let env = HashMap::from([(
            "HOME".to_string(),
            home.path().to_string_lossy().into_owned(),
        )]);
        assert_eq!(chats_dir(cwd.path(), &env), Some(slug.join("chats")));
    }
}
