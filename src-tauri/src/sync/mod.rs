//! Sync between devices. The core knows nothing about networking or encryption: it collects local changes
//! ([`outbox::collect`]) and applies remote ones ([`apply`]). Transport and end-to-end encryption are separate.
//!
//! Model: every record has a global name (`uid`). A change is the full record state (or "deleted") with an [`hlc::Hlc`]
//! stamp and the stamp of the version it was made from (`b`). Changes from different devices merge the same way on all
//! devices, in any arrival order:
//! * a change made "on top of" a known version is simply applied;
//! * of concurrent changes the newer wins, with exceptions: the losing note or report text stays in version history,
//!   the earlier timer stop is kept, "reminded" stays set, and a deletion doesn't destroy new things added to the record;
//! * after applying, timers are reconciled ([`normalize`]): a paused task has no open segment, and segments of one task
//!   from two devices aren't counted twice.

pub mod capture;
pub mod engine;
pub mod hlc;
pub mod install;
pub mod link;
pub mod net;
pub mod normalize;
pub mod outbox;
pub mod rows;
pub mod schema;
pub mod seal;
#[cfg(test)]
pub mod test_dev;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;

use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use self::hlc::Hlc;
use self::rows::Data;
use self::schema::{Keep, Merge, Spec, spec};
use crate::error::{AppError, AppResult};
use crate::revocations;

/// One record change. Short field names — changes are sent by the thousands.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Change {
    /// Table.
    pub t: String,
    /// Global record name.
    pub u: String,
    /// When (HLC) and by whom it was made.
    pub h: Hlc,
    /// The version it was made from (None — the record was new to this device).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub b: Option<Hlc>,
    /// New state; None — deleted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub d: Option<Data>,
}

/// What happened while applying a batch.
#[derive(Debug, Default, PartialEq)]
pub struct Outcome {
    pub applied: usize,
    /// Waiting for a record they reference.
    pub waiting: usize,
    /// Concurrent edits resolved by merging.
    pub conflicts: usize,
    /// Tables where something changed (to refresh screens).
    pub tables: BTreeSet<String>,
}

enum Step {
    Done { changed: bool, conflict: bool },
    Wait,
    Skip,
}

const MAX_UID: usize = 200;

