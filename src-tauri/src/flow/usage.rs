//! Agent spending: tokens per channel and day from Claude Code session files. Money is computed by the UI from a price
//! table the user can edit. Other agents once their format has been checked against an installed CLI.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use chrono::{DateTime, Local, NaiveDate};
use serde::Serialize;
use serde_json::Value;

use super::agents;

/// Tokens of one model for one day.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    pub day: String,
    pub model: String,
    pub requests: u64,
    pub input: u64,
    pub output: u64,
    pub cache_write_5m: u64,
    pub cache_write_1h: u64,
    pub cache_read: u64,
}

fn n(v: &Value, k: &str) -> u64 {
    v.get(k).and_then(Value::as_u64).unwrap_or(0)
}

/// One session file → model responses (message id → day, model, usage). Claude Code writes the same usage into every
/// block of a response, so each message is counted once.
type Seen = HashMap<String, (NaiveDate, String, Value)>;

fn read_lines<S: AsRef<str>>(lines: impl IntoIterator<Item = S>, from: NaiveDate, seen: &mut Seen) {
    for line in lines {
        let line = line.as_ref();
        // Most lines aren't model responses (tools, output): skip without parsing JSON.
        if !line.contains("\"assistant\"") {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if v.get("type").and_then(Value::as_str) != Some("assistant") {
            continue;
        }
        let Some(m) = v.get("message") else { continue };
        let (Some(usage), Some(model)) = (m.get("usage"), m.get("model").and_then(Value::as_str))
        else {
            continue;
        };
        if model.starts_with('<') {
            continue; // service "<synthetic>" responses cost nothing
        }
        let Some(day) = v
            .get("timestamp")
            .and_then(Value::as_str)
            .and_then(|t| DateTime::parse_from_rfc3339(t).ok())
            .map(|t| t.with_timezone(&Local).date_naive())
        else {
            continue;
        };
        if day < from {
            continue;
        }
        let key = m
            .get("id")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| line.to_string());
        seen.insert(key, (day, model.to_string(), usage.clone()));
    }
}

/// Totals by day and model, newest days first (from texts, for tests; the app streams the files).
#[cfg(test)]
pub fn summarize(texts: &[String], from: NaiveDate) -> Vec<Usage> {
    let mut seen = HashMap::new();
    for t in texts {
        read_lines(t.lines(), from, &mut seen);
    }
    total(seen)
}

/// Like [`summarize`], but files are read line by line, one at a time: a year of sessions is hundreds of megabytes.
pub fn summarize_files(files: &[PathBuf], from: NaiveDate) -> Vec<Usage> {
    use std::io::BufRead;
    let mut seen = HashMap::new();
    for f in files {
        if let Ok(file) = std::fs::File::open(f) {
            read_lines(
                std::io::BufReader::new(file).lines().map_while(Result::ok),
                from,
                &mut seen,
            );
        }
    }
    total(seen)
}

fn total(seen: Seen) -> Vec<Usage> {
    let mut out: BTreeMap<(NaiveDate, String), Usage> = BTreeMap::new();
    for (day, model, u) in seen.into_values() {
        let e = out.entry((day, model.clone())).or_insert_with(|| Usage {
            day: day.to_string(),
            model,
            ..Default::default()
        });
        let cw = n(&u, "cache_creation_input_tokens");
        // Cache writes split into 5 min / 1 h; no split means 5 min (the API's default billing).
        let (w5, w1) = match u.get("cache_creation") {
            Some(c) => (
                n(c, "ephemeral_5m_input_tokens"),
                n(c, "ephemeral_1h_input_tokens"),
            ),
            None => (cw, 0),
        };
        e.requests += 1;
        e.input += n(&u, "input_tokens");
        e.output += n(&u, "output_tokens");
        e.cache_write_5m += w5;
        e.cache_write_1h += w1;
        e.cache_read += n(&u, "cache_read_input_tokens");
    }
    let mut v: Vec<Usage> = out.into_values().collect();
    v.sort_by(|a, b| b.day.cmp(&a.day).then(a.model.cmp(&b.model)));
    v
}

fn jsonl_under(dir: &Path, since: SystemTime, out: &mut Vec<PathBuf>, depth: u8) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() && depth > 0 {
            jsonl_under(&p, since, out, depth - 1); // <session>/subagents/*.jsonl: subagent work costs too
        } else if p.extension().is_some_and(|x| x == "jsonl")
            && e.metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|m| m >= since)
        {
            out.push(p);
        }
    }
}

