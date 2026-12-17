//! The daily report. Without details it is meant for copy-paste; with details it adds tasks with time, events with
//! state and comments, and steps from "Processes". Can be exported to `.md` with the files alongside.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use rusqlite::Connection;

use crate::error::AppResult;
use crate::store::{attachments, events, messages, processes, reports, stats, tasks};

pub use crate::i18n::Lang;
use crate::i18n::{self, Msg};

/// How to render `att:ID` attachment links in the text.
pub enum Links<'a> {
    /// File name only — for the clipboard.
    NamesOnly,
    /// Relative path to the exported file.
    Paths(&'a HashMap<String, String>),
}

pub fn format_duration(ms: i64, lang: Lang) -> String {
    let m = (ms / 60_000).max(0);
    let (h, m) = (m / 60, m % 60);
    if h == 0 {
        i18n::fmt(lang, Msg::DurMin, &[("m", &m.to_string())])
    } else {
        i18n::fmt(
            lang,
            Msg::DurHourMin,
            &[("h", &h.to_string()), ("m", &format!("{m:02}"))],
        )
    }
}

/// Replaces `](att:ID)` with a name or path; in "names only" mode images become plain text.
pub fn rewrite_links(md: &str, names: &HashMap<String, String>, links: &Links) -> String {
    let mut out = String::with_capacity(md.len());
    let mut rest = md;
    while let Some(pos) = rest.find("](att:") {
        let after = &rest[pos + 6..];
        let Some(end) = after.find(')') else { break };
        let id = &after[..end];
        let label_start = rest[..pos].rfind('[').unwrap_or(pos);
        let is_image = label_start > 0 && rest[..label_start].ends_with('!');
        let label = &rest[label_start + 1..pos];
        match links {
            Links::NamesOnly => {
                let cut = if is_image {
                    label_start - 1
                } else {
                    label_start
                };
                out.push_str(&rest[..cut]);
                out.push_str(names.get(id).map(String::as_str).unwrap_or(label));
            }
            Links::Paths(paths) => {
                out.push_str(&rest[..pos]);
                out.push_str("](");
                out.push_str(paths.get(id).map(String::as_str).unwrap_or(id));
                out.push(')');
            }
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

fn status_label(status: &str, lang: Lang) -> &'static str {
    match status {
        "done" => i18n::t(lang, Msg::StatusDone),
        "missed" => i18n::t(lang, Msg::StatusMissed),
        "cancelled" => i18n::t(lang, Msg::StatusCancelled),
        "running" | "in_progress" => i18n::t(lang, Msg::StatusRunning),
        "paused" => i18n::t(lang, Msg::StatusPaused),
        _ => i18n::t(lang, Msg::StatusPlanned),
    }
}

/// How to build the sub-item tree: `full` expands everything (the "Show details" checkbox), otherwise it follows what
/// the user expanded; `marks` adds markers for the on-screen expand arrows (never in the copy or the file).
#[derive(Clone, Copy)]
struct Shape {
    full: bool,
    marks: bool,
}

fn has_kids(steps: &[processes::Step], id: i64) -> bool {
    steps.iter().any(|x| x.parent_id == Some(id))
}

/// Marker for an on-screen arrow: `m` is a topic, `s` a sub-item; 1 means expanded.
fn mark(kind: char, id: i64, open: bool) -> String {
    format!("<span data-wf=\"{kind}:{id}:{}\"></span>", u8::from(open))
}

/// The step tree as a nested Markdown list, starting at level `depth` (1 = under a report item). An expanded item shows
/// its description and all sub-items; a collapsed one only its title. Every item of a level is shown, including those
/// without sub-items.
fn tree_lines(
    steps: &[processes::Step],
    parent: Option<i64>,
    depth: usize,
    shape: Shape,
    out: &mut Vec<String>,
) {
    for s in steps.iter().filter(|s| s.parent_id == parent) {
        let kids = has_kids(steps, s.id);
        let indent = "  ".repeat(depth);
        let open = shape.full || s.report_open == Some(true);
        let expandable = kids || !s.body.trim().is_empty();
        let m = if shape.marks && !shape.full && expandable {
            mark('s', s.id, open)
        } else {
            String::new()
        };
        out.push(format!("{indent}- {m}{}", s.title));
        if open {
            for line in s.body.lines().filter(|l| !l.trim().is_empty()) {
                out.push(format!("{indent}  {line}"));
            }
            tree_lines(steps, Some(s.id), depth + 1, shape, out);
        }
    }
}

fn push_tree(out: &mut String, steps: &[processes::Step]) {
    let mut lines = Vec::new();
    tree_lines(
        steps,
        None,
        1,
        Shape {
            full: true,
            marks: false,
        },
        &mut lines,
    );
    for l in lines {
        out.push_str(&l);
        out.push('\n');
    }
}

/// Is the report line the topic line `head` as the report editor rewrote it? The attachments must be the same too: several
/// pasted pictures often share one name.
fn reformatted(line: &str, head: &str) -> bool {
    let files = |s: &str| -> Vec<String> {
        s.split("](att:")
            .skip(1)
            .map(|r| r.split(')').next().unwrap_or(r).to_string())
            .collect()
    };
    line.starts_with("- ")
        && !crate::store::plain_line(head).is_empty()
        && messages::same_text(line, head)
        && files(line) == files(head)
}

/// Where the top-level list item at `at` ends: its indented lines, also after a blank one (the report editor puts blank
/// lines around a table), and a continuation line the editor saved without the indent.
fn block_end(lines: &[String], at: usize) -> usize {
    let blank = |i: usize| lines[i].trim().is_empty();
    let indented = |i: usize| lines[i].starts_with(char::is_whitespace) && !blank(i);
    let continues = |i: usize| {
        !blank(i) && !blank(i - 1) && lines[i].starts_with(|c: char| c.is_alphabetic() || c == '[')
    };
    let mut end = at + 1;
    let mut i = end;
    while i < lines.len() && (blank(i) || indented(i) || continues(i)) {
        i += 1;
        if !blank(i - 1) {
            end = i;
        }
    }
    end
}

/// Struck-through Markdown: a cancelled process.
fn struck(text: &str) -> String {
    let text = text.trim();
    if text.is_empty() || text.contains("~~") {
        text.to_string()
    } else {
        format!("~~{text}~~")
    }
}

/// Nests subtopics under their topics' lines in the report text. A topic is found by the entry's first line (`- text`),
/// in entry order, each line only once; insertion goes after the topic block (its indented lines). Returns the new
/// text, the ids of entries whose branches were nested, and topics whose lines are missing (the user removed them).
fn nest_topics(content: &str, topics: &[Topic], shape: Shape) -> (String, Vec<i64>, Vec<usize>) {
    let mut lines: Vec<String> = content.lines().map(String::from).collect();
    let mut claimed: Vec<usize> = Vec::new();
    let mut inserts: Vec<(usize, Vec<String>)> = Vec::new();
    let (mut nested, mut missing) = (Vec::new(), Vec::new());
    for (
        k,
        Topic {
            id,
            head,
            steps,
            open,
            cancelled,
        },
    ) in topics.iter().enumerate()
    {
        // A topic: expanded (the default) it shows all its top-level items, with deeper levels as the user expanded
        // them; collapsed, just the line.
        let shown = shape.full || *open != Some(false);
        let mut sub = Vec::new();
        if shown {
            tree_lines(steps, None, 1, shape, &mut sub);
        }
        // The exact line first; then the same text written differently: the report editor normalizes Markdown on save
        // (`_a_` → `*a*`, `a_b` → `a\_b`), and the branch must not disappear because of that.
        let find = |same: &dyn Fn(&str) -> bool| {
            lines
                .iter()
                .enumerate()
                .position(|(i, l)| !claimed.contains(&i) && same(l))
        };
        let at = find(&|l| l.trim_end() == head.trim_end()).or_else(|| {
            find(&|l| {
                reformatted(l, head) && !topics.iter().any(|t| t.head.trim_end() == l.trim_end())
            })
        });
        let Some(at) = at else {
            missing.push(k);
            continue;
        };
        claimed.push(at);
        nested.push(*id);
        // Only in what is shown and copied: the report text the user edits stays as they wrote it.
        if *cancelled && let Some(rest) = lines[at].strip_prefix("- ") {
            lines[at] = format!("- {}", struck(rest));
        }
        if shape.marks
            && !shape.full
            && !steps.is_empty()
            && let Some(rest) = lines[at].strip_prefix("- ")
        {
            lines[at] = format!("- {}{rest}", mark('m', *id, shown));
        }
        if sub.is_empty() {
            continue;
        }
        inserts.push((block_end(&lines, at), sub));
    }
    inserts.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    for (at, sub) in inserts {
        lines.splice(at..at, sub);
    }
    (lines.join("\n"), nested, missing)
}

/// Steps written within the day [from, to), plus their ancestors, so a detail isn't left without its parent.
fn written_in(steps: Vec<processes::Step>, from: i64, to: i64) -> Vec<processes::Step> {
    let mut keep: HashSet<i64> = HashSet::new();
    for s in steps
        .iter()
        .filter(|s| s.created_at >= from && s.created_at < to)
    {
        let mut cur = Some(s.id);
        while let Some(id) = cur {
            if !keep.insert(id) {
                break;
            }
            cur = steps.iter().find(|x| x.id == id).and_then(|x| x.parent_id);
        }
    }
    steps.into_iter().filter(|s| keep.contains(&s.id)).collect()
}

/// "Expand all" / "Collapse all": all of the day's topics and all their sub-items.
pub fn set_all_open(conn: &Connection, day: &str, open: bool) -> AppResult<()> {
    for m in messages::list_day(conn, day)?
        .into_iter()
        .filter(|m| m.kind == "text")
    {
        messages::set_report_open(conn, m.id, Some(open))?;
        for s in &m.steps {
            processes::set_report_open(conn, s.id, Some(open))?;
        }
    }
    Ok(())
}

/// A report topic: the chat entry, its line in the report, the step tree and whether it is expanded.
struct Topic {
    id: i64,
    head: String,
    steps: Vec<processes::Step>,
    open: Option<bool>,
    cancelled: bool,
}

/// Daily report Markdown (with `att:ID` links) — for the copy and the file.
pub fn compose(
    conn: &Connection,
    day: &str,
    details: bool,
    lang: Lang,
    now: i64,
) -> AppResult<String> {
    compose_with(conn, day, details, lang, now, false)
}

/// The same for on-screen display, with expand-arrow markers.
pub fn compose_view(
    conn: &Connection,
    day: &str,
    details: bool,
    lang: Lang,
    now: i64,
) -> AppResult<String> {
    compose_with(conn, day, details, lang, now, true)
}

fn compose_with(
    conn: &Connection,
    day: &str,
    details: bool,
    lang: Lang,
    now: i64,
    marks: bool,
) -> AppResult<String> {
    let content = reports::get(conn, day)?.content.trim_end().to_string();
    // The day's topics (chat entries) with their step trees, nested under their report lines.
    let topics: Vec<Topic> = messages::list_day(conn, day)?
        .into_iter()
        .filter(|m| m.kind == "text")
        .map(|m| {
            let head = reports::line_for_message(&m.body, &m.attachments)
                .lines()
                .next()
                .unwrap_or_default()
                .to_string();
            Topic {
                id: m.id,
                head,
                steps: m.steps,
                open: m.report_open,
                cancelled: m.cancelled,
            }
        })
        .collect();
    let (mut out, nested, missing) = nest_topics(
        &content,
        &topics,
        Shape {
            full: details,
            marks,
        },
    );
    if !details {
        return Ok(out);
    }
    let (from, to) = stats::day_bounds(day).unwrap_or((0, 0));
    // The report covers the user's own work (what they write in the chat); agent work in Flow channels is shown in Flow
    // and in the stats.
    let ts: Vec<tasks::Task> = tasks::for_range(conn, from, to)?
        .into_iter()
        .filter(|t| t.channel_id.is_none())
        .collect();
    let evs = events::list_range(conn, day, day)?;
    // Topics with a tree whose report line is gone go into the details, so the branch isn't lost.
    let entries: Vec<&Topic> = missing
        .iter()
        .map(|&k| &topics[k])
        .filter(|t| !t.steps.is_empty())
        .collect();
    let task_steps = |t: &tasks::Task| -> AppResult<Vec<processes::Step>> {
        // A task may have started earlier or run on (a forgotten timer): the daily report shows only that day's steps.
        if t.message_id
            .is_some_and(|m| nested.contains(&m) || entries.iter().any(|e| e.id == m))
        {
            Ok(vec![])
        } else {
            Ok(written_in(processes::list(conn, "task", t.id)?, from, to))
        }
    };
    // An event's task goes under its event. An event from another day isn't shown here, so such tasks alone must not
    // produce an empty "Details" section.
    if !ts.iter().any(|t| t.event_id.is_none()) && evs.is_empty() && entries.is_empty() {
        return Ok(out);
    }
    out.push_str(&format!("\n\n## {}\n", i18n::t(lang, Msg::Details)));
    if !entries.is_empty() {
        out.push_str(&format!("\n### {}\n\n", i18n::t(lang, Msg::Processes)));
        for e in entries.iter().copied() {
            let title = format!("**{}**", e.head.trim_start_matches("- "));
            let title = if e.cancelled { struck(&title) } else { title };
            out.push_str(&format!("- {title}\n"));
            push_tree(&mut out, &e.steps);
        }
    }
    if ts.iter().any(|t| t.event_id.is_none()) {
        out.push_str(&format!("\n### {}\n\n", i18n::t(lang, Msg::Tasks)));
        for t in ts.iter().filter(|t| t.event_id.is_none()) {
            let spent = stats::sum(&stats::clip(&t.intervals, from, to, now));
            out.push_str(&format!(
                "- **{}** — {}, {}\n",
                t.title,
                format_duration(spent, lang),
                status_label(if t.cancelled { "cancelled" } else { &t.state }, lang)
            ));
            // Steps of a task with a report topic already sit under its line; only steps of topic-less tasks go here.
            push_tree(&mut out, &task_steps(t)?);
        }
    }
    if !evs.is_empty() {
        out.push_str(&format!("\n### {}\n\n", i18n::t(lang, Msg::Events)));
        for e in &evs {
            let spent = ts
                .iter()
                .find(|t| t.event_id == Some(e.id))
                .map(|t| stats::sum(&stats::clip(&t.intervals, from, to, now)))
                .filter(|ms| *ms > 0);
            let spent = spent
                .map(|ms| format!(", {}", format_duration(ms, lang)))
                .unwrap_or_default();
            out.push_str(&format!(
                "- **{}** {} — {}{spent}\n",
                crate::store::hhmm(e.start_at),
                e.title,
                status_label(&e.status, lang)
            ));
            for c in &e.comments {
                out.push_str(&format!("  > {}\n", c.body.replace('\n', "\n  > ")));
            }
            push_tree(&mut out, &processes::list(conn, "event", e.id)?);
        }
    }
    Ok(out.trim_end().to_string())
}

fn attachment_names(conn: &Connection, md: &str) -> AppResult<HashMap<String, String>> {
    let mut names = HashMap::new();
    for part in md.split("](att:").skip(1) {
        if let Some(id) = part.split(')').next()
            && let Ok(a) = attachments::get(conn, id)
        {
            names.insert(id.to_string(), a.name);
        }
    }
    Ok(names)
}

/// Clipboard text: attachments by name only.
pub fn for_clipboard(
    conn: &Connection,
    day: &str,
    details: bool,
    lang: Lang,
    now: i64,
) -> AppResult<String> {
    let md = compose(conn, day, details, lang, now)?;
    let names = attachment_names(conn, &md)?;
    Ok(rewrite_links(&md, &names, &Links::NamesOnly))
}

fn safe_file_name(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if "/\\:*?\"<>|".contains(c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    // Windows forbids file names ending in a dot or space, and reserved names (CON, NUL, COM1… with any extension).
    let s = s
        .trim()
        .trim_start_matches('.')
        .trim_end_matches(['.', ' '])
        .to_string();
    if s.is_empty() {
        return "file".into();
    }
    let stem = s.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit());
    if reserved { format!("_{s}") } else { s }
}

/// Export: `<dir>/<day>.md` and the decrypted files in `<dir>/<day>-files/`. Returns the path to the `.md`.
#[allow(clippy::too_many_arguments)] // each argument is a separate, independent export option
pub fn export(
    conn: &Connection,
    files: &crate::files::FileStore,
    key: &crate::crypto::SecretKey,
    dir: &Path,
    day: &str,
    details: bool,
    lang: Lang,
    now: i64,
) -> AppResult<PathBuf> {
    let md = compose(conn, day, details, lang, now)?;
    let names = attachment_names(conn, &md)?;
    let files_dir_name = format!("{day}-files");
    let mut paths = HashMap::new();
    // Duplicate names are compared case-insensitively (on Windows and macOS "A.png" and "a.png" are the same file), and
    // the one later in the text gets the number, so the result doesn't depend on HashMap order.
    let mut order: Vec<(&String, &String)> = names.iter().collect();
    order.sort_by_key(|(id, _)| (md.find(id.as_str()).unwrap_or(usize::MAX), (*id).clone()));
    let mut used: HashMap<String, usize> = HashMap::new();
    for (id, name) in order {
        let mut fname = safe_file_name(name);
        let n = used.entry(fname.to_lowercase()).or_insert(0);
        *n += 1;
        if *n > 1 {
            fname = format!("{}-{}", *n, fname);
        }
        let bytes = files.get(key, id)?;
        crate::fsutil::write_atomic(&dir.join(&files_dir_name).join(&fname), &bytes)?;
        paths.insert(
            id.clone(),
            format!("{files_dir_name}/{}", fname.replace(' ', "%20")),
        );
    }
    let out = rewrite_links(&md, &names, &Links::Paths(&paths));
    let target = dir.join(format!("{day}.md"));
    crate::fsutil::write_atomic(&target, out.as_bytes())?;
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::attachments::NewAttachment;
    use crate::store::messages;
    const D: &str = "2026-11-30";

    fn names() -> HashMap<String, String> {
        HashMap::from([("a1".to_string(), "скрін.png".to_string())])
    }

    #[test]
    fn clipboard_mode_turns_images_and_links_into_names() {
        let md = "- Помилка ![скрін.png](att:a1) і [spec](att:zz)";
        assert_eq!(
            rewrite_links(md, &names(), &Links::NamesOnly),
            "- Помилка скрін.png і spec"
        );
    }

    #[test]
    fn export_mode_points_to_relative_files() {
        let paths = HashMap::from([("a1".to_string(), "2026-11-30-files/skrin.png".to_string())]);
        let md = "![скрін.png](att:a1)";
        assert_eq!(
            rewrite_links(md, &names(), &Links::Paths(&paths)),
            "![скрін.png](2026-11-30-files/skrin.png)"
        );
    }

    #[test]
    fn duration_is_human_readable() {
        assert_eq!(format_duration(95 * 60_000, Lang::Uk), "1 год 35 хв");
        assert_eq!(format_duration(5 * 60_000, Lang::En), "5 min");
        // Other languages follow Intl in the UI; minutes are zero-padded when there are hours.
        assert_eq!(format_duration(65 * 60_000, Lang::De), "1 Std. 05 Min.");
        assert_eq!(format_duration(65 * 60_000, Lang::Ja), "1 時間 05 分");
    }

    #[test]
    fn report_without_details_is_plain_content() {
        let c = crate::db::open_memory_for_tests();
        messages::add_text(&c, D, "Полив квіти", &[], 0).unwrap();
        assert_eq!(compose(&c, D, false, Lang::Uk, 0).unwrap(), "- Полив квіти");
    }

    /// An event from another day was started today: its task is among the day's tasks, but it belongs under the event
    /// on that other day. There must be no empty "Details" heading here.
    #[test]
    fn task_of_an_event_from_another_day_leaves_no_empty_details_heading() {
        let c = crate::db::open_memory_for_tests();
        let (from, _) = stats::day_bounds(D).unwrap();
        let (later, _) = stats::day_bounds("2026-12-09").unwrap();
        messages::add_text(&c, D, "Полив квіти", &[], from + 8 * 3_600_000).unwrap();
        let e = events::create(
            &c,
            "Нарада наступного тижня",
            later + 10 * 3_600_000,
            &[],
            0,
        )
        .unwrap();
        events::set_status(&c, e.id, "in_progress", from + 9 * 3_600_000).unwrap();
        let md = compose(&c, D, true, Lang::Uk, from + 10 * 3_600_000).unwrap();
        assert!(!md.contains("Деталі"), "{md}");
    }

    #[test]
    fn details_include_task_time_steps_event_status_and_comments() {
        let c = crate::db::open_memory_for_tests();
        let (from, _) = stats::day_bounds(D).unwrap();
        let m = messages::add_text(&c, D, "Святковий торт", &[], from + 9 * 3_600_000).unwrap();
        let t = tasks::start_for_message(&c, m.id, from + 9 * 3_600_000).unwrap();
        tasks::finish(&c, t.id, from + 10 * 3_600_000 + 30 * 60_000).unwrap();
        processes::add(&c, "task", t.id, None, "Спекти з маком", "начинка 12 г", 0).unwrap();
        let e = events::create(&c, "Ярмарок Q&A", from + 15 * 3_600_000, &[], 0).unwrap();
        events::set_status(&c, e.id, "missed", 0).unwrap();
        events::add_comment(&c, e.id, "перенесли на завтра", 0).unwrap();
        let md = compose(&c, D, true, Lang::Uk, from + 20 * 3_600_000).unwrap();
        assert!(
            md.starts_with("- Святковий торт\n  - Спекти з маком\n    начинка 12 г\n\n## Деталі"),
            "{md}"
        );
        assert!(md.contains("- **Святковий торт** — 1 год 30 хв, виконано"));
        assert_eq!(
            md.matches("Спекти з маком").count(),
            1,
            "a topic step is not repeated under the task: {md}"
        );
        assert!(md.contains("Ярмарок Q&A — не виконано"));
        assert!(md.contains("  > перенесли на завтра"));
    }

    /// A task left running overnight appears in the next day's details (its time ran then), but only with that day's
    /// steps; a step added today is shown with yesterday's parent item, so it's clear what it belongs to.
    #[test]
    fn task_from_another_day_shows_only_steps_written_that_day() {
        let c = crate::db::open_memory_for_tests();
        let (today, _) = stats::day_bounds(D).unwrap();
        let (yesterday, _) = stats::day_bounds("2026-11-29").unwrap();
        let t =
            tasks::create(&c, "Bakery", "2026-11-29", None, yesterday + 18 * 3_600_000).unwrap();
        processes::add(
            &c,
            "task",
            t.id,
            None,
            "вчорашня відповідь агента",
            "довгий текст",
            yesterday + 19 * 3_600_000,
        )
        .unwrap();
        let s = processes::add(
            &c,
            "task",
            t.id,
            None,
            "вчорашній пункт",
            "",
            yesterday + 20 * 3_600_000,
        )
        .unwrap();
        let parent = s.iter().find(|x| x.title == "вчорашній пункт").unwrap().id;
        processes::add(
            &c,
            "task",
            t.id,
            Some(parent),
            "сьогоднішня деталь",
            "",
            today + 9 * 3_600_000,
        )
        .unwrap();
        processes::add(
            &c,
            "task",
            t.id,
            None,
            "сьогоднішній крок",
            "",
            today + 9 * 3_600_000 + 60_000,
        )
        .unwrap();
        let md = compose(&c, D, true, Lang::Uk, today + 10 * 3_600_000).unwrap();
        assert!(md.contains("- **Bakery** — 10 год 00 хв, у роботі"), "{md}");
        assert!(
            !md.contains("вчорашня відповідь агента") && !md.contains("довгий текст"),
            "{md}"
        );
        assert!(
            md.contains("  - вчорашній пункт\n    - сьогоднішня деталь\n  - сьогоднішній крок"),
            "{md}"
        );
        let old = compose(&c, "2026-11-29", true, Lang::Uk, today + 10 * 3_600_000).unwrap();
        assert!(
            old.contains("вчорашня відповідь агента") && old.contains("вчорашній пункт"),
            "{old}"
        );
        assert!(!old.contains("сьогоднішн"), "{old}");
    }

    #[test]
    fn export_writes_md_and_decrypted_files() {
        let c = crate::db::open_memory_for_tests();
        let d = tempfile::tempdir().unwrap();
        let fs = crate::files::FileStore::new(d.path().join("files"));
        let key = crate::crypto::random_key();
        let id = fs.put(&key, b"PNGDATA").unwrap();
        attachments::insert(
            &c,
            NewAttachment {
                id: &id,
                day: D,
                name: "скрін 1.png",
                mime: "image/png",
                size: 7,
                kind: "image",
                url: None,
            },
        )
        .unwrap();
        messages::add_text(&c, D, "Помилка", std::slice::from_ref(&id), 0).unwrap();
        let out = d.path().join("export");
        let p = export(&c, &fs, &key, &out, D, false, Lang::Uk, 0).unwrap();
        let md = std::fs::read_to_string(&p).unwrap();
        assert!(md.contains("](2026-11-30-files/скрін%201.png)"), "{md}");
        assert_eq!(
            std::fs::read(out.join("2026-11-30-files/скрін 1.png")).unwrap(),
            b"PNGDATA"
        );
    }

    #[test]
    fn exported_file_names_are_valid_on_windows_and_never_collide_by_case() {
        assert_eq!(safe_file_name("con.png"), "_con.png");
        assert_eq!(safe_file_name("NUL"), "_NUL");
        assert_eq!(safe_file_name("com1.txt"), "_com1.txt");
        assert_eq!(safe_file_name("computer.png"), "computer.png");
        assert_eq!(safe_file_name("звіт. "), "звіт");
        assert_eq!(safe_file_name("..."), "file");
        let c = crate::db::open_memory_for_tests();
        let d = tempfile::tempdir().unwrap();
        let fs = crate::files::FileStore::new(d.path().join("files"));
        let key = crate::crypto::random_key();
        let mut ids = vec![];
        for (name, body) in [("A.png", b"1"), ("a.png", b"2"), ("con.png", b"3")] {
            let id = fs.put(&key, body).unwrap();
            attachments::insert(
                &c,
                NewAttachment {
                    id: &id,
                    day: D,
                    name,
                    mime: "image/png",
                    size: 1,
                    kind: "image",
                    url: None,
                },
            )
            .unwrap();
            ids.push(id);
        }
        messages::add_text(&c, D, "Скріни", &ids, 0).unwrap();
        let out = d.path().join("export");
        export(&c, &fs, &key, &out, D, false, Lang::Uk, 0).unwrap();
        let mut got: Vec<String> = std::fs::read_dir(out.join("2026-11-30-files"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        got.sort();
        assert_eq!(
            got,
            vec!["2-a.png", "A.png", "_con.png"],
            "the first one in the text keeps its name"
        );
    }

    #[test]
    fn agent_work_stays_out_of_the_persons_report() {
        let c = crate::db::open_memory_for_tests();
        let (from, _) = stats::day_bounds("2026-12-02").unwrap();
        let t = tasks::create_for_channel(
            &c,
            1,
            "Workflowice · Claude Code",
            "2026-12-02",
            from + 9 * 3_600_000,
        )
        .unwrap();
        tasks::pause(&c, t.id, from + 11 * 3_600_000).unwrap();
        tasks::set_detail(
            &c,
            t.id,
            Some(r#"{"requests":["спекти печиво","додати корицю"],"more":2,"commits":3}"#),
        )
        .unwrap();
        let own = tasks::create(
            &c,
            "Випічка з маком",
            "2026-12-02",
            None,
            from + 9 * 3_600_000,
        )
        .unwrap();
        tasks::pause(&c, own.id, from + 10 * 3_600_000).unwrap();
        let md = compose(&c, "2026-12-02", true, Lang::Uk, from + 12 * 3_600_000).unwrap();
        assert!(
            md.contains("- **Випічка з маком** — 1 год"),
            "the user's tasks remain: {md}"
        );
        assert!(
            !md.contains("Claude Code") && !md.contains("Запити") && !md.contains("Комітів"),
            "{md}"
        );
        let only_agent = crate::db::open_memory_for_tests();
        tasks::create_for_channel(
            &only_agent,
            1,
            "Bakery · Claude Code",
            "2026-12-02",
            from + 9 * 3_600_000,
        )
        .unwrap();
        assert!(
            !compose(
                &only_agent,
                "2026-12-02",
                true,
                Lang::Uk,
                from + 12 * 3_600_000
            )
            .unwrap()
            .contains("Деталі")
        );
    }

    #[test]
    fn event_timer_is_shown_on_the_event_not_as_a_separate_task() {
        let c = crate::db::open_memory_for_tests();
        let day = "2026-03-10";
        let (from, _) = stats::day_bounds(day).unwrap();
        let e = events::create(&c, "Випічка з маком", from + 10 * 3_600_000, &[], 0).unwrap();
        events::set_status(&c, e.id, "in_progress", from + 10 * 3_600_000).unwrap();
        events::set_status(&c, e.id, "done", from + 11 * 3_600_000 + 15 * 60_000).unwrap();
        let md = compose(&c, day, true, Lang::Uk, from + 20 * 3_600_000).unwrap();
        assert!(
            md.contains("Випічка з маком — виконано, 1 год 15 хв"),
            "{md}"
        );
        assert!(!md.contains("### Задачі"), "{md}");
    }

    /// A started event is a chat entry and a report line; the entry's details go under the line, and the time appears
    /// once, in the event line (not again as a task).
    #[test]
    fn a_started_event_is_a_report_topic_with_its_details_and_time_counted_once() {
        let c = crate::db::open_memory_for_tests();
        let day = "2026-03-10";
        let (from, _) = stats::day_bounds(day).unwrap();
        let e = events::create(&c, "Нарада", from + 10 * 3_600_000, &[], 0).unwrap();
        events::set_status(&c, e.id, "in_progress", from + 10 * 3_600_000).unwrap();
        let m = messages::list_day(&c, day).unwrap()[0].id;
        processes::add_from_chat(
            &c,
            "message",
            m,
            None,
            "домовились про торт",
            &[],
            from + 10 * 3_600_000 + 60_000,
        )
        .unwrap();
        events::set_status(&c, e.id, "done", from + 11 * 3_600_000).unwrap();
        assert_eq!(
            compose(&c, day, false, Lang::Uk, from + 20 * 3_600_000).unwrap(),
            "- Нарада\n  - домовились про торт"
        );
        let md = compose(&c, day, true, Lang::Uk, from + 20 * 3_600_000).unwrap();
        assert!(
            md.contains("- **10:00** Нарада — виконано, 1 год 00 хв"),
            "{md}"
        );
        assert!(
            !md.contains("### Задачі"),
            "time is not duplicated as a task: {md}"
        );
        assert_eq!(md.matches("домовились про торт").count(), 1, "{md}");
    }

    #[test]
    fn details_of_plain_report_entries_sit_under_their_line() {
        let c = crate::db::open_memory_for_tests();
        let m =
            crate::store::messages::add_text(&c, "2026-11-30", "Випічка з маком", &[], 1).unwrap();
        processes::add(
            &c,
            "message",
            m.id,
            None,
            "Замісити тісто",
            "з житнього борошна",
            2,
        )
        .unwrap();
        let md = compose(&c, "2026-11-30", true, Lang::Uk, 10).unwrap();
        assert_eq!(
            md,
            "- Випічка з маком\n  - Замісити тісто\n    з житнього борошна"
        );
        assert_eq!(
            compose(&c, "2026-11-30", false, Lang::Uk, 10).unwrap(),
            "- Випічка з маком\n  - Замісити тісто",
            "an item without sub-items is in the report too; its description only when expanded"
        );
    }

    /// A realistic example: without details, topics and all their top-level items; with details, the whole tree.
    #[test]
    fn subtopics_nest_under_topics_first_level_without_details_whole_tree_with_them() {
        let c = crate::db::open_memory_for_tests();
        let day = "2026-12-03";
        let a = messages::add_text(&c, day, "Суботній ярмарок", &[], 1).unwrap();
        let b = messages::add_text(&c, day, "Прикрасити вітрину", &[], 2).unwrap();
        let step = |m: i64, parent: Option<i64>, t: &str| -> i64 {
            let v = processes::add(&c, "message", m, parent, t, "", 3).unwrap();
            v.iter().find(|s| s.title == t).unwrap().id
        };
        let srv = step(a.id, None, "закінчилось борошно, замовили");
        step(a.id, Some(srv), "була порожня велика бочка");
        let fix = step(a.id, Some(srv), "план закупівлі: три мішки житнього");
        step(a.id, Some(fix), "знайшли рецепт із казки про колобка");
        let routes = step(a.id, None, "пироги на прилавку");
        step(a.id, Some(routes), "Намалювали цінники, все гаразд");
        step(b.id, None, "шукаємо гірлянду");
        assert_eq!(
            compose(&c, day, false, Lang::Uk, 10).unwrap(),
            "- Суботній ярмарок\n  - закінчилось борошно, замовили\n  - пироги на прилавку\n- Прикрасити вітрину\n  - шукаємо гірлянду"
        );
        assert_eq!(
            compose(&c, day, true, Lang::Uk, 10).unwrap(),
            "- Суботній ярмарок\n  - закінчилось борошно, замовили\n    - була порожня велика бочка\n    - план закупівлі: три мішки житнього\n      - знайшли рецепт із казки про колобка\n  - пироги на прилавку\n    - Намалювали цінники, все гаразд\n- Прикрасити вітрину\n  - шукаємо гірлянду"
        );
    }

    /// Without the checkbox the report is exactly as the user expanded it; the copy and file are the same without arrow
    /// markers; the "Show details" checkbox shows everything.
    #[test]
    fn report_shows_exactly_the_branches_the_person_expanded() {
        let c = crate::db::open_memory_for_tests();
        let day = "2026-12-03";
        let a = messages::add_text(&c, day, "Суботній ярмарок", &[], 1).unwrap();
        let b = messages::add_text(&c, day, "Bakery", &[], 2).unwrap();
        let step = |m: i64, parent: Option<i64>, t: &str, body: &str| -> i64 {
            let v = processes::add(&c, "message", m, parent, t, body, 3).unwrap();
            v.iter().find(|s| s.title == t).unwrap().id
        };
        let srv = step(a.id, None, "борошно", "");
        step(a.id, Some(srv), "мішок порожній", "");
        let fix = step(a.id, Some(srv), "план закупівлі", "мішки перелічено");
        step(a.id, Some(fix), "рецепт із казки", "");
        let routes = step(a.id, None, "пироги", "");
        step(a.id, Some(routes), "цінники", "");
        step(a.id, None, "проста деталь", "");
        step(b.id, None, "лист", "");
        let brief =
            "- Суботній ярмарок\n  - борошно\n  - пироги\n  - проста деталь\n- Bakery\n  - лист";
        assert_eq!(
            compose(&c, day, false, Lang::Uk, 10).unwrap(),
            brief,
            "nothing touched — unchanged"
        );

        // Expanded "борошно" and within it "план закупівлі"; "пироги" stayed collapsed.
        processes::set_report_open(&c, srv, Some(true)).unwrap();
        processes::set_report_open(&c, fix, Some(true)).unwrap();
        let chosen = "- Суботній ярмарок\n  - борошно\n    - мішок порожній\n    - план закупівлі\n      мішки перелічено\n      - рецепт із казки\n  - пироги\n  - проста деталь\n- Bakery\n  - лист";
        assert_eq!(compose(&c, day, false, Lang::Uk, 10).unwrap(), chosen);
        assert_eq!(
            for_clipboard(&c, day, false, Lang::Uk, 10).unwrap(),
            chosen,
            "the copy looks the same"
        );

        // An expanded topic looks the same as the default (all items); a collapsed one is just the topic line.
        messages::set_report_open(&c, b.id, Some(true)).unwrap();
        assert_eq!(compose(&c, day, false, Lang::Uk, 10).unwrap(), chosen);
        messages::set_report_open(&c, a.id, Some(false)).unwrap();
        assert_eq!(
            compose(&c, day, false, Lang::Uk, 10).unwrap(),
            "- Суботній ярмарок\n- Bakery\n  - лист"
        );

        // The "Show details" checkbox shows the whole tree, whatever is collapsed.
        let full = compose(&c, day, true, Lang::Uk, 10).unwrap();
        assert!(
            full.contains("  - пироги\n    - цінники") && full.contains("  - проста деталь"),
            "{full}"
        );

        set_all_open(&c, day, false).unwrap();
        assert_eq!(
            compose(&c, day, false, Lang::Uk, 10).unwrap(),
            "- Суботній ярмарок\n- Bakery"
        );
        set_all_open(&c, day, true).unwrap();
        assert_eq!(
            compose(&c, day, false, Lang::Uk, 10).unwrap(),
            compose(&c, day, true, Lang::Uk, 10).unwrap()
        );
    }

    /// On screen, arrow markers appear only where there is something to expand; the copy has none.
    #[test]
    fn view_marks_only_expandable_items_with_their_state() {
        let c = crate::db::open_memory_for_tests();
        let day = "2026-12-03";
        let a = messages::add_text(&c, day, "Суботній ярмарок", &[], 1).unwrap();
        messages::add_text(&c, day, "Без пунктів", &[], 2).unwrap();
        let v = processes::add(&c, "message", a.id, None, "борошно", "", 3).unwrap();
        let srv = v[0].id;
        processes::add(&c, "message", a.id, Some(srv), "мішок", "", 4).unwrap();
        let md = compose_view(&c, day, false, Lang::Uk, 10).unwrap();
        let (m, s) = (
            format!("data-wf=\"m:{}:1\"", a.id),
            format!("data-wf=\"s:{srv}:0\""),
        );
        assert!(md.contains(&m) && md.contains(&s), "{md}");
        assert_eq!(
            md.matches("data-wf").count(),
            2,
            "no arrow for an item without children or a topic without items: {md}"
        );
        assert!(
            !compose_view(&c, day, true, Lang::Uk, 10)
                .unwrap()
                .contains("data-wf"),
            "no arrows with the checkbox on"
        );
        assert!(
            !compose(&c, day, false, Lang::Uk, 10)
                .unwrap()
                .contains("data-wf")
        );
    }

    /// A topic whose only sub-item has no sub-items of its own still shows it: all top-level items appear by default,
    /// and deeper levels are expanded with the arrows.
    #[test]
    fn a_single_leaf_subtopic_shows_in_the_report_without_details() {
        let c = crate::db::open_memory_for_tests();
        let day = "2026-12-07";
        let m = messages::add_text(&c, day, "Bakery", &[], 1).unwrap();
        processes::add(&c, "message", m.id, None, "оновили меню", "", 2).unwrap();
        assert_eq!(
            compose(&c, day, false, Lang::Uk, 10).unwrap(),
            "- Bakery\n  - оновили меню"
        );
        let view = compose_view(&c, day, false, Lang::Uk, 10).unwrap();
        assert!(
            view.contains(&format!("data-wf=\"m:{}:1\"", m.id)),
            "the topic shows its items — the arrow is in the expanded state: {view}"
        );
        messages::set_report_open(&c, m.id, Some(false)).unwrap();
        assert_eq!(
            compose(&c, day, false, Lang::Uk, 10).unwrap(),
            "- Bakery",
            "a collapsed topic is just its line"
        );
    }

    #[test]
    fn subtopics_go_after_lines_the_person_added_under_the_topic() {
        let c = crate::db::open_memory_for_tests();
        let day = "2026-12-03";
        let m = messages::add_text(&c, day, "Випічка", &[], 1).unwrap();
        messages::add_text(&c, day, "Пошта", &[], 2).unwrap();
        reports::save(&c, day, "- Випічка\n  свій коментар у звіті\n- Пошта", 5).unwrap();
        let p = processes::add(&c, "message", m.id, None, "начинка", "", 3).unwrap()[0].id;
        processes::add(&c, "message", m.id, Some(p), "12 г", "", 4).unwrap();
        assert_eq!(
            compose(&c, day, false, Lang::Uk, 10).unwrap(),
            "- Випічка\n  свій коментар у звіті\n  - начинка\n- Пошта"
        );
    }

    /// The report editor normalizes Markdown on save; the steps must stay under their topic.
    #[test]
    fn subtopics_survive_the_formatting_changes_of_the_report_editor() {
        let c = crate::db::open_memory_for_tests();
        let day = "2026-12-03";
        for (i, (body, step)) in [
            ("Замовлення_118 на _сьогодні_", "спекти"),
            ("Мука & мак\nдругий рядок", "купити"),
            (
                "Замовлення:\n\n| Дата | Хто |\n| --- | --- |\n| 17.12 | Кав'ярня |",
                "порахувати",
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let m = messages::add_text(&c, day, body, &[], i as i64).unwrap();
            processes::add(&c, "message", m.id, None, step, "", 3).unwrap();
        }
        let table = "\n \n  | Дата  | Хто      |\n  | ----- | -------- |\n  | 17.12 | Кав'ярня |";
        let edited = format!(
            "- Замовлення\\_118 на *сьогодні*\n- Мука &amp; мак\nдругий рядок\n- Замовлення:{table}\n \n- Своє"
        );
        reports::save(&c, day, &edited, 5).unwrap();
        assert_eq!(
            compose(&c, day, false, Lang::Uk, 10).unwrap(),
            format!(
                "- Замовлення\\_118 на *сьогодні*\n  - спекти\n- Мука &amp; мак\nдругий рядок\n  - купити\n\
                 - Замовлення:{table}\n  - порахувати\n \n- Своє"
            )
        );
    }

    /// A topic removed from the report must not put its steps under another topic that only looks alike.
    #[test]
    fn branch_of_a_removed_topic_does_not_move_to_a_similar_line() {
        let c = crate::db::open_memory_for_tests();
        let day = "2026-12-03";
        for (i, (body, step)) in [
            ("**Торт**", "перший"),
            ("Торт", "другий"),
            ("![фото](att:1)", "третій"),
        ]
        .into_iter()
        .enumerate()
        {
            let m = messages::add_text(&c, day, body, &[], i as i64).unwrap();
            processes::add(&c, "message", m.id, None, step, "", 3).unwrap();
        }
        reports::save(&c, day, "- Торт\n- ![фото](att:2)", 5).unwrap();
        assert_eq!(
            compose(&c, day, false, Lang::Uk, 10).unwrap(),
            "- Торт\n  - другий\n- ![фото](att:2)"
        );
    }

    #[test]
    fn branch_of_a_topic_removed_from_the_report_text_goes_to_details() {
        let c = crate::db::open_memory_for_tests();
        let day = "2026-12-03";
        let m = messages::add_text(&c, day, "Випічка", &[], 1).unwrap();
        reports::save(&c, day, "- Інше", 5).unwrap();
        let p = processes::add(&c, "message", m.id, None, "начинка", "", 3).unwrap()[0].id;
        processes::add(&c, "message", m.id, Some(p), "12 г", "", 4).unwrap();
        assert_eq!(compose(&c, day, false, Lang::Uk, 10).unwrap(), "- Інше");
        let md = compose(&c, day, true, Lang::Uk, 10).unwrap();
        assert!(
            md.contains("### Процеси\n\n- **Випічка**\n  - начинка\n    - 12 г"),
            "{md}"
        );
    }

    #[test]
    fn a_cancelled_topic_is_struck_through_and_its_steps_are_not() {
        let c = crate::db::open_memory_for_tests();
        let day = "2026-12-03";
        let m = messages::add_text(&c, day, "Випічка", &[], 1).unwrap();
        processes::add(&c, "message", m.id, None, "замовник відмовився", "", 3).unwrap();
        crate::store::cancel::set(&c, "message", m.id, true, 4).unwrap();
        assert_eq!(
            compose(&c, day, false, Lang::Uk, 10).unwrap(),
            "- ~~Випічка~~\n  - замовник відмовився"
        );
        assert_eq!(
            reports::get(&c, day).unwrap().content.trim_end(),
            "- Випічка"
        );
        crate::store::cancel::set(&c, "message", m.id, false, 5).unwrap();
        assert!(
            !compose(&c, day, false, Lang::Uk, 10)
                .unwrap()
                .contains("~~")
        );
    }
}
