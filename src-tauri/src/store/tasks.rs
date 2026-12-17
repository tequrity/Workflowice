//! Task timers: "running" / "paused" / "done". Several tasks can run in parallel;
//! each one counts its time from the intervals when it was running.

use crate::tr;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Interval {
    pub start: i64,
    pub end: Option<i64>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: i64,
    pub message_id: Option<i64>,
    /// Timer of a planner event that is "In progress".
    pub event_id: Option<i64>,
    /// An agent's work in a Flow channel.
    pub channel_id: Option<i64>,
    /// What was done (for agent tasks: your requests to the agent that day and the commits).
    pub detail: Option<String>,
    pub title: String,
    pub day: String,
    pub state: String,
    pub created_at: i64,
    pub done_at: Option<i64>,
    pub intervals: Vec<Interval>,
    /// Cancelled, itself or through its chat entry (the state is then "done").
    pub cancelled: bool,
}

impl Task {
    /// Total task time as of `now` (an open interval counts up to `now`).
    pub fn total_ms(&self, now: i64) -> i64 {
        self.intervals
            .iter()
            .map(|i| (i.end.unwrap_or(now) - i.start).max(0))
            .sum()
    }
}

fn load(conn: &Connection, id: i64) -> AppResult<Task> {
    let mut t = conn
        .query_row(
            "SELECT id, message_id, title, day, state, created_at, done_at, event_id, channel_id, detail,
                    cancelled_at IS NOT NULL OR EXISTS (SELECT 1 FROM messages m WHERE m.id = tasks.message_id AND m.cancelled_at IS NOT NULL)
             FROM tasks WHERE id = ?1",
            [id],
            |r| {
                Ok(Task {
                    id: r.get(0)?,
                    message_id: r.get(1)?,
                    event_id: r.get(7)?,
                    channel_id: r.get(8)?,
                    detail: r.get(9)?,
                    title: r.get(2)?,
                    day: r.get(3)?,
                    state: r.get(4)?,
                    created_at: r.get(5)?,
                    done_at: r.get(6)?,
                    intervals: vec![],
                    cancelled: r.get(10)?,
                })
            },
        )
        .optional()?
        .ok_or_else(|| AppError::NotFound(tr!(WhatTask)))?;
    t.intervals = conn
        .prepare(
            "SELECT start_at, end_at FROM task_intervals WHERE task_id = ?1 ORDER BY start_at",
        )?
        .query_map([id], |r| {
            Ok(Interval {
                start: r.get(0)?,
                end: r.get(1)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(t)
}

pub fn get(conn: &Connection, id: i64) -> AppResult<Task> {
    load(conn, id)
}

pub(crate) fn title_from(body: &str) -> String {
    let first = body
        .lines()
        .map(super::plain_line)
        .find(|l| !l.is_empty())
        .unwrap_or_else(|| tr!(DefaultTaskTitle).to_string());
    first.chars().take(200).collect()
}

/// Starts a timer for a chat message. If a task for it already exists, resumes it.
pub fn start_for_message(conn: &Connection, message_id: i64, at: i64) -> AppResult<Task> {
    if let Some(t) = for_message(conn, message_id)? {
        if t.state == "running" {
            return Ok(t);
        }
        // The entry was started from the planner: ▶ in the chat puts its event back to "In progress".
        let t = resume(conn, t.id, at)?;
        sync_event(conn, &t, at)?;
        return Ok(t);
    }
    let (day, body): (String, String) = conn
        .query_row(
            "SELECT day, body FROM messages WHERE id = ?1 AND kind = 'text'",
            [message_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .ok_or_else(|| AppError::NotFound(tr!(WhatMessage)))?;
    let t = create(conn, &title_from(&body), &day, Some(message_id), at)?;
    super::processes::adopt_message_steps(conn, message_id, t.id)?;
    clear_cancelled(conn, t.id)?;
    load(conn, t.id)
}

pub fn create(
    conn: &Connection,
    title: &str,
    day: &str,
    message_id: Option<i64>,
    at: i64,
) -> AppResult<Task> {
    super::validate_day(day)?;
    let title = title.trim();
    if title.is_empty() {
        return Err(AppError::Invalid(tr!(TaskTitleEmpty)));
    }
    conn.execute(
        "INSERT INTO tasks(message_id, title, day, state, created_at) VALUES (?1, ?2, ?3, 'running', ?4)",
        params![message_id, title, day, at],
    )?;
    let id = conn.last_insert_rowid();
    conn.execute(
        "INSERT INTO task_intervals(task_id, start_at) VALUES (?1, ?2)",
        params![id, at],
    )?;
    load(conn, id)
}

fn close_open_interval(conn: &Connection, id: i64, at: i64) -> AppResult<()> {
    conn.execute("UPDATE task_intervals SET end_at = max(start_at, ?2) WHERE task_id = ?1 AND end_at IS NULL", params![id, at])?;
    Ok(())
}

fn transition(conn: &Connection, id: i64, allowed_from: &[&str], to: &str) -> AppResult<Task> {
    let t = load(conn, id)?;
    if !allowed_from.contains(&t.state.as_str()) {
        return Err(AppError::Conflict(tr!(
            TaskBadTransition,
            from = t.state,
            to = to
        )));
    }
    Ok(t)
}

pub fn pause(conn: &Connection, id: i64, at: i64) -> AppResult<Task> {
    transition(conn, id, &["running"], "paused")?;
    close_open_interval(conn, id, at)?;
    conn.execute("UPDATE tasks SET state = 'paused' WHERE id = ?1", [id])?;
    load(conn, id)
}

pub fn resume(conn: &Connection, id: i64, at: i64) -> AppResult<Task> {
    transition(conn, id, &["paused", "done"], "running")?;
    conn.execute(
        "INSERT INTO task_intervals(task_id, start_at) VALUES (?1, ?2)",
        params![id, at],
    )?;
    conn.execute(
        "UPDATE tasks SET state = 'running', done_at = NULL WHERE id = ?1",
        [id],
    )?;
    clear_cancelled(conn, id)?;
    load(conn, id)
}

/// The user took the work up again: it's no longer cancelled.
pub fn clear_cancelled(conn: &Connection, task: i64) -> AppResult<()> {
    conn.execute(
        "UPDATE tasks SET cancelled_at = NULL WHERE id = ?1 AND cancelled_at IS NOT NULL",
        [task],
    )?;
    conn.execute(
        "UPDATE messages SET cancelled_at = NULL
         WHERE cancelled_at IS NOT NULL AND id = (SELECT message_id FROM tasks WHERE id = ?1)",
        [task],
    )?;
    Ok(())
}

pub fn finish(conn: &Connection, id: i64, at: i64) -> AppResult<Task> {
    transition(conn, id, &["running", "paused"], "done")?;
    close_open_interval(conn, id, at)?;
    conn.execute(
        "UPDATE tasks SET state = 'done', done_at = ?2 WHERE id = ?1",
        params![id, at],
    )?;
    load(conn, id)
}

pub fn rename(conn: &Connection, id: i64, title: &str) -> AppResult<Task> {
    let title = title.trim();
    if title.is_empty() {
        return Err(AppError::Invalid(tr!(TaskTitleEmpty)));
    }
    load(conn, id)?;
    conn.execute(
        "UPDATE tasks SET title = ?2 WHERE id = ?1",
        params![id, title],
    )?;
    load(conn, id)
}

pub fn delete(conn: &Connection, id: i64) -> AppResult<()> {
    conn.execute(
        "DELETE FROM process_steps WHERE ref_type = 'task' AND ref_id = ?1",
        [id],
    )?;
    conn.execute("DELETE FROM tasks WHERE id = ?1", [id])?;
    Ok(())
}

/// The channel agent's latest task for the day.
pub fn for_channel(conn: &Connection, channel_id: i64, day: &str) -> AppResult<Option<Task>> {
    let id: Option<i64> = conn
        .query_row(
            "SELECT id FROM tasks WHERE channel_id = ?1 AND day = ?2 ORDER BY id DESC LIMIT 1",
            params![channel_id, day],
            |r| r.get(0),
        )
        .optional()?;
    id.map(|id| load(conn, id)).transpose()
}

/// Agent tasks whose time is currently running.
pub fn running_channel_tasks(conn: &Connection) -> AppResult<Vec<Task>> {
    load_many(
        conn,
        "SELECT id FROM tasks WHERE channel_id IS NOT NULL AND state = 'running' ORDER BY id",
        [],
    )
}

/// A channel agent's task: timer from moment `at`.
pub fn create_for_channel(
    conn: &Connection,
    channel_id: i64,
    title: &str,
    day: &str,
    at: i64,
) -> AppResult<Task> {
    let t = create(conn, title, day, None, at)?;
    conn.execute(
        "UPDATE tasks SET channel_id = ?2 WHERE id = ?1",
        params![t.id, channel_id],
    )?;
    load(conn, t.id)
}

pub fn set_detail(conn: &Connection, id: i64, detail: Option<&str>) -> AppResult<()> {
    conn.execute(
        "UPDATE tasks SET detail = ?2 WHERE id = ?1",
        params![id, detail],
    )?;
    Ok(())
}

/// Channel deleted: tasks keep their time but belong to no one; a running timer is stopped.
pub fn unlink_channel(conn: &Connection, channel_id: i64, at: i64) -> AppResult<()> {
    for t in load_many(
        conn,
        "SELECT id FROM tasks WHERE channel_id = ?1 AND state = 'running'",
        [channel_id],
    )? {
        pause(conn, t.id, at)?;
    }
    conn.execute(
        "UPDATE tasks SET channel_id = NULL WHERE channel_id = ?1",
        [channel_id],
    )?;
    Ok(())
}

pub fn for_event(conn: &Connection, event_id: i64) -> AppResult<Option<Task>> {
    let id: Option<i64> = conn
        .query_row(
            "SELECT id FROM tasks WHERE event_id = ?1 ORDER BY id DESC LIMIT 1",
            [event_id],
            |r| r.get(0),
        )
        .optional()?;
    id.map(|id| load(conn, id)).transpose()
}

/// A timer action in the chat also changes its event's state: running → "In progress", paused → "Planned", done →
/// "Done".
pub fn sync_event(conn: &Connection, t: &Task, now: i64) -> AppResult<()> {
    let Some(e) = t.event_id else { return Ok(()) };
    let status = match t.state.as_str() {
        "running" => "in_progress",
        "paused" => "planned",
        _ if t.cancelled => "missed",
        _ => "done",
    };
    conn.execute(
        "UPDATE events SET status = ?2, updated_at = ?3 WHERE id = ?1 AND status != ?2",
        params![e, status, now],
    )?;
    if status != "planned" {
        conn.execute(
            "UPDATE event_reminders SET fired = 1 WHERE event_id = ?1",
            [e],
        )?;
    }
    Ok(())
}

pub fn for_message(conn: &Connection, message_id: i64) -> AppResult<Option<Task>> {
    let id: Option<i64> = conn
        .query_row(
            "SELECT id FROM tasks WHERE message_id = ?1 ORDER BY id DESC LIMIT 1",
            [message_id],
            |r| r.get(0),
        )
        .optional()?;
    id.map(|id| load(conn, id)).transpose()
}

fn load_many(conn: &Connection, sql: &str, p: impl rusqlite::Params) -> AppResult<Vec<Task>> {
    let ids: Vec<i64> = conn
        .prepare(sql)?
        .query_map(p, |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    ids.into_iter().map(|id| load(conn, id)).collect()
}

/// A long-running task: remind "running for N hours already".
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LongTask {
    pub id: i64,
    pub title: String,
    pub day: String,
    pub total_ms: i64,
    /// How many multiples of `limit` have accrued (1 = the first reminder).
    pub times: i64,
}

/// The user's (not agents') tasks that are running and have accrued another `limit_ms` of total time since the last
/// reminder. Returns them and records it so the same span is not reminded again (even after a restart).
pub fn take_long(conn: &Connection, now: i64, limit_ms: i64) -> AppResult<Vec<LongTask>> {
    if limit_ms <= 0 {
        return Ok(vec![]);
    }
    let running = load_many(
        conn,
        "SELECT id FROM tasks WHERE state = 'running' AND channel_id IS NULL ORDER BY id",
        [],
    )?;
    let mut out = vec![];
    for t in running {
        let times = t.total_ms(now) / limit_ms;
        let done: i64 = conn.query_row(
            "SELECT long_reminded FROM tasks WHERE id = ?1",
            [t.id],
            |r| r.get(0),
        )?;
        if times > done {
            conn.execute(
                "UPDATE tasks SET long_reminded = ?2 WHERE id = ?1",
                params![t.id, times],
            )?;
            out.push(LongTask {
                id: t.id,
                title: t.title.clone(),
                day: t.day.clone(),
                total_ms: t.total_ms(now),
                times,
            });
        }
    }
    Ok(out)
}

/// The user's (not agents') tasks whose time is running — we ask about them before the app quits.
pub fn running_person(conn: &Connection) -> AppResult<Vec<Task>> {
    load_many(
        conn,
        "SELECT id FROM tasks WHERE state = 'running' AND channel_id IS NULL ORDER BY created_at",
        [],
    )
}

/// Unfinished tasks — for the active tasks panel above the input field.
pub fn active(conn: &Connection) -> AppResult<Vec<Task>> {
    load_many(
        conn,
        "SELECT id FROM tasks WHERE state IN ('running','paused') ORDER BY created_at",
        [],
    )
}

/// Tasks relevant to a day: created that day or with working time within the day [from, to).
pub fn for_range(conn: &Connection, from_ms: i64, to_ms: i64) -> AppResult<Vec<Task>> {
    load_many(
        conn,
        "SELECT DISTINCT t.id FROM tasks t LEFT JOIN task_intervals i ON i.task_id = t.id
         WHERE (t.created_at >= ?1 AND t.created_at < ?2)
            OR (i.start_at < ?2 AND coalesce(i.end_at, 9223372036854775807) > ?1)
         ORDER BY t.created_at",
        params![from_ms, to_ms],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    const D: &str = "2026-11-30";
    const MIN: i64 = 60_000;

    fn conn_with_task() -> (Connection, Task) {
        let c = crate::db::open_memory_for_tests();
        let t = create(&c, "Pie for the bakery", D, None, 0).unwrap();
        (c, t)
    }

    #[test]
    fn long_task_is_reminded_once_per_period_of_work() {
        let (c, t) = conn_with_task();
        let h = 60 * MIN;
        assert!(
            take_long(&c, 2 * h - MIN, 2 * h).unwrap().is_empty(),
            "not 2 hours yet"
        );
        let first = take_long(&c, 2 * h, 2 * h).unwrap();
        assert_eq!(
            first
                .iter()
                .map(|l| (l.id, l.times, l.total_ms))
                .collect::<Vec<_>>(),
            vec![(t.id, 1, 2 * h)]
        );
        assert!(
            take_long(&c, 3 * h, 2 * h).unwrap().is_empty(),
            "the same span is not repeated"
        );
        assert_eq!(
            take_long(&c, 4 * h, 2 * h).unwrap()[0].times,
            2,
            "another 2 hours — remind again"
        );
    }

    #[test]
    fn long_reminder_counts_only_working_time_and_skips_paused_done_agents() {
        let (c, t) = conn_with_task();
        let h = 60 * MIN;
        pause(&c, t.id, h).unwrap();
        assert!(
            take_long(&c, 5 * h, 2 * h).unwrap().is_empty(),
            "no reminder while paused"
        );
        resume(&c, t.id, 5 * h).unwrap();
        assert!(
            take_long(&c, 6 * h - MIN, 2 * h).unwrap().is_empty(),
            "the pause doesn't count: worked less than 2 h"
        );
        assert_eq!(take_long(&c, 6 * h, 2 * h).unwrap().len(), 1);
        finish(&c, t.id, 9 * h).unwrap();
        create_for_channel(&c, 7, "Сайт · Claude", D, 0).unwrap();
        assert!(
            take_long(&c, 10 * h, 2 * h).unwrap().is_empty(),
            "done tasks and agent tasks get no reminders"
        );
        assert!(take_long(&c, 10 * h, 0).unwrap().is_empty(), "0 means off");
    }

    #[test]
    fn pause_and_resume_count_only_running_time() {
        let (c, t) = conn_with_task();
        pause(&c, t.id, 10 * MIN).unwrap();
        resume(&c, t.id, 30 * MIN).unwrap();
        let t = finish(&c, t.id, 35 * MIN).unwrap();
        assert_eq!(t.total_ms(99 * MIN), 15 * MIN);
        assert_eq!(t.state, "done");
    }

    #[test]
    fn running_task_counts_until_now() {
        let (_c, t) = conn_with_task();
        assert_eq!(t.total_ms(7 * MIN), 7 * MIN);
    }

    #[test]
    fn parallel_tasks_each_count_full_time() {
        let c = crate::db::open_memory_for_tests();
        let a = create(&c, "A", D, None, 0).unwrap();
        let b = create(&c, "B", D, None, 0).unwrap();
        let a = finish(&c, a.id, 60 * MIN).unwrap();
        let b = finish(&c, b.id, 60 * MIN).unwrap();
        assert_eq!(a.total_ms(0) + b.total_ms(0), 120 * MIN);
    }

    #[test]
    fn forbidden_transitions_are_rejected() {
        let (c, t) = conn_with_task();
        assert!(
            matches!(resume(&c, t.id, 1), Err(AppError::Conflict(_))),
            "running → running"
        );
        pause(&c, t.id, 2).unwrap();
        assert!(
            matches!(pause(&c, t.id, 3), Err(AppError::Conflict(_))),
            "paused → paused"
        );
        finish(&c, t.id, 4).unwrap();
        assert!(
            matches!(finish(&c, t.id, 5), Err(AppError::Conflict(_))),
            "done → done"
        );
        assert!(
            matches!(pause(&c, t.id, 6), Err(AppError::Conflict(_))),
            "done → paused"
        );
        assert_eq!(
            resume(&c, t.id, 7).unwrap().state,
            "running",
            "done → running is allowed (back to work)"
        );
    }

    #[test]
    fn start_for_message_uses_first_line_and_resumes_existing() {
        let c = crate::db::open_memory_for_tests();
        let m = crate::store::messages::add_text(&c, D, "\nCheck the recipes\ndetails", &[], 0)
            .unwrap();
        let t = start_for_message(&c, m.id, 0).unwrap();
        assert_eq!(t.title, "Check the recipes");
        pause(&c, t.id, MIN).unwrap();
        let again = start_for_message(&c, m.id, 2 * MIN).unwrap();
        assert_eq!((again.id, again.state.as_str()), (t.id, "running"));
    }

    #[test]
    fn active_lists_only_unfinished() {
        let c = crate::db::open_memory_for_tests();
        let a = create(&c, "A", D, None, 0).unwrap();
        create(&c, "B", D, None, 0).unwrap();
        finish(&c, a.id, 1).unwrap();
        let titles: Vec<String> = active(&c).unwrap().into_iter().map(|t| t.title).collect();
        assert_eq!(titles, vec!["B"]);
    }

    #[test]
    fn missing_task_is_not_found() {
        let c = crate::db::open_memory_for_tests();
        assert!(matches!(pause(&c, 42, 0), Err(AppError::NotFound(_))));
    }
}
