//! The node's `hub.db`: the same schema as the standalone server (encrypted batches, devices, codes), plus `hub_conf` —
//! node certificates and settings. The whole database is SQLCipher with a key derived from the profile data key
//! (HKDF-SHA256, label `workflowice/hub.db/v1`): it cannot be read without the profile password, and the profile
//! data key cannot be derived from it.

use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, params};
use zeroize::Zeroizing;

use crate::crypto::{KEY_LEN, SecretKey};
use crate::error::{AppError, AppResult};

pub const DIR: &str = "hub";
pub const FILE: &str = "hub.db";
const LABEL: &[u8] = b"workflowice/hub.db/v1";

pub fn dir_of(profile_dir: &Path) -> PathBuf {
    profile_dir.join(DIR)
}

/// `hub.db` key: HKDF-SHA256 from the profile data key and a separate label.
pub fn key_from(data_key: &[u8; KEY_LEN]) -> SecretKey {
    struct Len;
    impl ring::hkdf::KeyType for Len {
        fn len(&self) -> usize {
            KEY_LEN
        }
    }
    let mut out = Zeroizing::new([0u8; KEY_LEN]);
    let prk = ring::hkdf::Salt::new(ring::hkdf::HKDF_SHA256, b"workflowice").extract(data_key);
    prk.expand(&[LABEL], Len)
        .and_then(|okm| okm.fill(out.as_mut()))
        .expect("HKDF: key length within limits");
    out
}

/// Opens (creates) `hub.db` with the key. Wrong key — [`AppError::WrongSecret`].
pub fn open(path: &Path, key: &SecretKey) -> AppResult<Connection> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(d, std::fs::Permissions::from_mode(0o700));
        }
    }
    let conn = Connection::open(path)?;
    let hex = Zeroizing::new(crate::crypto::to_hex(key.as_ref()));
    conn.execute_batch(&format!("PRAGMA key = \"x'{}'\";", hex.as_str()))?;
    if conn
        .query_row("SELECT count(*) FROM sqlite_master", [], |r| {
            r.get::<_, i64>(0)
        })
        .is_err()
    {
        return Err(AppError::WrongSecret);
    }
    // WAL: device reads don't wait for writes. NORMAL: a power failure loses at most the last commit, not integrity
    // (the device just sends the batch again). The second connection (node settings) may run into a device write and
    // then waits briefly.
    conn.execute_batch(
        "PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA busy_timeout = 5000;
         CREATE TABLE IF NOT EXISTS hub_conf (k TEXT PRIMARY KEY, v BLOB NOT NULL);",
    )?;
    Ok(conn)
}

pub fn get_bytes(c: &Connection, k: &str) -> AppResult<Option<Vec<u8>>> {
    Ok(
        c.query_row("SELECT v FROM hub_conf WHERE k = ?1", [k], |r| r.get(0))
            .optional()?,
    )
}

pub fn get(c: &Connection, k: &str) -> AppResult<Option<String>> {
    Ok(get_bytes(c, k)?.and_then(|b| String::from_utf8(b).ok()))
}

pub fn set(c: &Connection, k: &str, v: &[u8]) -> AppResult<()> {
    c.execute(
        "INSERT INTO hub_conf(k, v) VALUES (?1, ?2) ON CONFLICT(k) DO UPDATE SET v = excluded.v",
        params![k, v],
    )?;
    Ok(())
}

pub fn del(c: &Connection, k: &str) -> AppResult<()> {
    c.execute("DELETE FROM hub_conf WHERE k = ?1", [k])?;
    Ok(())
}
