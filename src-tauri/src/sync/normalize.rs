//! After applying remote changes: reconcile things made of several records.
//! Everything here is deterministic — every device that receives the same changes arrives at the same result.

use std::collections::BTreeSet;

use rusqlite::{Connection, OptionalExtension, params};

use super::outbox;
use crate::error::AppResult;

pub fn after_apply(conn: &Connection, touched: &[(String, String)], now: i64) -> AppResult<()> {
    let mut tasks: BTreeSet<i64> = BTreeSet::new();
    for (t, u) in touched {
        match t.as_str() {
            "notes" => reindex_note(conn, u)?,
            "tasks" => {
                if let Some(id) = conn
                    .query_row("SELECT id FROM tasks WHERE uid = ?1", [u], |r| r.get(0))
                    .optional()?
                {
                    tasks.insert(id);
                }
            }
            "task_intervals" => {
                if let Some(id) = conn
                    .query_row(
                        "SELECT task_id FROM task_intervals WHERE uid = ?1",
                        [u],
                        |r| r.get(0),
                    )
                    .optional()?
                {
                    tasks.insert(id);
                }
            }
            _ => {}
        }
    }
    let mut kept = BTreeSet::new();
    for id in tasks {
        kept.insert(dedupe(conn, id)?);
    }
    for id in kept {
        settle(conn, id, now)?;
    }
    Ok(())
}

fn reindex_note(conn: &Connection, id: &str) -> AppResult<()> {
    conn.execute("DELETE FROM notes_fts WHERE id = ?1", [id])?;
    conn.execute("INSERT INTO notes_fts(id, title, body) SELECT id, title, body FROM notes WHERE id = ?1 AND deleted_at IS NULL", [id])?;
    Ok(())
}

/// One timer per chat entry or event: if two devices independently started a timer for the same entry,
/// the task with the smaller `uid` stays, and the other's segments and steps move to it. Returns the surviving id.
fn dedupe(conn: &Connection, id: i64) -> AppResult<i64> {
    let row: Option<(Option<i64>, Option<i64>)> = conn
        .query_row(
            "SELECT message_id, event_id FROM tasks WHERE id = ?1 AND channel_id IS NULL",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((msg, ev)) = row else { return Ok(id) };
    let (col, val) = match (ev, msg) {
        (Some(e), _) => ("event_id", e),
        (None, Some(m)) => ("message_id", m),
        _ => return Ok(id),
    };
    let group: Vec<(i64, String, String)> = conn
        .prepare(&format!(
            "SELECT id, uid, state FROM tasks WHERE {col} = ?1 AND channel_id IS NULL ORDER BY uid"
        ))?
        .query_map([val], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    if group.len() < 2 {
        return Ok(id);
    }
    let keep = group[0].0;
    let running = group.iter().any(|(_, _, s)| s == "running");
    for (other, _, _) in &group[1..] {
        conn.execute(
            "UPDATE task_intervals SET task_id = ?1 WHERE task_id = ?2",
            params![keep, other],
        )?;
        conn.execute(
            "UPDATE process_steps SET ref_id = ?1 WHERE ref_type = 'task' AND ref_id = ?2",
            params![keep, other],
        )?;
        conn.execute("DELETE FROM tasks WHERE id = ?1", [other])?;
    }
    if running {
        conn.execute("UPDATE tasks SET state = 'running', done_at = NULL WHERE id = ?1 AND state <> 'running'", [keep])?;
    }
    log::info!("sync: two timers for the same entry from different devices merged into one");
    Ok(keep)
}

/// A task isn't "running" — it has no open segments (they're closed at the moment it was stopped); overlapping
/// segments (the timer ran on two devices at once) are merged so time isn't counted twice.
fn settle(conn: &Connection, id: i64, now: i64) -> AppResult<()> {
    let Some((state, uid, done_at)) = conn
        .query_row(
            "SELECT state, uid, done_at FROM tasks WHERE id = ?1",
            [id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<i64>>(2)?,
                ))
            },
        )
        .optional()?
    else {
        return Ok(());
    };
    if state != "running" {
        // Stop moment: "completed" has its own time; pause uses the task's change time on that device.
        let at = match done_at {
            Some(d) if state == "done" => d,
            _ => outbox::known(conn, "tasks", &uid)?
                .map(|(h, _)| h.pt)
                .unwrap_or(now),
        };
        conn.execute("UPDATE task_intervals SET end_at = max(start_at, ?2) WHERE task_id = ?1 AND end_at IS NULL", params![id, at])?;
    }
    let ivs: Vec<(i64, i64, Option<i64>)> = conn
        .prepare("SELECT id, start_at, end_at FROM task_intervals WHERE task_id = ?1 ORDER BY start_at, uid")?
        .query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    let mut cur: Option<(i64, i64, Option<i64>)> = None;
    for (iid, start, end) in ivs {
        match cur {
            Some((cid, cstart, cend)) if cend.is_none_or(|e| start < e) => {
                let merged = match (cend, end) {
                    (None, _) | (_, None) => None,
                    (Some(a), Some(b)) => Some(a.max(b)),
                };
                conn.execute("DELETE FROM task_intervals WHERE id = ?1", [iid])?;
                if merged != cend {
                    conn.execute(
                        "UPDATE task_intervals SET end_at = ?2 WHERE id = ?1",
                        params![cid, merged],
                    )?;
                }
                cur = Some((cid, cstart, merged));
            }
            _ => cur = Some((iid, start, end)),
        }
    }
    Ok(())
}
