//! Chat: the day's messages. A sent message is immediately appended to the daily report.

use crate::tr;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use super::attachments::{self, Attachment};
use super::processes::{self, Step};
use super::{reports, tasks};
use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub id: i64,
    pub day: String,
    pub created_at: i64,
    pub kind: String,
    pub body: String,
    /// Mark (emoji or symbols) — display only: it goes into neither the report nor the title.
    pub mark: String,
    pub event_id: Option<i64>,
    pub attachments: Vec<Attachment>,
    pub task: Option<tasks::Task>,
    /// This entry's process steps (from its task, if time was tracked on it).
    pub steps: Vec<Step>,
    /// Topic in the report: `None` or `Some(true)` shows all its top-level items, `Some(false)` collapses it.
    pub report_open: Option<bool>,
    /// Cancelled: shown struck through, sub-items stay as they were.
    pub cancelled: bool,
}

pub const MAX_BODY: usize = super::MAX_TEXT;
/// A mark is short: a few emoji or symbols (emoji with modifiers take several characters).
pub const MAX_MARK: usize = 24;

/// A new text message with attachments; a line for it is added to the daily report.
pub fn add_text(
    conn: &Connection,
    day: &str,
    body: &str,
    attachment_ids: &[String],
    at: i64,
) -> AppResult<Message> {
    super::validate_day(day)?;
    let body = body.trim();
    if body.is_empty() && attachment_ids.is_empty() {
        return Err(AppError::Invalid(tr!(EmptyMessage)));
    }
    if body.chars().count() > MAX_BODY {
        return Err(AppError::Invalid(tr!(MessageTooLong)));
    }
    conn.execute(
        "INSERT INTO messages(day, created_at, kind, body) VALUES (?1, ?2, 'text', ?3)",
        params![day, at, body],
    )?;
    let id = conn.last_insert_rowid();
    attachments::link_to_message(conn, attachment_ids, id)?;
    let atts = attachments::for_message(conn, id)?;
    reports::append(conn, day, &reports::line_for_message(body, &atts), at)?;
    get(conn, id)
}

/// A system message about a created event or countdown (not added to the report).
pub fn add_event_note(conn: &Connection, day: &str, event_id: i64, at: i64) -> AppResult<Message> {
    conn.execute(
        "INSERT INTO messages(day, created_at, kind, body, event_id) VALUES (?1, ?2, 'event', '', ?3)",
        params![day, at, event_id],
    )?;
    get(conn, conn.last_insert_rowid())
}

/// Expand or collapse a topic in the report; `None` means the default.
pub fn set_report_open(conn: &Connection, id: i64, open: Option<bool>) -> AppResult<()> {
    let n = conn.execute(
        "UPDATE messages SET report_open = ?2 WHERE id = ?1",
        params![id, open],
    )?;
    if n == 0 {
        return Err(AppError::NotFound(tr!(WhatMessage)));
    }
    Ok(())
}

pub fn get(conn: &Connection, id: i64) -> AppResult<Message> {
    let m = conn
        .query_row("SELECT id, day, created_at, kind, body, event_id, mark, report_open, cancelled_at IS NOT NULL FROM messages WHERE id = ?1", [id], |r| {
            Ok(Message {
                id: r.get(0)?,
                day: r.get(1)?,
                created_at: r.get(2)?,
                kind: r.get(3)?,
                body: r.get(4)?,
                mark: r.get(6)?,
                event_id: r.get(5)?,
                attachments: vec![],
                task: None,
                steps: vec![],
                report_open: r.get(7)?,
                cancelled: r.get(8)?,
            })
        })
        .optional()?
        .ok_or_else(|| AppError::NotFound(tr!(WhatMessage)))?;
    hydrate(conn, m)
}

fn hydrate(conn: &Connection, mut m: Message) -> AppResult<Message> {
    m.attachments = attachments::for_message(conn, m.id)?;
    m.task = tasks::for_message(conn, m.id)?;
    if m.kind == "text" {
        let (rt, ri) = processes::entry_ref(conn, m.id)?;
        m.steps = processes::list(conn, rt, ri)?;
    }
    Ok(m)
}

