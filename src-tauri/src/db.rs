//! Encrypted profile database (SQLCipher) and schema migrations.
//!
//! A new app version upgrades the schema the first time it opens a profile; before any migration the database file is
//! copied to `backups/` (the copy is encrypted too).

use crate::tr;
use std::path::Path;

use rusqlite::Connection;

use crate::crypto::{self, SecretKey};
use crate::error::{AppError, AppResult};

/// Migrations in order. Index + 1 = schema version (`PRAGMA user_version`). Only ever append.
const MIGRATIONS: &[&str] = &[
    // 1 — initial schema
    r#"
    CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);

    CREATE TABLE messages (
        id INTEGER PRIMARY KEY,
        day TEXT NOT NULL,
        created_at INTEGER NOT NULL,
        kind TEXT NOT NULL DEFAULT 'text',      -- text | event
        body TEXT NOT NULL DEFAULT '',
        event_id INTEGER
    );
    CREATE INDEX messages_day ON messages(day, created_at);

    CREATE TABLE attachments (
        id TEXT PRIMARY KEY,
        message_id INTEGER,
        day TEXT NOT NULL,
        name TEXT NOT NULL,
        mime TEXT NOT NULL,
        size INTEGER NOT NULL,
        kind TEXT NOT NULL,                      -- image | file | link | sound | avatar
        url TEXT,
        created_at INTEGER NOT NULL
    );
    CREATE INDEX attachments_day ON attachments(day);
    CREATE INDEX attachments_message ON attachments(message_id);

    CREATE TABLE tasks (
        id INTEGER PRIMARY KEY,
        message_id INTEGER,
        title TEXT NOT NULL,
        day TEXT NOT NULL,
        state TEXT NOT NULL,                     -- running | paused | done
        created_at INTEGER NOT NULL,
        done_at INTEGER
    );
    CREATE TABLE task_intervals (
        id INTEGER PRIMARY KEY,
        task_id INTEGER NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
        start_at INTEGER NOT NULL,
        end_at INTEGER
    );
    CREATE INDEX task_intervals_task ON task_intervals(task_id);

    CREATE TABLE reports (
        day TEXT PRIMARY KEY,
        content TEXT NOT NULL,
        updated_at INTEGER NOT NULL
    );
    CREATE TABLE report_versions (
        id INTEGER PRIMARY KEY,
        day TEXT NOT NULL,
        content TEXT NOT NULL,
        saved_at INTEGER NOT NULL
    );
    CREATE INDEX report_versions_day ON report_versions(day, saved_at);

    CREATE TABLE events (
        id INTEGER PRIMARY KEY,
        title TEXT NOT NULL,
        kind TEXT NOT NULL,                      -- event | countdown
        start_at INTEGER NOT NULL,
        day TEXT NOT NULL,
        status TEXT NOT NULL DEFAULT 'planned',  -- planned | done | missed
        created_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL
    );
    CREATE INDEX events_day ON events(day);
    CREATE TABLE event_reminders (
        id INTEGER PRIMARY KEY,
        event_id INTEGER NOT NULL REFERENCES events(id) ON DELETE CASCADE,
        offset_min INTEGER NOT NULL,
        fire_at INTEGER NOT NULL,
        fired INTEGER NOT NULL DEFAULT 0
    );
    CREATE INDEX event_reminders_due ON event_reminders(fired, fire_at);
    CREATE TABLE event_comments (
        id INTEGER PRIMARY KEY,
        event_id INTEGER NOT NULL REFERENCES events(id) ON DELETE CASCADE,
        body TEXT NOT NULL,
        created_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL
    );

    CREATE TABLE process_steps (
        id INTEGER PRIMARY KEY,
        ref_type TEXT NOT NULL,                  -- task | event
        ref_id INTEGER NOT NULL,
        position INTEGER NOT NULL,
        title TEXT NOT NULL,
        body TEXT NOT NULL DEFAULT '',
        created_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL
    );
    CREATE INDEX process_steps_ref ON process_steps(ref_type, ref_id, position);
    "#,
    // 2 (0.4.0): steps of an entry with tracked time belong to its task. They used to stay on the entry and vanished
    // from "Processes" and the report. Put them after the task's steps, keeping order.
    r#"
    UPDATE process_steps
    SET position = position + 100000 + coalesce((SELECT max(p.position) + 1 FROM process_steps p
            WHERE p.ref_type = 'task' AND p.position < 100000 AND p.ref_id = (SELECT t.id FROM tasks t WHERE t.message_id = process_steps.ref_id ORDER BY t.id DESC LIMIT 1)), 0),
        ref_id = (SELECT t.id FROM tasks t WHERE t.message_id = process_steps.ref_id ORDER BY t.id DESC LIMIT 1),
        ref_type = 'task'
    WHERE ref_type = 'message' AND EXISTS (SELECT 1 FROM tasks t WHERE t.message_id = process_steps.ref_id);
    "#,
    // 3 (0.6.0): entry mark (emoji or symbols) — display only, not included in the report.
    "ALTER TABLE messages ADD COLUMN mark TEXT NOT NULL DEFAULT '';",
    // 4 (0.7.0): recurring events. A series is a rule plus a template; its events are ordinary `events` rows
    // created ahead of time, so reminders, states and comments work for them unchanged.
    r#"
    CREATE TABLE event_series (
        id INTEGER PRIMARY KEY,
        rule TEXT NOT NULL,                      -- daily | weekdays | weekly | monthly
        title TEXT NOT NULL,
        first_day TEXT NOT NULL,
        time TEXT NOT NULL,                      -- HH:MM local time
        until_day TEXT,                          -- inclusive; NULL means no end
        offsets TEXT NOT NULL DEFAULT '[]',      -- JSON: reminder minutes before the event
        filled_to TEXT NOT NULL                  -- the day up to which events are already created
    );
    ALTER TABLE events ADD COLUMN series_id INTEGER REFERENCES event_series(id) ON DELETE SET NULL;
    CREATE INDEX events_series ON events(series_id, day);
    "#,
    // 5 (0.8.0): notes. A tree of folders and notes; search uses an FTS5 full-text index (it holds
    // the same content as the table and is encrypted along with the database).
    r#"
    CREATE TABLE notes (
        id TEXT PRIMARY KEY,
        parent_id TEXT,
        kind TEXT NOT NULL,                      -- folder | note
        title TEXT NOT NULL,
        icon TEXT NOT NULL DEFAULT '',
        body TEXT NOT NULL DEFAULT '',
        position INTEGER NOT NULL DEFAULT 0,
        favorite INTEGER NOT NULL DEFAULT 0,
        created_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL,
        deleted_at INTEGER
    );
    CREATE INDEX notes_parent ON notes(parent_id, position);
    CREATE VIRTUAL TABLE notes_fts USING fts5(id UNINDEXED, title, body, tokenize = 'unicode61 remove_diacritics 2');
    "#,
    // 6 (0.10.0): photos, audio, video and files in notes — attachments tagged with their note.
    r#"
    ALTER TABLE attachments ADD COLUMN note_id TEXT;
    CREATE INDEX attachments_note ON attachments(note_id);
    "#,
    // 7 (0.11.0): note version history and reminders from a note.
    r#"
    CREATE TABLE note_versions (
        id INTEGER PRIMARY KEY,
        note_id TEXT NOT NULL,
        title TEXT NOT NULL,
        body TEXT NOT NULL,
        saved_at INTEGER NOT NULL
    );
    CREATE INDEX note_versions_note ON note_versions(note_id, saved_at);
    ALTER TABLE events ADD COLUMN note_id TEXT;
    "#,
    // 8 (0.14.0): Flow channels — an agent in a terminal in a project folder. Processes don't survive restarts;
    // only the channel settings are stored.
    r#"
    CREATE TABLE flow_channels (
        id INTEGER PRIMARY KEY,
        name TEXT NOT NULL,
        dir TEXT NOT NULL,
        agent TEXT NOT NULL,                     -- claude | opencode | gemini | codex | custom
        command TEXT NOT NULL DEFAULT '',        -- for custom
        position INTEGER NOT NULL DEFAULT 0,
        created_at INTEGER NOT NULL
    );
    "#,
    // 9 (0.15.0): Flow agent API keys — in the encrypted database, never handed to the UI.
    r#"
    CREATE TABLE agent_keys (
        agent TEXT PRIMARY KEY,
        api_key TEXT NOT NULL,
        updated_at INTEGER NOT NULL
    );
    "#,
    // 10 (0.17.0): "In progress" event timer — a task linked to the event.
    r#"
    ALTER TABLE tasks ADD COLUMN event_id INTEGER;
    CREATE INDEX tasks_event ON tasks(event_id);
    "#,
    // 11 (0.18.0): agent work in a Flow channel as a task, plus a report line from the conversation.
    r#"
    ALTER TABLE tasks ADD COLUMN channel_id INTEGER;
    ALTER TABLE tasks ADD COLUMN detail TEXT;
    CREATE INDEX tasks_channel ON tasks(channel_id, day);
    "#,
    // 12 (0.20.0): how many times "task running for N hours" was already reminded — to avoid repeats.
    r#"
    ALTER TABLE tasks ADD COLUMN long_reminded INTEGER NOT NULL DEFAULT 0;
    "#,
    // 13 (0.23.0): subtopics — a step can have its own steps at any depth. An empty parent means
    // a top-level step, so existing steps stay as they were. All tree nodes carry the root ref.
    r#"
    ALTER TABLE process_steps ADD COLUMN parent_id INTEGER;
    CREATE INDEX process_steps_parent ON process_steps(parent_id);
    "#,
    // 14 (0.25.0): whether a topic and a sub-item are expanded in the report. Empty means the default: a topic shows
    // its subtopics, a sub-item only its title.
    r#"
    ALTER TABLE messages ADD COLUMN report_open INTEGER;
    ALTER TABLE process_steps ADD COLUMN report_open INTEGER;
    "#,
    // 15 (0.40.0): global record names and internal sync tables.
    crate::sync::capture::MIGRATION,
    // 16 (0.41.0): attachments already uploaded to the sync server.
    crate::sync::capture::MIGRATION_FILES,
    // 17: starting Claude Code without permission prompts became a setting, off by default. The schema is the same;
    // existing profiles get the setting turned on, see [`UPGRADE_ONLY`].
    "",
    // 18 (0.59.3): when a process was cancelled, see `store::cancel`.
    r#"
    ALTER TABLE messages ADD COLUMN cancelled_at INTEGER;
    ALTER TABLE tasks ADD COLUMN cancelled_at INTEGER;
    "#, // 19 (0.61.0): the own agent's conversation in a Flow channel, one row per message in the OpenAI chat format. Local
    // to this device, like the channel itself; removed with the channel.
    r#"
    CREATE TABLE local_messages (
        id INTEGER PRIMARY KEY,
        channel_id INTEGER NOT NULL,
        body TEXT NOT NULL,                      -- JSON: role, content, reasoning, tool_calls, tool_call_id
        created_at INTEGER NOT NULL
    );
    CREATE INDEX local_messages_channel ON local_messages(channel_id, id);
    "#,
    // 20 (0.62.0): own-agent conversations as a list per project, synced directly between the person's own computers
    // (not through the sync server). A conversation belongs to a project (git origin or folder name), not to a channel,
    // so the same project's channel on another computer finds it. Messages get a stable id and an order; rows from 0.61
    // are given a conversation when their channel is first opened (`store::local_messages::adopt`). A deleted
    // conversation stays as a mark, so the deletion reaches the other computers.
    r#"
    CREATE TABLE local_conversations (
        id TEXT PRIMARY KEY,
        project TEXT NOT NULL,
        branch_of TEXT,                          -- a copy that went its own way on another computer
        created_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL,
        deleted INTEGER NOT NULL DEFAULT 0
    );
    CREATE INDEX local_conversations_project ON local_conversations(project, updated_at);
    ALTER TABLE local_messages ADD COLUMN conversation_id TEXT;
    ALTER TABLE local_messages ADD COLUMN uid TEXT;
    ALTER TABLE local_messages ADD COLUMN seq INTEGER;
    CREATE UNIQUE INDEX local_messages_uid ON local_messages(conversation_id, uid);
    CREATE INDEX local_messages_conversation ON local_messages(conversation_id, seq);
    CREATE TABLE local_channel_project (
        channel_id INTEGER PRIMARY KEY,          -- a project set by hand for a channel
        project TEXT NOT NULL
    );
    CREATE TABLE local_peers (
        id TEXT PRIMARY KEY,                     -- the other computer's key
        name TEXT NOT NULL DEFAULT '',
        addr TEXT NOT NULL DEFAULT '',           -- host:port typed by the person (own VPN); empty: found on the network
        last_sync INTEGER,
        blocked INTEGER NOT NULL DEFAULT 0       -- forgotten: not let in again by its beacon, only by a new code
    );
    "#,
    // 21 (0.65.0): a permanent random name for Flow channels (an id is given again after a deletion, and another device
    // could then act on the wrong channel) and a revision, so that an edit made on old data is refused.
    r#"
    ALTER TABLE flow_channels ADD COLUMN uid TEXT NOT NULL DEFAULT '';
    ALTER TABLE flow_channels ADD COLUMN revision INTEGER NOT NULL DEFAULT 1;
    UPDATE flow_channels SET uid = lower(hex(randomblob(16)));
    CREATE UNIQUE INDEX flow_channels_uid ON flow_channels(uid);
    CREATE TRIGGER flow_channels_uid_fixed BEFORE UPDATE OF uid ON flow_channels
    BEGIN SELECT RAISE(ABORT, 'uid is permanent'); END;
    "#,
    // 22 (0.65.0): keys that are no longer let in, on any of the person's computers.
    crate::revocations::MIGRATION,
    // 23 (0.65.0): remote Flow — this device's key, the devices let in, known computers, the log.
    crate::store::remote::MIGRATION,
];

