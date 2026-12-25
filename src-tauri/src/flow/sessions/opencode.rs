//! OpenCode sessions: an SQLite database (`$XDG_DATA_HOME/opencode/opencode.db`, `OPENCODE_DB` names another) with
//! tables `session` (one row per session, `directory` = its folder; rows with a `parent_id` are subagents'),
//! `message` and `part` (JSON in `data`). Read only, never written: its rows reference each other, and OpenCode's own
//! `opencode import` is the way to add one. Resumed with `-s <id>` (checked against 1.19).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags};
use serde_json::Value;

use super::{Session, Store, home, same_dir, short_title, valid_id};
use crate::flow::transcripts::{Conversation, Turn, Who};

pub struct OpenCode;

fn db_path(env: &HashMap<String, String>) -> Option<PathBuf> {
    let data = env
        .get("XDG_DATA_HOME")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .or_else(|| home(env).map(|h| h.join(".local").join("share")))?
        .join("opencode");
    let p = match env.get("OPENCODE_DB").filter(|d| !d.is_empty()) {
        Some(d) if Path::new(d).is_absolute() => PathBuf::from(d),
        Some(d) => data.join(d),
        None => data.join("opencode.db"),
    };
    p.is_file().then_some(p)
}

fn open(env: &HashMap<String, String>) -> Option<Connection> {
    Connection::open_with_flags(
        db_path(env)?,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()
}

fn sessions(conn: &Connection, cwd: &Path) -> Option<Vec<Session>> {
    let mut st = conn
        .prepare(
            "SELECT id, title, directory, time_created, time_updated FROM session \
             WHERE parent_id IS NULL AND time_archived IS NULL ORDER BY time_updated DESC",
        )
        .ok()?;
    let rows = st
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, Option<i64>>(3)?,
                r.get::<_, Option<i64>>(4)?,
            ))
        })
        .ok()?;
    let mut out = vec![];
    for (id, title, dir, created, updated) in rows.flatten() {
        if !same_dir(&dir, cwd) || !valid_id(&id) {
            continue;
        }
        // Until the model names it, the title is a placeholder: show the first message instead.
        let title = if title.starts_with("New session - ") {
            first_message(conn, &id).unwrap_or(title)
        } else {
            title
        };
        let bytes = conn
            .query_row(
                "SELECT COALESCE(SUM(LENGTH(data)), 0) FROM part WHERE session_id = ?1",
                [&id],
                |r| r.get::<_, i64>(0),
            )
            .unwrap_or(0);
        out.push(Session {
            id,
            title: short_title(&title, 90),
            started: created,
            updated,
            bytes: u64::try_from(bytes).unwrap_or(0),
        });
    }
    Some(out)
}

/// Messages with their parts, in order: (role, time, part JSON).
pub(crate) fn parts(conn: &Connection, id: &str) -> Vec<(String, Option<i64>, Value)> {
    let Ok(mut st) = conn.prepare(
        "SELECT m.data, m.time_created, p.data FROM part p JOIN message m ON m.id = p.message_id \
         WHERE p.session_id = ?1 ORDER BY m.time_created, m.id, p.time_created, p.id",
    ) else {
        return vec![];
    };
    let Ok(rows) = st.query_map([id], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, Option<i64>>(1)?,
            r.get::<_, String>(2)?,
        ))
    }) else {
        return vec![];
    };
    rows.flatten()
        .filter_map(|(m, t, p)| {
            let m: Value = serde_json::from_str(&m).ok()?;
            let p: Value = serde_json::from_str(&p).ok()?;
            Some((m.get("role")?.as_str()?.to_string(), t, p))
        })
        .collect()
}

fn first_message(conn: &Connection, id: &str) -> Option<String> {
    parts(conn, id).into_iter().find_map(|(role, _, p)| {
        (role == "user" && p.get("type").and_then(Value::as_str) == Some("text"))
            .then(|| {
                p.get("text")
                    .and_then(Value::as_str)
                    .map(|t| t.trim().to_string())
            })
            .flatten()
            .filter(|t| !t.is_empty())
    })
}

fn conversation(conn: &Connection, id: &str) -> Conversation {
    use chrono::TimeZone;
    let mut turns: Vec<Turn> = vec![];
    for (role, t, p) in parts(conn, id) {
        let who = if role == "user" {
            Who::Person
        } else {
            Who::Agent
        };
        let at = t.and_then(|ms| chrono::Local.timestamp_millis_opt(ms).single());
        let (text, action) = match p.get("type").and_then(Value::as_str) {
            Some("text") if !p.get("synthetic").and_then(Value::as_bool).unwrap_or(false) => (
                p.get("text")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_string(),
                None,
            ),
            Some("tool") => (
                String::new(),
                p.get("tool").and_then(Value::as_str).map(str::to_string),
            ),
            _ => continue, // steps, reasoning, snapshots
        };
        if text.is_empty() && action.is_none() {
            continue;
        }
        match turns.last_mut() {
            Some(last) if last.who == who => {
                if !text.is_empty() {
                    if !last.text.is_empty() {
                        last.text.push_str("\n\n");
                    }
                    last.text.push_str(&text);
                }
                last.actions.extend(action);
            }
            _ => turns.push(Turn {
                who,
                at,
                text,
                actions: action.into_iter().collect(),
                media: vec![],
            }),
        }
    }
    Conversation {
        session: id.to_string(),
        started: turns.first().and_then(|t| t.at),
        turns,
    }
}

impl Store for OpenCode {
    fn list(&self, cwd: &Path, env: &HashMap<String, String>) -> Vec<Session> {
        open(env)
            .and_then(|c| sessions(&c, cwd))
            .unwrap_or_default()
    }

