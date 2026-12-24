//! Search in agent conversations.
//! Searches the Claude Code session files themselves, so it works without the `.md` logs. Conversations are parsed
//! once and kept in memory until the file changes: the files are hundreds of megabytes (with tool results), while
//! only the user's and the agent's messages go into the search.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use serde::Serialize;
use serde_json::Value;

use super::transcripts::{self, Who};

const SNIPPET: usize = 70;
pub const LIMIT: usize = 100;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TurnView {
    pub person: bool,
    pub at: Option<String>,
    pub text: String,
    pub actions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ConversationView {
    pub file: String,
    /// The project folder where the conversation took place.
    pub project: String,
    pub started: Option<String>,
    pub turns: Vec<TurnView>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Hit {
    pub file: String,
    pub project: String,
    pub started: Option<String>,
    pub at: Option<String>,
    pub person: bool,
    /// Message index in the conversation, to open the conversation right at it.
    pub turn: usize,
    /// Excerpt around the match; `mark` is where the match is in it (in characters).
    pub snippet: String,
    pub mark: (usize, usize),
}

type Cache = Mutex<HashMap<PathBuf, (SystemTime, Arc<ConversationView>)>>;
static CACHE: std::sync::LazyLock<Cache> = std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));

/// Folder the conversation was started from (`cwd` in Claude Code records).
fn cwd_of(jsonl: &str) -> String {
    jsonl
        .lines()
        .take(200)
        .filter(|l| l.contains("\"cwd\""))
        .find_map(|l| {
            serde_json::from_str::<Value>(l)
                .ok()?
                .get("cwd")?
                .as_str()
                .map(str::to_string)
        })
        .unwrap_or_default()
}

pub fn view(file: &Path, jsonl: &str) -> ConversationView {
    let c = transcripts::parse_claude(jsonl);
    ConversationView {
        file: file.to_string_lossy().into_owned(),
        project: cwd_of(jsonl),
        started: c.started.map(|d| d.to_rfc3339()),
        turns: c
            .turns
            .into_iter()
            .map(|t| TurnView {
                person: t.who == Who::Person,
                at: t.at.map(|d| d.to_rfc3339()),
                text: t.text,
                actions: t.actions,
            })
            .collect(),
    }
}

/// Conversation from the cache (or re-read if the file changed).
pub fn conversation(file: &Path) -> Option<Arc<ConversationView>> {
    let modified = std::fs::metadata(file).and_then(|m| m.modified()).ok()?;
    if let Some((m, v)) = CACHE.lock().ok()?.get(file)
        && *m == modified
    {
        return Some(v.clone());
    }
    let text = std::fs::read_to_string(file).ok()?;
    let v = Arc::new(view(file, &text));
    CACHE
        .lock()
        .ok()?
        .insert(file.to_path_buf(), (modified, v.clone()));
    Some(v)
}

/// Session files (without subagents), newest first.
pub fn session_files(projects: &Path) -> Vec<PathBuf> {
    let mut files: Vec<(SystemTime, PathBuf)> = std::fs::read_dir(projects)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .flat_map(|d| std::fs::read_dir(d.path()).into_iter().flatten().flatten())
        .filter(|e| e.path().extension().is_some_and(|x| x == "jsonl"))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    files.sort_by_key(|f| std::cmp::Reverse(f.0));
    files.into_iter().map(|(_, p)| p).collect()
}

