//! Who may work with this computer's Flow from afar, and which computers this device may call. All of it stays in this
//! profile on this device: sync doesn't know these tables, `settings_set` can't reach them, and a copy of the profile
//! on another machine starts without them ([`forget_copy`]).

use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::error::{AppError, AppResult};
use crate::tr;

pub const MIGRATION: &str = r#"
    -- This device's own key and switches. Not in `settings`: the page can write there.
    CREATE TABLE remote_meta (k TEXT PRIMARY KEY, v TEXT NOT NULL);
    -- Devices let in by the person at this computer. AUTOINCREMENT: an id the page still holds never means another one.
    CREATE TABLE remote_devices (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        key TEXT NOT NULL UNIQUE,
        name TEXT NOT NULL,
        kind TEXT NOT NULL CHECK (kind IN ('phone', 'computer')),
        level TEXT NOT NULL CHECK (level IN ('none', 'view', 'control')),
        confirm_key BLOB,                        -- what a phone proves the person's presence with
        added INTEGER NOT NULL,
        last_seen INTEGER,
        revoked INTEGER,
        CHECK (kind = 'computer' OR confirm_key IS NOT NULL),
        CHECK (revoked IS NULL OR level = 'none')
    );
    -- A phone must not become a computer: computers aren't asked to confirm.
    CREATE TRIGGER remote_devices_fixed BEFORE UPDATE OF id, key, kind ON remote_devices
    BEGIN SELECT RAISE(ABORT, 'the key and the kind are permanent'); END;
    -- Computers this device was let in by.
    CREATE TABLE remote_hosts (
        key TEXT PRIMARY KEY,
        name TEXT NOT NULL,
        addrs TEXT NOT NULL,                     -- JSON: ["ip:port", …]
        level TEXT NOT NULL,                     -- what the computer said; it decides by itself every time
        added INTEGER NOT NULL,
        last_seen INTEGER
    );
    -- What happened, never what was said or typed.
    CREATE TABLE remote_log (
        id INTEGER PRIMARY KEY,
        at INTEGER NOT NULL,
        device INTEGER,
        name TEXT NOT NULL,
        what TEXT NOT NULL,
        count INTEGER NOT NULL DEFAULT 1
    );
    -- Keys turned away for good, known here or not. A device comes back only with a new key.
    CREATE TABLE remote_revoked (key TEXT PRIMARY KEY, at INTEGER NOT NULL) WITHOUT ROWID;
"#;

/// The log keeps this many rows.
pub const LOG_ROWS: i64 = 1000;
/// The same thing from the same device within this time is one row with a count: a noisy device can't push the rest out.
const LOG_TOGETHER_MS: i64 = 10 * 60_000;
const MAX_HOST_ADDRS: usize = 8;

/// What a device may do. The order matters: each level includes the ones before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Level {
    None,
    View,
    /// As good as sitting at the computer: the terminal takes any command.
    Control,
}

impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Level::None => "none",
            Level::View => "view",
            Level::Control => "control",
        }
    }

    /// Anything unknown means no access.
    fn parse(s: &str) -> Self {
        match s {
            "view" => Level::View,
            "control" => Level::Control,
            _ => Level::None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Phone,
    Computer,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Phone => "phone",
            Kind::Computer => "computer",
        }
    }

    /// Anything unknown is a phone: that is the stricter kind.
    fn parse(s: &str) -> Self {
        match s {
            "computer" => Kind::Computer,
            _ => Kind::Phone,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    pub id: i64,
    /// The device's public key in text form.
    pub key: String,
    pub name: String,
    pub kind: Kind,
    pub level: Level,
    pub confirm_key: Option<Vec<u8>>,
    pub added: i64,
    pub last_seen: Option<i64>,
    pub revoked: Option<i64>,
}

fn device(r: &Row) -> rusqlite::Result<Device> {
    Ok(Device {
        id: r.get(0)?,
        key: r.get(1)?,
        name: r.get(2)?,
        kind: Kind::parse(&r.get::<_, String>(3)?),
        level: Level::parse(&r.get::<_, String>(4)?),
        confirm_key: r.get(5)?,
        added: r.get(6)?,
        last_seen: r.get(7)?,
        revoked: r.get(8)?,
    })
}

const DEVICE: &str = "id, key, name, kind, level, confirm_key, added, last_seen, revoked";

pub fn devices(c: &Connection) -> AppResult<Vec<Device>> {
    let mut st = c.prepare(&format!(
        "SELECT {DEVICE} FROM remote_devices ORDER BY revoked IS NOT NULL, added, id"
    ))?;
    Ok(st.query_map([], device)?.collect::<Result<_, _>>()?)
}

fn no_device() -> AppError {
    AppError::NotFound(tr!(WhatRemoteDevice))
}

pub fn get(c: &Connection, id: i64) -> AppResult<Device> {
    c.query_row(
        &format!("SELECT {DEVICE} FROM remote_devices WHERE id = ?1"),
        [id],
        device,
    )
    .optional()?
    .ok_or_else(no_device)
}

pub fn by_key(c: &Connection, key: &str) -> AppResult<Option<Device>> {
    Ok(c.query_row(
        &format!("SELECT {DEVICE} FROM remote_devices WHERE key = ?1"),
        [key],
        device,
    )
    .optional()?)
}

/// Whether a key, or a phone's key for confirming, belonged to a device that was revoked. Neither is taken again: who
/// holds them may not be the person.
pub fn is_revoked(c: &Connection, key: &str, confirm_key: Option<&[u8]>) -> AppResult<bool> {
    Ok(c.query_row(
        "SELECT EXISTS(SELECT 1 FROM remote_revoked WHERE key = ?1)
             OR EXISTS(SELECT 1 FROM remote_devices WHERE revoked IS NOT NULL AND confirm_key = ?2)",
        params![key, confirm_key],
        |r| r.get(0),
    )?)
}

/// A device a person has just let in. One that pairs again gets the new grant, but never another kind; a revoked key is
/// refused.
pub fn admit(
    c: &Connection,
    key: &str,
    name: &str,
    kind: Kind,
    level: Level,
    confirm_key: Option<&[u8]>,
    now: i64,
) -> AppResult<Device> {
    if is_revoked(c, key, confirm_key)? {
        return Err(AppError::Conflict(tr!(RemotePairAgain)));
    }
    if let Some(d) = by_key(c, key)? {
        if d.kind != kind {
            return Err(AppError::Conflict(tr!(RemoteKindChanged)));
        }
        c.execute(
            "UPDATE remote_devices SET name = ?2, level = ?3, confirm_key = ?4, added = ?5 WHERE id = ?1",
            params![d.id, name, level.as_str(), confirm_key, now],
        )?;
        return get(c, d.id);
    }
    c.execute(
        "INSERT INTO remote_devices(key, name, kind, level, confirm_key, added) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![key, name, kind.as_str(), level.as_str(), confirm_key, now],
    )?;
    get(c, c.last_insert_rowid())
}

/// Another level for a device that is let in. A revoked one has to be paired again.
pub fn set_level(c: &Connection, id: i64, level: Level) -> AppResult<Device> {
    let n = c.execute(
        "UPDATE remote_devices SET level = ?2 WHERE id = ?1 AND revoked IS NULL",
        params![id, level.as_str()],
    )?;
    if n == 0 {
        return Err(no_device());
    }
    get(c, id)
}

/// Take the access away for good. Returns the device as it is now.
pub fn revoke(c: &Connection, id: i64, now: i64) -> AppResult<Device> {
    let d = get(c, id)?;
    turn_away(c, &d.key, now)?;
    get(c, id)
}

/// Turn a key away for good, whether it is known here or not. `false`: it was turned away before.
pub fn turn_away(c: &Connection, key: &str, now: i64) -> AppResult<bool> {
    let new = c.execute(
        "INSERT OR IGNORE INTO remote_revoked(key, at) VALUES (?1, ?2)",
        params![key, now],
    )? > 0;
    // Always: a device let in must not outlive its entry.
    c.execute(
        "UPDATE remote_devices SET level = 'none', revoked = ?2 WHERE key = ?1 AND revoked IS NULL",
        params![key, now],
    )?;
    Ok(new)
}

pub fn seen(c: &Connection, id: i64, now: i64) -> AppResult<()> {
    c.execute(
        "UPDATE remote_devices SET last_seen = ?2 WHERE id = ?1",
        params![id, now],
    )?;
    Ok(())
}

// ── This device ─────────────────────────────────────────────────────────────

const SECRET: &str = "secret";
const DEVICE_SECRET: &str = "deviceSecret";
const ON: &str = "on";
const PORT: &str = "port";

fn meta(c: &Connection, k: &str) -> AppResult<Option<String>> {
    Ok(
        c.query_row("SELECT v FROM remote_meta WHERE k = ?1", [k], |r| r.get(0))
            .optional()?,
    )
}

fn set_meta(c: &Connection, k: &str, v: &str) -> AppResult<()> {
    c.execute(
        "INSERT INTO remote_meta(k, v) VALUES (?1, ?2) ON CONFLICT(k) DO UPDATE SET v = excluded.v",
        params![k, v],
    )?;
    Ok(())
}

/// The key other devices know this computer by, made the first time it is needed.
pub fn secret(c: &Connection) -> AppResult<Zeroizing<[u8; 32]>> {
    kept_secret(c, SECRET)
}

/// The key this device calls other computers with. Apart from [`secret`]: it is replaced when somebody revokes it, and
/// the devices that call this computer must not notice.
pub fn device_secret(c: &Connection) -> AppResult<Zeroizing<[u8; 32]>> {
    kept_secret(c, DEVICE_SECRET)
}

/// This device's key was revoked: the next pairing is made with a new one.
pub fn new_device_secret(c: &Connection) -> AppResult<()> {
    c.execute("DELETE FROM remote_meta WHERE k = ?1", [DEVICE_SECRET])?;
    Ok(())
}

fn kept_secret(c: &Connection, name: &str) -> AppResult<Zeroizing<[u8; 32]>> {
    if let Some(h) = meta(c, name)?.map(Zeroizing::new)
        && let Ok(b) = data_encoding::HEXLOWER
            .decode(h.as_bytes())
            .map(Zeroizing::new)
        && let Ok(k) = <[u8; 32]>::try_from(b.as_slice())
    {
        return Ok(Zeroizing::new(k));
    }
    let k = Zeroizing::new(workflowice_direct::new_secret());
    set_meta(
        c,
        name,
        &Zeroizing::new(data_encoding::HEXLOWER.encode(k.as_ref())),
    )?;
    Ok(k)
}

/// Whether other devices may connect at all. Off until the person turns it on.
pub fn is_on(c: &Connection) -> AppResult<bool> {
    Ok(meta(c, ON)?.as_deref() == Some("1"))
}

pub fn set_on(c: &Connection, on: bool) -> AppResult<()> {
    set_meta(c, ON, if on { "1" } else { "0" })
}

/// The port devices remember; 0: not chosen yet.
pub fn port(c: &Connection) -> AppResult<u16> {
    Ok(meta(c, PORT)?.and_then(|p| p.parse().ok()).unwrap_or(0))
}

pub fn set_port(c: &Connection, port: u16) -> AppResult<()> {
    set_meta(c, PORT, &port.to_string())
}

/// The profile was copied to another machine: it gets a key of its own later, and nobody the original let in, or was
/// let in by, is known to it. Keys turned away stay so.
pub fn forget_copy(c: &Connection) -> AppResult<()> {
    for t in [
        "remote_meta",
        "remote_devices",
        "remote_hosts",
        "remote_log",
    ] {
        c.execute(&format!("DELETE FROM {t}"), [])?;
    }
    Ok(())
}

// ── Computers this device calls ─────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownHost {
    pub key: String,
    pub name: String,
    pub addrs: Vec<std::net::SocketAddr>,
    pub level: Level,
    pub added: i64,
    pub last_seen: Option<i64>,
}

