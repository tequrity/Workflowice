//! Flow conversation logs: an agent's conversation is taken from its own files (not from the terminal screen, since
//! full-screen agents constantly redraw it) and written as a tidy `.md` into the folder the user chose:
//! `<folder>/<project>/<date> <time> <channel>.md`. Logs aren't encrypted: the user turns them on deliberately.

use crate::i18n::{Lang, Msg, t};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::AppResult;

/// Who is speaking.
#[derive(Debug, Clone, PartialEq)]
pub enum Who {
    Person,
    Agent,
}

/// One message: text and (for the agent) the actions it performed.
#[derive(Debug, Clone, PartialEq)]
pub struct Turn {
    pub who: Who,
    pub at: Option<DateTime<Local>>,
    pub text: String,
    pub actions: Vec<String>,
    /// Pictures, sound, video and documents of the message, only when asked for (an export); empty otherwise.
    pub media: Vec<Media>,
}

/// A file inside a conversation (a pasted screenshot, a picture a tool read, a PDF).
#[derive(Debug, Clone, PartialEq)]
pub struct Media {
    /// MIME type, e.g. `image/png`.
    pub mime: String,
    pub bytes: Vec<u8>,
}

/// A base64 `source` block of Claude Code (`{"type":"base64","media_type":…,"data":…}`) as a file.
fn media_of(block: &Value) -> Option<Media> {
    let src = block.get("source")?;
    if src.get("type").and_then(Value::as_str) != Some("base64") {
        return None;
    }
    let mime = src.get("media_type").and_then(Value::as_str)?.to_string();
    let data = src.get("data").and_then(Value::as_str)?;
    let bytes = data_encoding::BASE64.decode(data.as_bytes()).ok()?;
    Some(Media { mime, bytes })
}

/// A conversation from one agent session file.
#[derive(Debug, Clone, PartialEq)]
pub struct Conversation {
    pub session: String,
    pub started: Option<DateTime<Local>>,
    pub turns: Vec<Turn>,
}

fn ts(v: &Value) -> Option<DateTime<Local>> {
    v.get("timestamp")
        .and_then(Value::as_str)
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|d| d.with_timezone(&Local))
}

/// Claude Code's service insertions in the user's messages (system reminders, local command output) aren't part of
/// the conversation.
pub(crate) fn clean_person_text(s: &str) -> String {
    let mut out = s.to_string();
    for tag in [
        "system-reminder",
        "local-command-stdout",
        "local-command-stderr",
        "local-command-caveat",
        "command-message",
    ] {
        let (open, close) = (format!("<{tag}>"), format!("</{tag}>"));
        while let Some(a) = out.find(&open) {
            let end = out[a..]
                .find(&close)
                .map(|b| a + b + close.len())
                .unwrap_or(out.len());
            out.replace_range(a..end, "");
        }
    }
    // What the user pasted is their text, without the `<pasted_content id="…">…</pasted_content id="…">` wrapper.
    for open in ["<pasted_content", "</pasted_content"] {
        while let Some(a) = out.find(open) {
            let end = out[a..].find('>').map(|b| a + b + 1).unwrap_or(out.len());
            out.replace_range(a..end, "");
        }
    }
    // `<command-name>/compact</command-name>` → `/compact`
    while let (Some(a), Some(b)) = (out.find("<command-name>"), out.find("</command-name>")) {
        if b < a {
            break;
        }
        let name = out[a + 14..b].to_string();
        out.replace_range(a..b + 15, &name);
    }
    // `<command-args>` holds what the person wrote after the command.
    let out = out.replace("<command-args></command-args>", "");
    let out = out
        .replace("\n<command-args>", " ")
        .replace("<command-args>", " ");
    out.replace("</command-args>", "").trim().to_string()
}