/// Case-insensitive (Cyrillic too), character by character, so positions match the original.
fn fold(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

fn find(hay: &[char], needle: &[char]) -> Option<usize> {
    if needle.is_empty() || needle.len() > hay.len() {
        return None;
    }
    (0..=hay.len() - needle.len()).find(|&i| {
        hay[i..i + needle.len()]
            .iter()
            .zip(needle)
            .all(|(a, b)| fold(*a) == *b)
    })
}

fn snippet(text: &[char], at: usize, len: usize) -> (String, (usize, usize)) {
    let from = at.saturating_sub(SNIPPET);
    let to = (at + len + SNIPPET).min(text.len());
    let mut s: String = text[from..to]
        .iter()
        .map(|c| if c.is_whitespace() { ' ' } else { *c })
        .collect();
    let mut start = at - from;
    if from > 0 {
        s.insert(0, '…');
        start += 1;
    }
    if to < text.len() {
        s.push('…');
    }
    (s, (start, len))
}

/// Matches in one conversation, one per message.
pub fn hits_in(c: &ConversationView, query: &str) -> Vec<Hit> {
    let needle: Vec<char> = query.trim().chars().map(fold).collect();
    let mut out = vec![];
    for (i, t) in c.turns.iter().enumerate() {
        let text: Vec<char> = t.text.chars().collect();
        if let Some(at) = find(&text, &needle) {
            let (snippet, mark) = snippet(&text, at, needle.len());
            out.push(Hit {
                file: c.file.clone(),
                project: c.project.clone(),
                started: c.started.clone(),
                at: t.at.clone(),
                person: t.person,
                turn: i,
                snippet,
                mark,
            });
        }
    }
    out
}

/// Parse all conversations into the cache in parallel (otherwise the first search would read hundreds of megabytes
/// sequentially).
pub fn warm(projects: &Path) -> Vec<PathBuf> {
    let files = session_files(projects);
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(1, 8);
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                while let Some(f) =
                    files.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
                {
                    conversation(f);
                }
            });
        }
    });
    // Deleted and moved conversations of this folder leave the cache: otherwise they'd live in memory until restart.
    let keep: std::collections::HashSet<&PathBuf> = files.iter().collect();
    if let Ok(mut c) = CACHE.lock() {
        c.retain(|p, _| keep.contains(p) || !p.starts_with(projects));
    }
    files
}

#[cfg(test)]
fn cached(p: &Path) -> bool {
    CACHE.lock().unwrap().contains_key(p)
}

/// Search all conversations: newest conversations first, within a conversation from the last message.
pub fn search(projects: &Path, query: &str, limit: usize) -> Vec<Hit> {
    search_in(projects, query, limit, |_| true)
}