const HOST: &str = "key, name, addrs, level, added, last_seen";

fn host(r: &Row) -> rusqlite::Result<KnownHost> {
    Ok(KnownHost {
        key: r.get(0)?,
        name: r.get(1)?,
        addrs: serde_json::from_str(&r.get::<_, String>(2)?).unwrap_or_default(),
        level: Level::parse(&r.get::<_, String>(3)?),
        added: r.get(4)?,
        last_seen: r.get(5)?,
    })
}

pub fn hosts(c: &Connection) -> AppResult<Vec<KnownHost>> {
    let mut st = c.prepare(&format!(
        "SELECT {HOST} FROM remote_hosts ORDER BY added, key"
    ))?;
    Ok(st.query_map([], host)?.collect::<Result<_, _>>()?)
}

pub fn host_by_key(c: &Connection, key: &str) -> AppResult<KnownHost> {
    c.query_row(
        &format!("SELECT {HOST} FROM remote_hosts WHERE key = ?1"),
        [key],
        host,
    )
    .optional()?
    .ok_or_else(|| AppError::NotFound(tr!(WhatRemoteComputer)))
}

pub fn save_host(c: &Connection, h: &KnownHost) -> AppResult<()> {
    c.execute(
        "INSERT INTO remote_hosts(key, name, addrs, level, added, last_seen) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(key) DO UPDATE SET name = excluded.name, addrs = excluded.addrs, level = excluded.level,
             last_seen = excluded.last_seen",
        params![
            h.key,
            h.name,
            serde_json::to_string(&h.addrs)?,
            h.level.as_str(),
            h.added,
            h.last_seen
        ],
    )?;
    Ok(())
}