/// A short summary of an agent action: tool and main parameter (command, file, address).
fn action(block: &Value) -> String {
    let name = block.get("name").and_then(Value::as_str).unwrap_or("?");
    let input = block.get("input");
    let pick = |k: &str| input.and_then(|i| i.get(k)).and_then(Value::as_str);
    let arg = pick("command")
        .or_else(|| pick("file_path"))
        .or_else(|| pick("path"))
        .or_else(|| pick("pattern"))
        .or_else(|| pick("url"))
        .or_else(|| pick("description"));
    match arg {
        Some(a) => {
            let line = a.lines().next().unwrap_or("").trim();
            let short: String = line.chars().take(160).collect();
            let more = if short.len() < line.len() || a.lines().count() > 1 {
                "…"
            } else {
                ""
            };
            format!("{name}: `{}{more}`", short.replace('`', "'"))
        }
        None => name.to_string(),
    }
}

/// A Claude Code conversation from its `.jsonl`. Side branches (subagents) and service records are skipped, and
/// consecutive agent records are merged into one message.
pub fn parse_claude(jsonl: &str) -> Conversation {
    parse_claude_with(jsonl, false)
}

/// [`parse_claude`], and with `media` also the pictures and documents of each message: those the person pasted, and
/// those a tool showed the agent (attached to the agent's message).
pub fn parse_claude_with(jsonl: &str, media: bool) -> Conversation {
    let mut c = Conversation {
        session: String::new(),
        started: None,
        turns: vec![],
    };
    for line in jsonl.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        // What the person wrote while the agent worked is their message like any other.
        let queued = super::feed::queued(&v).filter(|(_, human)| *human);
        let kind = match queued {
            Some(_) => "user",
            None => v.get("type").and_then(Value::as_str).unwrap_or(""),
        };
        if kind != "user" && kind != "assistant" {
            continue;
        }
        let flag = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
        if flag("isSidechain")
            || flag("isMeta")
            || flag("isCompactSummary")
            || flag("isVisibleInTranscriptOnly")
        {
            continue;
        }
        // Claude Code also writes on the user's behalf itself (background task notifications): the user's words are
        // only `origin.kind = human` or records from older versions without `origin`.
        if kind == "user"
            && v.pointer("/origin/kind")
                .and_then(Value::as_str)
                .is_some_and(|k| k != "human")
        {
            continue;
        }
        if c.session.is_empty()
            && let Some(s) = v.get("sessionId").and_then(Value::as_str)
        {
            c.session = s.to_string();
        }
        let at = ts(&v);
        if c.started.is_none() {
            c.started = at;
        }
        let content = queued
            .map(|(prompt, _)| prompt)
            .or_else(|| v.pointer("/message/content"));
        let mut text = Vec::new();
        let mut actions = Vec::new();
        let mut files = Vec::new();
        // What a tool showed the agent arrives in a "user" record: it belongs to the agent's message.
        let mut shown = Vec::new();
        match content {
            Some(Value::String(s)) => text.push(s.clone()),
            Some(Value::Array(blocks)) => {
                for b in blocks {
                    match b.get("type").and_then(Value::as_str) {
                        Some("text") => {
                            text.extend(b.get("text").and_then(Value::as_str).map(str::to_string))
                        }
                        Some("tool_use") => actions.push(action(b)),
                        Some("image" | "document") if media => files.extend(media_of(b)),
                        Some("tool_result") if media => {
                            if let Some(Value::Array(inner)) = b.get("content") {
                                shown.extend(inner.iter().filter_map(media_of));
                            }
                        }
                        _ => {} // thinking, tool_result, images: not logged
                    }
                }
            }
            _ => {}
        }
        if !shown.is_empty()
            && let Some(last) = c.turns.last_mut().filter(|t| t.who == Who::Agent)
        {
            last.media.extend(shown);
        }
        let who = if kind == "user" {
            Who::Person
        } else {
            Who::Agent
        };
        let mut text = text.join("\n\n");
        if who == Who::Person {
            text = clean_person_text(&text);
        }
        let text = text.trim().to_string();
        if text.is_empty() && actions.is_empty() && files.is_empty() {
            continue;
        }
        match c.turns.last_mut() {
            Some(last) if last.who == Who::Agent && who == Who::Agent => {
                if !text.is_empty() {
                    if !last.text.is_empty() {
                        last.text.push_str("\n\n");
                    }
                    last.text.push_str(&text);
                }
                last.actions.extend(actions);
                last.media.extend(files);
            }
            _ => c.turns.push(Turn {
                who,
                at,
                text,
                actions,
                media: files,
            }),
        }
    }
    c
}

