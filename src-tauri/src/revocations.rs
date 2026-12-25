//! "This device key is no longer let in": a list that only grows and that every computer of the person learns, so a
//! lost device removed on one computer is turned away by all of them.
//!
//! Two roads, either is enough: the end-to-end encrypted sync (the table `revocations`), and directly between
//! computers that sync conversations (`local::peers` sends its list with every exchange). What arrives by one road goes
//! on by the other.
//!
//! An entry can only take access away. There is no "undo" entry: deleting or changing one is refused by the database
//! and ignored when it comes from another device. A key on the list stays out for good; the device comes back by being
//! connected again, with a new key. Whatever does not look like an entry is skipped.
//!
//! Limits, by design. Anyone who holds the vault key (a stolen device that was not cut off from sync in time) or is an
//! allowed computer can add false entries. That only disconnects devices, which the person sees with the name the entry
//! came with and repairs by connecting them again. That name is what the writer claimed, not proof of who it was.
//! Versions before 0.65 do not know the table: they skip it and lose nothing, but they do not obey it either, and a
//! snapshot they make for the server leaves it out. So each device sends the list again once a day (`sync::engine`).

use std::sync::LazyLock;

use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tokio::sync::watch;

use crate::error::{AppError, AppResult};

/// The synced table.
pub const TABLE: &str = "revocations";
/// Entries taken from other devices at most; a person has a handful. Always kept: entries made here and those about a
/// key that has access here, or a flood of false entries would shield a device revoked after it.
const MAX_FOREIGN: i64 = 2000;
/// The longest name kept, in characters.
const MAX_NAME: usize = 48;

/// Migration 22 (0.65.0). `local_peers.port` — the last known port of a computer; `signed` — its beacons are signed, so
/// unsigned ones in its name are not believed.
pub const MIGRATION: &str = r#"
CREATE TABLE revocations (
    id TEXT PRIMARY KEY,                     -- "peer:<key>" or "remote:<key>"
    at INTEGER NOT NULL,                     -- when, ms
    by_name TEXT NOT NULL DEFAULT ''         -- the computer it was done on, as it called itself
);
CREATE TRIGGER revocations_no_delete BEFORE DELETE ON revocations
BEGIN SELECT RAISE(ABORT, 'a revocation is permanent'); END;
CREATE TRIGGER revocations_no_update BEFORE UPDATE ON revocations
BEGIN SELECT RAISE(ABORT, 'a revocation is permanent'); END;
ALTER TABLE local_peers ADD COLUMN port INTEGER NOT NULL DEFAULT 0;
ALTER TABLE local_peers ADD COLUMN signed INTEGER NOT NULL DEFAULT 0;
"#;

/// What the revoked key was for. The two never mix: removing a computer from conversation sync does not touch its
/// remote access, and the other way round.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A computer that syncs own-agent conversations.
    Peer,
    /// A device allowed to work with Flow remotely.
    Remote,
}

impl Kind {
    pub const fn prefix(self) -> &'static str {
        match self {
            Self::Peer => "peer:",
            Self::Remote => "remote:",
        }
    }
}

/// An entry as it travels directly between computers; the same fields as the synced table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    pub at: i64,
    #[serde(default)]
    pub by_name: String,
}

/// A revoked key, for the code that applies it and for the person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Revoked {
    pub key: String,
    pub at: i64,
    /// The computer that did it, by its own claim. Cleaned, safe to show as plain text.
    pub by: String,
}

static CHANGED: LazyLock<watch::Sender<u64>> = LazyLock::new(|| watch::channel(0).0);

/// Wakes when an entry was added by any road. Read the list again then: the signal may come a moment before the
/// transaction ends, and the database lock makes the reader wait for it.
pub fn watch() -> watch::Receiver<u64> {
    CHANGED.subscribe()
}

fn signal() {
    CHANGED.send_modify(|n| *n = n.wrapping_add(1));
}

/// A name that came from another device, made safe to show in one line: no control or invisible characters and none
/// that turn the text direction around, at most 48 characters.
pub fn clean_name(s: &str) -> String {
    let visible: String = s
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|c| {
            !c.is_control()
                && !matches!(c, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{feff}'
                    | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}'
                    | '\u{fff9}'..='\u{fffb}' | '\u{e0000}'..='\u{e007f}')
        })
        .collect();
    let words: Vec<&str> = visible.split(' ').filter(|w| !w.is_empty()).collect();
    words.join(" ").chars().take(MAX_NAME).collect()
}

