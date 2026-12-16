//! Change capture. Database triggers notice every insert, update and delete in sync tables themselves —
//! whatever code made them — so no change gets lost because of a forgotten call.
//!
//! * A new record always gets a `uid` (even when sync is off), so the record has a global name.
//! * Changes go into the `sync_outbox` queue only while sync is on (`capture` = 1). While
//!   applying remote changes `capture` = 0 — so they aren't sent back.
//! * A record deleted with sync on leaves a snapshot in `sync_graveyard`: if another device meanwhile
//!   added something new to it, the record comes back instead of losing the new data.
//!
//! Triggers are recreated on every database open from the tables' current columns, so a new column in a
//! future migration automatically lands in snapshots.

use rusqlite::{Connection, OptionalExtension, params};

use super::schema::{Key, SPECS, Spec};
use crate::error::AppResult;

/// Migration 15: global identifiers and sync service tables.
pub const MIGRATION: &str = r#"
ALTER TABLE event_series ADD COLUMN uid TEXT;
ALTER TABLE events ADD COLUMN uid TEXT;
ALTER TABLE event_reminders ADD COLUMN uid TEXT;
ALTER TABLE event_comments ADD COLUMN uid TEXT;
ALTER TABLE messages ADD COLUMN uid TEXT;
ALTER TABLE note_versions ADD COLUMN uid TEXT;
ALTER TABLE tasks ADD COLUMN uid TEXT;
ALTER TABLE task_intervals ADD COLUMN uid TEXT;
ALTER TABLE process_steps ADD COLUMN uid TEXT;
ALTER TABLE report_versions ADD COLUMN uid TEXT;
UPDATE event_series SET uid = lower(hex(randomblob(16)));
UPDATE events SET uid = lower(hex(randomblob(16)));
UPDATE event_reminders SET uid = lower(hex(randomblob(16)));
UPDATE event_comments SET uid = lower(hex(randomblob(16)));
UPDATE messages SET uid = lower(hex(randomblob(16)));
UPDATE note_versions SET uid = lower(hex(randomblob(16)));
UPDATE tasks SET uid = lower(hex(randomblob(16)));
UPDATE task_intervals SET uid = lower(hex(randomblob(16)));
UPDATE process_steps SET uid = lower(hex(randomblob(16)));
UPDATE report_versions SET uid = lower(hex(randomblob(16)));
CREATE UNIQUE INDEX event_series_uid ON event_series(uid);
CREATE UNIQUE INDEX events_uid ON events(uid);
CREATE UNIQUE INDEX event_reminders_uid ON event_reminders(uid);
CREATE UNIQUE INDEX event_comments_uid ON event_comments(uid);
CREATE UNIQUE INDEX messages_uid ON messages(uid);
CREATE UNIQUE INDEX note_versions_uid ON note_versions(uid);
CREATE UNIQUE INDEX tasks_uid ON tasks(uid);
CREATE UNIQUE INDEX task_intervals_uid ON task_intervals(uid);
CREATE UNIQUE INDEX process_steps_uid ON process_steps(uid);
CREATE UNIQUE INDEX report_versions_uid ON report_versions(uid);

-- on: sync is enabled; capture: record changes now (on and not applying remote ones);
-- device: this device's name; clock: HLC clock state.
CREATE TABLE sync_meta (k TEXT PRIMARY KEY, v TEXT NOT NULL);
INSERT INTO sync_meta(k, v) VALUES ('on', '0'), ('capture', '0');

-- Outgoing change queue: only "what changed" — data is read from the table at send time, so
-- a hundred note autosaves between sends are one change.
CREATE TABLE sync_outbox (
    tbl TEXT NOT NULL,
    uid TEXT NOT NULL,
    seq INTEGER NOT NULL,
    at INTEGER NOT NULL,
    PRIMARY KEY (tbl, uid)
);
CREATE INDEX sync_outbox_seq ON sync_outbox(seq);

-- Last known version of each record (ours sent or a remote one applied).
CREATE TABLE sync_rows (
    tbl TEXT NOT NULL,
    uid TEXT NOT NULL,
    hlc TEXT NOT NULL,
    deleted INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (tbl, uid)
) WITHOUT ROWID;

-- Snapshots of deleted records (local ids), to restore a record if something new was added to it on another device.
CREATE TABLE sync_graveyard (
    tbl TEXT NOT NULL,
    uid TEXT NOT NULL,
    local_id INTEGER,
    data TEXT NOT NULL,
    at INTEGER NOT NULL,
    PRIMARY KEY (tbl, uid)
);
CREATE INDEX sync_graveyard_local ON sync_graveyard(tbl, local_id);

-- Remote changes that can't be applied yet: the record they reference hasn't arrived.
CREATE TABLE sync_pending (
    tbl TEXT NOT NULL,
    uid TEXT NOT NULL,
    change TEXT NOT NULL,
    PRIMARY KEY (tbl, uid)
);
"#;

/// Change time: the device clock (in tests, set in `sync_meta.now`, so the order of actions is exact).
/// Migration 16 (0.41.0): which attachments are already on the sync server.
pub const MIGRATION_FILES: &str = r#"
    CREATE TABLE sync_files (id TEXT PRIMARY KEY);
"#;

pub const NOW_MS: &str = "coalesce((SELECT CAST(v AS INTEGER) FROM sync_meta WHERE k = 'now'), CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER))";
const CAPTURE: &str = "(SELECT v FROM sync_meta WHERE k = 'capture') = '1'";
const ON: &str = "(SELECT v FROM sync_meta WHERE k = 'on') = '1'";