/// Log header and data.
pub struct Meta<'a> {
    pub channel: &'a str,
    pub agent: &'a str,
    pub dir: &'a str,
}

/// Headings in message text are demoted two levels so they don't mix with message headings (`##`).
/// Nothing inside code blocks (```) is touched.
pub fn demote_headings(text: &str) -> String {
    let mut fence = false;
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        let t = line.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            fence = !fence;
        }
        let level = t.chars().take_while(|c| *c == '#').count();
        if !fence && (1..=6).contains(&level) && t[level..].starts_with(' ') {
            out.push(format!("{}{}", "#".repeat((level + 2).min(6)), &t[level..]));
        } else {
            out.push(line.to_string());
        }
    }
    out.join("\n")
}

pub fn to_markdown(c: &Conversation, m: &Meta, lang: Lang) -> String {
    let date = c
        .started
        .map(|d| d.format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_default();
    let (person, folder, session) = (
        t(lang, Msg::Person),
        t(lang, Msg::Folder),
        t(lang, Msg::Session),
    );
    let mut out = format!(
        "# {} — {date}\n\n- {folder}: `{}`\n- {}: {}\n- {session}: `{}`\n",
        m.channel,
        m.dir,
        t(lang, Msg::Agent),
        m.agent,
        c.session
    );
    for (i, t) in c.turns.iter().enumerate() {
        let who = if t.who == Who::Person {
            person
        } else {
            m.agent
        };
        let time =
            t.at.map(|d| format!(" · {}", d.format("%H:%M")))
                .unwrap_or_default();
        out.push_str(&format!("\n## {who}{time}\n\n"));
        if !t.text.is_empty() {
            out.push_str(&demote_headings(&t.text));
            out.push('\n');
        }
        if !t.actions.is_empty() {
            if !t.text.is_empty() {
                out.push('\n');
            }
            for a in &t.actions {
                out.push_str(&format!("- 🔧 {a}\n"));
            }
        }
        // Files of the message lie next to the text (see `media_name`): pictures are shown, the rest are links.
        for (n, f) in t.media.iter().enumerate() {
            let name = media_name(i, n, &f.mime);
            if f.mime.starts_with("image/") {
                out.push_str(&format!("\n![{name}](media/{name})\n"));
            } else {
                out.push_str(&format!("\n[{name}](media/{name})\n"));
            }
        }
    }
    out
}

/// File name of the `n`-th file of message `turn` in the `media/` folder of an export.
pub fn media_name(turn: usize, n: usize, mime: &str) -> String {
    let ext = match mime {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "application/pdf" => "pdf",
        "audio/mpeg" => "mp3",
        "audio/wav" | "audio/x-wav" => "wav",
        "audio/ogg" => "ogg",
        "video/mp4" => "mp4",
        "video/webm" => "webm",
        _ => mime
            .rsplit('/')
            .next()
            .filter(|e| e.chars().all(|c| c.is_ascii_alphanumeric()))
            .unwrap_or("bin"),
    };
    format!("{:03}-{}.{ext}", turn + 1, n + 1)
}

/// Log file name: session start date and time plus the channel name (without characters forbidden in file names).
pub fn file_name(c: &Conversation, channel: &str) -> String {
    let when = c
        .started
        .map(|d| d.format("%Y-%m-%d %H-%M").to_string())
        .unwrap_or_else(|| "0000-00-00 00-00".into());
    format!("{when} {}.md", safe(channel))
}

pub fn safe(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let s = s.trim().trim_matches('.').to_string();
    if s.is_empty() {
        "_".into()
    } else {
        s.chars().take(80).collect()
    }
}

/// Whether this is a log file the app created (rotation touches only those, not everything in the user's folder).
pub fn is_ours(name: &str) -> bool {
    let b = name.as_bytes();
    let digits =
        |r: std::ops::Range<usize>| b.get(r).is_some_and(|s| s.iter().all(u8::is_ascii_digit));
    (name.ends_with(".md") || name.ends_with(".md.gz"))
        && b.len() > 17
        && digits(0..4)
        && b[4] == b'-'
        && digits(5..7)
        && b[7] == b'-'
        && digits(8..10)
        && b[10] == b' '
        && digits(11..13)
        && b[13] == b'-'
        && digits(14..16)
        && b[16] == b' '
}

/// Conversation log settings (profile setting `flowLogs`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct LogSettings {
    /// Log folder; empty means logs are off.
    pub dir: String,
    /// Remove files older than this many days (0: ignore age).
    pub keep_days: u32,
    /// Remove the oldest when the total exceeds this many MB (0: no limit).
    pub max_mb: u32,
    /// Remove the oldest when there are more than this many files (0: no limit).
    pub max_files: u32,
    /// What to do with stale files: `delete` or `compress` (`.md.gz`; compressed files count but aren't compressed
    /// again).
    pub action: String,
}