    fn chat(
        &self,
        cwd: &Path,
        env: &HashMap<String, String>,
        id: &str,
        known: Option<&str>,
    ) -> Option<super::Chat> {
        if !valid_id(id) {
            return None;
        }
        let conn = open(env)?;
        // The session's last change and how many parts it has: what the chat last saw, without reading the parts.
        let (stamp, dir): (String, String) = conn
            .query_row(
                "SELECT s.time_updated || ':' || (SELECT count(*) FROM part WHERE session_id = s.id), s.directory \
                 FROM session s WHERE s.id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .ok()?;
        // The other agents keep sessions by folder; here one database has them all.
        if !same_dir(&dir, cwd) {
            return None;
        }
        if known == Some(stamp.as_str()) {
            return Some(super::Chat { stamp, items: None });
        }
        Some(super::Chat {
            stamp,
            items: Some(crate::flow::feed::opencode(&parts(&conn, id))),
        })
    }
    fn resume_args(&self, id: &str) -> Vec<String> {
        vec!["-s".into(), id.into()]
    }

    fn export(
        &self,
        cwd: &Path,
        env: &HashMap<String, String>,
        id: &str,
    ) -> Option<(Conversation, Option<PathBuf>)> {
        let conn = open(env)?;
        if !valid_id(id) || !sessions(&conn, cwd)?.iter().any(|s| s.id == id) {
            return None;
        }
        let c = conversation(&conn, id);
        (!c.turns.is_empty()).then_some((c, None))
    }

    fn context_tokens(&self, _cwd: &Path, env: &HashMap<String, String>, id: &str) -> Option<u64> {
        let conn = open(env)?;
        let data: String = conn
            .query_row(
                "SELECT data FROM message WHERE session_id = ?1 ORDER BY time_created DESC LIMIT 1",
                [id],
                |r| r.get(0),
            )
            .ok()?;
        let v: Value = serde_json::from_str(&data).ok()?;
        let n = |p: &str| v.pointer(p).and_then(Value::as_u64).unwrap_or(0);
        let total = n("/tokens/input") + n("/tokens/cache/read") + n("/tokens/cache/write");
        (total > 0).then_some(total)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tables as OpenCode 1.19 creates them (the columns read here).
    fn db(path: &Path, cwd: &str) {
        let c = Connection::open(path).unwrap();
        c.execute_batch(
            "CREATE TABLE session (id TEXT PRIMARY KEY, parent_id TEXT, directory TEXT NOT NULL, title TEXT NOT NULL,
               time_created INTEGER NOT NULL, time_updated INTEGER NOT NULL, time_archived INTEGER);
             CREATE TABLE message (id TEXT PRIMARY KEY, session_id TEXT NOT NULL, time_created INTEGER NOT NULL,
               time_updated INTEGER NOT NULL, data TEXT NOT NULL);
             CREATE TABLE part (id TEXT PRIMARY KEY, message_id TEXT NOT NULL, session_id TEXT NOT NULL,
               time_created INTEGER NOT NULL, time_updated INTEGER NOT NULL, data TEXT NOT NULL);",
        )
        .unwrap();
        c.execute(
            "INSERT INTO session VALUES ('ses_a', NULL, ?1, 'New session - 2026-12-24', 1, 5, NULL),
               ('ses_sub', 'ses_a', ?1, 'sub', 1, 6, NULL), ('ses_other', NULL, '/else', 'x', 1, 7, NULL)",
            [cwd],
        )
        .unwrap();
        c.execute_batch(
            r#"INSERT INTO message VALUES ('m1','ses_a',1,1,'{"role":"user"}'),
                 ('m2','ses_a',2,2,'{"role":"assistant","tokens":{"input":100,"cache":{"read":900,"write":0}}}');
               INSERT INTO part VALUES ('p1','m1','ses_a',1,1,'{"type":"text","text":"Refactor the menu"}'),
                 ('p2','m2','ses_a',2,2,'{"type":"step-start"}'),
                 ('p3','m2','ses_a',3,3,'{"type":"tool","tool":"edit"}'),
                 ('p4','m2','ses_a',4,4,'{"type":"text","text":"Done"}');"#,
        )
        .unwrap();
    }

    #[test]
    fn sessions_of_this_folder_are_read_without_writing_the_database() {
        let (data, cwd) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let dir = data.path().join("opencode");
        std::fs::create_dir_all(&dir).unwrap();
        db(&dir.join("opencode.db"), &cwd.path().to_string_lossy());
        let env = HashMap::from([(
            "XDG_DATA_HOME".to_string(),
            data.path().to_string_lossy().into_owned(),
        )]);
        let got = OpenCode.list(cwd.path(), &env);
        assert_eq!(got.len(), 1, "no subagents, no other folders");
        assert_eq!(
            (got[0].id.as_str(), got[0].title.as_str()),
            ("ses_a", "Refactor the menu")
        );
        let (c, original) = OpenCode.export(cwd.path(), &env, "ses_a").unwrap();
        assert!(original.is_none());
        assert_eq!(c.turns[1].text, "Done");
        assert_eq!(c.turns[1].actions, ["edit"]);
        assert_eq!(
            OpenCode.context_tokens(cwd.path(), &env, "ses_a"),
            Some(1000)
        );
        assert!(OpenCode.export(cwd.path(), &env, "ses_other").is_none());
        assert!(OpenCode.chat(cwd.path(), &env, "ses_a", None).is_some());
        assert!(
            OpenCode.chat(cwd.path(), &env, "ses_other", None).is_none(),
            "a conversation of another folder"
        );
        assert!(OpenCode.import(cwd.path(), &env, Path::new("x")).is_err());
    }
}
