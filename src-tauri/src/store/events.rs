//! Planner: events and countdowns, reminders (several per event), completion state and comments.

use crate::tr;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use crate::error::{AppError, AppResult};

pub const STATUSES: [&str; 4] = ["planned", "in_progress", "done", "missed"];
/// The earliest reminder is 8 weeks before the event.
pub const MAX_OFFSET_MIN: i64 = 8 * 7 * 24 * 60;
pub const MIN: i64 = 60_000;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Reminder {
    pub id: i64,
    pub offset_min: i64,
    pub fire_at: i64,
    pub fired: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Comment {
    pub id: i64,
    pub event_id: i64,
    pub body: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub id: i64,
    pub title: String,
    pub kind: String,
    pub start_at: i64,
    pub day: String,
    pub status: String,
    pub created_at: i64,
    pub updated_at: i64,
    /// Recurring event: series, rule and last day.
    pub series_id: Option<i64>,
    pub repeat: Option<String>,
    pub repeat_until: Option<String>,
    /// The event was created from a note: the reminder offers to open it.
    pub note_id: Option<String>,
    pub reminders: Vec<Reminder>,
    pub comments: Vec<Comment>,
    /// "In progress" timer: accumulated time and the start of the current segment, if running.
    pub timer: Option<Timer>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Timer {
    pub task_id: i64,
    pub state: String,
    /// Time of closed segments.
    pub done_ms: i64,
    /// The current segment has been running since this moment.
    pub since: Option<i64>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DueReminder {
    pub reminder_id: i64,
    pub event_id: i64,
    pub title: String,
    pub kind: String,
    pub start_at: i64,
    pub offset_min: i64,
    pub note_id: Option<String>,
}

pub(super) fn validate_title(title: &str) -> AppResult<String> {
    let t = title.trim();
    if t.is_empty() {
        return Err(AppError::Invalid(tr!(EventTitleRequired)));
    }
    Ok(t.chars().take(500).collect())
}

pub(super) fn validate_offsets(offsets: &[i64]) -> AppResult<Vec<i64>> {
    let mut v: Vec<i64> = offsets.to_vec();
    if v.iter().any(|o| *o < 0 || *o > MAX_OFFSET_MIN) {
        return Err(AppError::Invalid(tr!(ReminderRange)));
    }
    v.sort_unstable();
    v.dedup();
    Ok(v)
}

pub fn get(conn: &Connection, id: i64) -> AppResult<Event> {
    let mut e = conn
        .query_row(
            "SELECT e.id, e.title, e.kind, e.start_at, e.day, e.status, e.created_at, e.updated_at, e.series_id, s.rule, s.until_day, e.note_id
             FROM events e LEFT JOIN event_series s ON s.id = e.series_id WHERE e.id = ?1",
            [id],
            |r| {
                Ok(Event {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    kind: r.get(2)?,
                    start_at: r.get(3)?,
                    day: r.get(4)?,
                    status: r.get(5)?,
                    created_at: r.get(6)?,
                    updated_at: r.get(7)?,
                    series_id: r.get(8)?,
                    repeat: r.get(9)?,
                    repeat_until: r.get(10)?,
                    note_id: r.get(11)?,
                    reminders: vec![],
                    comments: vec![],
                    timer: None,
                })
            },
        )
        .optional()?
        .ok_or_else(|| AppError::NotFound(tr!(WhatEvent)))?;
    e.reminders = conn
        .prepare("SELECT id, offset_min, fire_at, fired FROM event_reminders WHERE event_id = ?1 ORDER BY fire_at")?
        .query_map([id], |r| Ok(Reminder { id: r.get(0)?, offset_min: r.get(1)?, fire_at: r.get(2)?, fired: r.get(3)? }))?
        .collect::<Result<_, _>>()?;
    e.comments = conn
        .prepare("SELECT id, event_id, body, created_at, updated_at FROM event_comments WHERE event_id = ?1 ORDER BY created_at")?
        .query_map([id], |r| {
            Ok(Comment { id: r.get(0)?, event_id: r.get(1)?, body: r.get(2)?, created_at: r.get(3)?, updated_at: r.get(4)? })
        })?
        .collect::<Result<_, _>>()?;
    e.timer = super::tasks::for_event(conn, id)?.map(|t| Timer {
        task_id: t.id,
        done_ms: t
            .intervals
            .iter()
            .filter_map(|i| i.end.map(|end| (end - i.start).max(0)))
            .sum(),
        since: t
            .intervals
            .iter()
            .find(|i| i.end.is_none())
            .map(|i| i.start),
        state: t.state,
    });
    Ok(e)
}

fn set_reminders(
    conn: &Connection,
    event_id: i64,
    start_at: i64,
    offsets: &[i64],
    now: i64,
) -> AppResult<()> {
    conn.execute(
        "DELETE FROM event_reminders WHERE event_id = ?1",
        [event_id],
    )?;
    for o in offsets {
        let fire_at = start_at - o * MIN;
        // A reminder whose time has already passed at creation does not fire retroactively.
        let fired = fire_at < now - MIN;
        conn.execute(
            "INSERT INTO event_reminders(event_id, offset_min, fire_at, fired) VALUES (?1, ?2, ?3, ?4)",
            params![event_id, o, fire_at, fired],
        )?;
    }
    Ok(())
}

/// An event at a given time with reminders `offsets` minutes before it.
pub fn create(
    conn: &Connection,
    title: &str,
    start_at: i64,
    offsets: &[i64],
    now: i64,
) -> AppResult<Event> {
    insert(conn, title, "event", start_at, offsets, now)
}

/// Countdown: a reminder exactly `minutes` minutes from now (e.g. for an estimate).
pub fn countdown(conn: &Connection, title: &str, minutes: i64, now: i64) -> AppResult<Event> {
    if !(1..=7 * 24 * 60).contains(&minutes) {
        return Err(AppError::Invalid(tr!(CountdownRange)));
    }
    insert(conn, title, "countdown", now + minutes * MIN, &[0], now)
}

fn insert(
    conn: &Connection,
    title: &str,
    kind: &str,
    start_at: i64,
    offsets: &[i64],
    now: i64,
) -> AppResult<Event> {
    insert_in(conn, title, kind, start_at, offsets, None, now)
}

/// A new event; `series_id` is for events of a recurring series (store::series).
pub(super) fn insert_in(
    conn: &Connection,
    title: &str,
    kind: &str,
    start_at: i64,
    offsets: &[i64],
    series_id: Option<i64>,
    now: i64,
) -> AppResult<Event> {
    let title = validate_title(title)?;
    let offsets = validate_offsets(offsets)?;
    conn.execute(
        "INSERT INTO events(title, kind, start_at, day, status, created_at, updated_at, series_id) VALUES (?1, ?2, ?3, ?4, 'planned', ?5, ?5, ?6)",
        params![title, kind, start_at, super::day_of(start_at), now, series_id],
    )?;
    let id = conn.last_insert_rowid();
    set_reminders(conn, id, start_at, &offsets, now)?;
    get(conn, id)
}

pub fn update(
    conn: &Connection,
    id: i64,
    title: &str,
    start_at: i64,
    offsets: &[i64],
    now: i64,
) -> AppResult<Event> {
    let title = validate_title(title)?;
    let offsets = validate_offsets(offsets)?;
    let old = get(conn, id)?;
    conn.execute(
        "UPDATE events SET title = ?2, start_at = ?3, day = ?4, updated_at = ?5 WHERE id = ?1",
        params![id, title, start_at, super::day_of(start_at), now],
    )?;
    set_reminders(conn, id, start_at, &offsets, now)?;
    // A started event's chat entry is renamed with it unless the user has already changed it.
    if let Some(m) = super::tasks::for_event(conn, id)?.and_then(|t| t.message_id) {
        let body: Option<String> = conn
            .query_row(
                "SELECT body FROM messages WHERE id = ?1 AND kind = 'text'",
                [m],
                |r| r.get(0),
            )
            .optional()?;
        if body.as_deref() == Some(old.title.as_str()) && old.title != title {
            super::messages::edit(conn, m, &title, now)?;
        }
    }
    conn.execute(
        "UPDATE tasks SET title = ?2 WHERE event_id = ?1",
        params![id, title],
    )?;
    get(conn, id)
}

/// "Done" / "not done" / back to "planned" — any transition is allowed. "In progress" starts the event timer, "Planned"
/// and "Not done" pause it, "Done" finishes it. No time is lost: returning to "In progress" continues the same timer.
pub fn set_status(conn: &Connection, id: i64, status: &str, now: i64) -> AppResult<Event> {
    if !STATUSES.contains(&status) {
        return Err(AppError::Invalid(tr!(UnknownStatus, status = status)));
    }
    get(conn, id)?;
    let e = get(conn, id)?;
    conn.execute(
        "UPDATE events SET status = ?2, updated_at = ?3 WHERE id = ?1",
        params![id, status, now],
    )?;
    let mut task = super::tasks::for_event(conn, id)?;
    if status != "missed"
        && let Some(t) = task.take_if(|t| t.cancelled)
    {
        super::cancel::set(conn, "task", t.id, false, now)?;
        conn.execute(
            "UPDATE events SET status = ?2 WHERE id = ?1",
            params![id, status],
        )?;
        task = super::tasks::for_event(conn, id)?;
    }
    match (status, task) {
        ("in_progress", None) => {
            // Work started — the event becomes a chat entry: details are added to it, and the event's
            // timer is the entry's timer, so time is counted once.
            let m = entry_for(conn, &e, now)?;
            let t = super::tasks::create(conn, &e.title, &e.day, Some(m), now)?;
            conn.execute(
                "UPDATE tasks SET event_id = ?2 WHERE id = ?1",
                params![t.id, id],
            )?;
        }
        ("in_progress", Some(t)) => {
            // A repeated start reuses the same entry. A new one is created only if there was none (the event was
            // started by a version before 0.55.2) or the user deleted it.
            if !t.message_id.is_some_and(|m| entry_exists(conn, m)) {
                let m = entry_for(conn, &e, now)?;
                conn.execute(
                    "UPDATE tasks SET message_id = ?2 WHERE id = ?1",
                    params![t.id, m],
                )?;
            }
            if t.state != "running" {
                super::tasks::resume(conn, t.id, now)?;
            }
        }
        ("planned" | "missed", Some(t)) if t.state == "running" => {
            super::tasks::pause(conn, t.id, now)?;
        }
        ("done", Some(t)) if t.state != "done" => {
            super::tasks::finish(conn, t.id, now)?;
        }
        _ => {}
    }
    if status != "planned" {
        // A done or missed event is no longer reminded.
        conn.execute(
            "UPDATE event_reminders SET fired = 1 WHERE event_id = ?1",
            [id],
        )?;
    }
    get(conn, id)
}

/// Chat entry for an event that was started: the event title, on the day and at the moment of start (the line goes into
/// the daily report).
fn entry_for(conn: &Connection, e: &Event, now: i64) -> AppResult<i64> {
    Ok(super::messages::add_text(conn, &super::day_of(now), &e.title, &[], now)?.id)
}

fn entry_exists(conn: &Connection, message_id: i64) -> bool {
    conn.query_row(
        "SELECT 1 FROM messages WHERE id = ?1 AND kind = 'text'",
        [message_id],
        |_| Ok(()),
    )
    .is_ok()
}

pub fn delete(conn: &Connection, id: i64) -> AppResult<()> {
    // Worked time stays in the stats: the timer becomes an ordinary finished task.
    let now = super::now_ms();
    conn.execute("UPDATE task_intervals SET end_at = max(start_at, ?2) WHERE end_at IS NULL AND task_id IN (SELECT id FROM tasks WHERE event_id = ?1)", params![id, now])?;
    conn.execute("UPDATE tasks SET event_id = NULL, state = 'done', done_at = coalesce(done_at, ?2) WHERE event_id = ?1", params![id, now])?;
    conn.execute(
        "DELETE FROM process_steps WHERE ref_type = 'event' AND ref_id = ?1",
        [id],
    )?;
    conn.execute(
        "DELETE FROM messages WHERE kind = 'event' AND event_id = ?1",
        [id],
    )?;
    conn.execute("DELETE FROM events WHERE id = ?1", [id])?;
    Ok(())
}

pub fn list_range(conn: &Connection, from_day: &str, to_day: &str) -> AppResult<Vec<Event>> {
    let ids: Vec<i64> = conn
        .prepare("SELECT id FROM events WHERE day BETWEEN ?1 AND ?2 ORDER BY start_at")?
        .query_map(params![from_day, to_day], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    ids.into_iter().map(|id| get(conn, id)).collect()
}

pub fn add_comment(conn: &Connection, event_id: i64, body: &str, now: i64) -> AppResult<Event> {
    let body = body.trim();
    if body.is_empty() {
        return Err(AppError::Invalid(tr!(EmptyComment)));
    }
    get(conn, event_id)?;
    conn.execute(
        "INSERT INTO event_comments(event_id, body, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)",
        params![event_id, body, now],
    )?;
    get(conn, event_id)
}

pub fn edit_comment(conn: &Connection, comment_id: i64, body: &str, now: i64) -> AppResult<Event> {
    let body = body.trim();
    if body.is_empty() {
        return Err(AppError::Invalid(tr!(EmptyComment)));
    }
    let event_id: i64 = conn
        .query_row(
            "SELECT event_id FROM event_comments WHERE id = ?1",
            [comment_id],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| AppError::NotFound(tr!(WhatComment)))?;
    conn.execute(
        "UPDATE event_comments SET body = ?2, updated_at = ?3 WHERE id = ?1",
        params![comment_id, body, now],
    )?;
    get(conn, event_id)
}

pub fn delete_comment(conn: &Connection, comment_id: i64) -> AppResult<Event> {
    let event_id: i64 = conn
        .query_row(
            "SELECT event_id FROM event_comments WHERE id = ?1",
            [comment_id],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| AppError::NotFound(tr!(WhatComment)))?;
    conn.execute("DELETE FROM event_comments WHERE id = ?1", [comment_id])?;
    get(conn, event_id)
}

/// Link an event to a note (the event was created by the note's "Remind" button).
pub fn set_note(conn: &Connection, id: i64, note_id: Option<&str>) -> AppResult<Event> {
    conn.execute(
        "UPDATE events SET note_id = ?2 WHERE id = ?1",
        params![id, note_id],
    )?;
    get(conn, id)
}

/// Reminders that are due — and immediately marks them as fired (so they aren't shown twice).
pub fn take_due(conn: &Connection, now: i64) -> AppResult<Vec<DueReminder>> {
    let due: Vec<DueReminder> = conn
        .prepare(
            "SELECT r.id, e.id, e.title, e.kind, e.start_at, r.offset_min, e.note_id FROM event_reminders r
             JOIN events e ON e.id = r.event_id
             WHERE r.fired = 0 AND r.fire_at <= ?1 AND e.status = 'planned' ORDER BY r.fire_at",
        )?
        .query_map([now], |r| {
            Ok(DueReminder {
                reminder_id: r.get(0)?,
                event_id: r.get(1)?,
                title: r.get(2)?,
                kind: r.get(3)?,
                start_at: r.get(4)?,
                offset_min: r.get(5)?,
                note_id: r.get(6)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    for d in &due {
        conn.execute(
            "UPDATE event_reminders SET fired = 1 WHERE id = ?1",
            [d.reminder_id],
        )?;
    }
    Ok(due)
}

/// An upcoming reminder for the phone's system schedule: only the time and kind — no event title,
/// because the Android schedule is stored outside the encrypted database.
#[derive(Debug, Clone, PartialEq)]
pub struct Upcoming {
    pub reminder_id: i64,
    pub fire_at: i64,
    pub start_at: i64,
    pub countdown: bool,
}

/// Reminders firing after `now` and no later than `until`, soonest first, at most `limit`.
pub fn upcoming(conn: &Connection, now: i64, until: i64, limit: usize) -> AppResult<Vec<Upcoming>> {
    let v = conn
        .prepare(
            "SELECT r.id, r.fire_at, e.start_at, e.kind FROM event_reminders r
             JOIN events e ON e.id = r.event_id
             WHERE r.fired = 0 AND r.fire_at > ?1 AND r.fire_at <= ?2 AND e.status = 'planned'
             ORDER BY r.fire_at LIMIT ?3",
        )?
        .query_map(rusqlite::params![now, until, limit as i64], |r| {
            Ok(Upcoming {
                reminder_id: r.get(0)?,
                fire_at: r.get(1)?,
                start_at: r.get(2)?,
                countdown: r.get::<_, String>(3)? == "countdown",
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(v)
}

/// Reminders missed by more than a day (the app was closed) are dismissed without being shown.
pub fn expire_stale(conn: &Connection, now: i64) -> AppResult<usize> {
    Ok(conn.execute(
        "UPDATE event_reminders SET fired = 1 WHERE fired = 0 AND fire_at < ?1",
        [now - 24 * 60 * MIN],
    )?)
}

/// "Snooze": one more reminder in `minutes` minutes.
pub fn snooze(conn: &Connection, event_id: i64, minutes: i64, now: i64) -> AppResult<Event> {
    if !(1..=24 * 60).contains(&minutes) {
        return Err(AppError::Invalid(tr!(SnoozeRange)));
    }
    let e = get(conn, event_id)?;
    let fire_at = now + minutes * MIN;
    conn.execute(
        "INSERT INTO event_reminders(event_id, offset_min, fire_at, fired) VALUES (?1, ?2, ?3, 0)",
        params![event_id, (e.start_at - fire_at) / MIN, fire_at],
    )?;
    get(conn, event_id)
}

#[cfg(test)]
mod tests {
    #[test]
    fn in_progress_runs_the_event_timer_and_every_status_moves_it() {
        let c = crate::db::open_memory_for_tests();
        let e = create(&c, "Baking with poppy", 2_000_000_000_000, &[15], 0).unwrap();
        assert!(e.timer.is_none());
        let t0 = 2_000_000_000_000;
        let e = set_status(&c, e.id, "in_progress", t0).unwrap();
        let tm = e.timer.clone().unwrap();
        assert_eq!(
            (tm.state.as_str(), tm.done_ms, tm.since),
            ("running", 0, Some(t0))
        );
        assert!(
            e.reminders.iter().all(|r| r.fired),
            "reminders don't fire for an event in progress"
        );
        // Back to "Planned" — paused, time preserved.
        let e = set_status(&c, e.id, "planned", t0 + 10 * MIN).unwrap();
        assert_eq!(
            e.timer.clone().unwrap(),
            Timer {
                task_id: tm.task_id,
                state: "paused".into(),
                done_ms: 10 * MIN,
                since: None
            }
        );
        // "In progress" again — the same timer.
        let e = set_status(&c, e.id, "in_progress", t0 + 20 * MIN).unwrap();
        assert_eq!(e.timer.clone().unwrap().task_id, tm.task_id);
        // "Not done" — paused.
        let e = set_status(&c, e.id, "missed", t0 + 25 * MIN).unwrap();
        assert_eq!(e.timer.clone().unwrap().state, "paused");
        let e = set_status(&c, e.id, "in_progress", t0 + 30 * MIN).unwrap();
        // "Done" — finishes.
        let e = set_status(&c, e.id, "done", t0 + 40 * MIN).unwrap();
        assert_eq!(
            e.timer.clone().unwrap(),
            Timer {
                task_id: tm.task_id,
                state: "done".into(),
                done_ms: 25 * MIN,
                since: None
            }
        );
        let t = crate::store::tasks::get(&c, tm.task_id).unwrap();
        assert_eq!(
            (t.title.as_str(), t.event_id),
            ("Baking with poppy", Some(e.id))
        );
        // Renaming the event renames its task.
        update(&c, e.id, "Baking with raisins", e.start_at, &[], t0).unwrap();
        assert_eq!(
            crate::store::tasks::get(&c, tm.task_id).unwrap().title,
            "Baking with raisins"
        );
        assert!(matches!(
            set_status(&c, e.id, "running", t0),
            Err(AppError::Invalid(_))
        ));
    }

    #[test]
    fn timer_actions_in_chat_move_the_event_status() {
        let c = crate::db::open_memory_for_tests();
        let e = create(&c, "Дзвінок", 2_000_000_000_000, &[], 0).unwrap();
        let e = set_status(&c, e.id, "in_progress", 1).unwrap();
        let id = e.timer.unwrap().task_id;
        let t = crate::store::tasks::pause(&c, id, 2).unwrap();
        crate::store::tasks::sync_event(&c, &t, 2).unwrap();
        assert_eq!(get(&c, e.id).unwrap().status, "planned");
        let t = crate::store::tasks::resume(&c, id, 3).unwrap();
        crate::store::tasks::sync_event(&c, &t, 3).unwrap();
        assert_eq!(get(&c, e.id).unwrap().status, "in_progress");
        let t = crate::store::tasks::finish(&c, id, 4).unwrap();
        crate::store::tasks::sync_event(&c, &t, 4).unwrap();
        assert_eq!(get(&c, e.id).unwrap().status, "done");
    }

    #[test]
    fn deleting_an_event_keeps_the_worked_time() {
        let c = crate::db::open_memory_for_tests();
        let e = create(&c, "Дзвінок", 2_000_000_000_000, &[], 0).unwrap();
        let id = set_status(&c, e.id, "in_progress", 1_000)
            .unwrap()
            .timer
            .unwrap()
            .task_id;
        delete(&c, e.id).unwrap();
        let t = crate::store::tasks::get(&c, id).unwrap();
        assert_eq!((t.state.as_str(), t.event_id), ("done", None));
        assert!(t.intervals.iter().all(|i| i.end.is_some()));
    }

    use super::*;
    const H: i64 = 60 * MIN;

    #[test]
    fn countdown_reminds_exactly_after_duration() {
        let c = crate::db::open_memory_for_tests();
        let e = countdown(&c, "Finishing the task", 120, 0).unwrap();
        assert_eq!(e.kind, "countdown");
        assert!(take_due(&c, 2 * H - 1).unwrap().is_empty());
        let due = take_due(&c, 2 * H).unwrap();
        assert_eq!(due.len(), 1);
        assert!(
            take_due(&c, 3 * H).unwrap().is_empty(),
            "the reminder does not repeat"
        );
    }

    #[test]
    fn several_reminders_fire_in_order() {
        let c = crate::db::open_memory_for_tests();
        create(&c, "Tea with Q&A", 7 * 24 * H, &[60, 24 * 60, 15], 0).unwrap();
        let e = &list_range(&c, "1970-01-01", "1970-12-31").unwrap()[0];
        let offs: Vec<i64> = e.reminders.iter().map(|r| r.offset_min).collect();
        assert_eq!(offs, vec![24 * 60, 60, 15]);
    }

    #[test]
    fn upcoming_lists_only_future_planned_reminders_nearest_first_within_the_window() {
        let c = crate::db::open_memory_for_tests();
        let far = create(&c, "Далеко", 100 * H, &[0], 0).unwrap();
        create(&c, "Скоро", 3 * H, &[60, 0], 0).unwrap();
        let done = create(&c, "Зроблено", 4 * H, &[0], 0).unwrap();
        set_status(&c, done.id, "done", H).unwrap();
        countdown(&c, "Таймер", 30, 0).unwrap();
        let up = upcoming(&c, H, 48 * H, 10).unwrap();
        let at: Vec<i64> = up.iter().map(|u| u.fire_at).collect();
        assert_eq!(
            at,
            vec![2 * H, 3 * H],
            "past, done and out-of-window ones excluded; soonest first"
        );
        assert!(up.iter().all(|u| !u.countdown && u.start_at == 3 * H));
        assert_eq!(upcoming(&c, 0, 48 * H, 10).unwrap()[0].fire_at, 30 * MIN);
        assert!(upcoming(&c, 0, 48 * H, 10).unwrap()[0].countdown);
        assert_eq!(
            upcoming(&c, 0, 48 * H, 1).unwrap().len(),
            1,
            "no more than the limit"
        );
        assert!(
            upcoming(&c, 0, 200 * H, 10)
                .unwrap()
                .iter()
                .any(|u| u.start_at == far.start_at)
        );
        take_due(&c, 2 * H).unwrap();
        assert_eq!(
            upcoming(&c, 0, 48 * H, 10)
                .unwrap()
                .iter()
                .filter(|u| u.fire_at == 2 * H)
                .count(),
            0,
            "a shown reminder is no longer scheduled"
        );
    }

    #[test]
    fn done_or_missed_event_is_not_reminded() {
        let c = crate::db::open_memory_for_tests();
        let e = create(&c, "Подія", 2 * H, &[0], 0).unwrap();
        set_status(&c, e.id, "done", H).unwrap();
        assert!(take_due(&c, 3 * H).unwrap().is_empty());
    }

    #[test]
    fn started_event_is_not_reminded_even_after_pause() {
        let c = crate::db::open_memory_for_tests();
        let e = create(&c, "Подія", 2 * H, &[0], 0).unwrap();
        set_status(&c, e.id, "in_progress", H).unwrap();
        assert!(
            take_due(&c, 2 * H).unwrap().is_empty(),
            "the user is already doing it — don't distract"
        );
        let e2 = create(&c, "Друга", 4 * H, &[0], 0).unwrap();
        set_status(&c, e2.id, "in_progress", H).unwrap();
        set_status(&c, e2.id, "planned", H + 1).unwrap();
        assert!(
            take_due(&c, 4 * H).unwrap().is_empty(),
            "the event has already started — a start reminder is unnecessary"
        );
    }

    #[test]
    fn status_can_be_changed_back_and_forth() {
        let c = crate::db::open_memory_for_tests();
        let e = create(&c, "Подія", H, &[], 0).unwrap();
        assert_eq!(set_status(&c, e.id, "missed", 1).unwrap().status, "missed");
        assert_eq!(set_status(&c, e.id, "done", 2).unwrap().status, "done");
        assert_eq!(
            set_status(&c, e.id, "planned", 3).unwrap().status,
            "planned"
        );
        assert!(matches!(
            set_status(&c, e.id, "maybe", 4),
            Err(AppError::Invalid(_))
        ));
    }

    #[test]
    fn comments_work_for_done_and_missed_events() {
        let c = crate::db::open_memory_for_tests();
        for status in ["done", "missed"] {
            let e = create(&c, "Подія", H, &[], 0).unwrap();
            set_status(&c, e.id, status, 1).unwrap();
            let e = add_comment(&c, e.id, "результат / причина", 2).unwrap();
            let cid = e.comments[0].id;
            assert_eq!(
                edit_comment(&c, cid, "виправлено", 3).unwrap().comments[0].body,
                "виправлено"
            );
            assert!(delete_comment(&c, cid).unwrap().comments.is_empty());
        }
    }

    #[test]
    fn invalid_input_is_rejected() {
        let c = crate::db::open_memory_for_tests();
        assert!(create(&c, "  ", H, &[], 0).is_err());
        assert!(create(&c, "x", H, &[-5], 0).is_err());
        assert!(countdown(&c, "x", 0, 0).is_err());
        assert!(matches!(
            add_comment(&c, 99, "x", 0),
            Err(AppError::NotFound(_))
        ));
    }

    #[test]
    fn past_reminders_on_creation_do_not_fire_and_stale_ones_expire() {
        let c = crate::db::open_memory_for_tests();
        create(&c, "Минула", 10 * H, &[0], 20 * H).unwrap();
        assert!(take_due(&c, 20 * H).unwrap().is_empty());
        create(&c, "Давня", 30 * H, &[0], 0).unwrap();
        assert_eq!(expire_stale(&c, 60 * H).unwrap(), 1);
        assert!(take_due(&c, 60 * H).unwrap().is_empty());
    }

    #[test]
    fn snooze_adds_new_reminder() {
        let c = crate::db::open_memory_for_tests();
        let e = create(&c, "Подія", 2 * H, &[0], 0).unwrap();
        take_due(&c, 2 * H).unwrap();
        snooze(&c, e.id, 5, 2 * H).unwrap();
        assert_eq!(take_due(&c, 2 * H + 5 * MIN).unwrap().len(), 1);
    }

    #[test]
    fn delete_removes_reminders_comments_and_chat_note() {
        let c = crate::db::open_memory_for_tests();
        let e = create(&c, "Подія", H, &[0], 0).unwrap();
        add_comment(&c, e.id, "x", 0).unwrap();
        crate::store::messages::add_event_note(&c, "1970-01-01", e.id, 0).unwrap();
        delete(&c, e.id).unwrap();
        let n: i64 = c.query_row("SELECT (SELECT count(*) FROM event_reminders) + (SELECT count(*) FROM event_comments) + (SELECT count(*) FROM messages)", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0);
    }

    // A started event becomes a chat entry.
    mod chat_entry {
        use super::*;
        use crate::store::{messages, processes, reports, stats, tasks};
        const DAY: &str = "2026-12-07";

        fn at(h: i64) -> i64 {
            stats::day_bounds(DAY).unwrap().0 + h * H
        }

        fn texts(c: &Connection) -> Vec<messages::Message> {
            messages::list_day(c, DAY)
                .unwrap()
                .into_iter()
                .filter(|m| m.kind == "text")
                .collect()
        }

        #[test]
        fn starting_an_event_adds_one_chat_entry_with_its_timer_and_report_line() {
            let c = crate::db::open_memory_for_tests();
            let e = create(&c, "Tea with the baker", at(10), &[15], 0).unwrap();
            let e = set_status(&c, e.id, "in_progress", at(10) + 3 * MIN).unwrap();
            let v = texts(&c);
            assert_eq!(v.len(), 1);
            let m = &v[0];
            assert_eq!(
                (m.body.as_str(), m.day.as_str(), m.created_at),
                ("Tea with the baker", DAY, at(10) + 3 * MIN)
            );
            let t = m.task.clone().expect("the event timer is the entry timer");
            assert_eq!(
                (t.id, t.event_id, t.state.as_str()),
                (e.timer.unwrap().task_id, Some(e.id), "running")
            );
            assert_eq!(
                reports::get(&c, DAY).unwrap().content,
                "- Tea with the baker"
            );
        }

        #[test]
        fn postponing_or_rescheduling_adds_nothing_to_the_chat() {
            let c = crate::db::open_memory_for_tests();
            let e = create(&c, "Дзвінок", at(10), &[15], 0).unwrap();
            snooze(&c, e.id, 10, at(9)).unwrap();
            update(&c, e.id, "Дзвінок", at(14), &[15], at(9)).unwrap();
            set_status(&c, e.id, "missed", at(9)).unwrap();
            set_status(&c, e.id, "planned", at(9)).unwrap();
            set_status(&c, e.id, "done", at(9)).unwrap();
            assert!(texts(&c).is_empty());
            assert!(tasks::for_event(&c, e.id).unwrap().is_none());
            assert_eq!(reports::get(&c, DAY).unwrap().content, "");
        }

        #[test]
        fn starting_again_reuses_the_same_entry_and_timer() {
            let c = crate::db::open_memory_for_tests();
            let e = create(&c, "Baking", at(10), &[], 0).unwrap();
            set_status(&c, e.id, "in_progress", at(10)).unwrap();
            set_status(&c, e.id, "in_progress", at(10) + MIN).unwrap();
            set_status(&c, e.id, "planned", at(10) + 20 * MIN).unwrap();
            set_status(&c, e.id, "in_progress", at(11)).unwrap();
            set_status(&c, e.id, "done", at(11) + 10 * MIN).unwrap();
            set_status(&c, e.id, "in_progress", at(12)).unwrap();
            let v = texts(&c);
            assert_eq!(v.len(), 1, "no duplicates");
            let n: i64 = c
                .query_row("SELECT count(*) FROM tasks", [], |r| r.get(0))
                .unwrap();
            assert_eq!(n, 1);
            assert_eq!(
                v[0].task.as_ref().unwrap().total_ms(at(12) + 5 * MIN),
                35 * MIN
            );
            assert_eq!(reports::get(&c, DAY).unwrap().content, "- Baking");
        }

        #[test]
        fn a_deleted_entry_is_recreated_on_the_next_start() {
            let c = crate::db::open_memory_for_tests();
            let e = create(&c, "Baking", at(10), &[], 0).unwrap();
            set_status(&c, e.id, "in_progress", at(10)).unwrap();
            set_status(&c, e.id, "planned", at(10) + 10 * MIN).unwrap();
            messages::delete(&c, texts(&c)[0].id).unwrap();
            set_status(&c, e.id, "in_progress", at(11)).unwrap();
            let v = texts(&c);
            assert_eq!(v.len(), 1);
            let t = v[0].task.clone().unwrap();
            assert_eq!(t.event_id, Some(e.id));
            assert_eq!(
                t.total_ms(at(11) + 5 * MIN),
                15 * MIN,
                "worked time is not lost"
            );
        }

        #[test]
        fn an_event_started_before_this_version_gets_its_entry_on_the_next_start() {
            let c = crate::db::open_memory_for_tests();
            let e = create(&c, "Стара подія", at(10), &[], 0).unwrap();
            let t = tasks::create(&c, "Стара подія", DAY, None, at(9)).unwrap();
            c.execute(
                "UPDATE tasks SET event_id = ?2 WHERE id = ?1",
                params![t.id, e.id],
            )
            .unwrap();
            tasks::pause(&c, t.id, at(9) + 10 * MIN).unwrap();
            set_status(&c, e.id, "in_progress", at(10)).unwrap();
            let v = texts(&c);
            assert_eq!(v.len(), 1);
            assert_eq!(
                v[0].task.as_ref().map(|x| x.id),
                Some(t.id),
                "the same task"
            );
        }

        #[test]
        fn play_on_the_entry_in_chat_starts_the_event_again() {
            let c = crate::db::open_memory_for_tests();
            let e = create(&c, "Baking", at(10), &[], 0).unwrap();
            set_status(&c, e.id, "in_progress", at(10)).unwrap();
            set_status(&c, e.id, "planned", at(10) + MIN).unwrap();
            tasks::start_for_message(&c, texts(&c)[0].id, at(11)).unwrap();
            assert_eq!(get(&c, e.id).unwrap().status, "in_progress");
            assert_eq!(texts(&c).len(), 1);
        }

        #[test]
        fn details_written_to_the_entry_stay_with_it_after_the_event_is_deleted() {
            let c = crate::db::open_memory_for_tests();
            let e = create(&c, "Baking", at(10), &[], 0).unwrap();
            set_status(&c, e.id, "in_progress", at(10)).unwrap();
            let m = texts(&c)[0].id;
            processes::add_from_chat(&c, "message", m, None, "filling 12 g", &[], at(10) + MIN)
                .unwrap();
            delete(&c, e.id).unwrap();
            let v = texts(&c);
            assert_eq!(v.len(), 1, "the entry remains");
            let t = v[0].task.clone().unwrap();
            assert_eq!((t.event_id, t.state.as_str()), (None, "done"));
            assert_eq!(v[0].steps[0].title, "filling 12 g");
        }

        #[test]
        fn renaming_the_event_renames_the_entry_unless_the_person_edited_it() {
            let c = crate::db::open_memory_for_tests();
            let e = create(&c, "Baking", at(10), &[], 0).unwrap();
            set_status(&c, e.id, "in_progress", at(10)).unwrap();
            update(&c, e.id, "Baking with poppy", at(10), &[], at(10) + MIN).unwrap();
            assert_eq!(texts(&c)[0].body, "Baking with poppy");
            assert_eq!(
                reports::get(&c, DAY).unwrap().content,
                "- Baking with poppy"
            );
            messages::edit(
                &c,
                texts(&c)[0].id,
                "Baking: found 12 g of sugar",
                at(10) + 2 * MIN,
            )
            .unwrap();
            update(
                &c,
                e.id,
                "Baking with raisins",
                at(10),
                &[],
                at(10) + 3 * MIN,
            )
            .unwrap();
            assert_eq!(texts(&c)[0].body, "Baking: found 12 g of sugar");
        }
    }
}