/// Agent spending in the channel folder over the last `days` days (including today).
pub fn channel(agent: &str, cwd: &Path, days: u32, env: &HashMap<String, String>) -> Vec<Usage> {
    if agent != "claude" {
        return vec![];
    }
    let Some(cfg) = agents::claude_config_dir(env) else {
        return vec![];
    };
    let from = Local::now().date_naive() - chrono::Days::new(u64::from(days.saturating_sub(1)));
    let since = SystemTime::now()
        .checked_sub(Duration::from_secs(u64::from(days + 1) * 86_400))
        .unwrap_or(SystemTime::UNIX_EPOCH);
    let mut files = vec![];
    jsonl_under(
        &cfg.join("projects").join(agents::claude_project_key(cwd)),
        since,
        &mut files,
        2,
    );
    summarize_files(&files, from)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(id: &str, ts: &str, model: &str, inp: u64, out: u64, w1h: u64, read: u64) -> String {
        serde_json::json!({"type":"assistant","timestamp":ts,"message":{"id":id,"model":model,"usage":{
            "input_tokens":inp,"output_tokens":out,"cache_creation_input_tokens":w1h,"cache_read_input_tokens":read,
            "cache_creation":{"ephemeral_1h_input_tokens":w1h,"ephemeral_5m_input_tokens":0}}}})
        .to_string()
    }

    #[test]
    fn each_reply_is_counted_once_per_day_and_model() {
        let today = Local::now().date_naive();
        let ts = Local::now().to_rfc3339();
        let a = [
            line("m1", &ts, "claude-opus-5-5", 2, 100, 1000, 50),
            line("m1", &ts, "claude-opus-5-5", 2, 100, 1000, 50), // same usage in the second block of the response
            line("m2", &ts, "claude-opus-5-5", 3, 10, 0, 2000),
            line("m3", &ts, "claude-haiku-5-5", 1, 1, 0, 0),
            line("m4", &ts, "<synthetic>", 9, 9, 9, 9),
            r#"{"type":"user","message":{"content":"привіт"}}"#.to_string(),
            "not json".to_string(),
        ]
        .join("\n");
        let old = line("m5", "2020-01-01T10:00:00Z", "claude-opus-5-5", 5, 5, 5, 5);
        // The same sessions as files (read line by line, one at a time) give the same totals.
        let d = tempfile::tempdir().unwrap();
        let (fa, fo) = (d.path().join("a.jsonl"), d.path().join("old.jsonl"));
        std::fs::write(&fa, &a).unwrap();
        std::fs::write(&fo, &old).unwrap();
        let from_files = summarize_files(&[fa, fo], today);
        let got = summarize(&[a, old], today);
        assert_eq!(format!("{from_files:?}"), format!("{got:?}"));
        assert_eq!(got.len(), 2, "{got:?}");
        let opus = got.iter().find(|u| u.model == "claude-opus-5-5").unwrap();
        assert_eq!(
            (
                opus.requests,
                opus.input,
                opus.output,
                opus.cache_write_1h,
                opus.cache_write_5m,
                opus.cache_read
            ),
            (2, 5, 110, 1000, 0, 2050)
        );
        assert_eq!(opus.day, today.to_string());
    }

    #[test]
    fn subagent_sessions_are_included_and_other_agents_give_nothing() {
        let cfg = tempfile::tempdir().unwrap();
        let work = tempfile::tempdir().unwrap();
        let env: HashMap<String, String> = [(
            "CLAUDE_CONFIG_DIR".to_string(),
            cfg.path().to_string_lossy().into_owned(),
        )]
        .into();
        let proj = cfg
            .path()
            .join("projects")
            .join(agents::claude_project_key(work.path()));
        std::fs::create_dir_all(proj.join("s1").join("subagents")).unwrap();
        let ts = Local::now().to_rfc3339();
        std::fs::write(
            proj.join("s1.jsonl"),
            line("a", &ts, "claude-opus-5-5", 1, 1, 0, 0),
        )
        .unwrap();
        std::fs::write(
            proj.join("s1").join("subagents").join("x.jsonl"),
            line("b", &ts, "claude-opus-5-5", 1, 1, 0, 0),
        )
        .unwrap();
        let got = channel("claude", work.path(), 1, &env);
        assert_eq!(got[0].requests, 2);
        assert!(channel("codex", work.path(), 1, &env).is_empty());
    }

    #[test]
    fn usage_is_sent_to_ui_in_camel_case() {
        let v = serde_json::to_value(Usage::default()).unwrap();
        assert!(v.get("cacheWrite1h").is_some() && v.get("cacheRead").is_some());
    }
}
