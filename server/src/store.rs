//! Server storage: SQLite in the data folder. Change batches and files are encrypted, and the server can't read them
//! (the key exists only on devices). Only service data is in the clear: which devices exist, when they were seen, how
//! much data they hold.

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};

pub type Res<T> = Result<T, Error>;

#[derive(Debug)]
pub enum Error {
    /// Invalid or revoked token / code.
    Denied,
    NotFound,
    /// The code was already used or has expired.
    Gone,
    Invalid(&'static str),
    /// The vault is full (server limit).
    Full,
    Db(rusqlite::Error),
}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Error::Db(e)
    }
}

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS vaults (
    id TEXT PRIMARY KEY,
    created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS devices (
    id TEXT PRIMARY KEY,
    vault TEXT NOT NULL REFERENCES vaults(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    token_hash TEXT NOT NULL UNIQUE,
    created_at INTEGER NOT NULL,
    seen_at INTEGER NOT NULL,
    revoked_at INTEGER
);
CREATE INDEX IF NOT EXISTS devices_vault ON devices(vault);
-- Invites: a code (hash only) for the first device of a new vault (vault IS NULL) or for joining an existing one.
CREATE TABLE IF NOT EXISTS invites (
    code_hash TEXT PRIMARY KEY,
    vault TEXT REFERENCES vaults(id) ON DELETE CASCADE,
    expires_at INTEGER NOT NULL,
    used_at INTEGER
);
-- One-time device link codes from a QR (5 min).
CREATE TABLE IF NOT EXISTS pairs (
    secret_hash TEXT PRIMARY KEY,
    vault TEXT NOT NULL REFERENCES vaults(id) ON DELETE CASCADE,
    expires_at INTEGER NOT NULL,
    used_at INTEGER
);
CREATE TABLE IF NOT EXISTS blobs (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    vault TEXT NOT NULL REFERENCES vaults(id) ON DELETE CASCADE,
    device TEXT NOT NULL,
    at INTEGER NOT NULL,
    data BLOB NOT NULL
);
CREATE INDEX IF NOT EXISTS blobs_vault ON blobs(vault, seq);
-- Vault state snapshot up to and including seq (built by a device); older batches aren't needed after it.
CREATE TABLE IF NOT EXISTS snapshots (
    vault TEXT PRIMARY KEY REFERENCES vaults(id) ON DELETE CASCADE,
    upto INTEGER NOT NULL,
    at INTEGER NOT NULL,
    data BLOB NOT NULL
);
-- Service: the log "epoch" — a random value, new after restoring the database from backup.
CREATE TABLE IF NOT EXISTS meta (
    k TEXT PRIMARY KEY,
    v TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS files (
    vault TEXT NOT NULL REFERENCES vaults(id) ON DELETE CASCADE,
    fid TEXT NOT NULL,
    idx INTEGER NOT NULL,
    at INTEGER NOT NULL,
    data BLOB NOT NULL,
    PRIMARY KEY (vault, fid, idx)
);
-- Direct path (iroh): the public key of each device that may use it. Gone with the device; ignored once revoked.
CREATE TABLE IF NOT EXISTS direct_keys (
    device TEXT PRIMARY KEY REFERENCES devices(id) ON DELETE CASCADE,
    key TEXT NOT NULL UNIQUE
);
"#;

pub struct Store {
    conn: Connection,
    /// Largest size of one vault (bytes), 0 — unlimited.
    pub quota: i64,
}

pub fn hash(secret: &str) -> String {
    data_encoding::HEXLOWER.encode(&Sha256::digest(secret.as_bytes()))
}

/// Random secret: `bytes` bytes in base32 without "=" (easy to read and type, no ambiguous characters).
pub fn random(bytes: usize) -> String {
    let mut b = vec![0u8; bytes];
    getrandom::fill(&mut b).expect("system randomness source");
    data_encoding::BASE32_NOPAD.encode(&b).to_lowercase()
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[derive(Debug, serde::Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub id: String,
    pub name: String,
    pub created_at: i64,
    pub seen_at: i64,
    pub revoked: bool,
}

#[derive(Debug, PartialEq)]
pub struct Auth {
    pub vault: String,
    pub device: String,
}

#[derive(Debug, serde::Serialize)]
pub struct Joined {
    pub vault: String,
    pub device: String,
    pub token: String,
    /// The vault was just created (first device) — this device generates the encryption key.
    pub fresh: bool,
}

/// What to give a device pulling changes after `after`.
#[derive(Debug, Default)]
pub struct Pull {
    /// Snapshot (seq, data), if the device fell behind it.
    pub snapshot: Option<(i64, Vec<u8>)>,
    pub blobs: Vec<(i64, Vec<u8>)>,
    /// The vault's last seq.
    pub head: i64,
    /// How many bytes of batches after the snapshot — the device decides whether it's time to build a new snapshot.
    pub log_bytes: i64,
    /// Log epoch ([`Store::epoch`]).
    pub epoch: String,
}

impl Store {
    pub fn open(path: &Path) -> Res<Self> {
        let conn = Connection::open(path)?;
        conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;")?;
        Self::from_connection(conn)
    }

    /// Storage on an already open connection: the embedded node opens the database itself (SQLCipher with a key,
    /// its own journal mode) and passes it here. The schema is created if it doesn't exist yet.
    pub fn from_connection(conn: Connection) -> Res<Self> {
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        conn.execute_batch(SCHEMA)?;
        conn.execute(
            "INSERT OR IGNORE INTO meta(k, v) VALUES ('epoch', ?1)",
            [random(10)],
        )?;
        Ok(Self { conn, quota: 0 })
    }

    /// Log epoch. A device that sees a new one knows the log was rolled back (restored from backup) — batch numbers
    /// after its cursor may have belonged to entirely different changes, so it re-reads everything and resends its own.
    pub fn epoch(&self) -> Res<String> {
        Ok(self
            .conn
            .query_row("SELECT v FROM meta WHERE k = 'epoch'", [], |r| r.get(0))?)
    }

    /// New epoch — after restoring the database from backup (`./Workflowice.sh server restore`).
    pub fn new_epoch(&self) -> Res<String> {
        let e = random(10);
        self.conn.execute(
            "INSERT INTO meta(k, v) VALUES ('epoch', ?1) ON CONFLICT(k) DO UPDATE SET v = excluded.v",
            [&e],
        )?;
        Ok(e)
    }

    #[cfg(test)]
    pub fn memory() -> Self {
        Self::from_connection(Connection::open_in_memory().unwrap()).unwrap()
    }

    /// A new invite. `vault` = None — for the first device of a new vault.
    pub fn invite(&self, vault: Option<&str>, ttl_ms: i64) -> Res<String> {
        let code = random(20);
        self.conn.execute(
            "INSERT INTO invites(code_hash, vault, expires_at) VALUES (?1, ?2, ?3)",
            params![hash(&code), vault, now_ms() + ttl_ms],
        )?;
        Ok(code)
    }

    fn add_device(&self, vault: &str, name: &str) -> Res<Joined> {
        add_device(&self.conn, vault, name)
    }

    /// A device arrives with an invite code.
    pub fn claim(&mut self, code: &str, name: &str) -> Res<Joined> {
        let tx = self.conn.transaction()?;
        let row: Option<(Option<String>, i64, Option<i64>)> = tx
            .query_row(
                "SELECT vault, expires_at, used_at FROM invites WHERE code_hash = ?1",
                [hash(code)],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let Some((vault, exp, used)) = row else {
            return Err(Error::Denied);
        };
        if used.is_some() || exp < now_ms() {
            return Err(Error::Gone);
        }
        tx.execute(
            "UPDATE invites SET used_at = ?2 WHERE code_hash = ?1",
            params![hash(code), now_ms()],
        )?;
        let fresh = vault.is_none();
        let vault = match vault {
            Some(v) => v,
            None => {
                let v = random(16);
                tx.execute(
                    "INSERT INTO vaults(id, created_at) VALUES (?1, ?2)",
                    params![v, now_ms()],
                )?;
                v
            }
        };
        let mut j = add_device(&tx, &vault, name)?;
        j.fresh = fresh;
        tx.commit()?;
        Ok(j)
    }

    pub fn auth(&self, token: &str) -> Res<Auth> {
        let row: Option<(String, String, Option<i64>)> = self
            .conn
            .query_row(
                "SELECT vault, id, revoked_at FROM devices WHERE token_hash = ?1",
                [hash(token)],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        match row {
            Some((vault, device, None)) => {
                self.conn.execute(
                    "UPDATE devices SET seen_at = ?2 WHERE id = ?1 AND seen_at < ?2 - 60000",
                    params![device, now_ms()],
                )?;
                Ok(Auth { vault, device })
            }
            _ => Err(Error::Denied),
        }
    }

    /// One-time code for a new device's QR (5 minutes).
    pub fn pair(&self, a: &Auth, ttl_ms: i64) -> Res<String> {
        let secret = random(20);
        self.conn.execute(
            "INSERT INTO pairs(secret_hash, vault, expires_at) VALUES (?1, ?2, ?3)",
            params![hash(&secret), a.vault, now_ms() + ttl_ms],
        )?;
        Ok(secret)
    }

    pub fn pair_claim(&mut self, vault: &str, secret: &str, name: &str) -> Res<Joined> {
        let row: Option<(String, i64, Option<i64>)> = self
            .conn
            .query_row(
                "SELECT vault, expires_at, used_at FROM pairs WHERE secret_hash = ?1",
                [hash(secret)],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let Some((v, exp, used)) = row else {
            return Err(Error::Denied);
        };
        if v != vault {
            return Err(Error::Denied);
        }
        if used.is_some() || exp < now_ms() {
            return Err(Error::Gone);
        }
        let n = self.conn.execute(
            "UPDATE pairs SET used_at = ?2 WHERE secret_hash = ?1 AND used_at IS NULL",
            params![hash(secret), now_ms()],
        )?;
        if n == 0 {
            return Err(Error::Gone);
        }
        self.add_device(vault, name)
    }

    pub fn devices(&self, a: &Auth) -> Res<Vec<Device>> {
        Ok(self
            .conn
            .prepare("SELECT id, name, created_at, seen_at, revoked_at IS NOT NULL FROM devices WHERE vault = ?1 ORDER BY created_at")?
            .query_map([&a.vault], |r| Ok(Device { id: r.get(0)?, name: r.get(1)?, created_at: r.get(2)?, seen_at: r.get(3)?, revoked: r.get(4)? }))?
            .collect::<Result<_, _>>()?)
    }

    pub fn revoke(&self, a: &Auth, device: &str) -> Res<()> {
        let n = self.conn.execute("UPDATE devices SET revoked_at = ?3 WHERE id = ?1 AND vault = ?2 AND revoked_at IS NULL", params![device, a.vault, now_ms()])?;
        if n == 0 {
            return Err(Error::NotFound);
        }
        Ok(())
    }

    /// The device's key for the direct path; a new key replaces its old one.
    pub fn set_direct_key(&self, a: &Auth, key: &str) -> Res<()> {
        // A key belongs to one device: another one may not take it over (a public key is no secret).
        let taken: bool = self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM direct_keys WHERE key = ?1 AND device <> ?2)",
            params![key, a.device],
            |r| r.get(0),
        )?;
        if taken {
            return Err(Error::Invalid("key already registered"));
        }
        self.conn.execute(
            "INSERT INTO direct_keys (device, key) VALUES (?1, ?2) ON CONFLICT(device) DO UPDATE SET key = excluded.key",
            params![a.device, key],
        )?;
        Ok(())
    }

    /// Keys of the devices that may use the direct path now: not revoked.
    pub fn direct_keys(&self) -> Res<Vec<String>> {
        Ok(self
            .conn
            .prepare("SELECT k.key FROM direct_keys k JOIN devices d ON d.id = k.device WHERE d.revoked_at IS NULL")?
            .query_map([], |r| r.get(0))?
            .collect::<Result<_, _>>()?)
    }

    fn used_bytes(&self, vault: &str) -> Res<i64> {
        Ok(self.conn.query_row(
            "SELECT coalesce((SELECT sum(length(data)) FROM blobs WHERE vault = ?1), 0)
                  + coalesce((SELECT sum(length(data)) FROM files WHERE vault = ?1), 0)
                  + coalesce((SELECT length(data) FROM snapshots WHERE vault = ?1), 0)",
            [vault],
            |r| r.get(0),
        )?)
    }

    fn check_quota(&self, vault: &str, more: usize) -> Res<()> {
        if self.quota > 0 && self.used_bytes(vault)? + more as i64 > self.quota {
            return Err(Error::Full);
        }
        Ok(())
    }

    pub fn push(&self, a: &Auth, data: &[u8]) -> Res<i64> {
        if data.is_empty() {
            return Err(Error::Invalid("empty batch"));
        }
        self.check_quota(&a.vault, data.len())?;
        self.conn.execute(
            "INSERT INTO blobs(vault, device, at, data) VALUES (?1, ?2, ?3, ?4)",
            params![a.vault, a.device, now_ms(), data],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn head(&self, vault: &str) -> Res<i64> {
        let blob: i64 = self.conn.query_row(
            "SELECT coalesce(max(seq), 0) FROM blobs WHERE vault = ?1",
            [vault],
            |r| r.get(0),
        )?;
        let snap: i64 = self.conn.query_row(
            "SELECT coalesce((SELECT upto FROM snapshots WHERE vault = ?1), 0)",
            [vault],
            |r| r.get(0),
        )?;
        Ok(blob.max(snap))
    }

    /// Batches after `after`, at most ~`max_bytes` (at least one).
    pub fn pull(&self, a: &Auth, after: i64, max_bytes: usize) -> Res<Pull> {
        let mut p = Pull {
            head: self.head(&a.vault)?,
            epoch: self.epoch()?,
            ..Default::default()
        };
        // First only the snapshot boundary: the snapshot itself (tens of MB) is read only when the device is behind it
        // — otherwise every poll from every device would pull it into the memory of a small server under the shared
        // lock.
        let floor: i64 = self
            .conn
            .query_row(
                "SELECT upto FROM snapshots WHERE vault = ?1",
                [&a.vault],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or(0);
        let mut from = after;
        let mut size = 0usize;
        if after < floor {
            let data: Vec<u8> = self.conn.query_row(
                "SELECT data FROM snapshots WHERE vault = ?1",
                [&a.vault],
                |r| r.get(0),
            )?;
            size += data.len();
            p.snapshot = Some((floor, data));
            from = floor;
        }
        let mut stmt = self
            .conn
            .prepare("SELECT seq, data FROM blobs WHERE vault = ?1 AND seq > ?2 ORDER BY seq")?;
        let mut rows = stmt.query(params![a.vault, from])?;
        while let Some(r) = rows.next()? {
            let data: Vec<u8> = r.get(1)?;
            if size > 0 && size + data.len() > max_bytes {
                break;
            }
            size += data.len();
            p.blobs.push((r.get(0)?, data));
        }
        p.log_bytes = self.conn.query_row(
            "SELECT coalesce(sum(length(data)), 0) FROM blobs WHERE vault = ?1 AND seq > ?2",
            params![a.vault, floor],
            |r| r.get(0),
        )?;
        Ok(p)
    }

    /// State snapshot up to `upto`: batches up to it are deleted (whoever is behind gets the snapshot).
    pub fn snapshot(&mut self, a: &Auth, upto: i64, data: &[u8]) -> Res<()> {
        if upto <= 0 || upto > self.head(&a.vault)? {
            return Err(Error::Invalid("snapshot is outside the log"));
        }
        let tx = self.conn.transaction()?;
        let cur: Option<i64> = tx
            .query_row(
                "SELECT upto FROM snapshots WHERE vault = ?1",
                [&a.vault],
                |r| r.get(0),
            )
            .optional()?;
        if cur.is_some_and(|c| c >= upto) {
            return Ok(()); // one at least as new already exists
        }
        tx.execute(
            "INSERT INTO snapshots(vault, upto, at, data) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(vault) DO UPDATE SET upto = excluded.upto, at = excluded.at, data = excluded.data",
            params![a.vault, upto, now_ms(), data],
        )?;
        tx.execute(
            "DELETE FROM blobs WHERE vault = ?1 AND seq <= ?2",
            params![a.vault, upto],
        )?;
        // Quota applies to the snapshot too: it usually frees space (replaces batches), but without the check a device
        // could bypass the limit with a snapshot up to MAX_SNAPSHOT. Exceeding it — rollback (the transaction isn't
        // committed).
        if self.quota > 0 {
            let used: i64 = tx.query_row(
                "SELECT coalesce((SELECT sum(length(data)) FROM blobs WHERE vault = ?1), 0)
                      + coalesce((SELECT sum(length(data)) FROM files WHERE vault = ?1), 0)
                      + coalesce((SELECT length(data) FROM snapshots WHERE vault = ?1), 0)",
                [&a.vault],
                |r| r.get(0),
            )?;
            if used > self.quota {
                return Err(Error::Full);
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn put_file(&self, a: &Auth, fid: &str, idx: i64, data: &[u8]) -> Res<()> {
        self.check_quota(&a.vault, data.len())?;
        self.conn.execute(
            "INSERT INTO files(vault, fid, idx, at, data) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(vault, fid, idx) DO UPDATE SET data = excluded.data, at = excluded.at",
            params![a.vault, fid, idx, now_ms(), data],
        )?;
        Ok(())
    }

    pub fn get_file(&self, a: &Auth, fid: &str, idx: i64) -> Res<Vec<u8>> {
        self.conn
            .query_row(
                "SELECT data FROM files WHERE vault = ?1 AND fid = ?2 AND idx = ?3",
                params![a.vault, fid, idx],
                |r| r.get(0),
            )
            .optional()?
            .ok_or(Error::NotFound)
    }

    /// How many chunks of a file already exist (for resuming).
    pub fn file_parts(&self, a: &Auth, fid: &str) -> Res<Vec<i64>> {
        Ok(self
            .conn
            .prepare("SELECT idx FROM files WHERE vault = ?1 AND fid = ?2 ORDER BY idx")?
            .query_map(params![a.vault, fid], |r| r.get(0))?
            .collect::<Result<_, _>>()?)
    }

    pub fn delete_file(&self, a: &Auth, fid: &str) -> Res<()> {
        self.conn.execute(
            "DELETE FROM files WHERE vault = ?1 AND fid = ?2",
            params![a.vault, fid],
        )?;
        Ok(())
    }

    /// Wipe the vault completely (the user disabled sync with "delete my data from the server").
    pub fn wipe_vault(&self, a: &Auth) -> Res<()> {
        self.conn
            .execute("DELETE FROM vaults WHERE id = ?1", [&a.vault])?;
        Ok(())
    }

    /// Purge: expired codes.
    pub fn cleanup(&self) -> Res<()> {
        let now = now_ms();
        self.conn.execute(
            "DELETE FROM invites WHERE expires_at < ?1 - 86400000",
            [now],
        )?;
        self.conn
            .execute("DELETE FROM pairs WHERE expires_at < ?1 - 86400000", [now])?;
        Ok(())
    }

    /// Overview for the server admin (the server can't read the contents).
    pub fn stats(&self) -> Res<Vec<(String, i64, i64, i64)>> {
        let vaults: Vec<String> = self
            .conn
            .prepare("SELECT id FROM vaults ORDER BY created_at")?
            .query_map([], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        let mut out = Vec::new();
        for v in vaults {
            let devs: i64 = self.conn.query_row(
                "SELECT count(*) FROM devices WHERE vault = ?1 AND revoked_at IS NULL",
                [&v],
                |r| r.get(0),
            )?;
            let head = self.head(&v)?;
            let bytes = self.used_bytes(&v)?;
            out.push((v, devs, head, bytes));
        }
        Ok(out)
    }

    pub fn all_devices(&self, vault: &str) -> Res<Vec<Device>> {
        self.devices(&Auth {
            vault: vault.into(),
            device: String::new(),
        })
    }

    pub fn admin_revoke(&self, device: &str) -> Res<()> {
        let n = self.conn.execute(
            "UPDATE devices SET revoked_at = ?2 WHERE id = ?1 AND revoked_at IS NULL",
            params![device, now_ms()],
        )?;
        if n == 0 {
            return Err(Error::NotFound);
        }
        Ok(())
    }
}

fn add_device(conn: &Connection, vault: &str, name: &str) -> Res<Joined> {
    let name: String = name
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(80)
        .collect();
    let name = if name.is_empty() {
        "Device".to_string()
    } else {
        name
    };
    let device = random(10);
    let token = random(32);
    let now = now_ms();
    conn.execute(
            "INSERT INTO devices(id, vault, name, token_hash, created_at, seen_at) VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
            params![device, vault, name, hash(&token), now],
        )?;
    Ok(Joined {
        vault: vault.into(),
        device,
        token,
        fresh: false,
    })
}