/// The same among the conversations of the project folders (where each one was started) that `shown` lets through.
pub fn search_in(
    projects: &Path,
    query: &str,
    limit: usize,
    shown: impl Fn(&Path) -> bool,
) -> Vec<Hit> {
    if query.trim().chars().count() < 2 {
        return vec![];
    }
    let mut out = vec![];
    for f in warm(projects) {
        let Some(c) = conversation(&f) else { continue };
        if !shown(Path::new(&c.project)) {
            continue;
        }
        let mut h = hits_in(&c, query);
        h.reverse();
        out.extend(h);
        if out.len() >= limit {
            out.truncate(limit);
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(kind: &str, text: &str, ts: &str) -> String {
        serde_json::json!({"type": kind, "cwd": "/home/alice/Проєкти/Сайт", "sessionId": "s1", "timestamp": ts,
            "message": {"role": kind, "content": [{"type": "text", "text": text}]}})
        .to_string()
    }

    #[test]
    fn finds_ignoring_case_in_cyrillic_with_a_marked_snippet() {
        let jsonl = [
            line(
                "user",
                "Спечи ПЕЧИВО на ярмарок, будь ласка",
                "2026-12-02T10:00:00Z",
            ),
            line(
                "assistant",
                "Готово: печиво вже на прилавку.",
                "2026-12-02T10:01:00Z",
            ),
            line("user", "Дякую", "2026-12-02T10:02:00Z"),
        ]
        .join("\n");
        let c = view(Path::new("/x/s1.jsonl"), &jsonl);
        assert_eq!(c.project, "/home/alice/Проєкти/Сайт");
        let h = hits_in(&c, "печиво");
        assert_eq!(
            h.iter().map(|h| (h.turn, h.person)).collect::<Vec<_>>(),
            vec![(0, true), (1, false)]
        );
        let (a, n) = h[0].mark;
        assert_eq!(
            h[0].snippet.chars().skip(a).take(n).collect::<String>(),
            "ПЕЧИВО"
        );
        assert!(hits_in(&c, "немає такого").is_empty());
    }

    /// Hidden conversations don't use up the limit, or the visible ones would be missing from the results.
    #[test]
    fn a_limited_search_counts_only_conversations_that_may_be_shown() {
        let d = tempfile::tempdir().unwrap();
        for (i, cwd) in ["/hidden", "/shown"].iter().enumerate() {
            let p = d.path().join(i.to_string());
            std::fs::create_dir_all(&p).unwrap();
            let l = line("user", "спільне слово", "2026-12-02T10:00:00Z")
                .replace("/home/alice/Проєкти/Сайт", cwd);
            std::fs::write(p.join("s.jsonl"), l).unwrap();
        }
        for only in ["/hidden", "/shown"] {
            let got = search_in(d.path(), "спільне", 1, |p| p == Path::new(only));
            assert_eq!(got.len(), 1);
            assert_eq!(got[0].project, only);
        }
    }

    #[test]
    fn long_text_gives_a_short_snippet_around_the_match() {
        let text: Vec<char> = format!("{}ключ{}", "а".repeat(500), "б".repeat(500))
            .chars()
            .collect();
        let (s, (a, n)) = snippet(&text, 500, 4);
        assert!(s.starts_with('…') && s.ends_with('…'));
        assert_eq!(s.chars().skip(a).take(n).collect::<String>(), "ключ");
        assert!(s.chars().count() < 160);
    }

    #[test]
    fn search_reads_newest_sessions_first_and_uses_the_cache() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("-home-alice-Сайт");
        std::fs::create_dir_all(p.join("s1").join("subagents")).unwrap();
        std::fs::write(
            p.join("old.jsonl"),
            line("user", "стара казка про пиріг", "2026-12-01T10:00:00Z"),
        )
        .unwrap();
        let old = std::fs::File::options()
            .write(true)
            .open(p.join("old.jsonl"))
            .unwrap();
        old.set_modified(SystemTime::now() - std::time::Duration::from_secs(3600))
            .unwrap();
        std::fs::write(
            p.join("new.jsonl"),
            line("user", "нова казка про пиріг", "2026-12-02T10:00:00Z"),
        )
        .unwrap();
        std::fs::write(
            p.join("s1").join("subagents").join("a.jsonl"),
            line("user", "пиріг субагента", "2026-12-02T10:00:00Z"),
        )
        .unwrap();
        let h = search(d.path(), "ПИРІГ", LIMIT);
        assert_eq!(h.len(), 2, "subagents aren't searched");
        assert!(h[0].file.ends_with("new.jsonl"));
        assert!(
            search(d.path(), "п", LIMIT).is_empty(),
            "a single character isn't searched"
        );
        assert_eq!(search(d.path(), "пиріг", 1).len(), 1);
    }

    #[test]
    fn deleted_conversations_leave_the_cache() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("-home-alice-Сайт");
        std::fs::create_dir_all(&p).unwrap();
        let f = p.join("gone.jsonl");
        std::fs::write(
            &f,
            line("user", "тимчасова розмова", "2026-12-01T10:00:00Z"),
        )
        .unwrap();
        assert_eq!(search(d.path(), "тимчасова", LIMIT).len(), 1);
        assert!(cached(&f));
        std::fs::remove_file(&f).unwrap();
        assert!(search(d.path(), "тимчасова", LIMIT).is_empty());
        assert!(!cached(&f), "a deleted conversation isn't kept in memory");
    }

    /// Manual speed check on real conversations:
    /// `WF_CLAUDE_PROJECTS=<folder> cargo test real_search -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn real_search() {
        let Ok(dir) = std::env::var("WF_CLAUDE_PROJECTS") else {
            return;
        };
        for q in ["tmux", "печиво"] {
            let t = std::time::Instant::now();
            let h = search(Path::new(&dir), q, LIMIT);
            eprintln!("\"{q}\": {} matches in {:?}", h.len(), t.elapsed());
        }
    }
}
