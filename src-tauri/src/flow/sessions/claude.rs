//! Claude Code sessions: one `<session id>.jsonl` per session in `<config>/projects/<folder key>/` (see
//! `agents::claude_project_key`), one JSON record per line; resumed with `--resume <id>`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::{Session, Store, head, iso_ms, modified_ms, short_title, tail, valid_id};
use crate::flow::agents;
use crate::flow::transcripts::{self, Conversation};

pub struct Claude;

/// How much of the beginning of a session is read for its first message and start time.
const HEAD: u64 = 256 * 1024;
/// How much of the end is read for a name given later and for the context the last reply used.
const TAIL: u64 = 512 * 1024;

fn dir(cwd: &Path, env: &HashMap<String, String>) -> Option<PathBuf> {
    Some(
        agents::claude_config_dir(env)?
            .join("projects")
            .join(agents::claude_project_key(cwd)),
    )
}

fn file(cwd: &Path, env: &HashMap<String, String>, id: &str) -> Option<PathBuf> {
    let p = dir(cwd, env)?.join(format!("{id}.jsonl"));
    (valid_id(id) && p.is_file()).then_some(p)
}

/// The name the person gave the session (`/rename`, `-n`) or Claude Code's own title, the latest one in `text`.
fn given_title(text: &str) -> Option<String> {
    let mut custom = None;
    let mut ai = None;
    for line in text.lines() {
        if !line.contains("-title\"") && !line.contains("\"summary\"") {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let get = |k: &str| {
            v.get(k)
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string)
        };
        match v.get("type").and_then(Value::as_str) {
            Some("custom-title") => custom = get("customTitle").or(custom),
            Some("ai-title") => ai = get("aiTitle").or(ai),
            Some("summary") => ai = ai.or(get("summary")),
            _ => {}
        }
    }
    custom.or(ai)
}

/// The first thing the person typed and when; `None`: no message from the person yet (an empty session the CLI left
/// behind).
fn first_message(text: &str) -> Option<(String, Option<i64>)> {
    for line in text.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if v.get("type").and_then(Value::as_str) != Some("user") {
            continue;
        }
        // `parse_claude` skips service records and strips what Claude Code adds to the person's words.
        if let Some(t) = transcripts::parse_claude(line).turns.first() {
            return Some((t.text.clone(), iso_ms(v.get("timestamp"))));
        }
    }
    None
}

impl Store for Claude {
    fn list(&self, cwd: &Path, env: &HashMap<String, String>) -> Vec<Session> {
        let Some(dir) = dir(cwd, env) else {
            return vec![];
        };
        let Ok(rd) = std::fs::read_dir(dir) else {
            return vec![];
        };
        let mut out: Vec<Session> = rd
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                if p.extension().is_none_or(|x| x != "jsonl") {
                    return None;
                }
                let id = p.file_stem()?.to_str()?.to_string();
                if !valid_id(&id) {
                    return None;
                }
                let meta = e.metadata().ok()?;
                let start = head(&p, HEAD)?;
                let (first, started) = first_message(&start)?;
                let end = if meta.len() > HEAD {
                    tail(&p, TAIL).unwrap_or_default()
                } else {
                    String::new()
                };
                let title = given_title(&end)
                    .or_else(|| given_title(&start))
                    .unwrap_or(first);
                Some(Session {
                    id,
                    title: short_title(&title, 90),
                    started,
                    updated: modified_ms(&meta),
                    bytes: meta.len(),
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
        super::file_chat(&file(cwd, env, id)?, known, crate::flow::feed::claude)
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
        let file = file(cwd, env, id)?;
        let c = transcripts::parse_claude_with(&std::fs::read_to_string(&file).ok()?, true);
        (!c.turns.is_empty()).then_some((c, Some(file)))
    }

    fn context_tokens(&self, cwd: &Path, env: &HashMap<String, String>, id: &str) -> Option<u64> {
        let text = tail(&file(cwd, env, id)?, TAIL)?;
        text.lines().rev().find_map(|line| {
            let v: Value = serde_json::from_str(line).ok()?;
            if v.get("type").and_then(Value::as_str) != Some("assistant")
                || v.get("isSidechain")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
            {
                return None;
            }
            let u = v.pointer("/message/usage")?;
            let n = |k: &str| u.get(k).and_then(Value::as_u64).unwrap_or(0);
            Some(
                n("input_tokens") + n("cache_read_input_tokens") + n("cache_creation_input_tokens"),
            )
        })
    }

    fn import(
        &self,
        cwd: &Path,
        env: &HashMap<String, String>,
        file: &Path,
    ) -> Result<String, String> {
        let text = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
        if first_message(&text).is_none() {
            return Err("not a Claude Code session".into());
        }
        // The id Claude Code resumes by is the file name; the records carry it too, so the file keeps that name. The
        // folder decides which project the session belongs to (checked against Claude Code 2.1).
        let id = text
            .lines()
            .find_map(|l| {
                let v: Value = serde_json::from_str(l).ok()?;
                v.get("sessionId")
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
            .filter(|s| valid_id(s))
            .ok_or("no session id")?;
        let dir = dir(cwd, env).ok_or("no Claude Code folder")?;
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let dest = dir.join(format!("{id}.jsonl"));
        if dest.exists() {
            return Err("exists".into());
        }
        std::fs::write(&dest, text).map_err(|e| e.to_string())?;
        Ok(id)
    }
}
