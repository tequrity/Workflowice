//! The computers this one knows (`local_peers`): who may talk to it, who was removed, who was refused.
//!
//! A key is let in only if a person let it in here and no computer of theirs has removed it since. That is read from the
//! database under the same lock as the data it guards, so nothing is handed out after a removal.

use rusqlite::{Connection, OptionalExtension, params};

use crate::error::{AppError, AppResult};
use crate::revocations::{self, Kind};

/// A computer that is let in.
#[derive(Debug, Clone, PartialEq)]
pub struct Known {
    pub id: String,
    pub name: String,
    /// Typed by the person (own VPN); empty when found on the network.
    pub addr: String,
    /// The last port it announced; 0 — not known yet.
    pub port: u16,
    /// Its beacons are signed (0.65 and later).
    pub signed: bool,
    pub last_sync: Option<i64>,
}

/// What a key means to this computer. The numbers of `local_peers.blocked`: 0, 1 (removed), 2 (refused).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    Allowed,
    /// Removed here or on another computer of the person: this key stays out, its computer needs a new one.
    Removed,
    /// Asked and was refused: it does not ask again, but a code lets it in.
    Refused,
    Unknown,
}

const ALLOWED: &str = "blocked = 0 AND NOT EXISTS (SELECT 1 FROM revocations r WHERE r.id = 'peer:' || local_peers.id)";

pub fn allowed(c: &Connection) -> AppResult<Vec<Known>> {
    Ok(c.prepare_cached(&format!(
        "SELECT id, name, addr, port, signed, last_sync FROM local_peers WHERE {ALLOWED} ORDER BY name, id"
    ))?
    .query_map([], |r| {
        Ok(Known {
            id: r.get(0)?,
            name: r.get(1)?,
            addr: r.get(2)?,
            port: r.get(3)?,
            signed: r.get(4)?,
            last_sync: r.get(5)?,
        })
    })?
    .collect::<Result<_, _>>()?)
}

pub fn standing(c: &Connection, id: &str) -> AppResult<Standing> {
    if revocations::is_revoked(c, Kind::Peer, id)? {
        return Ok(Standing::Removed);
    }
    let blocked: Option<i64> = c
        .prepare_cached("SELECT blocked FROM local_peers WHERE id = ?1")?
        .query_row([id], |r| r.get(0))
        .optional()?;
    Ok(match blocked {
        None => Standing::Unknown,
        Some(0) => Standing::Allowed,
        Some(2) => Standing::Refused,
        Some(_) => Standing::Removed,
    })
}

/// Fails unless the computer is let in at this moment.
pub fn check(c: &Connection, id: &str) -> AppResult<()> {
    match standing(c, id)? {
        Standing::Allowed => Ok(()),
        _ => Err(AppError::Other("this computer is not let in".into())),
    }
}

/// Let a computer in: the person pressed "Allow" or connected it with a code. A removed key is not let in again.
pub fn add(c: &Connection, id: &str, name: &str, port: u16, addr: Option<&str>) -> AppResult<()> {
    if standing(c, id)? == Standing::Removed {
        return Err(AppError::Other("this key was removed".into()));
    }
    c.execute(
        "INSERT INTO local_peers(id, name, port, addr) VALUES (?1, ?2, ?3, COALESCE(?4, '')) \
         ON CONFLICT(id) DO UPDATE SET name = excluded.name, port = excluded.port, \
         addr = COALESCE(?4, local_peers.addr), blocked = 0",
        params![id, name, port, addr],
    )?;
    Ok(())
}

pub fn refuse(c: &Connection, id: &str, name: &str) -> AppResult<()> {
    c.execute(
        "INSERT INTO local_peers(id, name, blocked) VALUES (?1, ?2, 2) ON CONFLICT(id) DO NOTHING",
        [id, name],
    )?;
    Ok(())
}

/// Remove a computer here and, through the list of revoked keys, on all the person's computers.
pub fn remove(c: &Connection, id: &str, by: &str) -> AppResult<()> {
    c.execute(
        "UPDATE local_peers SET blocked = 1, addr = '' WHERE id = ?1",
        [id],
    )?;
    revocations::publish(c, Kind::Peer, id, by)?;
    Ok(())
}

/// A signed beacon said what this computer is called and where it listens now.
pub fn heard(c: &Connection, known: &Known, name: &str, port: u16) -> AppResult<()> {
    if !known.signed || known.port != port || known.name != name {
        c.execute(
            "UPDATE local_peers SET name = ?2, port = ?3, signed = 1 WHERE id = ?1",
            params![known.id, name, port],
        )?;
    }
    Ok(())
}

/// The port from an unsigned beacon of an older version: taken only while there is none.
pub fn first_port(c: &Connection, id: &str, port: u16) -> AppResult<()> {
    c.execute(
        "UPDATE local_peers SET port = ?2 WHERE id = ?1 AND port = 0",
        params![id, port],
    )?;
    Ok(())
}

/// A computer the person knows by name whose key was removed, for the settings.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Removed {
    pub name: String,
    /// The computer it was removed on, by its own claim; may be empty.
    pub by: String,
    pub at: i64,
}

/// The computers known here that were removed, the latest first.
pub fn removed(c: &Connection, limit: usize) -> AppResult<Vec<Removed>> {
    let mut out = Vec::new();
    let mut names = c.prepare("SELECT name FROM local_peers WHERE id = ?1 AND blocked <> 2")?;
    for r in revocations::revoked(c, Kind::Peer)? {
        if out.len() == limit {
            break;
        }
        if let Some(name) = names
            .query_row([&r.key], |x| x.get::<_, String>(0))
            .optional()?
        {
            out.push(Removed {
                name: revocations::clean_name(&name),
                by: r.by,
                at: r.at,
            });
        }
    }
    Ok(out)
}