/// What a computer said about itself in a session. New addresses go first; old ones stay as a fallback, since the key
/// is what is checked, not the address.
pub fn host_seen(
    c: &Connection,
    key: &str,
    level: Level,
    addrs: &[std::net::SocketAddr],
    now: i64,
) -> AppResult<Vec<std::net::SocketAddr>> {
    let mut h = host_by_key(c, key)?;
    let mut all = addrs.to_vec();
    all.extend(h.addrs.iter().filter(|a| !addrs.contains(a)));
    all.truncate(MAX_HOST_ADDRS);
    h.addrs = all;
    h.level = level;
    h.last_seen = Some(now);
    save_host(c, &h)?;
    Ok(h.addrs)
}

pub fn forget_host(c: &Connection, key: &str) -> AppResult<()> {
    c.execute("DELETE FROM remote_hosts WHERE key = ?1", [key])?;
    Ok(())
}

// ── Log ─────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogRow {
    pub at: i64,
    pub device: Option<i64>,
    pub name: String,
    /// What happened: a fixed word, never anything a person wrote.
    pub what: String,
    /// How many times in a row.
    pub count: i64,
}

/// `what` is `'static`, so nothing from a message can end up here.
pub fn log(
    c: &Connection,
    device: Option<i64>,
    name: &str,
    what: &'static str,
    now: i64,
) -> AppResult<()> {
    let n = c.execute(
        "UPDATE remote_log SET count = count + 1, at = ?4 WHERE id =
           (SELECT id FROM remote_log WHERE device IS ?1 AND name = ?2 AND what = ?3 AND at > ?5 ORDER BY id DESC LIMIT 1)",
        params![device, name, what, now, now - LOG_TOGETHER_MS],
    )?;
    if n == 0 {
        c.execute(
            "INSERT INTO remote_log(at, device, name, what) VALUES (?1, ?2, ?3, ?4)",
            params![now, device, name, what],
        )?;
        c.execute(
            "DELETE FROM remote_log WHERE id <= (SELECT max(id) FROM remote_log) - ?1",
            [LOG_ROWS],
        )?;
    }
    Ok(())
}