/// Applies remote changes. One transaction: either the whole batch or nothing.
pub fn apply(conn: &Connection, changes: &[Change], now: i64) -> AppResult<Outcome> {
    let tx = conn.unchecked_transaction()?;
    let own = outbox::device(&tx)?.unwrap_or_default();
    outbox::set_meta(&tx, "capture", "0")?;
    let mut k = outbox::clock(&tx)?;
    let mut sorted: Vec<&Change> = changes.iter().collect();
    sorted.sort_by_key(|c| {
        (
            spec(&c.t).map(Spec::order).unwrap_or(usize::MAX),
            c.h.clone(),
        )
    });
    let mut out = Outcome::default();
    let mut touched: Vec<(String, String)> = Vec::new();
    for c in sorted {
        k.observe(&c.h, now);
        // A local change that came back from the server, recognized because this database knows it or a newer local
        // edit is already waiting on the record. Otherwise it's a change from a profile copy with the same device id
        // (import to another PC, restoring an older copy), which must be applied like a remote one, or the data would
        // diverge without any error.
        if c.h.dev == own {
            let seen = outbox::known(&tx, &c.t, &c.u)?.is_some_and(|(kh, _)| kh >= c.h);
            if seen || outbox::queued_at(&tx, &c.t, &c.u)?.is_some() {
                outbox::remember(&tx, &c.t, &c.u, &c.h, c.d.is_none())?;
                continue;
            }
        }
        run(&tx, c, &own, &mut out, &mut touched)?;
    }
    // Changes that were waiting for their records: keep trying while something succeeds.
    loop {
        let waiting: Vec<String> = tx
            .prepare("SELECT change FROM sync_pending")?
            .query_map([], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        let before = out.applied;
        for w in &waiting {
            let c: Change = serde_json::from_str(w)?;
            tx.execute(
                "DELETE FROM sync_pending WHERE tbl = ?1 AND uid = ?2",
                params![c.t, c.u],
            )?;
            run(&tx, &c, &own, &mut out, &mut touched)?;
        }
        if out.applied == before {
            break;
        }
    }
    out.waiting = tx.query_row("SELECT count(*) FROM sync_pending", [], |r| {
        r.get::<_, i64>(0)
    })? as usize;
    outbox::save_clock(&tx, &k)?;
    outbox::set_meta(&tx, "capture", if outbox::is_on(&tx)? { "1" } else { "0" })?;
    normalize::after_apply(&tx, &touched, now)?;
    tx.commit()?;
    Ok(out)
}

fn run(
    conn: &Connection,
    c: &Change,
    own: &str,
    out: &mut Outcome,
    touched: &mut Vec<(String, String)>,
) -> AppResult<()> {
    match step(conn, c, own)? {
        Step::Done { changed, conflict } => {
            out.applied += 1;
            out.conflicts += conflict as usize;
            if changed {
                out.tables.insert(c.t.clone());
                touched.push((c.t.clone(), c.u.clone()));
            }
        }
        Step::Wait => {
            conn.execute(
                "INSERT INTO sync_pending(tbl, uid, change) VALUES (?1, ?2, ?3)
                 ON CONFLICT(tbl, uid) DO UPDATE SET change = excluded.change WHERE json_extract(excluded.change, '$.h') > json_extract(sync_pending.change, '$.h')",
                params![c.t, c.u, serde_json::to_string(c)?],
            )?;
        }
        Step::Skip => {}
    }
    Ok(())
}

fn merge(s: &Spec, winner: &Data, loser: &Data) -> Data {
    let mut m = winner.clone();
    for (col, rule) in s.merge {
        let (a, b) = (
            winner.get(*col).and_then(Value::as_i64),
            loser.get(*col).and_then(Value::as_i64),
        );
        let v = match rule {
            Merge::MinNonNull => match (a, b) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            },
            Merge::Max => match (a, b) {
                (Some(a), Some(b)) => Some(a.max(b)),
                (a, b) => a.or(b),
            },
        };
        m.insert((*col).into(), v.map(Value::from).unwrap_or(Value::Null));
    }
    m
}

