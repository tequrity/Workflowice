//! Notes in the profile's encrypted database (the default). Search uses FTS5.

use crate::tr;
use rusqlite::{Connection, OptionalExtension, params};

use super::{
    Hit, Node, Note, NotesStore, check_body, check_move, clean_title, hit, reorder,
    sorted_children, subtree, terms, validate_kind,
};
use crate::error::{AppError, AppResult};

pub struct DbStore<'a> {
    conn: &'a Connection,
}

impl<'a> DbStore<'a> {
    pub fn new(conn: &'a Connection) -> Self {
        Self { conn }
    }

    fn node(&self, id: &str) -> AppResult<Node> {
        self.conn
            .query_row(
                &format!("SELECT {COLS} FROM notes WHERE id = ?1"),
                [id],
                row,
            )
            .optional()?
            .ok_or_else(|| AppError::NotFound(tr!(WhatFolderOrNote)))
    }

    fn live(&self, id: &str) -> AppResult<Node> {
        let n = self.node(id)?;
        if n.deleted_at.is_some() {
            return Err(AppError::NotFound(tr!(WhatFolderOrNote)));
        }
        Ok(n)
    }

    fn index(&self, id: &str) -> AppResult<()> {
        self.conn
            .execute("DELETE FROM notes_fts WHERE id = ?1", [id])?;
        self.conn.execute(
            "INSERT INTO notes_fts(id, title, body) SELECT id, title, body FROM notes WHERE id = ?1 AND deleted_at IS NULL",
            [id],
        )?;
        Ok(())
    }

    fn renumber(&self, ids: &[String]) -> AppResult<()> {
        for (i, id) in ids.iter().enumerate() {
            self.conn.execute(
                "UPDATE notes SET position = ?2 WHERE id = ?1",
                params![id, i as i64],
            )?;
        }
        Ok(())
    }
}

const COLS: &str =
    "id, parent_id, kind, title, icon, favorite, position, created_at, updated_at, deleted_at";

fn row(r: &rusqlite::Row) -> rusqlite::Result<Node> {
    Ok(Node {
        id: r.get(0)?,
        parent_id: r.get(1)?,
        kind: r.get(2)?,
        title: r.get(3)?,
        icon: r.get(4)?,
        favorite: r.get(5)?,
        position: r.get(6)?,
        created_at: r.get(7)?,
        updated_at: r.get(8)?,
        deleted_at: r.get(9)?,
    })
}

