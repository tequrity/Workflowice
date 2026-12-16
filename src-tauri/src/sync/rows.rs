//! Table row ↔ change data. In a change, references to other records are global `uid`s, not local `id`s,
//! because each device has its own `id`s.

use crate::tr;
use rusqlite::types::{Value as Sql, ValueRef};
use rusqlite::{Connection, OptionalExtension, params_from_iter};
use serde_json::{Map, Value};

use super::capture::{columns, touch};
use super::schema::{Key, Spec, spec};
use crate::error::{AppError, AppResult};

pub type Data = Map<String, Value>;

fn to_json(v: ValueRef) -> AppResult<Value> {
    Ok(match v {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(i) => Value::from(i),
        ValueRef::Real(f) => serde_json::Number::from_f64(f)
            .map(Value::Number)
            .unwrap_or(Value::Null),
        ValueRef::Text(t) => Value::String(String::from_utf8_lossy(t).into_owned()),
        ValueRef::Blob(_) => {
            return Err(AppError::Invalid(tr!(BinaryColumnsNotSynced)));
        }
    })
}

pub fn to_sql(v: &Value) -> AppResult<Sql> {
    Ok(match v {
        Value::Null => Sql::Null,
        Value::Bool(b) => Sql::Integer(*b as i64),
        Value::Number(n) => match n.as_i64() {
            Some(i) => Sql::Integer(i),
            None => Sql::Real(n.as_f64().unwrap_or(0.0)),
        },
        Value::String(s) => Sql::Text(s.clone()),
        _ => {
            return Err(AppError::Invalid(tr!(BadSyncValue)));
        }
    })
}

/// Global name of the `target` record with local `id` (for a deleted one — from its snapshot).
pub fn uid_of(conn: &Connection, target: &str, id: i64) -> AppResult<Option<String>> {
    let live: Option<String> = conn
        .query_row(
            &format!("SELECT uid FROM {target} WHERE id = ?1"),
            [id],
            |r| r.get(0),
        )
        .optional()?;
    if live.is_some() {
        return Ok(live);
    }
    Ok(conn
        .query_row("SELECT uid FROM sync_graveyard WHERE tbl = ?1 AND local_id = ?2 ORDER BY at DESC LIMIT 1", rusqlite::params![target, id], |r| r.get(0))
        .optional()?)
}

pub fn local_id(conn: &Connection, target: &str, uid: &str) -> AppResult<Option<i64>> {
    Ok(conn
        .query_row(
            &format!("SELECT id FROM {target} WHERE uid = ?1"),
            [uid],
            |r| r.get(0),
        )
        .optional()?)
}

fn poly_target(s: &Spec, ty: &Value) -> Option<&'static str> {
    let p = s.poly?;
    let ty = ty.as_str()?;
    p.targets.iter().find(|(k, _)| *k == ty).map(|(_, t)| *t)
}

/// Current state of a record for sending. None — the record doesn't exist (deleted) or isn't synced.
pub fn read(conn: &Connection, s: &Spec, uid: &str) -> AppResult<Option<Data>> {
    let sql = format!(
        "SELECT * FROM {t} r WHERE r.{u} = ?1 AND {only}",
        t = s.table,
        u = s.uid_col(),
        only = s.only_sql("r")
    );
    let mut stmt = conn.prepare(&sql)?;
    let names: Vec<String> = stmt.column_names().map(String::from).collect();
    let row = stmt
        .query_row([uid], |r| {
            let mut vals = Vec::with_capacity(names.len());
            for i in 0..names.len() {
                vals.push(
                    to_json(r.get_ref(i)?)
                        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?,
                );
            }
            Ok(vals)
        })
        .optional()?;
    let Some(vals) = row else { return Ok(None) };
    let mut d = Data::new();
    for (n, v) in names.iter().zip(vals) {
        if !s.is_key_col(n) {
            d.insert(n.clone(), v);
        }
    }
    // Local reference ids → global names.
    for r in s.refs {
        if let Some(id) = d.get(r.col).and_then(Value::as_i64) {
            d.insert(
                r.col.into(),
                uid_of(conn, r.target, id)?
                    .map(Value::String)
                    .unwrap_or(Value::Null),
            );
        }
    }
    if let Some(p) = s.poly {
        let target = d.get(p.type_col).and_then(|t| poly_target(s, t));
        if let (Some(t), Some(id)) = (target, d.get(p.id_col).and_then(Value::as_i64)) {
            d.insert(
                p.id_col.into(),
                uid_of(conn, t, id)?
                    .map(Value::String)
                    .unwrap_or(Value::Null),
            );
        }
    }
    Ok(Some(d))
}