impl Default for LogSettings {
    fn default() -> Self {
        Self {
            dir: String::new(),
            keep_days: 90,
            max_mb: 0,
            max_files: 0,
            action: "delete".into(),
        }
    }
}

#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Rotated {
    pub deleted: usize,
    pub compressed: usize,
}

fn our_logs(root: &Path) -> Vec<(PathBuf, SystemTime, u64)> {
    let mut out = vec![];
    for project in std::fs::read_dir(root).into_iter().flatten().flatten() {
        if !project.path().is_dir() {
            continue;
        }
        for f in std::fs::read_dir(project.path())
            .into_iter()
            .flatten()
            .flatten()
        {
            let name = f.file_name().to_string_lossy().into_owned();
            if is_ours(&name)
                && let Ok(m) = f.metadata()
                && m.is_file()
            {
                out.push((
                    f.path(),
                    m.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                    m.len(),
                ));
            }
        }
    }
    out.sort_by_key(|x| x.1); // oldest first
    out
}

fn gzip(path: &Path) -> AppResult<()> {
    use std::io::Write;
    let data = std::fs::read(path)?;
    let gz = PathBuf::from(format!("{}.gz", path.display()));
    let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    enc.write_all(&data)?;
    crate::fsutil::write_atomic(&gz, &enc.finish()?)?;
    std::fs::remove_file(path)?;
    Ok(())
}

/// Rotation by age, total size and count. Only the app's files (see [`is_ours`]) in project subfolders.
pub fn rotate(s: &LogSettings, now: SystemTime) -> AppResult<Rotated> {
    let mut r = Rotated::default();
    if s.dir.is_empty() || (s.keep_days == 0 && s.max_mb == 0 && s.max_files == 0) {
        return Ok(r);
    }
    let files = our_logs(Path::new(&s.dir));
    let mut total: u64 = files.iter().map(|f| f.2).sum();
    let mut count = files.len();
    let age_limit = (s.keep_days > 0).then(|| Duration::from_secs(u64::from(s.keep_days) * 86_400));
    let compress = s.action == "compress";
    for (path, modified, size) in files {
        let old = age_limit.is_some_and(|l| now.duration_since(modified).unwrap_or_default() > l);
        let too_big = s.max_mb > 0 && total > u64::from(s.max_mb) * 1024 * 1024;
        let too_many = s.max_files > 0 && count > s.max_files as usize;
        if !(old || too_big || too_many) {
            continue;
        }
        let gz = path.to_string_lossy().ends_with(".gz");
        if compress && !gz && !too_many {
            gzip(&path)?;
            r.compressed += 1;
            let new = std::fs::metadata(format!("{}.gz", path.display()))
                .map(|m| m.len())
                .unwrap_or(0);
            total = total.saturating_sub(size) + new;
        } else if compress && gz && !too_big && !too_many {
            // Already compressed and only old: it stays (compression itself means "keep compactly").
        } else {
            std::fs::remove_file(&path)?;
            r.deleted += 1;
            total = total.saturating_sub(size);
            count -= 1;
        }
    }
    Ok(r)
}