/// Extra steps for profiles that existed before the given schema version; a newly created profile skips them. 17:
/// Claude Code was always started without permission prompts, so existing profiles keep that until the user turns it
/// off (`flow::agents::SKIP_PERMISSIONS_SETTING`).
const UPGRADE_ONLY: &[(u32, &str)] = &[(
    17,
    "INSERT OR IGNORE INTO settings(key, value) VALUES ('flowClaudeSkipPermissions', 'true');",
)];

pub fn latest_version() -> u32 {
    MIGRATIONS.len() as u32
}

/// Opens (or creates) the encrypted database. Wrong key → [`AppError::WrongSecret`].
pub fn open(path: &Path, key: &SecretKey) -> AppResult<Connection> {
    let conn = Connection::open(path)?;
    let hex = zeroize::Zeroizing::new(crypto::to_hex(key.as_ref()));
    // The PRAGMA string contains the same key, so it is wiped after use too.
    let pragma = zeroize::Zeroizing::new(format!("PRAGMA key = \"x'{}'\";", hex.as_str()));
    conn.execute_batch(pragma.as_str())?;
    // Key check: SQLCipher reports a wrong key only on the first read.
    if conn
        .query_row("SELECT count(*) FROM sqlite_master", [], |r| {
            r.get::<_, i64>(0)
        })
        .is_err()
    {
        return Err(AppError::WrongSecret);
    }
    conn.execute_batch(
        "PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;",
    )?;
    Ok(conn)
}