/// The latest first.
pub fn log_rows(c: &Connection, limit: u32) -> AppResult<Vec<LogRow>> {
    let mut st = c.prepare(
        "SELECT at, device, name, what, count FROM remote_log ORDER BY at DESC, id DESC LIMIT ?1",
    )?;
    Ok(st
        .query_map([limit], |r| {
            Ok(LogRow {
                at: r.get(0)?,
                device: r.get(1)?,
                name: r.get(2)?,
                what: r.get(3)?,
                count: r.get(4)?,
            })
        })?
        .collect::<Result<_, _>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_memory_for_tests;

    fn phone(c: &Connection, key: &str, level: Level) -> Device {
        admit(c, key, "Phone", Kind::Phone, level, Some(&[4; 65]), 1).unwrap()
    }

    #[test]
    fn access_is_off_and_nobody_is_let_in_until_the_person_says_so() {
        let c = open_memory_for_tests();
        assert!(!is_on(&c).unwrap());
        assert!(devices(&c).unwrap().is_empty());
        set_on(&c, true).unwrap();
        assert!(is_on(&c).unwrap());
    }

    #[test]
    fn the_key_is_made_once_and_a_copy_of_the_profile_gets_another_and_no_grants() {
        let c = open_memory_for_tests();
        let k = secret(&c).unwrap();
        assert_eq!(*secret(&c).unwrap(), *k);
        set_on(&c, true).unwrap();
        phone(&c, "k1", Level::Control);
        log(&c, None, "x", "paired", 1).unwrap();
        save_host(
            &c,
            &KnownHost {
                key: "h".into(),
                name: "PC".into(),
                addrs: vec![],
                level: Level::View,
                added: 1,
                last_seen: None,
            },
        )
        .unwrap();
        forget_copy(&c).unwrap();
        assert!(!is_on(&c).unwrap());
        assert!(devices(&c).unwrap().is_empty() && hosts(&c).unwrap().is_empty());
        assert!(log_rows(&c, 9).unwrap().is_empty());
        assert_ne!(*secret(&c).unwrap(), *k);
    }

    #[test]
    fn a_new_device_key_leaves_the_computers_own_key_alone() {
        let c = open_memory_for_tests();
        let (host, device) = (secret(&c).unwrap(), device_secret(&c).unwrap());
        assert_ne!(*host, *device);
        assert_eq!(*device_secret(&c).unwrap(), *device);
        new_device_secret(&c).unwrap();
        assert_ne!(*device_secret(&c).unwrap(), *device);
        assert_eq!(*secret(&c).unwrap(), *host);
    }

    #[test]
    fn a_phone_cannot_become_a_computer() {
        let c = open_memory_for_tests();
        let d = phone(&c, "k1", Level::View);
        for revoked in [false, true] {
            if revoked {
                revoke(&c, d.id, 5).unwrap();
            }
            assert!(matches!(
                admit(&c, "k1", "PC", Kind::Computer, Level::Control, None, 9),
                Err(AppError::Conflict(_))
            ));
        }
        assert!(
            c.execute("UPDATE remote_devices SET kind = 'computer'", [])
                .is_err()
        );
        assert!(
            c.execute("UPDATE remote_devices SET key = 'k2'", [])
                .is_err()
        );
        assert!(
            admit(&c, "k3", "Phone", Kind::Phone, Level::View, None, 1).is_err(),
            "a phone without a key to confirm with"
        );
    }

    #[test]
    fn a_revoked_device_comes_back_only_with_new_keys() {
        let c = open_memory_for_tests();
        let d = phone(&c, "k1", Level::Control);
        let r = revoke(&c, d.id, 5).unwrap();
        assert_eq!((r.level, r.revoked), (Level::None, Some(5)));
        assert!(set_level(&c, d.id, Level::Control).is_err());
        assert!(
            c.execute("UPDATE remote_devices SET level = 'view'", [])
                .is_err()
        );
        let again = |key: &str, confirm: &[u8]| {
            admit(&c, key, "Phone", Kind::Phone, Level::View, Some(confirm), 9)
        };
        assert!(again("k1", &[5; 65]).is_err(), "the revoked key");
        assert!(again("k2", &[4; 65]).is_err(), "its key for confirming");
        let new = again("k2", &[5; 65]).unwrap();
        assert!(new.id != d.id && new.level == Level::View);
        assert_eq!(get(&c, d.id).unwrap().level, Level::None);
    }

    #[test]
    fn a_key_turned_away_before_it_was_known_is_never_let_in() {
        let c = open_memory_for_tests();
        let d = phone(&c, "k1", Level::Control);
        assert!(turn_away(&c, "unknown", 3).unwrap());
        assert_eq!(devices(&c).unwrap(), std::slice::from_ref(&d));
        assert!(admit(&c, "unknown", "PC", Kind::Computer, Level::View, None, 4).is_err());
        assert!(turn_away(&c, "k1", 3).unwrap() && !turn_away(&c, "k1", 9).unwrap());
        let d = get(&c, d.id).unwrap();
        assert_eq!((d.level, d.revoked), (Level::None, Some(3)));
        // Not even a copy of the profile forgets it.
        forget_copy(&c).unwrap();
        assert!(is_revoked(&c, "k1", None).unwrap());
    }

    #[test]
    fn the_log_stays_small_and_a_noisy_device_does_not_push_the_rest_out() {
        let c = open_memory_for_tests();
        log(&c, Some(1), "A", "paired", 1).unwrap();
        for i in 0..5000 {
            log(&c, Some(2), "B", "refused", i).unwrap();
        }
        let rows = log_rows(&c, 100).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!((rows[0].what.as_str(), rows[0].count), ("refused", 5000));
        for i in 0..LOG_ROWS + 50 {
            log(&c, Some(3), "C", "connected", i * LOG_TOGETHER_MS * 2).unwrap();
        }
        assert_eq!(log_rows(&c, 5000).unwrap().len() as i64, LOG_ROWS);
    }

    #[test]
    fn a_computer_keeps_its_old_addresses_behind_the_new_ones() {
        let c = open_memory_for_tests();
        let a = |s: &str| s.parse().unwrap();
        let mut h = KnownHost {
            key: "h".into(),
            name: "PC".into(),
            addrs: vec![a("192.168.1.5:7000")],
            level: Level::View,
            added: 1,
            last_seen: None,
        };
        save_host(&c, &h).unwrap();
        host_seen(
            &c,
            "h",
            Level::Control,
            &[a("10.0.0.2:7000"), a("192.168.1.5:7000")],
            7,
        )
        .unwrap();
        h.addrs = vec![a("10.0.0.2:7000"), a("192.168.1.5:7000")];
        h.level = Level::Control;
        h.last_seen = Some(7);
        assert_eq!(host_by_key(&c, "h").unwrap(), h);
        assert!(host_seen(&c, "other", Level::View, &[], 7).is_err());
        forget_host(&c, "h").unwrap();
        assert!(host_by_key(&c, "h").is_err());
    }
}
