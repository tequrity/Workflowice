//! Enabling sync, the queue of local changes and sending them.

use rusqlite::{Connection, OptionalExtension, params};

use super::Change;
pub use super::capture::{is_on, meta, set_meta, touch};
use super::hlc::{Clock, Hlc};
use super::rows;
use super::schema::{Key, SPECS, spec};
use crate::error::AppResult;

pub fn device(conn: &Connection) -> AppResult<Option<String>> {
    meta(conn, "device")
}

pub fn clock(conn: &Connection) -> AppResult<Clock> {
    let dev = device(conn)?.unwrap_or_else(|| "local".into());
    Ok(Clock::decode(
        &dev,
        &meta(conn, "clock")?.unwrap_or_default(),
    ))
}

pub fn save_clock(conn: &Connection, k: &Clock) -> AppResult<()> {
    set_meta(conn, "clock", &k.encode())
}

/// Enables sync on this device: sets the device name (if not set yet) and queues all records, because changes weren't
/// recorded while sync was off. Anything deleted in that time also goes out as a deletion.
pub fn enable(conn: &Connection, now: i64) -> AppResult<String> {
    let tx = conn.unchecked_transaction()?;
    let dev = match device(&tx)? {
        Some(d) => d,
        None => {
            let d = uuid::Uuid::new_v4().simple().to_string()[..16].to_string();
            set_meta(&tx, "device", &d)?;
            d
        }
    };
    set_meta(&tx, "on", "1")?;
    set_meta(&tx, "capture", "1")?;
    for s in SPECS {
        let u = s.uid_col();
        tx.execute(
            &format!(
                "INSERT INTO sync_outbox(tbl, uid, seq, at)
                   SELECT '{t}', r.{u}, (SELECT coalesce(max(seq), 0) FROM sync_outbox) + row_number() OVER (ORDER BY r.rowid), ?1
                   FROM {t} r WHERE r.{u} IS NOT NULL AND {only} AND 1
                 ON CONFLICT(tbl, uid) DO NOTHING",
                t = s.table,
                only = s.only_sql("r"),
            ),
            [now],
        )?;
        tx.execute(
            &format!(
                "INSERT INTO sync_outbox(tbl, uid, seq, at)
                   SELECT k.tbl, k.uid, (SELECT coalesce(max(seq), 0) FROM sync_outbox) + row_number() OVER (ORDER BY k.uid), ?1
                   FROM sync_rows k WHERE k.tbl = '{t}' AND k.deleted = 0 AND NOT EXISTS (SELECT 1 FROM {t} r WHERE r.{u} = k.uid)
                 ON CONFLICT(tbl, uid) DO NOTHING",
                t = s.table,
            ),
            [now],
        )?;
    }
    let mut k = clock(&tx)?;
    k.dev = dev.clone();
    save_clock(&tx, &k)?;
    tx.commit()?;
    Ok(dev)
}

/// Disables sync: the app works purely locally and the queue is cleared. Knowledge of record versions is kept so that
/// re-enabling doesn't duplicate records.
pub fn disable(conn: &Connection) -> AppResult<()> {
    let tx = conn.unchecked_transaction()?;
    set_meta(&tx, "on", "0")?;
    set_meta(&tx, "capture", "0")?;
    tx.execute("DELETE FROM sync_outbox", [])?;
    tx.execute("DELETE FROM sync_graveyard", [])?;
    tx.execute("DELETE FROM sync_pending", [])?;
    tx.commit()?;
    Ok(())
}

/// Forgets the link on an open profile database, also before the profile became a session (a profile copy).
/// `wiped` — the vault is gone: both the key and what's known about it.
pub fn forget_conn(c: &Connection, wiped: bool) -> AppResult<()> {
    {
        disable(c)?;
        // The pipe to the forgotten link closes now, not at the next start.
        if let Some(v) = meta(c, "vault")? {
            super::net::close_front(&v);
        }
        let tx = c.unchecked_transaction()?;
        tx.execute(
            "DELETE FROM sync_meta WHERE k IN ('server', 'token', 'sdev', 'skew', 'source')",
            [],
        )?;
        // The direct path's keys of this link (`direct_*`; the `direct` switch itself stays): a copied profile must
        // not reuse the device key.
        tx.execute(
            r"DELETE FROM sync_meta WHERE k LIKE 'direct\_%' ESCAPE '\'",
            [],
        )?;
        tx.execute("DELETE FROM sync_files", [])?;
        if wiped {
            // The vault is gone: the key and what's known about it go too.
            tx.execute(
                "DELETE FROM sync_meta WHERE k IN ('vault', 'vkey', 'cursor', 'epoch')",
                [],
            )?;
            tx.execute("DELETE FROM sync_rows", [])?;
        }
        tx.commit()?;
        Ok(())
    }
}

pub fn pending_count(conn: &Connection) -> AppResult<i64> {
    Ok(conn.query_row("SELECT count(*) FROM sync_outbox", [], |r| r.get(0))?)
}

/// A batch of local changes to send. After a successful send, call [`ack`].
#[derive(Debug, Default)]
pub struct Batch {
    pub changes: Vec<Change>,
    marks: Vec<(String, String, i64)>,
}