pub fn schema_version(conn: &Connection) -> AppResult<u32> {
    Ok(conn.query_row("PRAGMA user_version", [], |r| r.get(0))?)
}

/// Applies new migrations. If the database already had data, copies it to `backups_dir` first.
/// Returns the backup path if one was made.
pub fn migrate(
    conn: &mut Connection,
    db_path: &Path,
    backups_dir: &Path,
) -> AppResult<Option<std::path::PathBuf>> {
    let backup = migrate_with(conn, db_path, backups_dir, MIGRATIONS)?;
    prepare(conn)?;
    Ok(backup)
}

fn migrate_with(
    conn: &mut Connection,
    db_path: &Path,
    backups_dir: &Path,
    migrations: &[&str],
) -> AppResult<Option<std::path::PathBuf>> {
    let current = schema_version(conn)?;
    let latest = migrations.len() as u32;
    if current > latest {
        return Err(AppError::Conflict(tr!(
            DataFromNewerVersion,
            current = current,
            latest = latest
        )));
    }
    if current == latest {
        return Ok(None);
    }
    let mut backup = None;
    if current > 0 {
        std::fs::create_dir_all(backups_dir)?;
        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
        let target = backups_dir.join(format!("data-schema{current}-{stamp}.db"));
        std::fs::copy(db_path, &target)?;
        backup = Some(target);
    }
    if current == 0 {
        // A new profile: the whole schema in one transaction. An interrupted creation then leaves version 0, so a
        // non-zero version always means a profile that was really in use (what `UPGRADE_ONLY` relies on).
        let tx = conn.transaction()?;
        for sql in migrations {
            tx.execute_batch(sql)?;
        }
        tx.pragma_update(None, "user_version", latest)?;
        tx.commit()?;
        return Ok(None);
    }
    for (i, sql) in migrations.iter().enumerate().skip(current as usize) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        let version = (i + 1) as u32;
        for (_, extra) in UPGRADE_ONLY.iter().filter(|(v, _)| *v == version) {
            tx.execute_batch(extra)?;
        }
        tx.pragma_update(None, "user_version", version)?;
        tx.commit()?;
    }
    Ok(backup)
}

