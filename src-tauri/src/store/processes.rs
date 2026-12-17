//! "Processes": steps of carrying out a task or event, with notes; they go into the report details. Steps form a tree:
//! a step with steps is a subtopic. All nodes carry the root `ref` (entry, task, event), `parent_id` is the parent step
//! (empty for the top level), `position` is the order among siblings.

use crate::tr;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub id: i64,
    pub ref_type: String,
    pub ref_id: i64,
    /// Parent step; `None` for a top-level step.
    pub parent_id: Option<i64>,
    pub position: i64,
    pub title: String,
    pub body: String,
    pub created_at: i64,
    pub updated_at: i64,
    /// Expanded in the report: `Some(true)` shows the description and all sub-items; otherwise only the title.
    pub report_open: Option<bool>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub ref_type: String,
    pub ref_id: i64,
    pub title: String,
    pub day: String,
    pub state: String,
    pub steps: i64,
    /// The chat entry the process comes from (its first line is the title): used for renaming.
    pub message_id: Option<i64>,
    /// The entry's first line as is (with formatting, untruncated) — so renaming doesn't mangle it.
    pub edit_title: Option<String>,
    /// The entry's mark (display only, not included in the report).
    pub mark: String,
    pub cancelled: bool,
}

fn check_ref(conn: &Connection, ref_type: &str, ref_id: i64) -> AppResult<()> {
    let table = match ref_type {
        "task" => "tasks",
        "event" => "events",
        "message" => "messages",
        _ => return Err(AppError::Invalid(tr!(UnknownType, ref_type = ref_type))),
    };
    let found: Option<i64> = conn
        .query_row(
            &format!("SELECT id FROM {table} WHERE id = ?1"),
            [ref_id],
            |r| r.get(0),
        )
        .optional()?;
    found
        .map(|_| ())
        .ok_or_else(|| AppError::NotFound(tr!(WhatRecordTaskEvent)))
}

fn row(r: &rusqlite::Row) -> rusqlite::Result<Step> {
    Ok(Step {
        id: r.get(0)?,
        ref_type: r.get(1)?,
        ref_id: r.get(2)?,
        position: r.get(3)?,
        title: r.get(4)?,
        body: r.get(5)?,
        created_at: r.get(6)?,
        updated_at: r.get(7)?,
        parent_id: r.get(8)?,
        report_open: r.get(9)?,
    })
}
const COLS: &str =
    "id, ref_type, ref_id, position, title, body, created_at, updated_at, parent_id, report_open";

/// Expand or collapse a sub-item in the report; `None` means the default.
pub fn set_report_open(conn: &Connection, id: i64, open: Option<bool>) -> AppResult<()> {
    let n = conn.execute(
        "UPDATE process_steps SET report_open = ?2 WHERE id = ?1",
        params![id, open],
    )?;
    if n == 0 {
        return Err(AppError::NotFound(tr!(WhatStep)));
    }
    Ok(())
}

pub fn list(conn: &Connection, ref_type: &str, ref_id: i64) -> AppResult<Vec<Step>> {
    let v = conn
        .prepare(&format!("SELECT {COLS} FROM process_steps WHERE ref_type = ?1 AND ref_id = ?2 ORDER BY position, id"))?
        .query_map(params![ref_type, ref_id], row)?
        .collect::<Result<_, _>>()?;
    Ok(v)
}

fn get(conn: &Connection, id: i64) -> AppResult<Step> {
    conn.query_row(
        &format!("SELECT {COLS} FROM process_steps WHERE id = ?1"),
        [id],
        row,
    )
    .optional()?
    .ok_or_else(|| AppError::NotFound(tr!(WhatStep)))
}