impl NotesStore for DbStore<'_> {
    fn list(&self) -> AppResult<Vec<Node>> {
        let v = self
            .conn
            .prepare(&format!(
                "SELECT {COLS} FROM notes ORDER BY parent_id, position, created_at"
            ))?
            .query_map([], row)?
            .collect::<Result<_, _>>()?;
        Ok(v)
    }

    fn get(&self, id: &str) -> AppResult<Note> {
        let node = self.node(id)?;
        let body: String =
            self.conn
                .query_row("SELECT body FROM notes WHERE id = ?1", [id], |r| r.get(0))?;
        Ok(Note { node, body })
    }

    fn create(
        &self,
        parent: Option<&str>,
        kind: &str,
        title: &str,
        body: &str,
        now: i64,
    ) -> AppResult<Node> {
        validate_kind(kind)?;
        check_body(body)?;
        if let Some(p) = parent {
            self.live(p)?;
        }
        let pos: i64 = self.conn.query_row(
            "SELECT coalesce(max(position), -1) + 1 FROM notes WHERE parent_id IS ?1 AND deleted_at IS NULL",
            [parent],
            |r| r.get(0),
        )?;
        let id = uuid::Uuid::new_v4().to_string();
        self.conn.execute(
            "INSERT INTO notes(id, parent_id, kind, title, body, position, created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?7)",
            params![id, parent, kind, clean_title(title), body, pos, now],
        )?;
        self.index(&id)?;
        self.node(&id)
    }

    fn save(&self, id: &str, title: &str, body: &str, now: i64) -> AppResult<Node> {
        check_body(body)?;
        self.live(id)?;
        self.conn.execute(
            "UPDATE notes SET title = ?2, body = ?3, updated_at = ?4 WHERE id = ?1",
            params![id, clean_title(title), body, now],
        )?;
        self.index(id)?;
        self.node(id)
    }

    fn set_icon(&self, id: &str, icon: &str) -> AppResult<Node> {
        self.live(id)?;
        self.conn.execute(
            "UPDATE notes SET icon = ?2 WHERE id = ?1",
            params![id, icon.trim()],
        )?;
        self.node(id)
    }

    fn set_favorite(&self, id: &str, favorite: bool) -> AppResult<Node> {
        self.live(id)?;
        self.conn.execute(
            "UPDATE notes SET favorite = ?2 WHERE id = ?1",
            params![id, favorite],
        )?;
        self.node(id)
    }

    fn move_to(&self, id: &str, parent: Option<&str>, index: usize, now: i64) -> AppResult<()> {
        self.live(id)?;
        let nodes = self.list()?;
        check_move(&nodes, id, parent)?;
        let old_parent = nodes
            .iter()
            .find(|n| n.id == id)
            .and_then(|n| n.parent_id.clone());
        self.conn.execute(
            "UPDATE notes SET parent_id = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, parent, now],
        )?;
        let nodes = self.list()?;
        self.renumber(&reorder(&sorted_children(&nodes, parent), id, index))?;
        if old_parent.as_deref() != parent {
            let rest: Vec<String> = sorted_children(&nodes, old_parent.as_deref())
                .into_iter()
                .map(|n| n.id)
                .collect();
            self.renumber(&rest)?;
        }
        Ok(())
    }

    fn trash(&self, id: &str, now: i64) -> AppResult<()> {
        self.live(id)?;
        let nodes = self.list()?;
        for nid in subtree(&nodes, id) {
            // Anything inside that was deleted earlier keeps its own date — it is restored separately.
            self.conn.execute(
                "UPDATE notes SET deleted_at = ?2 WHERE id = ?1 AND deleted_at IS NULL",
                params![nid, now],
            )?;
            self.conn
                .execute("DELETE FROM notes_fts WHERE id = ?1", [&nid])?;
            self.conn
                .execute("DELETE FROM note_versions WHERE note_id = ?1", [&nid])?;
        }
        Ok(())
    }

    fn add_version(&self, id: &str, title: &str, body: &str, saved_at: i64) -> AppResult<()> {
        self.conn.execute(
            "INSERT INTO note_versions(note_id, title, body, saved_at) VALUES (?1, ?2, ?3, ?4)",
            params![id, title, body, saved_at],
        )?;
        self.conn.execute(
            "DELETE FROM note_versions WHERE note_id = ?1 AND id NOT IN
             (SELECT id FROM note_versions WHERE note_id = ?1 ORDER BY saved_at DESC, id DESC LIMIT ?2)",
            params![id, super::MAX_VERSIONS as i64],
        )?;
        Ok(())
    }

    fn versions(&self, id: &str) -> AppResult<Vec<super::Version>> {
        let v = self
            .conn
            .prepare("SELECT saved_at, title, body FROM note_versions WHERE note_id = ?1 ORDER BY saved_at DESC, id DESC")?
            .query_map([id], |r| Ok(super::Version { saved_at: r.get(0)?, title: r.get(1)?, body: r.get(2)? }))?
            .collect::<Result<_, _>>()?;
        Ok(v)
    }

    fn restore(&self, id: &str, now: i64) -> AppResult<()> {
        let n = self.node(id)?;
        let Some(at) = n.deleted_at else {
            return Ok(());
        };
        let nodes = self.list()?;
        let parent_alive = n
            .parent_id
            .as_deref()
            .is_some_and(|p| nodes.iter().any(|x| x.id == p && x.deleted_at.is_none()));
        let parent = if parent_alive {
            n.parent_id.clone()
        } else {
            None
        };
        for nid in subtree(&nodes, id) {
            if nodes
                .iter()
                .any(|x| x.id == nid && x.deleted_at == Some(at))
            {
                self.conn
                    .execute("UPDATE notes SET deleted_at = NULL WHERE id = ?1", [&nid])?;
                self.index(&nid)?;
            }
        }
        let pos: i64 = self.conn.query_row(
            "SELECT coalesce(max(position), -1) + 1 FROM notes WHERE parent_id IS ?1 AND deleted_at IS NULL AND id <> ?2",
            params![parent, id],
            |r| r.get(0),
        )?;
        self.conn.execute(
            "UPDATE notes SET parent_id = ?2, position = ?3, updated_at = ?4 WHERE id = ?1",
            params![id, parent, pos, now],
        )?;
        Ok(())
    }

    fn purge(&self, id: &str) -> AppResult<()> {
        let nodes = self.list()?;
        let root = nodes
            .iter()
            .find(|n| n.id == id)
            .ok_or_else(|| AppError::NotFound(tr!(WhatFolderOrNote)))?;
        // Only what went to the trash together with the root: anything deleted from it separately earlier stays in the
        // trash.
        let same = |nid: &String| {
            nodes
                .iter()
                .any(|n| &n.id == nid && n.deleted_at == root.deleted_at)
        };
        for nid in subtree(&nodes, id).into_iter().filter(same) {
            self.conn
                .execute("DELETE FROM notes WHERE id = ?1", [&nid])?;
            self.conn
                .execute("DELETE FROM notes_fts WHERE id = ?1", [&nid])?;
        }
        Ok(())
    }

    fn search(&self, query: &str, limit: usize) -> AppResult<Vec<Hit>> {
        let words = terms(query);
        if words.is_empty() {
            return Ok(vec![]);
        }
        // Each word is a quoted prefix: "pay" finds "payment", "payroll"; the quotes keep FTS syntax from breaking
        // the query.
        let fts: String = words
            .iter()
            .map(|w| format!("\"{}\"*", w.replace('"', "")))
            .collect::<Vec<_>>()
            .join(" ");
        let ids: Vec<(String, String)> = self
            .conn
            .prepare("SELECT id, body FROM notes_fts WHERE notes_fts MATCH ?1 ORDER BY bm25(notes_fts, 0.0, 10.0, 1.0) LIMIT ?2")?
            .query_map(params![fts, limit as i64], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        let nodes = self.list()?;
        Ok(ids
            .into_iter()
            .filter_map(|(id, body)| {
                nodes
                    .iter()
                    .find(|n| n.id == id)
                    .map(|n| hit(&nodes, n, &body, query))
            })
            .collect())
    }
}