/// Write a conversation log (overwrites the same file while the session goes on). Returns the path.
pub fn write(
    s: &LogSettings,
    project: &str,
    c: &Conversation,
    meta: &Meta,
    lang: Lang,
) -> AppResult<Option<PathBuf>> {
    if s.dir.is_empty() || c.turns.is_empty() {
        return Ok(None);
    }
    let dir = Path::new(&s.dir).join(safe(project));
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(file_name(c, meta.channel));
    let md = to_markdown(c, meta, lang);
    if std::fs::read_to_string(&path).ok().as_deref() != Some(md.as_str()) {
        crate::fsutil::write_atomic(&path, md.as_bytes())?;
    }
    Ok(Some(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{"type":"permission-mode","mode":"bypass"}
{"type":"user","sessionId":"s-1","timestamp":"2026-12-02T10:00:00Z","isSidechain":false,"message":{"role":"user","content":"<system-reminder>службове</system-reminder>Додай до казки «Колобка»"}}
{"type":"assistant","timestamp":"2026-12-02T10:00:05Z","isSidechain":false,"message":{"content":[{"type":"thinking","thinking":"секрет думок"},{"type":"text","text":"Читаю файл."},{"type":"tool_use","name":"Read","input":{"file_path":"src/pages/Report.tsx"}}]}}
{"type":"user","timestamp":"2026-12-02T10:00:06Z","message":{"content":[{"type":"tool_result","content":"1000 рядків"}]}}
{"type":"assistant","timestamp":"2026-12-02T10:00:09Z","isSidechain":true,"message":{"content":[{"type":"text","text":"субагент"}]}}
{"type":"assistant","timestamp":"2026-12-02T10:00:10Z","message":{"content":[{"type":"tool_use","name":"Bash","input":{"command":"./Workflowice.sh test\necho done"}},{"type":"text","text":"Готово."}]}}
не json
{"type":"user","timestamp":"2026-12-02T10:05:00Z","isMeta":true,"message":{"content":"meta"}}
{"type":"user","timestamp":"2026-12-02T10:06:00Z","message":{"content":"<command-name>/compact</command-name><command-args></command-args>"}}"#;

    #[test]
    fn claude_session_becomes_clean_dialogue() {
        let c = parse_claude(SAMPLE);
        assert_eq!(c.session, "s-1");
        assert_eq!(c.turns.len(), 3, "{:#?}", c.turns);
        assert_eq!(c.turns[0].who, Who::Person);
        assert_eq!(c.turns[0].text, "Додай до казки «Колобка»");
        assert_eq!(c.turns[1].who, Who::Agent);
        assert_eq!(
            c.turns[1].text, "Читаю файл.\n\nГотово.",
            "tool results between agent records don't split the message"
        );
        assert_eq!(
            c.turns[1].actions,
            vec![
                "Read: `src/pages/Report.tsx`",
                "Bash: `./Workflowice.sh test…`"
            ]
        );
        assert_eq!(c.turns[2].text, "/compact");
        let md = to_markdown(
            &c,
            &Meta {
                channel: "Workflowice",
                agent: "Claude Code",
                dir: "/p/w",
            },
            crate::i18n::Lang::Uk,
        );
        assert!(md.starts_with("# Workflowice — 2026-12-02"));
        assert!(
            md.contains("## Людина · ")
                && md.contains("## Claude Code · ")
                && md.contains("- 🔧 Read: `src/pages/Report.tsx`")
        );
        for hidden in [
            "службове",
            "секрет думок",
            "субагент",
            "1000 рядків",
            "meta",
        ] {
            assert!(
                !md.contains(hidden),
                "the log must not contain \"{hidden}\""
            );
        }
    }

    /// Records Claude Code adds itself on the user's behalf (made-up text in the same shape): a summary after the
    /// conversation is compacted, background task notifications. Text the user pasted is their own, just unwrapped.
    #[test]
    fn agent_generated_person_records_are_not_the_persons_words() {
        let log = r#"{"type":"user","timestamp":"2026-12-03T07:00:00Z","origin":{"kind":"task-notification"},"message":{"content":"<task-notification>\n<task-id>t1</task-id>\n</task-notification>"}}
{"type":"user","timestamp":"2026-12-03T07:10:00Z","isVisibleInTranscriptOnly":true,"isCompactSummary":true,"message":{"content":"This session is being continued from a previous conversation"}}
{"type":"user","timestamp":"2026-12-03T07:20:00Z","origin":{"kind":"human"},"message":{"content":"<pasted_content id=\"p1\">\nСуботній ярмарок\nBakery\n</pasted_content id=\"p1\">\n\n - а де тут рецепт пирога?"}}
{"type":"user","timestamp":"2026-12-03T07:30:00Z","message":{"content":"Без поля origin — як у старих журналах"}}"#;
        let c = parse_claude(log);
        let texts: Vec<&str> = c.turns.iter().map(|t| t.text.as_str()).collect();
        assert_eq!(
            texts,
            vec![
                "Суботній ярмарок\nBakery\n\n\n - а де тут рецепт пирога?",
                "Без поля origin — як у старих журналах"
            ]
        );
    }

    #[test]
    fn headings_inside_turns_do_not_break_the_log_structure() {
        assert_eq!(
            demote_headings("## Як перевірено\n# План\n#тег\n```\n## у коді\n```\n###### глибоко"),
            "#### Як перевірено\n### План\n#тег\n```\n## у коді\n```\n###### глибоко"
        );
    }

    #[test]
    fn file_names_are_dated_safe_and_recognised() {
        let c = parse_claude(SAMPLE);
        let n = file_name(&c, "Сайт: кав'ярня/дев");
        assert!(n.ends_with(" Сайт_ кав'ярня_дев.md"), "{n}");
        assert!(is_ours(&n));
        assert!(is_ours("2026-01-05 09-30 x.md.gz"));
        assert!(!is_ours("Мої нотатки.md"));
        assert!(!is_ours("2026-01-05 x.md"));
        assert_eq!(safe(" .. "), "_");
    }

    fn touch(dir: &Path, name: &str, days_ago: u64, bytes: usize) -> PathBuf {
        let p = dir.join(name);
        std::fs::write(&p, "x".repeat(bytes)).unwrap();
        let t = SystemTime::now() - Duration::from_secs(days_ago * 86_400);
        std::fs::File::options()
            .write(true)
            .open(&p)
            .unwrap()
            .set_modified(t)
            .unwrap();
        p
    }

    #[test]
    fn rotation_by_age_touches_only_our_files() {
        let d = tempfile::tempdir().unwrap();
        let proj = d.path().join("Workflowice");
        std::fs::create_dir(&proj).unwrap();
        let old = touch(&proj, "2026-01-01 10-00 Workflowice.md", 120, 10);
        let fresh = touch(&proj, "2026-11-30 10-00 Workflowice.md", 2, 10);
        let mine = touch(&proj, "План.md", 400, 10);
        let top = touch(d.path(), "2025-01-01 10-00 корінь.md", 400, 10);
        let s = LogSettings {
            dir: d.path().to_string_lossy().into(),
            ..Default::default()
        };
        assert_eq!(
            rotate(&s, SystemTime::now()).unwrap(),
            Rotated {
                deleted: 1,
                compressed: 0
            }
        );
        assert!(!old.exists() && fresh.exists() && mine.exists() && top.exists());
    }

    #[test]
    fn rotation_by_count_and_size_removes_oldest_and_can_compress() {
        let d = tempfile::tempdir().unwrap();
        let proj = d.path().join("p");
        std::fs::create_dir(&proj).unwrap();
        let a = touch(&proj, "2026-11-01 10-00 a.md", 30, 600_000);
        let b = touch(&proj, "2026-11-02 10-00 b.md", 20, 600_000);
        let c = touch(&proj, "2026-11-03 10-00 c.md", 10, 10);
        let by_count = LogSettings {
            dir: d.path().to_string_lossy().into(),
            keep_days: 0,
            max_files: 2,
            ..Default::default()
        };
        assert_eq!(rotate(&by_count, SystemTime::now()).unwrap().deleted, 1);
        assert!(!a.exists() && b.exists() && c.exists());
        let compress = LogSettings {
            dir: d.path().to_string_lossy().into(),
            keep_days: 15,
            action: "compress".into(),
            ..Default::default()
        };
        assert_eq!(
            rotate(&compress, SystemTime::now()).unwrap(),
            Rotated {
                deleted: 0,
                compressed: 1
            }
        );
        assert!(!b.exists() && PathBuf::from(format!("{}.gz", b.display())).exists());
        assert_eq!(
            rotate(&compress, SystemTime::now()).unwrap(),
            Rotated::default(),
            "compressed file isn't touched a second time"
        );
        let by_size = LogSettings {
            dir: d.path().to_string_lossy().into(),
            keep_days: 0,
            max_mb: 1,
            ..Default::default()
        };
        assert_eq!(
            rotate(&by_size, SystemTime::now()).unwrap(),
            Rotated::default(),
            "compressed fits in 1 MB"
        );
    }

    #[test]
    fn logs_are_off_without_a_folder_and_rewritten_in_place() {
        let c = parse_claude(SAMPLE);
        let m = Meta {
            channel: "W",
            agent: "Claude Code",
            dir: "/p",
        };
        assert_eq!(
            write(&LogSettings::default(), "p", &c, &m, Lang::Uk).unwrap(),
            None
        );
        let d = tempfile::tempdir().unwrap();
        let s = LogSettings {
            dir: d.path().to_string_lossy().into(),
            ..Default::default()
        };
        let p = write(&s, "Workflowice", &c, &m, Lang::Uk).unwrap().unwrap();
        assert!(p.starts_with(d.path().join("Workflowice")));
        assert_eq!(
            write(&s, "Workflowice", &c, &m, Lang::Uk).unwrap().unwrap(),
            p
        );
        assert_eq!(std::fs::read_dir(p.parent().unwrap()).unwrap().count(), 1);
    }
}

#[cfg(test)]
mod real {
    /// Manual check on a real conversation: `TRANSCRIPT_IN=… TRANSCRIPT_OUT=… cargo test -- --ignored real_session`.
    #[test]
    #[ignore]
    fn real_session() {
        let (Ok(i), Ok(o)) = (
            std::env::var("TRANSCRIPT_IN"),
            std::env::var("TRANSCRIPT_OUT"),
        ) else {
            return;
        };
        let c = super::parse_claude(&std::fs::read_to_string(i).unwrap());
        let md = super::to_markdown(
            &c,
            &super::Meta {
                channel: "Workflowice",
                agent: "Claude Code",
                dir: "/p",
            },
            crate::i18n::Lang::Uk,
        );
        std::fs::write(o, md).unwrap();
    }

    #[test]
    fn a_message_written_while_the_agent_worked_is_in_the_log() {
        let c = crate::flow::transcripts::parse_claude(
            r#"{"type":"user","message":{"content":"Begin"}}
{"type":"attachment","attachment":{"type":"queued_command","prompt":"Also the tests","commandMode":"prompt","origin":{"kind":"human"}}}
{"type":"attachment","attachment":{"type":"queued_command","prompt":"notice","commandMode":"task-notification","origin":{"kind":"task-notification"}}}
{"type":"assistant","message":{"content":[{"type":"text","text":"Both."}]}}"#,
        );
        let said: Vec<_> = c.turns.iter().map(|t| t.text.as_str()).collect();
        assert_eq!(said, ["Begin", "Also the tests", "Both."]);
    }
}