pub fn columns(conn: &Connection, table: &str) -> AppResult<Vec<String>> {
    Ok(conn
        .prepare(&format!("SELECT name FROM pragma_table_info('{table}')"))?
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<Result<_, _>>()?)
}

/// Queue a row: `row` is the row alias (NEW/OLD), `from` is where to take it from (or empty).
fn enqueue(s: &Spec, row: &str, from: &str) -> String {
    format!(
        "INSERT INTO sync_outbox(tbl, uid, seq, at)
           SELECT '{t}', {row}.{u}, (SELECT coalesce(max(seq), 0) + 1 FROM sync_outbox), {NOW_MS} {from} WHERE {CAPTURE} AND {only} {and}
           ON CONFLICT(tbl, uid) DO UPDATE SET seq = excluded.seq, at = excluded.at;",
        t = s.table,
        u = s.uid_col(),
        only = s.only_sql(row),
        and = if from.is_empty() { String::new() } else { format!("AND {row}.rowid = NEW.rowid") },
    )
}

fn triggers(conn: &Connection, s: &Spec) -> AppResult<Vec<String>> {
    let t = s.table;
    let u = s.uid_col();
    let cols = columns(conn, t)?;
    let mut out = Vec::new();
    // Insert: global name (deterministic if the rule yields one not yet taken, otherwise random), then the queue.
    let insert = if s.key == Key::Uid {
        let rule = s.uid_rule.unwrap_or("NULL");
        format!(
            "CREATE TRIGGER sync_{t}_ins AFTER INSERT ON {t} BEGIN
               UPDATE {t} SET uid = coalesce(
                   (SELECT c FROM (SELECT ({rule}) AS c) WHERE c IS NOT NULL AND NOT EXISTS (SELECT 1 FROM {t} x WHERE x.uid = c)),
                   lower(hex(randomblob(16))))
                 WHERE rowid = NEW.rowid AND uid IS NULL;
               DELETE FROM sync_graveyard WHERE tbl = '{t}' AND uid = (SELECT uid FROM {t} WHERE rowid = NEW.rowid);
               {q}
             END;",
            q = enqueue(s, "r", &format!("FROM {t} r")),
        )
    } else {
        format!(
            "CREATE TRIGGER sync_{t}_ins AFTER INSERT ON {t} BEGIN
               DELETE FROM sync_graveyard WHERE tbl = '{t}' AND uid = NEW.{u};
               {q}
             END;",
            q = enqueue(s, "NEW", ""),
        )
    };
    out.push(insert);
    out.push(format!(
        "CREATE TRIGGER sync_{t}_upd AFTER UPDATE ON {t} WHEN NEW.{u} IS NOT NULL BEGIN {q} END;",
        q = enqueue(s, "NEW", "")
    ));
    let json = cols
        .iter()
        .map(|c| format!("'{c}', OLD.{c}"))
        .collect::<Vec<_>>()
        .join(", ");
    let local_id = if s.key == Key::Uid { "OLD.id" } else { "NULL" };
    out.push(format!(
        "CREATE TRIGGER sync_{t}_del BEFORE DELETE ON {t} WHEN OLD.{u} IS NOT NULL AND {ON} BEGIN
           INSERT OR REPLACE INTO sync_graveyard(tbl, uid, local_id, data, at) VALUES ('{t}', OLD.{u}, {local_id}, json_object({json}), {NOW_MS});
           {q}
         END;",
        q = enqueue(s, "OLD", ""),
    ));
    Ok(out)
}

/// (Re)creates triggers for all sync tables. Safe to call on every database open.
pub fn install(conn: &Connection) -> AppResult<()> {
    let mut sql = String::from("BEGIN;");
    for s in SPECS {
        for kind in ["ins", "upd", "del"] {
            sql.push_str(&format!("DROP TRIGGER IF EXISTS sync_{}_{kind};", s.table));
        }
        for t in triggers(conn, s)? {
            sql.push_str(&t);
        }
    }
    sql.push_str("COMMIT;");
    conn.execute_batch(&sql)?;
    Ok(())
}

pub fn meta(conn: &Connection, k: &str) -> AppResult<Option<String>> {
    Ok(conn
        .query_row("SELECT v FROM sync_meta WHERE k = ?1", [k], |r| r.get(0))
        .optional()?)
}

pub fn set_meta(conn: &Connection, k: &str, v: &str) -> AppResult<()> {
    conn.execute(
        "INSERT INTO sync_meta(k, v) VALUES (?1, ?2) ON CONFLICT(k) DO UPDATE SET v = excluded.v",
        params![k, v],
    )?;
    Ok(())
}

pub fn is_on(conn: &Connection) -> AppResult<bool> {
    Ok(meta(conn, "on")?.as_deref() == Some("1"))
}

/// Queue a record manually (when triggers are off — while applying remote changes).
pub fn touch(conn: &Connection, table: &str, uid: &str) -> AppResult<()> {
    if !is_on(conn)? {
        return Ok(());
    }
    conn.execute(
        &format!(
            "INSERT INTO sync_outbox(tbl, uid, seq, at) VALUES (?1, ?2, (SELECT coalesce(max(seq), 0) + 1 FROM sync_outbox), {})
             ON CONFLICT(tbl, uid) DO UPDATE SET seq = excluded.seq, at = excluded.at",
            NOW_MS
        ),
        params![table, uid],
    )?;
    Ok(())
}