pub fn list_day(conn: &Connection, day: &str) -> AppResult<Vec<Message>> {
    super::validate_day(day)?;
    let ids: Vec<i64> = conn
        .prepare("SELECT id FROM messages WHERE day = ?1 ORDER BY created_at, id")?
        .query_map([day], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    ids.into_iter().map(|id| get(conn, id)).collect()
}

/// Edit a chat message's text. The first line is the process title: it propagates to the task (timer)
/// and to the report line — wherever the user hasn't changed it themselves.
pub fn edit(conn: &Connection, id: i64, body: &str, at: i64) -> AppResult<Message> {
    let body = body.trim();
    if body.is_empty() {
        return Err(AppError::Invalid(tr!(EmptyMessage)));
    }
    if body.chars().count() > MAX_BODY {
        return Err(AppError::Invalid(tr!(MessageTooLong)));
    }
    let (day, old): (String, String) = conn
        .query_row(
            "SELECT day, body FROM messages WHERE id = ?1 AND kind = 'text'",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .ok_or_else(|| AppError::NotFound(tr!(WhatMessage)))?;
    if old == body {
        return get(conn, id);
    }
    conn.execute(
        "UPDATE messages SET body = ?2 WHERE id = ?1",
        params![id, body],
    )?;
    sync_task_title(conn, id, &old, body)?;
    let atts = attachments::for_message(conn, id)?;
    reports::replace_entry(
        conn,
        &day,
        &reports::line_for_message(&old, &atts),
        &reports::line_for_message(body, &atts),
        at,
    )?;
    get(conn, id)
}

/// Rename a process ("Processes" tab): replaces the entry's first line and keeps the rest of the text.
pub fn rename(conn: &Connection, id: i64, title: &str, at: i64) -> AppResult<Message> {
    let title = title.trim();
    if title.is_empty() || title.contains('\n') {
        return Err(AppError::Invalid(tr!(TitleOneLine)));
    }
    let body: String = conn
        .query_row(
            "SELECT body FROM messages WHERE id = ?1 AND kind = 'text'",
            [id],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| AppError::NotFound(tr!(WhatMessage)))?;
    let rest = body.split_once('\n').map(|(_, r)| r).unwrap_or("");
    let new = if rest.trim().is_empty() {
        title.to_string()
    } else {
        format!("{title}\n{rest}")
    };
    let m = edit(conn, id, &new, at)?;
    // An explicit process rename — the task takes the new title even if it was named differently before.
    conn.execute(
        "UPDATE tasks SET title = ?2 WHERE message_id = ?1",
        params![id, tasks::title_from(&new)],
    )?;
    Ok(m)
}

/// The entry's mark (empty removes it). The report, title and task don't change.
pub fn set_mark(conn: &Connection, id: i64, mark: &str) -> AppResult<Message> {
    let mark = mark.trim();
    if mark.contains(['\n', '\r']) || mark.chars().count() > MAX_MARK {
        return Err(AppError::Invalid(tr!(MarkShort)));
    }
    let n = conn.execute(
        "UPDATE messages SET mark = ?2 WHERE id = ?1 AND kind = 'text'",
        params![id, mark],
    )?;
    if n == 0 {
        return Err(AppError::NotFound(tr!(WhatMessage)));
    }
    get(conn, id)
}

/// The task takes its title from the entry text — update it unless the user renamed the task separately.
fn sync_task_title(conn: &Connection, id: i64, old_body: &str, new_body: &str) -> AppResult<()> {
    if let Some(task) = tasks::for_message(conn, id)?
        && task.title == tasks::title_from(old_body)
    {
        conn.execute(
            "UPDATE tasks SET title = ?2 WHERE id = ?1",
            params![task.id, tasks::title_from(new_body)],
        )?;
    }
    Ok(())
}

/// The user changed an entry line in the report (`- title`): the title propagates to the chat entry and the task — if
/// they still hold exactly the old title. Formatting-only changes (the editor normalizes Markdown) don't count.
pub fn sync_titles_from_report(
    conn: &Connection,
    day: &str,
    old: &str,
    new: &str,
) -> AppResult<()> {
    let mut used: Vec<i64> = vec![];
    for (o, n) in reports::changed_lines(old, new) {
        let (Some(o), Some(n)) = (o.strip_prefix("- "), n.strip_prefix("- ")) else {
            continue;
        };
        let n = n.trim();
        if n.is_empty() || same_text(o, n) {
            continue;
        }
        let found: Option<(i64, String)> = conn
            .prepare("SELECT id, body FROM messages WHERE day = ?1 AND kind = 'text' ORDER BY created_at, id")?
            .query_map([day], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<Vec<(i64, String)>, _>>()?
            .into_iter()
            .find(|(id, b)| !used.contains(id) && b.lines().next() == Some(o));
        let Some((id, body)) = found else { continue };
        used.push(id);
        let new_body = match body.split_once('\n') {
            Some((_, rest)) => format!("{n}\n{rest}"),
            None => n.to_string(),
        };
        conn.execute(
            "UPDATE messages SET body = ?2 WHERE id = ?1",
            params![id, new_body],
        )?;
        sync_task_title(conn, id, &body, &new_body)?;
    }
    Ok(())
}

/// The same text, ignoring the formatting and escaping (`\_`, `&amp;`) added by the report editor.
pub fn same_text(a: &str, b: &str) -> bool {
    let u = |s: &str| {
        super::unescape_md(s)
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&amp;", "&")
    };
    super::plain_line(&u(a)) == super::plain_line(&u(b))
}

/// Processes for the chat's left panel: the day's entries plus entries from other days whose timer is running or
/// paused.
pub fn chat_processes(conn: &Connection, day: &str) -> AppResult<Vec<Message>> {
    let mut v: Vec<Message> = list_day(conn, day)?
        .into_iter()
        .filter(|m| m.kind == "text")
        .collect();
    for t in tasks::active(conn)? {
        if let Some(mid) = t.message_id
            && !v.iter().any(|m| m.id == mid)
        {
            v.push(get(conn, mid)?);
        }
    }
    Ok(v)
}

/// Deletes a message; attachments stay in the day's attachments (the report may reference them).
pub fn delete(conn: &Connection, id: i64) -> AppResult<()> {
    conn.execute(
        "UPDATE attachments SET message_id = NULL WHERE message_id = ?1",
        [id],
    )?;
    conn.execute(
        "UPDATE tasks SET message_id = NULL WHERE message_id = ?1",
        [id],
    )?;
    conn.execute(
        "DELETE FROM process_steps WHERE ref_type = 'message' AND ref_id = ?1",
        [id],
    )?;
    conn.execute("DELETE FROM messages WHERE id = ?1", [id])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::attachments::NewAttachment;
    const D: &str = "2026-11-30";

    #[test]
    fn sending_adds_message_and_report_line() {
        let c = crate::db::open_memory_for_tests();
        let m = add_text(&c, D, "  Кав'ярня, торт #214 👀  ", &[], 1).unwrap();
        assert_eq!(m.body, "Кав'ярня, торт #214 👀");
        assert_eq!(
            reports::get(&c, D).unwrap().content,
            "- Кав'ярня, торт #214 👀"
        );
    }

    #[test]
    fn attachments_are_linked_and_listed() {
        let c = crate::db::open_memory_for_tests();
        attachments::insert(
            &c,
            NewAttachment {
                id: "f1",
                day: D,
                name: "spec.pdf",
                mime: "application/pdf",
                size: 9,
                kind: "file",
                url: None,
            },
        )
        .unwrap();
        let m = add_text(&c, D, "", &["f1".into()], 1).unwrap();
        assert_eq!(m.attachments.len(), 1);
        assert!(
            reports::get(&c, D)
                .unwrap()
                .content
                .contains("[spec.pdf](att:f1)")
        );
    }

    #[test]
    fn editing_message_renames_its_task() {
        let c = crate::db::open_memory_for_tests();
        let m = add_text(&c, D, "Випічка з маком", &[], 1).unwrap();
        let t = tasks::start_for_message(&c, m.id, 2).unwrap();
        edit(&c, m.id, "**Випічка** з корицею\nдеталі", 3).unwrap();
        assert_eq!(tasks::get(&c, t.id).unwrap().title, "Випічка з корицею");
    }

    #[test]
    fn editing_message_keeps_manually_renamed_task_title() {
        let c = crate::db::open_memory_for_tests();
        let m = add_text(&c, D, "Випічка", &[], 1).unwrap();
        let t = tasks::start_for_message(&c, m.id, 2).unwrap();
        tasks::rename(&c, t.id, "Моя назва").unwrap();
        edit(&c, m.id, "Випічка з маком", 3).unwrap();
        assert_eq!(tasks::get(&c, t.id).unwrap().title, "Моя назва");
    }

    #[test]
    fn editing_message_updates_its_unchanged_report_line() {
        let c = crate::db::open_memory_for_tests();
        add_text(&c, D, "Інше", &[], 1).unwrap();
        let m = add_text(&c, D, "Випічка", &[], 2).unwrap();
        edit(&c, m.id, "Випічка з маком", 3).unwrap();
        assert_eq!(
            reports::get(&c, D).unwrap().content,
            "- Інше\n- Випічка з маком"
        );
    }

    #[test]
    fn editing_message_keeps_report_line_the_person_already_changed() {
        let c = crate::db::open_memory_for_tests();
        let m = add_text(&c, D, "Випічка", &[], 1).unwrap();
        reports::save(&c, D, "- Випічка (моя версія)", 2).unwrap();
        edit(&c, m.id, "Випічка з маком", 3).unwrap();
        assert_eq!(
            reports::get(&c, D).unwrap().content,
            "- Випічка (моя версія)"
        );
    }

    #[test]
    fn renaming_replaces_first_line_and_spreads_everywhere() {
        let c = crate::db::open_memory_for_tests();
        let m = add_text(&c, D, "Випічка\nз маком", &[], 1).unwrap();
        let t = tasks::start_for_message(&c, m.id, 2).unwrap();
        assert_eq!(
            rename(&c, m.id, "  Випічка рулетів ", 3).unwrap().body,
            "Випічка рулетів\nз маком"
        );
        assert_eq!(tasks::get(&c, t.id).unwrap().title, "Випічка рулетів");
        assert_eq!(
            reports::get(&c, D).unwrap().content,
            "- Випічка рулетів\n  з маком"
        );
        assert!(matches!(
            rename(&c, m.id, "два\nрядки", 4),
            Err(AppError::Invalid(_))
        ));
        assert!(matches!(
            rename(&c, m.id, "  ", 4),
            Err(AppError::Invalid(_))
        ));
    }

    #[test]
    fn renaming_in_report_spreads_to_message_and_task() {
        let c = crate::db::open_memory_for_tests();
        let m = add_text(&c, D, "Випічка\nдеталі", &[], 1).unwrap();
        add_text(&c, D, "Пошта", &[], 2).unwrap();
        let t = tasks::start_for_message(&c, m.id, 3).unwrap();
        let old = reports::get(&c, D).unwrap().content;
        let new = old.replace("- Випічка", "- Випічка з маком");
        sync_titles_from_report(&c, D, &old, &new).unwrap();
        assert_eq!(get(&c, m.id).unwrap().body, "Випічка з маком\nдеталі");
        assert_eq!(tasks::get(&c, t.id).unwrap().title, "Випічка з маком");
    }

    #[test]
    fn report_formatting_only_change_does_not_rename() {
        let c = crate::db::open_memory_for_tests();
        let m = add_text(&c, D, "Випічка_маку", &[], 1).unwrap();
        sync_titles_from_report(&c, D, "- Випічка_маку", "- Випічка\\_маку").unwrap();
        sync_titles_from_report(&c, D, "- Випічка_маку", "Новий абзац без маркера").unwrap();
        assert_eq!(get(&c, m.id).unwrap().body, "Випічка_маку");
    }

    #[test]
    fn steps_follow_entry_when_timer_starts() {
        let c = crate::db::open_memory_for_tests();
        let m = add_text(&c, D, "Випічка", &[], 1).unwrap();
        processes::add_from_chat(&c, "message", m.id, None, "Зібрати рецепти", &[], 2).unwrap();
        let t = tasks::start_for_message(&c, m.id, 3).unwrap();
        processes::add_from_chat(&c, "task", t.id, None, "Спекти\nз маком", &[], 4).unwrap();
        let steps = get(&c, m.id).unwrap().steps;
        assert_eq!(
            steps.iter().map(|s| s.title.as_str()).collect::<Vec<_>>(),
            vec!["Зібрати рецепти", "Спекти"]
        );
        assert_eq!(steps[1].body, "з маком");
        assert!(steps.iter().all(|s| s.ref_type == "task"));
    }

    #[test]
    fn mark_is_saved_and_cleared_without_touching_report_or_title() {
        let c = crate::db::open_memory_for_tests();
        let m = add_text(&c, D, "Пиріг для ярмарку", &[], 1).unwrap();
        let t = tasks::start_for_message(&c, m.id, 2).unwrap();
        let report = reports::get(&c, D).unwrap().content;
        let marked = set_mark(&c, m.id, "  🔥⭐  ").unwrap();
        assert_eq!(marked.mark, "🔥⭐");
        assert_eq!(marked.body, "Пиріг для ярмарку");
        assert_eq!(
            reports::get(&c, D).unwrap().content,
            report,
            "the mark does not go into the report"
        );
        assert_eq!(
            tasks::for_message(&c, m.id).unwrap().unwrap().title,
            t.title
        );
        assert_eq!(set_mark(&c, m.id, "").unwrap().mark, "");
    }

    #[test]
    fn mark_rejects_multiline_too_long_and_unknown() {
        let c = crate::db::open_memory_for_tests();
        let m = add_text(&c, D, "Запис", &[], 1).unwrap();
        assert!(matches!(
            set_mark(&c, m.id, "а\nб"),
            Err(AppError::Invalid(_))
        ));
        assert!(matches!(
            set_mark(&c, m.id, &"!".repeat(MAX_MARK + 1)),
            Err(AppError::Invalid(_))
        ));
        assert!(matches!(
            set_mark(&c, 999, "✅"),
            Err(AppError::NotFound(_))
        ));
        assert_eq!(
            get(&c, m.id).unwrap().mark,
            "",
            "a failed attempt changes nothing"
        );
    }

    #[test]
    fn mark_survives_edit_and_rename() {
        let c = crate::db::open_memory_for_tests();
        let m = add_text(&c, D, "Стара назва", &[], 1).unwrap();
        set_mark(&c, m.id, "📌").unwrap();
        edit(&c, m.id, "Нова назва", 2).unwrap();
        assert_eq!(rename(&c, m.id, "Ще новіша", 3).unwrap().mark, "📌");
    }

    #[test]
    fn chat_processes_include_unfinished_tasks_from_other_days() {
        let c = crate::db::open_memory_for_tests();
        let old = add_text(&c, "2026-11-29", "Вчорашній процес", &[], 1).unwrap();
        let done = add_text(&c, "2026-11-29", "Завершений", &[], 2).unwrap();
        tasks::start_for_message(&c, old.id, 3).unwrap();
        let t = tasks::start_for_message(&c, done.id, 4).unwrap();
        tasks::finish(&c, t.id, 5).unwrap();
        add_text(&c, D, "Сьогоднішній", &[], 6).unwrap();
        let v = chat_processes(&c, D).unwrap();
        assert_eq!(
            v.iter().map(|m| m.body.as_str()).collect::<Vec<_>>(),
            vec!["Сьогоднішній", "Вчорашній процес"]
        );
    }

    #[test]
    fn empty_message_is_rejected() {
        let c = crate::db::open_memory_for_tests();
        assert!(matches!(
            add_text(&c, D, "   ", &[], 1),
            Err(AppError::Invalid(_))
        ));
    }

    #[test]
    fn list_day_returns_messages_in_time_order() {
        let c = crate::db::open_memory_for_tests();
        add_text(&c, D, "друге", &[], 20).unwrap();
        add_text(&c, D, "перше", &[], 10).unwrap();
        add_text(&c, "2026-11-29", "вчора", &[], 5).unwrap();
        let v: Vec<String> = list_day(&c, D)
            .unwrap()
            .into_iter()
            .map(|m| m.body)
            .collect();
        assert_eq!(v, vec!["перше", "друге"]);
    }

    #[test]
    fn edit_and_delete_work_only_on_existing_messages() {
        let c = crate::db::open_memory_for_tests();
        let m = add_text(&c, D, "було", &[], 1).unwrap();
        assert_eq!(edit(&c, m.id, "стало", 3).unwrap().body, "стало");
        delete(&c, m.id).unwrap();
        assert!(matches!(edit(&c, m.id, "x", 3), Err(AppError::NotFound(_))));
    }

    // Report/title sync edge cases: deletions, explicit renames, escaped Markdown.
    #[test]
    fn deleting_one_entry_and_editing_next_in_report_does_not_rename_wrong_one() {
        let c = crate::db::open_memory_for_tests();
        let a = add_text(&c, D, "А", &[], 1).unwrap();
        let b = add_text(&c, D, "Б", &[], 2).unwrap();
        sync_titles_from_report(&c, D, "- А\n- Б", "- Б2").unwrap();
        assert_eq!(get(&c, a.id).unwrap().body, "А");
        assert_eq!(get(&c, b.id).unwrap().body, "Б");
    }

    #[test]
    fn explicit_rename_renames_task_even_if_it_was_renamed_before() {
        let c = crate::db::open_memory_for_tests();
        let m = add_text(&c, D, "Випічка", &[], 1).unwrap();
        let t = tasks::start_for_message(&c, m.id, 2).unwrap();
        tasks::rename(&c, t.id, "Моя назва").unwrap();
        rename(&c, m.id, "Нова", 3).unwrap();
        assert_eq!(tasks::get(&c, t.id).unwrap().title, "Нова");
    }

    #[test]
    fn report_escapes_do_not_reach_task_title() {
        let c = crate::db::open_memory_for_tests();
        let m = add_text(&c, D, "Випічка_маку", &[], 1).unwrap();
        let t = tasks::start_for_message(&c, m.id, 2).unwrap();
        sync_titles_from_report(&c, D, "- Випічка_маку", "- Випічка\\_маку з маком").unwrap();
        assert_eq!(tasks::get(&c, t.id).unwrap().title, "Випічка_маку з маком");
    }
}