/// The losing text version goes to history, with the same name on all devices (so it isn't duplicated).
fn keep_loser(conn: &Connection, s: &Spec, uid: &str, loser: &Data, stamp: &Hlc) -> AppResult<()> {
    let vuid = format!("{uid}~{stamp}");
    let text = |k: &str| {
        loser
            .get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    match s.keep {
        Some(Keep::NoteVersion) => {
            conn.execute(
                "INSERT INTO note_versions(note_id, title, body, saved_at, uid) VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT(uid) DO NOTHING",
                params![uid, text("title"), text("body"), loser.get("updated_at").and_then(Value::as_i64).unwrap_or(stamp.pt), vuid],
            )?;
            outbox::touch(conn, "note_versions", &vuid)?;
        }
        Some(Keep::ReportVersion) => {
            conn.execute(
                "INSERT INTO report_versions(day, content, saved_at, uid) VALUES (?1, ?2, ?3, ?4) ON CONFLICT(uid) DO NOTHING",
                params![uid, text("content"), loser.get("updated_at").and_then(Value::as_i64).unwrap_or(stamp.pt), vuid],
            )?;
            outbox::touch(conn, "report_versions", &vuid)?;
        }
        None => {}
    }
    Ok(())
}

fn same_text(s: &Spec, a: &Data, b: &Data) -> bool {
    let cols: &[&str] = match s.keep {
        Some(Keep::NoteVersion) => &["title", "body"],
        Some(Keep::ReportVersion) => &["content"],
        None => &[],
    };
    cols.iter().all(|c| a.get(*c) == b.get(*c))
}

fn step(conn: &Connection, c: &Change, own: &str) -> AppResult<Step> {
    let Some(s) = spec(&c.t) else {
        return Ok(Step::Skip); // a table from a newer app version — it doesn't exist here
    };
    if c.u.is_empty() || c.u.len() > MAX_UID {
        return Err(AppError::Invalid(crate::tr!(SyncBadRecordName)));
    }
    if s.table == revocations::TABLE && !revocations::admit(conn, &c.u, c.d.as_ref())? {
        return Ok(Step::Skip);
    }
    let known = outbox::known(conn, &c.t, &c.u)?;
    let queued = outbox::queued_at(conn, &c.t, &c.u)?;
    // We already have exactly this version (a batch redelivered), so it's accounted for even if a local edit waits on
    // top of it: merging with it would roll back the new data.
    if let Some((kh, _)) = &known
        && *kh == c.h
    {
        return Ok(Step::Skip);
    }
    if let Some((kh, _)) = &known
        && *kh >= c.h
        && queued.is_none()
    {
        // We already have this or a newer version. If it's a concurrent text edit, the loser goes to history.
        if c.b.as_ref() != Some(kh)
            && *kh != c.h
            && let (Some(_), Some(d)) = (s.keep, &c.d)
            && let Some(local) = rows::read(conn, s, &c.u)?
            && !same_text(s, &local, d)
        {
            keep_loser(conn, s, &c.u, d, &c.h)?;
            return Ok(Step::Done {
                changed: true,
                conflict: true,
            });
        }
        return Ok(Step::Skip);
    }
    let local = rows::read(conn, s, &c.u)?;
    let concurrent = queued.is_some()
        || match &known {
            Some((kh, _)) => c.b.as_ref() != Some(kh),
            None => local.is_some(),
        };
    // Whose version is newer. A not-yet-sent own edit has a tentative stamp from the moment it happened.
    let local_stamp = match (queued, &known) {
        (Some(at), Some((kh, _))) => Some(kh.clone().max(Hlc::new(at, 0, own))),
        (Some(at), None) => Some(Hlc::new(at, 0, own)),
        (None, Some((kh, _))) => Some(kh.clone()),
        (None, None) => None,
    };
    let incoming_wins = !concurrent || local_stamp.as_ref().is_none_or(|l| c.h > *l);
    let (winner, loser) = if incoming_wins {
        (c.d.clone(), local.clone())
    } else {
        (local.clone(), c.d.clone())
    };
    let mut fin = match (&winner, &loser) {
        (Some(w), Some(l)) if concurrent => Some(merge(s, w, l)),
        // Edit versus deletion: the edit wins regardless of which is newer, so new data isn't lost.
        (None, Some(l)) if concurrent => Some(l.clone()),
        _ => winner.clone(),
    };
    if concurrent
        && let (Some(w), Some(l)) = (&winner, &loser)
        && s.keep.is_some()
        && !same_text(s, w, l)
    {
        let stamp = if incoming_wins {
            local_stamp.clone().unwrap_or_else(|| c.h.clone())
        } else {
            c.h.clone()
        };
        keep_loser(conn, s, &c.u, l, &stamp)?;
    }
    // A remote deletion doesn't delete a record to which data that is not sent yet was added here.
    if fin.is_none() && local.is_some() && rows::has_new_children(conn, s, &c.u)? {
        fin = local.clone();
    }
    let changed = fin != local;
    if changed {
        match &fin {
            Some(d) => {
                if let Err(m) = rows::write(conn, s, &c.u, d)? {
                    log::info!(
                        "sync: {}/{} is waiting for {}/{}",
                        c.t,
                        c.u,
                        m.target,
                        m.uid
                    );
                    return Ok(Step::Wait);
                }
            }
            None => rows::delete(conn, s, &c.u)?,
        }
    }
    outbox::remember(conn, &c.t, &c.u, &c.h, c.d.is_none())?;
    // A local edit that wasn't beaten stays in the queue; if the outcome isn't what arrived, it has to be broadcast
    // (merge, restoring a deleted record).
    if fin != c.d {
        outbox::touch(conn, &c.t, &c.u)?;
    } else if queued.is_some() {
        outbox::unqueue(conn, &c.t, &c.u)?;
    }
    Ok(Step::Done {
        changed,
        conflict: concurrent,
    })
}