/// A new step at the end of the top-level steps (`parent` empty) or under step `parent` of the same process.
pub fn add(
    conn: &Connection,
    ref_type: &str,
    ref_id: i64,
    parent: Option<i64>,
    title: &str,
    body: &str,
    now: i64,
) -> AppResult<Vec<Step>> {
    check_ref(conn, ref_type, ref_id)?;
    if let Some(p) = parent {
        let ps = get(conn, p)?;
        if ps.ref_type != ref_type || ps.ref_id != ref_id {
            return Err(AppError::Invalid(tr!(SubtopicOtherProcess)));
        }
    }
    let title = title.trim();
    if title.is_empty() {
        return Err(AppError::Invalid(tr!(StepTitleRequired)));
    }
    let pos: i64 = conn.query_row(
        "SELECT coalesce(max(position), -1) + 1 FROM process_steps WHERE ref_type = ?1 AND ref_id = ?2 AND parent_id IS ?3",
        params![ref_type, ref_id, parent],
        |r| r.get(0),
    )?;
    conn.execute(
        "INSERT INTO process_steps(ref_type, ref_id, parent_id, position, title, body, created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?7)",
        params![ref_type, ref_id, parent, pos, title, body.trim(), now],
    )?;
    list(conn, ref_type, ref_id)
}

pub fn update(
    conn: &Connection,
    id: i64,
    title: &str,
    body: &str,
    now: i64,
) -> AppResult<Vec<Step>> {
    let s = get(conn, id)?;
    let title = title.trim();
    if title.is_empty() {
        return Err(AppError::Invalid(tr!(StepTitleRequired)));
    }
    conn.execute(
        "UPDATE process_steps SET title = ?2, body = ?3, updated_at = ?4 WHERE id = ?1",
        params![id, title, body.trim(), now],
    )?;
    list(conn, &s.ref_type, s.ref_id)
}

/// Delete a step together with its whole branch (a subtopic without its details makes no sense).
pub fn delete(conn: &Connection, id: i64) -> AppResult<Vec<Step>> {
    let s = get(conn, id)?;
    conn.execute(
        "WITH RECURSIVE sub(id) AS (SELECT ?1 UNION ALL SELECT p.id FROM process_steps p JOIN sub ON p.parent_id = sub.id)
         DELETE FROM process_steps WHERE id IN (SELECT id FROM sub)",
        [id],
    )?;
    list(conn, &s.ref_type, s.ref_id)
}

/// How many steps are in the branch under a step (excluding itself) — for the delete confirmation.
pub fn descendants(conn: &Connection, id: i64) -> AppResult<i64> {
    Ok(conn.query_row(
        "WITH RECURSIVE sub(id) AS (SELECT id FROM process_steps WHERE parent_id = ?1
           UNION ALL SELECT p.id FROM process_steps p JOIN sub ON p.parent_id = sub.id)
         SELECT count(*) FROM sub",
        [id],
        |r| r.get(0),
    )?)
}

/// Move a step up (`-1`) or down (`+1`) among its siblings (same parent).
pub fn move_step(conn: &Connection, id: i64, delta: i64) -> AppResult<Vec<Step>> {
    let s = get(conn, id)?;
    let mut steps: Vec<Step> = list(conn, &s.ref_type, s.ref_id)?
        .into_iter()
        .filter(|x| x.parent_id == s.parent_id)
        .collect();
    let i = steps.iter().position(|x| x.id == id).unwrap_or(0) as i64;
    let j = i + delta.signum();
    if j >= 0 && (j as usize) < steps.len() {
        steps.swap(i as usize, j as usize);
        for (pos, st) in steps.iter().enumerate() {
            conn.execute(
                "UPDATE process_steps SET position = ?2 WHERE id = ?1",
                params![st.id, pos as i64],
            )?;
        }
    }
    list(conn, &s.ref_type, s.ref_id)
}

/// Where a chat entry's steps belong: to its task if time was tracked on the entry, otherwise to the entry itself.
/// One rule for the chat, the "Processes" tab and the report — otherwise steps get "lost" when a timer starts.
pub fn entry_ref(conn: &Connection, message_id: i64) -> AppResult<(&'static str, i64)> {
    let task: Option<i64> = conn
        .query_row(
            "SELECT id FROM tasks WHERE message_id = ?1 ORDER BY id DESC LIMIT 1",
            [message_id],
            |r| r.get(0),
        )
        .optional()?;
    Ok(match task {
        Some(t) => ("task", t),
        None => ("message", message_id),
    })
}