/// Prepares an opened database for use: sync triggers matching the current table columns.
pub fn prepare(conn: &Connection) -> AppResult<()> {
    if schema_version(conn)? >= 15 {
        crate::sync::capture::install(conn)?;
    }
    Ok(())
}

#[cfg(test)]
pub fn migrations_for_tests() -> &'static [&'static str] {
    MIGRATIONS
}

#[cfg(test)]
pub fn open_memory_for_tests() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
    for sql in MIGRATIONS {
        conn.execute_batch(sql).unwrap();
    }
    conn.pragma_update(None, "user_version", latest_version())
        .unwrap();
    crate::sync::capture::install(&conn).unwrap();
    conn
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_database_gets_latest_schema_without_backup() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("data.db");
        let key = crypto::random_key();
        let mut c = open(&p, &key).unwrap();
        assert_eq!(
            migrate(&mut c, &p, &d.path().join("backups")).unwrap(),
            None
        );
        assert_eq!(schema_version(&c).unwrap(), latest_version());
    }

    #[test]
    fn database_file_is_not_plaintext() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("data.db");
        let key = crypto::random_key();
        let mut c = open(&p, &key).unwrap();
        migrate(&mut c, &p, d.path()).unwrap();
        c.execute("INSERT INTO messages(day, created_at, body) VALUES ('2026-11-30', 1, 'ДУЖЕ-СЕКРЕТНИЙ-ЗВІТ')", []).unwrap();
        c.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);").unwrap();
        drop(c);
        let raw = std::fs::read(&p).unwrap();
        assert!(!raw.starts_with(b"SQLite format 3"));
        let needle = "ДУЖЕ-СЕКРЕТНИЙ-ЗВІТ".as_bytes();
        assert!(!raw.windows(needle.len()).any(|w| w == needle));
    }

    #[test]
    fn wrong_key_is_rejected() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("data.db");
        let mut c = open(&p, &crypto::random_key()).unwrap();
        migrate(&mut c, &p, d.path()).unwrap();
        drop(c);
        assert!(matches!(
            open(&p, &crypto::random_key()),
            Err(AppError::WrongSecret)
        ));
    }

    #[test]
    fn upgrade_from_older_schema_keeps_data_and_makes_backup() {
        // A "previous version" database (migration 1 only) with data → a "new version" with an extra migration.
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("data.db");
        let key = crypto::random_key();
        let mut c = open(&p, &key).unwrap();
        migrate_with(&mut c, &p, d.path(), &MIGRATIONS[..1]).unwrap();
        c.execute(
            "INSERT INTO messages(day, created_at, body) VALUES ('2026-11-30', 1, 'старе')",
            [],
        )
        .unwrap();
        drop(c);

        let mut c = open(&p, &key).unwrap();
        let next = [
            MIGRATIONS[0],
            "ALTER TABLE messages ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0;",
        ];
        let backup = migrate_with(&mut c, &p, &d.path().join("backups"), &next)
            .unwrap()
            .expect("a backup must exist");
        assert!(backup.exists());
        let (body, pinned): (String, i64) = c
            .query_row("SELECT body, pinned FROM messages", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!((body.as_str(), pinned), ("старе", 0));
        assert_eq!(schema_version(&c).unwrap(), 2);
        // The backup opens with the same key and contains the pre-migration data.
        let b = open(&backup, &key).unwrap();
        assert_eq!(schema_version(&b).unwrap(), 1);
    }

    #[test]
    fn upgrade_from_0_5_keeps_entries_and_adds_empty_mark() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("data.db");
        let key = crypto::random_key();
        let mut c = open(&p, &key).unwrap();
        migrate_with(&mut c, &p, d.path(), &MIGRATIONS[..2]).unwrap();
        c.execute(
            "INSERT INTO messages(day, created_at, body) VALUES ('2026-11-30', 1, 'запис 0.5')",
            [],
        )
        .unwrap();
        migrate(&mut c, &p, &d.path().join("backups")).unwrap();
        let (body, mark): (String, String) = c
            .query_row("SELECT body, mark FROM messages", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!((body.as_str(), mark.as_str()), ("запис 0.5", ""));
    }

    #[test]
    fn upgrade_from_0_6_keeps_events_and_reminders_outside_any_series() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("data.db");
        let key = crypto::random_key();
        let mut c = open(&p, &key).unwrap();
        migrate_with(&mut c, &p, d.path(), &MIGRATIONS[..3]).unwrap();
        c.execute("INSERT INTO events(title, kind, start_at, day, created_at, updated_at) VALUES ('Fair', 'event', 5, '2026-12-01', 1, 1)", []).unwrap();
        c.execute(
            "INSERT INTO event_reminders(event_id, offset_min, fire_at) VALUES (1, 15, 0)",
            [],
        )
        .unwrap();
        migrate(&mut c, &p, &d.path().join("backups")).unwrap();
        let e = crate::store::events::get(&c, 1).unwrap();
        assert_eq!(
            (e.title.as_str(), e.series_id, e.reminders.len()),
            ("Fair", None, 1)
        );
    }

    #[test]
    fn upgrade_from_0_7_keeps_events_and_starts_with_empty_encrypted_notes() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("data.db");
        let key = crypto::random_key();
        let mut c = open(&p, &key).unwrap();
        migrate_with(&mut c, &p, d.path(), &MIGRATIONS[..4]).unwrap();
        c.execute("INSERT INTO events(title, kind, start_at, day, created_at, updated_at) VALUES ('Fair', 'event', 5, '2026-12-01', 1, 1)", []).unwrap();
        migrate(&mut c, &p, &d.path().join("backups")).unwrap();
        assert_eq!(crate::store::events::get(&c, 1).unwrap().title, "Fair");
        assert_eq!(
            crate::notes::storage(&c),
            crate::notes::Storage::Db,
            "by default — encrypted in the profile"
        );
        use crate::notes::NotesStore;
        let st = crate::notes::db::DbStore::new(&c);
        assert!(st.list().unwrap().is_empty());
        st.create(None, crate::notes::NOTE, "Перша", "текст", 1)
            .unwrap();
        assert_eq!(st.search("текст", 5).unwrap().len(), 1);
    }

    #[test]
    fn upgrade_from_0_9_keeps_attachments_and_marks_none_as_note_files() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("data.db");
        let key = crypto::random_key();
        let mut c = open(&p, &key).unwrap();
        migrate_with(&mut c, &p, d.path(), &MIGRATIONS[..5]).unwrap();
        c.execute("INSERT INTO attachments(id, day, name, mime, size, kind, created_at) VALUES ('a1', '2026-12-01', 'скан.png', 'image/png', 3, 'image', 1)", []).unwrap();
        migrate(&mut c, &p, &d.path().join("backups")).unwrap();
        let note: Option<String> = c
            .query_row("SELECT note_id FROM attachments WHERE id = 'a1'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(note, None);
        assert_eq!(
            crate::store::attachments::for_day(&c, "2026-12-01")
                .unwrap()
                .len(),
            1,
            "the day's old attachments are intact"
        );
    }

    #[test]
    fn upgrade_from_0_10_keeps_events_and_reminder_offers_the_note() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("data.db");
        let key = crypto::random_key();
        let mut c = open(&p, &key).unwrap();
        migrate_with(&mut c, &p, d.path(), &MIGRATIONS[..6]).unwrap();
        c.execute("INSERT INTO events(title, kind, start_at, day, created_at, updated_at) VALUES ('Fair', 'event', 5, '2026-12-01', 1, 1)", []).unwrap();
        migrate(&mut c, &p, &d.path().join("backups")).unwrap();
        use crate::store::events;
        assert_eq!(events::get(&c, 1).unwrap().note_id, None);
        let e = events::create(&c, "Water the flowers", 10 * 60_000, &[5], 0).unwrap();
        assert_eq!(
            events::set_note(&c, e.id, Some("n-1"))
                .unwrap()
                .note_id
                .as_deref(),
            Some("n-1")
        );
        let due = events::take_due(&c, 10 * 60_000).unwrap();
        assert_eq!(
            due.iter()
                .find(|r| r.event_id == e.id)
                .and_then(|r| r.note_id.clone())
                .as_deref(),
            Some("n-1")
        );
    }

    #[test]
    fn upgrade_from_0_13_keeps_notes_and_adds_empty_channels() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("data.db");
        let key = crypto::random_key();
        let mut c = open(&p, &key).unwrap();
        migrate_with(&mut c, &p, d.path(), &MIGRATIONS[..7]).unwrap();
        c.execute("INSERT INTO notes(id, kind, title, body, created_at, updated_at) VALUES ('n1', 'note', 'План', 'x', 1, 1)", []).unwrap();
        let backup = migrate(&mut c, &p, &d.path().join("backups")).unwrap();
        assert!(backup.is_some(), "backup before migration");
        let title: String = c
            .query_row("SELECT title FROM notes WHERE id = 'n1'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(title, "План");
        assert!(crate::store::channels::list(&c).unwrap().is_empty());
        crate::store::channels::create(&c, "Workflowice", "/p/Workflowice", "claude", "").unwrap();
        assert_eq!(crate::store::channels::list(&c).unwrap().len(), 1);
    }

    #[test]
    fn upgrade_from_0_14_keeps_channels_and_adds_key_storage() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("data.db");
        let key = crypto::random_key();
        let mut c = open(&p, &key).unwrap();
        migrate_with(&mut c, &p, d.path(), &MIGRATIONS[..8]).unwrap();
        c.execute("INSERT INTO flow_channels(name, dir, agent, created_at) VALUES ('W', '/p/w', 'claude', 1)", []).unwrap();
        assert!(
            migrate(&mut c, &p, &d.path().join("backups"))
                .unwrap()
                .is_some(),
            "backup before migration"
        );
        assert_eq!(crate::store::channels::list(&c).unwrap().len(), 1);
        crate::store::agent_keys::set(&c, "codex", Some("sk-test-0000")).unwrap();
        assert!(crate::store::agent_keys::has(&c, "codex").unwrap());
    }

    #[test]
    fn upgrade_from_0_64_keeps_channels_and_gives_each_its_own_uid() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("data.db");
        let key = crypto::random_key();
        let mut c = open(&p, &key).unwrap();
        migrate_with(&mut c, &p, d.path(), &MIGRATIONS[..20]).unwrap();
        c.execute_batch(
            "INSERT INTO flow_channels(id, name, dir, agent, command, position, created_at) VALUES
                (3, 'Сайт', '/p/site', 'claude', '', 1, 10),
                (7, 'Сервер', '/p/srv', 'custom', 'npm run dev', 0, 20),
                (9, 'Бот', '/p/bot', 'codex', '', 2, 30);",
        )
        .unwrap();
        assert!(
            migrate(&mut c, &p, &d.path().join("backups"))
                .unwrap()
                .is_some(),
            "backup before migration"
        );
        let list = crate::store::channels::list(&c).unwrap();
        let old: Vec<_> = list
            .iter()
            .map(|c| {
                (
                    c.id,
                    c.name.as_str(),
                    c.dir.as_str(),
                    c.agent.as_str(),
                    c.command.as_str(),
                    c.created_at,
                )
            })
            .collect();
        assert_eq!(
            old,
            [
                (7, "Сервер", "/p/srv", "custom", "npm run dev", 20),
                (3, "Сайт", "/p/site", "claude", "", 10),
                (9, "Бот", "/p/bot", "codex", "", 30),
            ]
        );
        let uids: std::collections::HashSet<_> = list.iter().map(|c| &c.uid).collect();
        assert_eq!(uids.len(), 3, "each its own");
        assert!(uids.iter().all(|u| u.len() == 32));
        assert!(list.iter().all(|c| c.revision == 1));
        // Opening the profile again changes nothing.
        assert!(migrate(&mut c, &p, d.path()).unwrap().is_none());
        assert_eq!(crate::store::channels::list(&c).unwrap(), list);
    }

    #[test]
    fn upgrade_from_0_16_keeps_tasks_and_events_and_links_timers() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("data.db");
        let key = crypto::random_key();
        let mut c = open(&p, &key).unwrap();
        migrate_with(&mut c, &p, d.path(), &MIGRATIONS[..9]).unwrap();
        // Data in the 0.16 format (no event_id column) — via raw SQL.
        c.execute_batch(
            "INSERT INTO tasks(id, title, day, state, created_at) VALUES (1, 'Стара задача', '2026-12-01', 'done', 1000);
             INSERT INTO events(id, title, kind, start_at, day, status, created_at, updated_at) VALUES (1, 'Дзвінок', 'event', 2000000000000, '2033-05-18', 'planned', 0, 0);",
        )
        .unwrap();
        let (tid, e) = (1i64, 1i64);
        assert!(
            migrate(&mut c, &p, &d.path().join("backups"))
                .unwrap()
                .is_some(),
            "backup before migration"
        );
        let t = crate::store::tasks::get(&c, tid).unwrap();
        assert_eq!((t.title.as_str(), t.event_id), ("Стара задача", None));
        let e = crate::store::events::set_status(&c, e, "in_progress", 2_000_000_000_000).unwrap();
        assert_eq!(e.timer.unwrap().state, "running");
    }

    #[test]
    fn upgrade_from_0_17_keeps_tasks_and_adds_agent_work() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("data.db");
        let key = crypto::random_key();
        let mut c = open(&p, &key).unwrap();
        migrate_with(&mut c, &p, d.path(), &MIGRATIONS[..10]).unwrap();
        // Data in the 0.17 format (no channel_id or detail) — via raw SQL.
        c.execute_batch(
            "INSERT INTO tasks(id, title, day, state, created_at, event_id) VALUES (1, 'Baking', '2026-12-02', 'paused', 1000, 3);
             INSERT INTO task_intervals(task_id, start_at, end_at) VALUES (1, 1000, 61000);",
        )
        .unwrap();
        assert!(
            migrate(&mut c, &p, &d.path().join("backups"))
                .unwrap()
                .is_some(),
            "backup before migration"
        );
        let t = crate::store::tasks::get(&c, 1).unwrap();
        assert_eq!(
            (
                t.title.as_str(),
                t.event_id,
                t.channel_id,
                t.detail.as_deref(),
                t.total_ms(0)
            ),
            ("Baking", Some(3), None, None, 60_000)
        );
        let a = crate::store::tasks::create_for_channel(&c, 4, "Сайт · Codex", "2026-12-02", 5000)
            .unwrap();
        assert_eq!(
            crate::store::tasks::for_channel(&c, 4, "2026-12-02")
                .unwrap()
                .unwrap()
                .id,
            a.id
        );
    }

    #[test]
    fn upgrade_from_0_19_keeps_running_task_and_starts_long_reminders_from_zero() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("data.db");
        let key = crypto::random_key();
        let mut c = open(&p, &key).unwrap();
        migrate_with(&mut c, &p, d.path(), &MIGRATIONS[..11]).unwrap();
        c.execute_batch(
            "INSERT INTO tasks(id, title, day, state, created_at) VALUES (1, 'Pie of the year', '2026-12-02', 'running', 0);
             INSERT INTO task_intervals(task_id, start_at) VALUES (1, 0);",
        )
        .unwrap();
        assert!(
            migrate(&mut c, &p, &d.path().join("backups"))
                .unwrap()
                .is_some(),
            "backup before migration"
        );
        let t = crate::store::tasks::get(&c, 1).unwrap();
        assert_eq!(
            (t.title.as_str(), t.state.as_str()),
            ("Pie of the year", "running")
        );
        let hour = 3_600_000;
        let long = crate::store::tasks::take_long(&c, 3 * hour, 2 * hour).unwrap();
        assert_eq!(
            long.iter().map(|l| (l.id, l.times)).collect::<Vec<_>>(),
            vec![(1, 1)]
        );
    }

    #[test]
    fn upgrade_from_0_22_keeps_steps_as_first_level_details() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("data.db");
        let key = crypto::random_key();
        let mut c = open(&p, &key).unwrap();
        migrate_with(&mut c, &p, d.path(), &MIGRATIONS[..12]).unwrap();
        c.execute_batch(
            "INSERT INTO messages(id, day, created_at, kind, body) VALUES (1, '2026-12-03', 0, 'text', 'Saturday fair');
             INSERT INTO process_steps(ref_type, ref_id, position, title, body, created_at, updated_at) VALUES
               ('message', 1, 0, 'flour', '', 0, 0), ('message', 1, 1, 'pies', '', 0, 0);",
        )
        .unwrap();
        assert!(
            migrate(&mut c, &p, &d.path().join("backups"))
                .unwrap()
                .is_some(),
            "backup before migration"
        );
        let steps = crate::store::processes::list(&c, "message", 1).unwrap();
        assert_eq!(
            steps
                .iter()
                .map(|s| (s.title.as_str(), s.parent_id))
                .collect::<Vec<_>>(),
            vec![("flour", None), ("pies", None)]
        );
        let v = crate::store::processes::add(
            &c,
            "message",
            1,
            Some(steps[0].id),
            "the sack is empty",
            "",
            1,
        )
        .unwrap();
        let disk = v.iter().find(|s| s.title == "the sack is empty").unwrap();
        assert_eq!(
            disk.parent_id,
            Some(steps[0].id),
            "after the migration a step can have its own steps"
        );
    }

    #[test]
    fn upgrade_from_0_24_keeps_the_report_as_it_was() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("data.db");
        let key = crypto::random_key();
        let mut c = open(&p, &key).unwrap();
        migrate_with(&mut c, &p, d.path(), &MIGRATIONS[..13]).unwrap();
        c.execute_batch(
            "INSERT INTO messages(id, day, created_at, kind, body) VALUES (1, '2026-12-03', 0, 'text', 'Saturday fair');
             INSERT INTO process_steps(id, ref_type, ref_id, position, title, body, created_at, updated_at, parent_id) VALUES
               (1, 'message', 1, 0, 'flour', '', 0, 0, NULL), (2, 'message', 1, 0, 'empty sack', '', 0, 0, 1);",
        )
        .unwrap();
        assert!(
            migrate(&mut c, &p, &d.path().join("backups"))
                .unwrap()
                .is_some(),
            "backup before migration"
        );
        assert_eq!(
            crate::store::messages::get(&c, 1).unwrap().report_open,
            None
        );
        crate::store::reports::save(&c, "2026-12-03", "- Saturday fair", 0).unwrap();
        assert_eq!(
            crate::compose::compose(&c, "2026-12-03", false, crate::compose::Lang::Uk, 0).unwrap(),
            "- Saturday fair\n  - flour"
        );
    }

    const SKIP: &str = crate::flow::agents::SKIP_PERMISSIONS_SETTING;

    /// Before this setting existed, Claude Code always ran without permission prompts: whichever version an existing
    /// profile comes from, it keeps working that way until the user turns it off, and the next sign-in doesn't turn it
    /// back on.
    #[test]
    fn existing_profiles_keep_claude_without_prompts_after_the_update() {
        for from in 1..=16 {
            let d = tempfile::tempdir().unwrap();
            let p = d.path().join("data.db");
            let key = crypto::random_key();
            let mut c = open(&p, &key).unwrap();
            migrate_with(&mut c, &p, d.path(), &MIGRATIONS[..from]).unwrap();
            drop(c);
            let mut c = open(&p, &key).unwrap();
            migrate(&mut c, &p, &d.path().join("b")).unwrap();
            let get = |c: &Connection| crate::store::settings::get(c, SKIP).unwrap();
            assert_eq!(get(&c), Some(serde_json::json!(true)), "from schema {from}");
            crate::store::settings::set(&c, SKIP, &serde_json::json!(false)).unwrap();
            migrate(&mut c, &p, &d.path().join("b")).unwrap();
            assert_eq!(
                get(&c),
                Some(serde_json::json!(false)),
                "the user's choice stays"
            );
        }
    }

    #[test]
    fn new_profiles_start_with_claude_asking_for_permission() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("data.db");
        let key = crypto::random_key();
        let mut c = open(&p, &key).unwrap();
        migrate(&mut c, &p, d.path()).unwrap();
        assert_eq!(crate::store::settings::get(&c, SKIP).unwrap(), None);
        migrate(&mut c, &p, d.path()).unwrap();
        assert_eq!(
            crate::store::settings::get(&c, SKIP).unwrap(),
            None,
            "second sign-in"
        );
    }

    /// A crash while a profile is being created must not leave a half-built database that looks like an existing one.
    #[test]
    fn an_interrupted_creation_leaves_no_partial_schema() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("data.db");
        let key = crypto::random_key();
        let mut c = open(&p, &key).unwrap();
        let broken = [MIGRATIONS[0], MIGRATIONS[1], "NOT SQL;"];
        assert!(migrate_with(&mut c, &p, d.path(), &broken).is_err());
        assert_eq!(schema_version(&c).unwrap(), 0);
        migrate(&mut c, &p, d.path()).unwrap();
        assert_eq!(crate::store::settings::get(&c, SKIP).unwrap(), None);
    }

    #[test]
    fn newer_schema_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("data.db");
        let key = crypto::random_key();
        let mut c = open(&p, &key).unwrap();
        c.pragma_update(None, "user_version", latest_version() + 1)
            .unwrap();
        assert!(matches!(
            migrate(&mut c, &p, d.path()),
            Err(AppError::Conflict(_))
        ));
    }

    #[test]
    fn migration_2_moves_entry_steps_to_its_task_in_order() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("data.db");
        let key = crypto::random_key();
        let mut c = open(&p, &key).unwrap();
        migrate_with(&mut c, &p, d.path(), &MIGRATIONS[..1]).unwrap();
        c.execute_batch(
            "INSERT INTO messages(id, day, created_at, body) VALUES (1, '2026-11-30', 1, 'Baking'), (2, '2026-11-30', 2, 'Нотатка');
             INSERT INTO tasks(id, message_id, title, day, state, created_at) VALUES (7, 1, 'Baking', '2026-11-30', 'paused', 3);
             INSERT INTO process_steps(ref_type, ref_id, position, title, created_at, updated_at) VALUES
               ('task', 7, 0, 'крок задачі', 1, 1),
               ('message', 1, 1, 'другий', 1, 1), ('message', 1, 0, 'перший', 1, 1),
               ('message', 2, 0, 'без таймера', 1, 1);",
        )
        .unwrap();
        migrate_with(&mut c, &p, &d.path().join("b"), MIGRATIONS).unwrap();
        let task: Vec<String> = c
            .prepare("SELECT title FROM process_steps WHERE ref_type = 'task' AND ref_id = 7 ORDER BY position, id").unwrap()
            .query_map([], |r| r.get(0)).unwrap().collect::<Result<_, _>>().unwrap();
        assert_eq!(task, vec!["крок задачі", "перший", "другий"]);
        let left: i64 = c
            .query_row(
                "SELECT count(*) FROM process_steps WHERE ref_type = 'message' AND ref_id = 2",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            left, 1,
            "steps of an entry without a timer stay on the entry"
        );
    }

    #[test]
    fn upgrade_from_0_64_keeps_channels_and_leaves_remote_access_off_with_no_devices() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("data.db");
        let key = crypto::random_key();
        let mut c = open(&p, &key).unwrap();
        migrate_with(&mut c, &p, d.path(), &MIGRATIONS[..20]).unwrap();
        c.execute(
            "INSERT INTO flow_channels(name, dir, agent, created_at) VALUES ('Site', '/p/site', 'claude', 1)",
            [],
        )
        .unwrap();
        // Another computer trusted by 0.62 for conversations: that trust gives no remote access.
        c.execute("INSERT INTO local_peers(id, name) VALUES ('k', 'PC')", [])
            .unwrap();
        migrate(&mut c, &p, &d.path().join("backups")).unwrap();
        assert_eq!(crate::store::channels::list(&c).unwrap()[0].name, "Site");
        use crate::store::remote;
        assert!(!remote::is_on(&c).unwrap());
        assert!(remote::devices(&c).unwrap().is_empty());
        assert!(remote::hosts(&c).unwrap().is_empty());
        let all = crate::store::settings::all(&c).unwrap();
        assert!(all.keys().all(|k| !k.contains("remote")), "{all:?}");
    }

    #[test]
    fn remote_access_is_never_synced() {
        let c = open_memory_for_tests();
        let of = |t: &str| {
            c.query_row(
                "SELECT count(*) FROM sqlite_master WHERE type = 'trigger' AND tbl_name = ?1 AND name LIKE 'sync%'",
                [t],
                |r| r.get::<_, i64>(0),
            )
            .unwrap()
        };
        assert!(of("messages") > 0);
        for t in [
            "remote_meta",
            "remote_devices",
            "remote_hosts",
            "remote_log",
            "remote_revoked",
        ] {
            assert_eq!(of(t), 0, "{t}");
            assert!(
                crate::sync::schema::SPECS.iter().all(|s| s.table != t),
                "{t}"
            );
        }
    }
}
