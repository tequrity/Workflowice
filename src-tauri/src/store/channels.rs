//! Flow channels: name, project folder, agent and position in the list.

use crate::tr;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Channel {
    pub id: i64,
    pub name: String,
    pub dir: String,
    pub agent: String,
    pub command: String,
    pub position: i64,
    pub created_at: i64,
}

impl Channel {
    /// Terminal: a "custom command" with no command is the user's plain shell, not an agent.
    pub fn is_terminal(&self) -> bool {
        self.agent == "custom" && self.command.trim().is_empty()
    }
}

/// Name for a new terminal: "<base> N" with the smallest free N, so names don't repeat.
pub fn terminal_name(existing: &[Channel], base: &str) -> String {
    (1..)
        .map(|n| format!("{base} {n}"))
        .find(|n| !existing.iter().any(|c| c.name == *n))
        .unwrap_or_default()
}

const COLS: &str = "id, name, dir, agent, command, position, created_at";

fn row(r: &rusqlite::Row) -> rusqlite::Result<Channel> {
    Ok(Channel {
        id: r.get(0)?,
        name: r.get(1)?,
        dir: r.get(2)?,
        agent: r.get(3)?,
        command: r.get(4)?,
        position: r.get(5)?,
        created_at: r.get(6)?,
    })
}

fn check(name: &str, dir: &str) -> AppResult<()> {
    if name.trim().is_empty() {
        return Err(AppError::Invalid(tr!(ChannelNameEmpty)));
    }
    if dir.trim().is_empty() {
        return Err(AppError::Invalid(tr!(ChannelDirNotChosen)));
    }
    Ok(())
}

pub fn list(conn: &Connection) -> AppResult<Vec<Channel>> {
    let mut st = conn.prepare(&format!(
        "SELECT {COLS} FROM flow_channels ORDER BY position, id"
    ))?;
    let out = st.query_map([], row)?.collect::<Result<_, _>>()?;
    Ok(out)
}

pub fn get(conn: &Connection, id: i64) -> AppResult<Channel> {
    conn.query_row(
        &format!("SELECT {COLS} FROM flow_channels WHERE id = ?1"),
        [id],
        row,
    )
    .optional()?
    .ok_or_else(|| AppError::NotFound(tr!(WhatChannel)))
}

/// A new channel goes to the end of the list.
pub fn create(
    conn: &Connection,
    name: &str,
    dir: &str,
    agent: &str,
    command: &str,
) -> AppResult<Channel> {
    check(name, dir)?;
    let pos: i64 = conn.query_row(
        "SELECT COALESCE(MAX(position) + 1, 0) FROM flow_channels",
        [],
        |r| r.get(0),
    )?;
    conn.execute(
        "INSERT INTO flow_channels(name, dir, agent, command, position, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![name.trim(), dir.trim(), agent, command.trim(), pos, super::now_ms()],
    )?;
    get(conn, conn.last_insert_rowid())
}

pub fn update(
    conn: &Connection,
    id: i64,
    name: &str,
    dir: &str,
    agent: &str,
    command: &str,
) -> AppResult<Channel> {
    check(name, dir)?;
    let n = conn.execute(
        "UPDATE flow_channels SET name = ?2, dir = ?3, agent = ?4, command = ?5 WHERE id = ?1",
        params![id, name.trim(), dir.trim(), agent, command.trim()],
    )?;
    if n == 0 {
        return Err(AppError::NotFound(tr!(WhatChannel)));
    }
    get(conn, id)
}

pub fn delete(conn: &Connection, id: i64) -> AppResult<()> {
    conn.execute("DELETE FROM flow_channels WHERE id = ?1", [id])?;
    crate::store::local_messages::forget_channel(conn, id)?;
    Ok(())
}

/// New order: channels from `ids` in that order, the rest (if the list is incomplete) after them, as they were.
pub fn reorder(conn: &Connection, ids: &[i64]) -> AppResult<Vec<Channel>> {
    let mut all: Vec<i64> = list(conn)?.into_iter().map(|c| c.id).collect();
    all.retain(|id| !ids.contains(id));
    let order: Vec<i64> = ids.iter().copied().chain(all).collect();
    let tx = conn.unchecked_transaction()?;
    for (pos, id) in order.iter().enumerate() {
        tx.execute(
            "UPDATE flow_channels SET position = ?2 WHERE id = ?1",
            params![id, pos as i64],
        )?;
    }
    tx.commit()?;
    list(conn)
}

/// A channel already working in this folder (for "Start" in the project row).
pub fn by_dir(conn: &Connection, dir: &str) -> AppResult<Option<Channel>> {
    Ok(conn
        .query_row(
            &format!(
                "SELECT {COLS} FROM flow_channels WHERE dir = ?1 ORDER BY position, id LIMIT 1"
            ),
            [dir],
            row,
        )
        .optional()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_is_a_shell_without_command_and_gets_the_first_free_number() {
        let c = crate::db::open_memory_for_tests();
        let t1 = create(&c, "Термінал 1", "/tmp", "custom", "").unwrap();
        let cmd = create(&c, "Сервер", "/tmp", "custom", "npm run dev").unwrap();
        let agent = create(&c, "Термінал 3", "/tmp", "claude", "").unwrap();
        assert!(t1.is_terminal());
        assert!(!cmd.is_terminal(), "a custom command is not a terminal");
        assert!(!agent.is_terminal());
        let all = list(&c).unwrap();
        assert_eq!(terminal_name(&all, "Термінал"), "Термінал 2");
        assert_eq!(terminal_name(&[], "Terminal"), "Terminal 1");
    }

    #[test]
    fn channels_are_created_in_order_edited_and_reordered() {
        let c = crate::db::open_memory_for_tests();
        let a = create(&c, " Workflowice ", "/p/Workflowice", "claude", "").unwrap();
        let b = create(&c, "Сервер", "/p/srv", "custom", " npm run dev ").unwrap();
        let x = create(&c, "Bakery", "/p/bakery", "codex", "").unwrap();
        assert_eq!(
            (a.name.as_str(), a.position, b.command.as_str()),
            ("Workflowice", 0, "npm run dev")
        );
        let order: Vec<i64> = reorder(&c, &[x.id, a.id])
            .unwrap()
            .into_iter()
            .map(|c| c.id)
            .collect();
        assert_eq!(order, vec![x.id, a.id, b.id]);
        let b2 = update(&c, b.id, "Dev server", "/p/srv", "gemini", "").unwrap();
        assert_eq!(
            (b2.name.as_str(), b2.agent.as_str(), b2.position),
            ("Dev server", "gemini", 2)
        );
        assert_eq!(by_dir(&c, "/p/bakery").unwrap().map(|c| c.id), Some(x.id));
        assert_eq!(by_dir(&c, "/p/none").unwrap(), None);
        delete(&c, a.id).unwrap();
        assert_eq!(list(&c).unwrap().len(), 2);
        assert!(matches!(get(&c, a.id), Err(AppError::NotFound(_))));
    }

    #[test]
    fn invalid_channels_are_refused() {
        let c = crate::db::open_memory_for_tests();
        assert!(matches!(
            create(&c, " ", "/p", "claude", ""),
            Err(AppError::Invalid(_))
        ));
        assert!(matches!(
            create(&c, "a", "", "claude", ""),
            Err(AppError::Invalid(_))
        ));
        assert!(matches!(
            update(&c, 99, "a", "/p", "claude", ""),
            Err(AppError::NotFound(_))
        ));
    }
}