/// Moves an entry's steps to its new task (after the task's existing steps), keeping order and tree:
/// only top-level positions shift; nested steps stay under their parents.
pub fn adopt_message_steps(conn: &Connection, message_id: i64, task_id: i64) -> AppResult<()> {
    let base: i64 = conn.query_row(
        "SELECT coalesce(max(position), -1) + 1 FROM process_steps WHERE ref_type = 'task' AND ref_id = ?1 AND parent_id IS NULL",
        [task_id],
        |r| r.get(0),
    )?;
    let steps = list(conn, "message", message_id)?;
    let mut top = 0;
    for s in &steps {
        let pos = if s.parent_id.is_none() {
            top += 1;
            base + top - 1
        } else {
            s.position
        };
        conn.execute(
            "UPDATE process_steps SET ref_type = 'task', ref_id = ?2, position = ?3 WHERE id = ?1",
            params![s.id, task_id, pos],
        )?;
    }
    Ok(())
}

/// A step written in the chat while a process is selected: the first line is the title, the rest and attachments are
/// the note.
#[allow(clippy::too_many_arguments)]
pub fn add_from_chat(
    conn: &Connection,
    ref_type: &str,
    ref_id: i64,
    parent: Option<i64>,
    text: &str,
    attachment_ids: &[String],
    now: i64,
) -> AppResult<Vec<Step>> {
    // An entry whose timer was just started hands its steps to the task: a step sent "to the entry" at the same
    // moment must land there too instead of getting lost.
    let (ref_type, ref_id) = if ref_type == "message" {
        entry_ref(conn, ref_id)?
    } else {
        (ref_type, ref_id)
    };
    if text.chars().count() > super::MAX_TEXT {
        return Err(AppError::Invalid(tr!(MessageTooLong)));
    }
    let atts = attachment_ids
        .iter()
        .map(|id| super::attachments::get(conn, id))
        .collect::<AppResult<Vec<_>>>()?;
    let text = text.trim();
    let (mut title, mut body) = match text.split_once('\n') {
        Some((first, rest)) => (first.trim().to_string(), rest.trim().to_string()),
        None => (text.to_string(), String::new()),
    };
    let links: Vec<String> = atts.iter().map(super::reports::attachment_link).collect();
    if title.is_empty() {
        let Some(first) = links.first() else {
            return Err(AppError::Invalid(tr!(EmptyMessage)));
        };
        title = first.clone();
        body = links[1..].join("\n");
    } else if !links.is_empty() {
        body = [body, links.join("\n")]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
    }
    // The parent step may have moved with the tree to the task (the timer was just started) — then use its new
    // location.
    let parent_step = parent.map(|p| get(conn, p)).transpose()?;
    let (ref_type, ref_id) = match &parent_step {
        Some(ps) => (ps.ref_type.as_str(), ps.ref_id),
        None => (ref_type, ref_id),
    };
    add(conn, ref_type, ref_id, parent, &title, &body, now)
}

/// Entry title for the process list: the first non-empty line of text.
pub fn entry_title(body: &str) -> String {
    let line = body
        .lines()
        .map(super::plain_line)
        .find(|l| !l.is_empty())
        .unwrap_or_default();
    let mut t: String = line.chars().take(120).collect();
    let line = line.as_str();
    if line.chars().count() > 120 {
        t.push('…');
    }
    t
}