/// A reference that can't be resolved yet: record `target`/`uid` hasn't arrived.
#[derive(Debug, PartialEq)]
pub struct Missing {
    pub target: &'static str,
    pub uid: String,
}

/// Restores a deleted record from its snapshot (recursively — and its deleted parents too). Returns the new local id.
pub fn resurrect(conn: &Connection, table: &str, uid: &str) -> AppResult<Option<i64>> {
    let Some(s) = spec(table) else {
        return Ok(None);
    };
    let data: Option<String> = conn
        .query_row(
            "SELECT data FROM sync_graveyard WHERE tbl = ?1 AND uid = ?2",
            rusqlite::params![table, uid],
            |r| r.get(0),
        )
        .optional()?;
    let Some(data) = data else { return Ok(None) };
    let mut d: Data = serde_json::from_str(&data)?;
    if s.key == Key::Uid {
        d.remove("id");
    }
    // The snapshot stores local ids; those that vanished are restored too or nulled.
    for r in s.refs {
        if let Some(id) = d.get(r.col).and_then(Value::as_i64) {
            let alive: bool = conn.query_row(
                &format!("SELECT count(*) FROM {} WHERE id = ?1", r.target),
                [id],
                |x| x.get::<_, i64>(0),
            )? > 0;
            if !alive {
                let back = match uid_of(conn, r.target, id)? {
                    Some(pu) => resurrect(conn, r.target, &pu)?,
                    None => None,
                };
                d.insert(r.col.into(), back.map(Value::from).unwrap_or(Value::Null));
            }
        }
    }
    let local = columns(conn, table)?;
    let cols: Vec<&String> = d.keys().filter(|c| local.contains(c)).collect();
    let vals = cols
        .iter()
        .map(|c| to_sql(&d[c.as_str()]))
        .collect::<AppResult<Vec<_>>>()?;
    let list = cols
        .iter()
        .map(|c| c.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let marks = (1..=cols.len())
        .map(|i| format!("?{i}"))
        .collect::<Vec<_>>()
        .join(", ");
    conn.execute(
        &format!("INSERT INTO {table}({list}) VALUES ({marks})"),
        params_from_iter(vals),
    )?;
    let id = conn.last_insert_rowid();
    conn.execute(
        "DELETE FROM sync_graveyard WHERE tbl = ?1 AND uid = ?2",
        rusqlite::params![table, uid],
    )?;
    touch(conn, table, uid)?;
    log::info!(
        "sync: restored deleted record {table} — something new was added to it on another device"
    );
    Ok(Some(id))
}

fn resolve(conn: &Connection, target: &'static str, uid: &str) -> AppResult<Result<i64, Missing>> {
    if let Some(id) = local_id(conn, target, uid)? {
        return Ok(Ok(id));
    }
    if let Some(id) = resurrect(conn, target, uid)? {
        return Ok(Ok(id));
    }
    Ok(Err(Missing {
        target,
        uid: uid.to_string(),
    }))
}

/// Writes the record state from change data (insert or update). Unknown columns (a newer app version on
/// another device) are skipped.
pub fn write(conn: &Connection, s: &Spec, uid: &str, d: &Data) -> AppResult<Result<(), Missing>> {
    let local = columns(conn, s.table)?;
    let mut set: Vec<(String, Sql)> = Vec::new();
    for (c, v) in d {
        if s.is_key_col(c) || !local.contains(c) {
            continue;
        }
        let target = s.ref_target(c).or_else(|| match s.poly {
            Some(p) if p.id_col == c => d.get(p.type_col).and_then(|t| poly_target(s, t)),
            _ => None,
        });
        let val = match (target, v) {
            (Some(t), Value::String(u)) => match resolve(conn, t, u)? {
                Ok(id) => Sql::Integer(id),
                Err(m) => return Ok(Err(m)),
            },
            (Some(_), Value::Null) => Sql::Null,
            (Some(_), _) => {
                return Err(AppError::Invalid(tr!(BadSyncRef, table = s.table, c = c)));
            }
            (None, v) => to_sql(v)?,
        };
        set.push((c.clone(), val));
    }
    let u = s.uid_col();
    let exists: bool = conn.query_row(
        &format!("SELECT count(*) FROM {} WHERE {u} = ?1", s.table),
        [uid],
        |r| r.get::<_, i64>(0),
    )? > 0;
    if exists {
        if set.is_empty() {
            return Ok(Ok(()));
        }
        let assign = set
            .iter()
            .enumerate()
            .map(|(i, (c, _))| format!("{c} = ?{}", i + 2))
            .collect::<Vec<_>>()
            .join(", ");
        let mut vals = vec![Sql::Text(uid.to_string())];
        vals.extend(set.into_iter().map(|(_, v)| v));
        conn.execute(
            &format!("UPDATE {} SET {assign} WHERE {u} = ?1", s.table),
            params_from_iter(vals),
        )?;
    } else {
        let mut cols = vec![u.to_string()];
        let mut vals = vec![Sql::Text(uid.to_string())];
        for (c, v) in set {
            cols.push(c);
            vals.push(v);
        }
        let marks = (1..=cols.len())
            .map(|i| format!("?{i}"))
            .collect::<Vec<_>>()
            .join(", ");
        conn.execute(
            &format!(
                "INSERT INTO {}({}) VALUES ({marks})",
                s.table,
                cols.join(", ")
            ),
            params_from_iter(vals),
        )?;
    }
    Ok(Ok(()))
}

/// Deletes a record (the trigger leaves a snapshot in `sync_graveyard`).
pub fn delete(conn: &Connection, s: &Spec, uid: &str) -> AppResult<()> {
    conn.execute(
        &format!("DELETE FROM {} WHERE {} = ?1", s.table, s.uid_col()),
        [uid],
    )?;
    Ok(())
}

/// Whether the record has children with not-yet-sent changes on this device (then a remote delete doesn't
/// delete it, so new data isn't lost).
pub fn has_new_children(conn: &Connection, s: &Spec, uid: &str) -> AppResult<bool> {
    let id: Option<i64> = if s.key == Key::Uid {
        local_id(conn, s.table, uid)?
    } else {
        None
    };
    for c in super::schema::SPECS {
        let cu = c.uid_col();
        for r in c.refs.iter().filter(|r| r.target == s.table) {
            if let Some(id) = id {
                let n: i64 = conn.query_row(
                    &format!("SELECT count(*) FROM sync_outbox o JOIN {t} x ON x.{cu} = o.uid WHERE o.tbl = '{t}' AND x.{col} = ?1", t = c.table, col = r.col),
                    [id],
                    |x| x.get(0),
                )?;
                if n > 0 {
                    return Ok(true);
                }
            }
        }
        if let (Some(p), Some(id)) = (c.poly, id) {
            for (ty, _) in p.targets.iter().filter(|(_, t)| *t == s.table) {
                let n: i64 = conn.query_row(
                    &format!(
                        "SELECT count(*) FROM sync_outbox o JOIN {t} x ON x.{cu} = o.uid WHERE o.tbl = '{t}' AND x.{tc} = '{ty}' AND x.{ic} = ?1",
                        t = c.table,
                        tc = p.type_col,
                        ic = p.id_col
                    ),
                    [id],
                    |x| x.get(0),
                )?;
                if n > 0 {
                    return Ok(true);
                }
            }
        }
    }
    // Note children and note attachments are text references.
    if s.table == "notes" {
        let n: i64 = conn.query_row(
            "SELECT (SELECT count(*) FROM sync_outbox o JOIN notes x ON x.id = o.uid WHERE o.tbl = 'notes' AND x.parent_id = ?1)
                  + (SELECT count(*) FROM sync_outbox o JOIN attachments a ON a.id = o.uid WHERE o.tbl = 'attachments' AND a.note_id = ?1)",
            [uid],
            |x| x.get(0),
        )?;
        return Ok(n > 0);
    }
    Ok(false)
}
