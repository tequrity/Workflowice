//! Attachments: metadata in the database, content as encrypted files in the profile folder (see `files.rs`).

use crate::tr;
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::Serialize;

use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Attachment {
    pub id: String,
    pub message_id: Option<i64>,
    pub day: String,
    pub name: String,
    pub mime: String,
    pub size: i64,
    pub kind: String,
    pub url: Option<String>,
    pub created_at: i64,
}

pub const KINDS: [&str; 7] = ["image", "file", "link", "sound", "avatar", "audio", "video"];

fn from_row(r: &Row) -> rusqlite::Result<Attachment> {
    Ok(Attachment {
        id: r.get(0)?,
        message_id: r.get(1)?,
        day: r.get(2)?,
        name: r.get(3)?,
        mime: r.get(4)?,
        size: r.get(5)?,
        kind: r.get(6)?,
        url: r.get(7)?,
        created_at: r.get(8)?,
    })
}
const COLS: &str = "id, message_id, day, name, mime, size, kind, url, created_at";

pub struct NewAttachment<'a> {
    pub id: &'a str,
    pub day: &'a str,
    pub name: &'a str,
    pub mime: &'a str,
    pub size: i64,
    pub kind: &'a str,
    pub url: Option<&'a str>,
}

pub fn insert(conn: &Connection, a: NewAttachment) -> AppResult<Attachment> {
    if !KINDS.contains(&a.kind) {
        return Err(AppError::Invalid(tr!(UnknownAttachmentKind, kind = a.kind)));
    }
    super::validate_day(a.day)?;
    conn.execute(
        "INSERT INTO attachments(id, day, name, mime, size, kind, url, created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
        params![a.id, a.day, a.name, a.mime, a.size, a.kind, a.url, super::now_ms()],
    )?;
    get(conn, a.id)
}

pub fn get(conn: &Connection, id: &str) -> AppResult<Attachment> {
    conn.query_row(
        &format!("SELECT {COLS} FROM attachments WHERE id = ?1"),
        [id],
        from_row,
    )
    .optional()?
    .ok_or_else(|| AppError::NotFound(tr!(WhatAttachment)))
}

pub fn link_to_message(conn: &Connection, ids: &[String], message_id: i64) -> AppResult<()> {
    for id in ids {
        conn.execute(
            "UPDATE attachments SET message_id = ?1 WHERE id = ?2",
            params![message_id, id],
        )?;
    }
    Ok(())
}

pub fn for_message(conn: &Connection, message_id: i64) -> AppResult<Vec<Attachment>> {
    let mut s = conn.prepare(&format!(
        "SELECT {COLS} FROM attachments WHERE message_id = ?1 ORDER BY created_at"
    ))?;
    let v = s
        .query_map([message_id], from_row)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(v)
}

/// The day's attachments for the panel under the calendar: photos, files and links (no sounds, avatars or note files).
pub fn for_day(conn: &Connection, day: &str) -> AppResult<Vec<Attachment>> {
    let mut s = conn.prepare(&format!(
        "SELECT {COLS} FROM attachments WHERE day = ?1 AND kind IN ('image','file','link') AND note_id IS NULL ORDER BY created_at"
    ))?;
    let v = s
        .query_map([day], from_row)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(v)
}

pub fn delete(conn: &Connection, id: &str) -> AppResult<()> {
    conn.execute("DELETE FROM attachments WHERE id = ?1", [id])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn add(c: &Connection, id: &str, kind: &str) {
        insert(
            c,
            NewAttachment {
                id,
                day: "2026-11-30",
                name: "a.png",
                mime: "image/png",
                size: 3,
                kind,
                url: None,
            },
        )
        .unwrap();
    }

    #[test]
    fn day_list_hides_sounds_and_avatars() {
        let c = crate::db::open_memory_for_tests();
        add(&c, "1", "image");
        add(&c, "2", "sound");
        add(&c, "3", "avatar");
        add(&c, "4", "file");
        let ids: Vec<String> = for_day(&c, "2026-11-30")
            .unwrap()
            .into_iter()
            .map(|a| a.id)
            .collect();
        assert_eq!(ids, vec!["1", "4"]);
    }

    #[test]
    fn unknown_kind_is_rejected() {
        let c = crate::db::open_memory_for_tests();
        let r = insert(
            &c,
            NewAttachment {
                id: "x",
                day: "2026-11-30",
                name: "a",
                mime: "a/b",
                size: 1,
                kind: "exe",
                url: None,
            },
        );
        assert!(matches!(r, Err(AppError::Invalid(_))));
    }
}