/// A device key as text: 64 lowercase hex digits (the only form `EndpointId` prints).
fn valid_key(key: &str) -> bool {
    key.len() == 64 && key.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn valid(e: &Entry) -> bool {
    [Kind::Peer, Kind::Remote]
        .iter()
        .any(|k| e.id.strip_prefix(k.prefix()).is_some_and(valid_key))
        && e.at >= 0
        && e.by_name.len() <= 4 * 256
}

fn has(conn: &Connection, id: &str) -> AppResult<bool> {
    Ok(conn
        .prepare_cached("SELECT EXISTS(SELECT 1 FROM revocations WHERE id = ?1)")?
        .query_row([id], |r| r.get(0))?)
}

fn insert(conn: &Connection, e: &Entry) -> AppResult<bool> {
    let n = conn.execute(
        "INSERT INTO revocations(id, at, by_name) VALUES (?1, ?2, ?3) ON CONFLICT(id) DO NOTHING",
        params![e.id, e.at, clean_name(&e.by_name)],
    )?;
    if n > 0 {
        signal();
    }
    Ok(n > 0)
}

/// Whether another device may add this entry. One dropped here because the list is full and nobody knew its key comes
/// again with the daily resend, so it still counts once the key is let in.
fn room(conn: &Connection, id: &str) -> AppResult<bool> {
    Ok(!is_full(conn)? || known(conn, id)?)
}

/// The list takes nothing more about unknown keys: a person never gets here, so somebody is flooding it.
pub fn is_full(conn: &Connection) -> AppResult<bool> {
    Ok(conn.query_row("SELECT count(*) FROM revocations", [], |r| {
        r.get::<_, i64>(0)
    })? >= MAX_FOREIGN)
}

/// Whether the entry is about a key this computer has let in.
fn known(conn: &Connection, id: &str) -> AppResult<bool> {
    Ok(conn
        .prepare_cached(
            "SELECT EXISTS(SELECT 1 FROM remote_devices WHERE ?1 = 'remote:' || key) \
             OR EXISTS(SELECT 1 FROM local_peers WHERE ?1 = 'peer:' || id)",
        )?
        .query_row([id], |r| r.get(0))?)
}

/// Turn a key away on all the person's computers, for good. `by` — the name of this computer. `false` if the key was on
/// the list already.
pub fn publish(conn: &Connection, kind: Kind, key: &str, by: &str) -> AppResult<bool> {
    let e = Entry {
        id: format!("{}{key}", kind.prefix()),
        at: crate::store::now_ms(),
        by_name: by.to_string(),
    };
    if !valid_key(key) {
        return Err(AppError::Other("not a device key".into()));
    }
    insert(conn, &e)
}

pub fn is_revoked(conn: &Connection, kind: Kind, key: &str) -> AppResult<bool> {
    has(conn, &format!("{}{key}", kind.prefix()))
}

/// Every revoked key of this kind, newest first.
pub fn revoked(conn: &Connection, kind: Kind) -> AppResult<Vec<Revoked>> {
    Ok(all(conn)?
        .into_iter()
        .filter_map(|e| {
            Some(Revoked {
                key: e.id.strip_prefix(kind.prefix())?.to_string(),
                at: e.at,
                by: clean_name(&e.by_name),
            })
        })
        .collect())
}

/// The whole list, for another computer.
pub fn all(conn: &Connection) -> AppResult<Vec<Entry>> {
    Ok(conn
        .prepare("SELECT id, at, by_name FROM revocations ORDER BY at DESC, id")?
        .query_map([], |r| {
            Ok(Entry {
                id: r.get(0)?,
                at: r.get(1)?,
                by_name: r.get(2)?,
            })
        })?
        .collect::<Result<_, _>>()?)
}

/// Take in what another computer sent directly. Returns how many entries were new; they go on through sync.
pub fn merge(conn: &Connection, entries: &[Entry]) -> AppResult<usize> {
    let mut n = 0;
    for e in entries.iter().filter(|e| valid(e)) {
        if !has(conn, &e.id)? && room(conn, &e.id)? {
            n += usize::from(insert(conn, e)?);
        }
    }
    Ok(n)
}

/// Whether a record of [`TABLE`] that came through sync may be written: only a new, well-formed entry. A deletion
/// (`None`), a rewrite of an entry known here and anything malformed are not.
pub fn admit(conn: &Connection, id: &str, data: Option<&Map<String, Value>>) -> AppResult<bool> {
    let Some(d) = data else { return Ok(false) };
    let e = Entry {
        id: id.to_string(),
        at: d.get("at").and_then(Value::as_i64).unwrap_or(-1),
        by_name: match d.get("by_name") {
            Some(Value::String(s)) => s.clone(),
            None => String::new(),
            Some(_) => return Ok(false),
        },
    };
    let ok = valid(&e) && !has(conn, &e.id)? && room(conn, &e.id)?;
    if ok {
        signal();
    }
    Ok(ok)
}

#[cfg(test)]
mod tests;
