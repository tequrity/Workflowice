//! "Cancelled": the user decided not to do it. The timer stops, the time already spent and all sub-items stay (they may
//! say why). The mark is a moment next to the state, not one more state: an app version that doesn't know it simply
//! shows a finished task. For a chat entry it is kept on the entry itself, which may have no timer at all.

use crate::tr;
use rusqlite::{Connection, OptionalExtension, params};

use super::tasks;
use crate::error::{AppError, AppResult};

/// Cancels a process or takes the cancellation back. `ref_type` is `message` or `task`, as in "Processes".
pub fn set(conn: &Connection, ref_type: &str, id: i64, on: bool, now: i64) -> AppResult<()> {
    match ref_type {
        "message" => {
            let at: Option<i64> = conn
                .query_row(
                    "SELECT cancelled_at FROM messages WHERE id = ?1 AND kind = 'text'",
                    [id],
                    |r| r.get(0),
                )
                .optional()?
                .ok_or_else(|| AppError::NotFound(tr!(WhatMessage)))?;
            let task = tasks::for_message(conn, id)?;
            change(conn, "messages", id, at, task, on, now)
        }
        "task" => {
            let t = tasks::get(conn, id)?;
            if let Some(m) = t.message_id
                && conn
                    .query_row("SELECT 1 FROM messages WHERE id = ?1", [m], |_| Ok(()))
                    .optional()?
                    .is_some()
            {
                return set(conn, "message", m, on, now);
            }
            let at = conn.query_row("SELECT cancelled_at FROM tasks WHERE id = ?1", [id], |r| {
                r.get(0)
            })?;
            change(conn, "tasks", id, at, Some(t), on, now)
        }
        _ => Err(AppError::Invalid(tr!(UnknownType, ref_type = ref_type))),
    }
}

fn change(
    conn: &Connection,
    table: &str,
    id: i64,
    was: Option<i64>,
    task: Option<tasks::Task>,
    on: bool,
    now: i64,
) -> AppResult<()> {
    if was.is_some() == on {
        return Ok(());
    }
    conn.execute(
        &format!("UPDATE {table} SET cancelled_at = ?2 WHERE id = ?1"),
        params![id, on.then_some(now)],
    )?;
    let Some(t) = task else { return Ok(()) };
    if on && t.state != "done" {
        tasks::finish(conn, t.id, now)?;
    } else if !on && t.state == "done" && t.done_at == was {
        // It was the cancellation that stopped the timer: back to an unfinished task. The time isn't started by itself.
        conn.execute(
            "UPDATE tasks SET state = 'paused', done_at = NULL WHERE id = ?1",
            [t.id],
        )?;
    }
    tasks::sync_event(conn, &tasks::get(conn, t.id)?, now)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{events, messages, processes, stats};

    const DAY: &str = "2026-12-17";
    const MIN: i64 = 60_000;

    fn entry(c: &Connection) -> i64 {
        messages::add_text(c, DAY, "Network map", &[], 0)
            .unwrap()
            .id
    }

    #[test]
    fn an_entry_without_a_timer_is_cancelled_and_taken_back() {
        let c = crate::db::open_memory_for_tests();
        let m = entry(&c);
        set(&c, "message", m, true, MIN).unwrap();
        let got = messages::get(&c, m).unwrap();
        assert!(got.cancelled && got.task.is_none());
        set(&c, "message", m, false, 2 * MIN).unwrap();
        assert!(!messages::get(&c, m).unwrap().cancelled);
    }

    #[test]
    fn cancelling_stops_the_timer_and_keeps_time_and_steps() {
        let c = crate::db::open_memory_for_tests();
        let m = entry(&c);
        let t = tasks::start_for_message(&c, m, 0).unwrap();
        processes::add(&c, "task", t.id, None, "The client refused", "", 1).unwrap();
        set(&c, "task", t.id, true, 5 * MIN).unwrap();
        let got = messages::get(&c, m).unwrap();
        let task = got.task.unwrap();
        assert!(got.cancelled && task.cancelled);
        assert_eq!(
            (task.state.as_str(), task.total_ms(9 * MIN)),
            ("done", 5 * MIN)
        );
        assert_eq!(got.steps[0].title, "The client refused");
        assert!(processes::items(&c, DAY, DAY).unwrap()[0].cancelled);
    }

    #[test]
    fn taking_back_returns_the_state_from_before() {
        let c = crate::db::open_memory_for_tests();
        let m = entry(&c);
        let t = tasks::start_for_message(&c, m, 0).unwrap();
        set(&c, "task", t.id, true, MIN).unwrap();
        set(&c, "task", t.id, false, 2 * MIN).unwrap();
        assert_eq!(tasks::get(&c, t.id).unwrap().state, "paused");
        tasks::finish(&c, t.id, 3 * MIN).unwrap();
        set(&c, "task", t.id, true, 4 * MIN).unwrap();
        set(&c, "task", t.id, false, 5 * MIN).unwrap();
        let t = tasks::get(&c, t.id).unwrap();
        assert_eq!((t.state.as_str(), t.done_at), ("done", Some(3 * MIN)));
    }

    #[test]
    fn starting_again_clears_the_cancellation() {
        let c = crate::db::open_memory_for_tests();
        let (a, b) = (entry(&c), entry(&c));
        set(&c, "message", a, true, 1).unwrap();
        tasks::start_for_message(&c, a, 2).unwrap();
        assert!(!messages::get(&c, a).unwrap().cancelled);
        let t = tasks::start_for_message(&c, b, 3).unwrap();
        set(&c, "task", t.id, true, 4).unwrap();
        tasks::resume(&c, t.id, 5).unwrap();
        assert!(!messages::get(&c, b).unwrap().cancelled);
    }

    #[test]
    fn a_task_without_an_entry_is_cancelled_too() {
        let c = crate::db::open_memory_for_tests();
        let t = tasks::create(&c, "Agent", DAY, None, 0).unwrap();
        set(&c, "task", t.id, true, MIN).unwrap();
        assert!(tasks::get(&c, t.id).unwrap().cancelled);
        assert!(set(&c, "event", 1, true, MIN).is_err());
        assert!(set(&c, "task", 999, true, MIN).is_err());
        assert!(set(&c, "message", 999, true, MIN).is_err());
    }

    #[test]
    fn the_planner_event_follows_and_can_bring_the_work_back() {
        let c = crate::db::open_memory_for_tests();
        let at = stats::day_bounds(DAY).unwrap().0 + 600 * MIN;
        let e = events::create(&c, "Odoo", at, &[], at).unwrap();
        events::set_status(&c, e.id, "in_progress", at).unwrap();
        let t = tasks::for_event(&c, e.id).unwrap().unwrap();
        set(&c, "task", t.id, true, at + MIN).unwrap();
        assert_eq!(events::get(&c, e.id).unwrap().status, "missed");
        events::set_status(&c, e.id, "done", at + 2 * MIN).unwrap();
        let t = tasks::get(&c, t.id).unwrap();
        assert_eq!((t.cancelled, t.state.as_str()), (false, "done"));
    }

    #[test]
    fn a_cancelled_task_is_not_counted_as_done() {
        let c = crate::db::open_memory_for_tests();
        let at = stats::day_bounds(DAY).unwrap().0 + 600 * MIN;
        let t = tasks::create(&c, "Agent", DAY, None, at).unwrap();
        set(&c, "task", t.id, true, at + MIN).unwrap();
        let d = stats::for_days(&c, &[DAY.to_string()], at + MIN).unwrap();
        assert_eq!((d[0].tasks_done, d[0].task_time_ms), (0, MIN));
    }
}