/// Report entries (chat messages), tasks and events in a date range: everything a process can be added to. An entry
/// with tracked time is shown as a task (with the task's steps).
pub fn items(conn: &Connection, from_day: &str, to_day: &str) -> AppResult<Vec<Item>> {
    let sql = "
        SELECT 'task', t.id, t.title, t.day, t.state,
               (SELECT count(*) FROM process_steps s WHERE s.ref_type = 'task' AND s.ref_id = t.id), t.created_at, t.message_id,
               (SELECT body FROM messages WHERE id = t.message_id),
               coalesce((SELECT mark FROM messages WHERE id = t.message_id), ''),
               t.cancelled_at IS NOT NULL OR EXISTS (SELECT 1 FROM messages m WHERE m.id = t.message_id AND m.cancelled_at IS NOT NULL)
        FROM tasks t WHERE t.day BETWEEN ?1 AND ?2
        UNION ALL
        SELECT 'event', e.id, e.title, e.day, e.status,
               (SELECT count(*) FROM process_steps s WHERE s.ref_type = 'event' AND s.ref_id = e.id), e.start_at, NULL, NULL, '', 0
        FROM events e WHERE e.day BETWEEN ?1 AND ?2
        UNION ALL
        SELECT 'message', m.id, m.body, m.day, 'note',
               (SELECT count(*) FROM process_steps s WHERE s.ref_type = 'message' AND s.ref_id = m.id), m.created_at, m.id, m.body, m.mark, m.cancelled_at IS NOT NULL
        FROM messages m
        WHERE m.kind = 'text' AND m.day BETWEEN ?1 AND ?2 AND trim(m.body) <> ''
          AND NOT EXISTS (SELECT 1 FROM tasks t WHERE t.message_id = m.id)
        ORDER BY 4 DESC, 7 DESC";
    let v = conn
        .prepare(sql)?
        .query_map(params![from_day, to_day], |r| {
            let ref_type: String = r.get(0)?;
            let title: String = r.get(2)?;
            let title = if ref_type == "message" {
                entry_title(&title)
            } else {
                title
            };
            Ok(Item {
                ref_type,
                ref_id: r.get(1)?,
                title,
                day: r.get(3)?,
                state: r.get(4)?,
                steps: r.get(5)?,
                message_id: r.get(7)?,
                edit_title: r
                    .get::<_, Option<String>>(8)?
                    .map(|b| b.split('\n').next().unwrap_or("").trim().to_string()),
                mark: r.get(9)?,
                cancelled: r.get(10)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::tasks;

    fn setup() -> (Connection, i64) {
        let c = crate::db::open_memory_for_tests();
        let t = tasks::create(&c, "Birthday cake", "2026-11-30", None, 0).unwrap();
        (c, t.id)
    }

    #[test]
    fn steps_are_added_in_order_and_can_be_moved() {
        let (c, id) = setup();
        add(&c, "task", id, None, "Collect recipes", "", 1).unwrap();
        add(&c, "task", id, None, "Bake", "with poppy", 2).unwrap();
        let v = add(&c, "task", id, None, "Open the shop", "", 3).unwrap();
        let moved = move_step(&c, v[2].id, -1).unwrap();
        let titles: Vec<&str> = moved.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(titles, vec!["Collect recipes", "Open the shop", "Bake"]);
        assert_eq!(
            move_step(&c, moved[0].id, -1).unwrap()[0].title,
            "Collect recipes",
            "nowhere to go above the first"
        );
    }

    #[test]
    fn items_carry_entry_mark_for_tasks_and_notes() {
        let c = crate::db::open_memory_for_tests();
        let note = crate::store::messages::add_text(&c, "2026-11-30", "Нотатка", &[], 1).unwrap();
        let timed =
            crate::store::messages::add_text(&c, "2026-11-30", "З таймером", &[], 2).unwrap();
        tasks::start_for_message(&c, timed.id, 3).unwrap();
        crate::store::messages::set_mark(&c, note.id, "⭐").unwrap();
        crate::store::messages::set_mark(&c, timed.id, "🔥").unwrap();
        let v = items(&c, "2026-11-30", "2026-11-30").unwrap();
        let mark = |title: &str| v.iter().find(|i| i.title == title).unwrap().mark.clone();
        assert_eq!(mark("Нотатка"), "⭐");
        assert_eq!(mark("З таймером"), "🔥");
    }

    #[test]
    fn update_and_delete_step() {
        let (c, id) = setup();
        let v = add(&c, "task", id, None, "Крок", "", 1).unwrap();
        assert_eq!(
            update(&c, v[0].id, "Крок 1", "нотатка", 2).unwrap()[0].body,
            "нотатка"
        );
        assert!(delete(&c, v[0].id).unwrap().is_empty());
    }

    #[test]
    fn unknown_reference_is_rejected() {
        let (c, _) = setup();
        assert!(matches!(
            add(&c, "task", 999, None, "x", "", 1),
            Err(AppError::NotFound(_))
        ));
        assert!(matches!(
            add(&c, "note", 1, None, "x", "", 1),
            Err(AppError::Invalid(_))
        ));
    }

    #[test]
    fn items_include_tasks_and_events_with_step_counts() {
        let (c, id) = setup();
        add(&c, "task", id, None, "Крок", "", 1).unwrap();
        let v = items(&c, "2026-11-01", "2026-11-30").unwrap();
        assert_eq!(v.len(), 1);
        assert_eq!((v[0].ref_type.as_str(), v[0].steps), ("task", 1));
    }

    #[test]
    fn every_report_entry_can_have_steps_and_timed_entries_stay_tasks() {
        let c = crate::db::open_memory_for_tests();
        let plain = crate::store::messages::add_text(
            &c,
            "2026-11-30",
            "Baking with poppy\ndetails",
            &[],
            1,
        )
        .unwrap();
        let timed =
            crate::store::messages::add_text(&c, "2026-11-30", "Recipe for a guest", &[], 2)
                .unwrap();
        crate::store::tasks::start_for_message(&c, timed.id, 3).unwrap();
        add(
            &c,
            "message",
            plain.id,
            None,
            "Knead the dough",
            "from rye flour",
            4,
        )
        .unwrap();
        let v = items(&c, "2026-11-30", "2026-11-30").unwrap();
        let entry = v.iter().find(|i| i.ref_type == "message").unwrap();
        assert_eq!(
            (entry.ref_id, entry.title.as_str(), entry.steps),
            (plain.id, "Baking with poppy", 1)
        );
        assert!(
            !v.iter()
                .any(|i| i.ref_type == "message" && i.ref_id == timed.id),
            "an entry with a timer appears only as a task"
        );
        assert!(v.iter().any(|i| i.ref_type == "task"));
    }

    #[test]
    fn steps_for_missing_entry_are_rejected() {
        let c = crate::db::open_memory_for_tests();
        assert!(add(&c, "message", 999, None, "крок", "", 0).is_err());
        assert!(add(&c, "unknown", 1, None, "крок", "", 0).is_err());
    }

    #[test]
    fn long_entry_title_is_shortened_to_first_line() {
        assert_eq!(entry_title("\n  перший  \nдругий"), "перший");
        assert_eq!(entry_title(&"я".repeat(130)).chars().count(), 121);
    }

    #[test]
    fn chat_step_with_attachments_puts_links_in_note() {
        let (c, id) = setup();
        crate::store::attachments::insert(
            &c,
            crate::store::attachments::NewAttachment {
                id: "f1",
                day: "2026-11-30",
                name: "recipe.pdf",
                mime: "application/pdf",
                size: 9,
                kind: "file",
                url: None,
            },
        )
        .unwrap();
        let v = add_from_chat(&c, "task", id, None, "Sign the recipe", &["f1".into()], 1).unwrap();
        assert_eq!(
            (v[0].title.as_str(), v[0].body.as_str()),
            ("Sign the recipe", "[recipe.pdf](att:f1)")
        );
        let v = add_from_chat(&c, "task", id, None, "  ", &["f1".into()], 2).unwrap();
        assert_eq!(
            v[1].title, "[recipe.pdf](att:f1)",
            "only a file — it becomes the step title"
        );
        assert!(matches!(
            add_from_chat(&c, "task", id, None, " ", &[], 3),
            Err(AppError::Invalid(_))
        ));
    }

    // A step sent to an entry right after its timer starts lands on the task.
    #[test]
    fn chat_step_to_entry_lands_on_its_task_after_timer_start() {
        let c = crate::db::open_memory_for_tests();
        let m = crate::store::messages::add_text(&c, "2026-11-30", "Baking", &[], 1).unwrap();
        let t = tasks::start_for_message(&c, m.id, 2).unwrap();
        add_from_chat(&c, "message", m.id, None, "Крок", &[], 3).unwrap();
        assert_eq!(list(&c, "task", t.id).unwrap().len(), 1);
    }

    // Subtopics: a tree of steps.
    fn by_title(v: &[Step], t: &str) -> i64 {
        v.iter().find(|s| s.title == t).unwrap().id
    }

    fn titles(v: &[Step], parent: Option<i64>) -> Vec<String> {
        v.iter()
            .filter(|s| s.parent_id == parent)
            .map(|s| s.title.clone())
            .collect()
    }

    #[test]
    fn step_can_have_its_own_steps_at_any_depth() {
        let (c, id) = setup();
        let v = add(&c, "task", id, None, "ran out of flour", "", 1).unwrap();
        let srv = v[0].id;
        add(&c, "task", id, Some(srv), "empty sack", "", 2).unwrap();
        let v = add(&c, "task", id, Some(srv), "shopping plan", "", 3).unwrap();
        let steps_id = v.iter().find(|s| s.title == "shopping plan").unwrap().id;
        let v = add(&c, "task", id, Some(steps_id), "fairy tale recipe", "", 4).unwrap();
        assert_eq!(titles(&v, None), vec!["ran out of flour"]);
        assert_eq!(titles(&v, Some(srv)), vec!["empty sack", "shopping plan"]);
        assert_eq!(titles(&v, Some(steps_id)), vec!["fairy tale recipe"]);
        assert_eq!(descendants(&c, srv).unwrap(), 3);
    }

    #[test]
    fn parent_from_another_process_is_refused() {
        let (c, id) = setup();
        let other = tasks::create(&c, "Інша", "2026-11-30", None, 0).unwrap();
        let p = add(&c, "task", other.id, None, "чужий", "", 1).unwrap()[0].id;
        assert!(matches!(
            add(&c, "task", id, Some(p), "x", "", 2),
            Err(AppError::Invalid(_))
        ));
        assert!(matches!(
            add(&c, "task", id, Some(9999), "x", "", 2),
            Err(AppError::NotFound(_))
        ));
    }

    #[test]
    fn deleting_a_subtopic_removes_its_whole_branch_only() {
        let (c, id) = setup();
        let a = add(&c, "task", id, None, "A", "", 1).unwrap()[0].id;
        add(&c, "task", id, None, "B", "", 2).unwrap();
        let a1 = by_title(&add(&c, "task", id, Some(a), "A1", "", 3).unwrap(), "A1");
        add(&c, "task", id, Some(a1), "A1a", "", 4).unwrap();
        let v = delete(&c, a).unwrap();
        assert_eq!(
            v.iter().map(|s| s.title.as_str()).collect::<Vec<_>>(),
            vec!["B"]
        );
    }

    #[test]
    fn moving_a_step_swaps_only_with_siblings() {
        let (c, id) = setup();
        let a = add(&c, "task", id, None, "A", "", 1).unwrap()[0].id;
        add(&c, "task", id, Some(a), "A1", "", 2).unwrap();
        let a2 = by_title(&add(&c, "task", id, Some(a), "A2", "", 3).unwrap(), "A2");
        add(&c, "task", id, None, "B", "", 4).unwrap();
        let v = move_step(&c, a2, -1).unwrap();
        assert_eq!(titles(&v, Some(a)), vec!["A2", "A1"]);
        assert_eq!(
            titles(&v, None),
            vec!["A", "B"],
            "the top level is untouched"
        );
        let v = move_step(&c, a2, -1).unwrap();
        assert_eq!(
            titles(&v, Some(a)),
            vec!["A2", "A1"],
            "nowhere to go above the first"
        );
    }

    #[test]
    fn subtopic_tree_follows_entry_to_its_task_when_timer_starts() {
        let c = crate::db::open_memory_for_tests();
        let m =
            crate::store::messages::add_text(&c, "2026-11-30", "Saturday fair", &[], 1).unwrap();
        let srv =
            add_from_chat(&c, "message", m.id, None, "ran out of flour", &[], 2).unwrap()[0].id;
        add_from_chat(&c, "message", m.id, Some(srv), "empty sack", &[], 3).unwrap();
        let t = tasks::start_for_message(&c, m.id, 4).unwrap();
        // The subtopic was picked before the timer started — the detail still lands in the task's tree.
        add_from_chat(&c, "message", m.id, Some(srv), "counted the sacks", &[], 5).unwrap();
        let v = list(&c, "task", t.id).unwrap();
        assert_eq!(titles(&v, None), vec!["ran out of flour"]);
        assert_eq!(
            titles(&v, Some(srv)),
            vec!["empty sack", "counted the sacks"]
        );
        assert!(list(&c, "message", m.id).unwrap().is_empty());
    }

    #[test]
    fn items_carry_raw_first_line_for_editing() {
        let c = crate::db::open_memory_for_tests();
        let long = format!("**{}**", "я".repeat(130));
        crate::store::messages::add_text(&c, "2026-11-30", &format!("{long}\ndetails"), &[], 1)
            .unwrap();
        let v = items(&c, "2026-11-30", "2026-11-30").unwrap();
        assert_eq!(v[0].edit_title.as_deref(), Some(long.as_str()));
    }
}