impl Batch {
    /// The queue was empty (a batch without a single mark).
    pub fn is_empty(&self) -> bool {
        self.marks.is_empty()
    }
}

/// Collects up to `limit` changes from the queue in the order they happened. Data is the record's current state.
pub fn collect(conn: &Connection, limit: usize) -> AppResult<Batch> {
    let mut k = clock(conn)?;
    let skew = skew(conn)?;
    let queued: Vec<(String, String, i64, i64)> = conn
        .prepare("SELECT tbl, uid, seq, at FROM sync_outbox ORDER BY seq LIMIT ?1")?
        .query_map([limit as i64], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })?
        .collect::<Result<_, _>>()?;
    let mut b = Batch::default();
    for (t, u, seq, at) in queued {
        b.marks.push((t.clone(), u.clone(), seq));
        let Some(s) = spec(&t) else { continue };
        let d = rows::read(conn, s, &u)?;
        let known = known(conn, &t, &u)?;
        if d.is_none() && known.as_ref().is_none_or(|(_, del)| *del) {
            continue; // created and deleted between sends, or the record isn't synced — nothing to report
        }
        b.changes.push(Change {
            t,
            u,
            h: k.tick(at + skew),
            b: known.map(|(h, _)| h),
            d,
        });
    }
    save_clock(conn, &k)?;
    Ok(b)
}

/// The server accepted the batch: changes leave the queue (unless the record changed again), versions become known.
pub fn ack(conn: &Connection, b: &Batch) -> AppResult<()> {
    let tx = conn.unchecked_transaction()?;
    for (t, u, seq) in &b.marks {
        tx.execute(
            "DELETE FROM sync_outbox WHERE tbl = ?1 AND uid = ?2 AND seq = ?3",
            params![t, u, seq],
        )?;
    }
    for c in &b.changes {
        remember(&tx, &c.t, &c.u, &c.h, c.d.is_none())?;
    }
    tx.commit()?;
    Ok(())
}

pub fn known(conn: &Connection, t: &str, u: &str) -> AppResult<Option<(Hlc, bool)>> {
    let r: Option<(String, i64)> = conn
        .query_row(
            "SELECT hlc, deleted FROM sync_rows WHERE tbl = ?1 AND uid = ?2",
            params![t, u],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    Ok(match r {
        Some((h, d)) => Some((Hlc::parse(&h)?, d != 0)),
        None => None,
    })
}

pub fn remember(conn: &Connection, t: &str, u: &str, h: &Hlc, deleted: bool) -> AppResult<()> {
    conn.execute(
        "INSERT INTO sync_rows(tbl, uid, hlc, deleted) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(tbl, uid) DO UPDATE SET hlc = excluded.hlc, deleted = excluded.deleted WHERE excluded.hlc > sync_rows.hlc",
        params![t, u, h.to_string(), deleted as i64],
    )?;
    Ok(())
}

pub fn queued_at(conn: &Connection, t: &str, u: &str) -> AppResult<Option<i64>> {
    Ok(conn
        .query_row(
            "SELECT at FROM sync_outbox WHERE tbl = ?1 AND uid = ?2",
            params![t, u],
            |r| r.get(0),
        )
        .optional()?)
}

pub fn unqueue(conn: &Connection, t: &str, u: &str) -> AppResult<()> {
    conn.execute(
        "DELETE FROM sync_outbox WHERE tbl = ?1 AND uid = ?2",
        params![t, u],
    )?;
    Ok(())
}

/// Table key — for external code (e.g. to find a task's global name).
pub fn is_uid_table(t: &str) -> bool {
    spec(t).is_some_and(|s| s.key == Key::Uid)
}

/// How far the server clock is ahead of ours, ms: change stamps use the shared time, so a device with a lagging clock
/// doesn't lose every concurrent edit.
pub fn skew(conn: &Connection) -> AppResult<i64> {
    Ok(meta(conn, "skew")?
        .and_then(|v| v.parse().ok())
        .unwrap_or(0))
}

/// Full vault state for a snapshot on the server: every known record in its latest version, deleted ones as
/// deletions (so a lagging device removes them too). Only when our own queue is empty.
pub fn snapshot(conn: &Connection) -> AppResult<Vec<Change>> {
    let mut out = Vec::new();
    for s in SPECS {
        let rows: Vec<(String, String, bool)> = conn
            .prepare("SELECT uid, hlc, deleted FROM sync_rows WHERE tbl = ?1 ORDER BY hlc")?
            .query_map([s.table], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? != 0))
            })?
            .collect::<Result<_, _>>()?;
        for (u, h, deleted) in rows {
            let Ok(h) = Hlc::parse(&h) else { continue };
            let d = if deleted {
                None
            } else {
                rows::read(conn, s, &u)?
            };
            if d.is_none() && !deleted {
                continue; // the record is no longer synced (e.g. the task was moved into a channel)
            }
            out.push(Change {
                t: s.table.to_string(),
                u,
                h,
                b: None,
                d,
            });
        }
    }
    Ok(out)
}
