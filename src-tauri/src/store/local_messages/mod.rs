//! The own agent's conversations: a list per project, each message as the OpenAI chat JSON the model is sent, in the
//! encrypted profile database. A conversation belongs to a project (the git `origin` of the channel folder, or the
//! folder's name), not to a channel, so the same project's channel on the person's other computer finds it.
//!
//! Synced directly between the person's own computers (`local::peers`), never through the sync server. Messages are
//! only ever added, each with a stable id, so two copies are merged by comparing ids: a copy that has more simply gets
//! the rest. When both computers continued the same conversation without seeing each other, the copies go different
//! ways; then both computers keep the same one under the conversation's id (the one whose first own message has the
//! smaller id) and the other becomes a branch with an id both derive the same way, so nothing is overwritten and both
//! end up with the same two conversations.

use std::collections::HashSet;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::error::AppResult;

/// One message as kept and as sent to the other computer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Msg {
    pub uid: String,
    pub body: String,
    pub at: i64,
}

/// A whole conversation, as sent to the other computer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Conv {
    pub id: String,
    pub project: String,
    pub branch_of: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted: bool,
    pub messages: Vec<Msg>,
}

/// What a computer has, to see which conversations differ without sending them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Inv {
    pub id: String,
    pub digest: String,
}

/// A conversation in the list of a channel.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConvInfo {
    pub id: String,
    pub title: String,
    pub branch_of: Option<String>,
    pub updated_at: i64,
    pub count: i64,
}

fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// The id of the branch made from `conv` when its copy went its own way at the message `first`: the same on every
/// computer, so the branch made here and the one made there are one conversation.
pub fn branch_id(conv: &str, first: &str) -> String {
    let h = Sha256::digest(format!("workflowice branch\n{conv}\n{first}").as_bytes());
    let mut b = [0u8; 16];
    b.copy_from_slice(&h[..16]);
    uuid::Builder::from_random_bytes(b).into_uuid().to_string()
}

/// Rows from 0.61 (one conversation per channel, without ids) become a conversation of the channel's project.
pub fn adopt(conn: &Connection, channel: i64, project: &str) -> AppResult<()> {
    let ids: Vec<(i64, i64)> = {
        let mut st = conn.prepare(
            "SELECT id, created_at FROM local_messages WHERE channel_id = ?1 AND conversation_id IS NULL ORDER BY id",
        )?;
        st.query_map([channel], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?
    };
    let (Some(first), Some(last)) = (ids.first(), ids.last()) else {
        return Ok(());
    };
    let tx = conn.unchecked_transaction()?;
    let conv = new_id();
    tx.execute(
        "INSERT INTO local_conversations(id, project, created_at, updated_at) VALUES (?1, ?2, ?3, ?4)",
        params![conv, project, first.1, last.1],
    )?;
    for (seq, (id, _)) in ids.iter().enumerate() {
        tx.execute(
            "UPDATE local_messages SET conversation_id = ?2, uid = ?3, seq = ?4 WHERE id = ?1",
            params![id, conv, new_id(), seq as i64],
        )?;
    }
    tx.commit()?;
    Ok(())
}

fn title(body: &str) -> Option<String> {
    let v: Value = serde_json::from_str(body).ok()?;
    if v["role"] != "user" {
        return None;
    }
    let line = v["content"]
        .as_str()?
        .lines()
        .find(|l| !l.trim().is_empty())?
        .trim();
    Some(line.chars().take(80).collect())
}

/// The project's conversations, the latest first.
pub fn conversations(conn: &Connection, project: &str) -> AppResult<Vec<ConvInfo>> {
    let mut st = conn.prepare(
        "SELECT c.id, c.branch_of, c.updated_at, \
           (SELECT COUNT(*) FROM local_messages m WHERE m.conversation_id = c.id) \
         FROM local_conversations c WHERE c.project = ?1 AND c.deleted = 0 ORDER BY c.updated_at DESC, c.id",
    )?;
    let rows: Vec<(String, Option<String>, i64, i64)> = st
        .query_map([project], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })?
        .collect::<Result<_, _>>()?;
    let mut first = conn.prepare(
        "SELECT body FROM local_messages WHERE conversation_id = ?1 ORDER BY seq LIMIT 5",
    )?;
    let mut out = Vec::new();
    for (id, branch_of, updated_at, count) in rows {
        let bodies: Vec<String> = first
            .query_map([&id], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        out.push(ConvInfo {
            title: bodies.iter().find_map(|b| title(b)).unwrap_or_default(),
            id,
            branch_of,
            updated_at,
            count,
        });
    }
    Ok(out)
}

/// A new empty conversation of the project.
pub fn create(conn: &Connection, project: &str) -> AppResult<String> {
    let id = new_id();
    let t = now();
    conn.execute(
        "INSERT INTO local_conversations(id, project, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)",
        params![id, project, t],
    )?;
    Ok(id)
}

/// The project of a conversation that is not deleted.
pub fn project_of(conn: &Connection, conv: &str) -> AppResult<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT project FROM local_conversations WHERE id = ?1 AND deleted = 0",
            [conv],
            |r| r.get(0),
        )
        .optional()?)
}

/// The messages of a conversation, in order.
pub fn list(conn: &Connection, conv: &str) -> AppResult<Vec<Value>> {
    let mut st =
        conn.prepare("SELECT body FROM local_messages WHERE conversation_id = ?1 ORDER BY seq")?;
    let rows = st.query_map([conv], |r| r.get::<_, String>(0))?;
    let mut out = Vec::new();
    for body in rows {
        // A row that no longer parses is skipped rather than losing the whole conversation.
        if let Ok(v) = serde_json::from_str(&body?) {
            out.push(v);
        }
    }
    Ok(out)
}

fn next_seq(conn: &Connection, conv: &str) -> AppResult<i64> {
    Ok(conn.query_row(
        "SELECT COALESCE(MAX(seq) + 1, 0) FROM local_messages WHERE conversation_id = ?1",
        [conv],
        |r| r.get(0),
    )?)
}

fn insert(conn: &Connection, conv: &str, seq: i64, m: &Msg) -> AppResult<()> {
    conn.execute(
        "INSERT OR IGNORE INTO local_messages(channel_id, conversation_id, uid, seq, body, created_at) \
         VALUES (0, ?1, ?2, ?3, ?4, ?5)",
        params![conv, m.uid, seq, m.body, m.at],
    )?;
    Ok(())
}

/// Add a message at the end of a conversation.
pub fn add(conn: &Connection, conv: &str, message: &Value) -> AppResult<()> {
    let t = now();
    let tx = conn.unchecked_transaction()?;
    let seq = next_seq(&tx, conv)?;
    insert(
        &tx,
        conv,
        seq,
        &Msg {
            uid: new_id(),
            body: message.to_string(),
            at: t,
        },
    )?;
    tx.execute(
        "UPDATE local_conversations SET updated_at = ?2 WHERE id = ?1",
        params![conv, t],
    )?;
    tx.commit()?;
    Ok(())
}

/// Delete a conversation: its messages go, a mark stays so the deletion reaches the other computers.
pub fn delete(conn: &Connection, conv: &str) -> AppResult<()> {
    let tx = conn.unchecked_transaction()?;
    delete_in(&tx, conv)?;
    tx.commit()?;
    Ok(())
}

fn delete_in(conn: &Connection, conv: &str) -> AppResult<()> {
    conn.execute(
        "DELETE FROM local_messages WHERE conversation_id = ?1",
        [conv],
    )?;
    conn.execute(
        "UPDATE local_conversations SET deleted = 1, updated_at = ?2 WHERE id = ?1",
        params![conv, now()],
    )?;
    Ok(())
}

fn digest(deleted: bool, uids: &[String]) -> String {
    let mut h = Sha256::new();
    h.update(if deleted { b"x" } else { b"-" });
    for u in uids {
        h.update(u.as_bytes());
        h.update(b"\n");
    }
    data_encoding::HEXLOWER.encode(&h.finalize()[..16])
}

/// Every conversation here (deleted ones included), with a digest of its message ids.
pub fn inventory(conn: &Connection) -> AppResult<Vec<Inv>> {
    let convs: Vec<(String, bool)> = {
        let mut st = conn.prepare("SELECT id, deleted FROM local_conversations ORDER BY id")?;
        st.query_map([], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? != 0)))?
            .collect::<Result<_, _>>()?
    };
    let mut st =
        conn.prepare("SELECT uid FROM local_messages WHERE conversation_id = ?1 ORDER BY seq")?;
    let mut out = Vec::with_capacity(convs.len());
    for (id, deleted) in convs {
        let uids: Vec<String> = st
            .query_map([&id], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        out.push(Inv {
            digest: digest(deleted, &uids),
            id,
        });
    }
    Ok(out)
}

/// A whole conversation, to send to the other computer.
pub fn full(conn: &Connection, id: &str) -> AppResult<Option<Conv>> {
    let head = conn
        .query_row(
            "SELECT project, branch_of, created_at, updated_at, deleted FROM local_conversations WHERE id = ?1",
            [id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, i64>(4)? != 0,
                ))
            },
        )
        .optional()?;
    let Some((project, branch_of, created_at, updated_at, deleted)) = head else {
        return Ok(None);
    };
    let mut st = conn.prepare(
        "SELECT uid, body, created_at FROM local_messages WHERE conversation_id = ?1 ORDER BY seq",
    )?;
    let messages = st
        .query_map([id], |r| {
            Ok(Msg {
                uid: r.get(0)?,
                body: r.get(1)?,
                at: r.get(2)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(Some(Conv {
        id: id.to_string(),
        project,
        branch_of,
        created_at,
        updated_at,
        deleted,
        messages,
    }))
}

fn insert_whole(conn: &Connection, c: &Conv) -> AppResult<()> {
    conn.execute(
        "INSERT INTO local_conversations(id, project, branch_of, created_at, updated_at, deleted) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            c.id,
            c.project,
            c.branch_of,
            c.created_at,
            c.updated_at,
            c.deleted as i64
        ],
    )?;
    if !c.deleted {
        for (seq, m) in c.messages.iter().enumerate() {
            insert(conn, &c.id, seq as i64, m)?;
        }
    }
    Ok(())
}

/// Take in the other computer's copy of a conversation. Returns whether anything here changed. A conversation in
/// `busy` (a turn is running on it here) is left for the next round, so a running turn never has its messages moved.
pub fn merge(conn: &Connection, remote: &Conv, busy: &HashSet<String>) -> AppResult<bool> {
    if busy.contains(&remote.id) {
        return Ok(false);
    }
    let tx = conn.unchecked_transaction()?;
    let changed = merge_in(&tx, remote)?;
    tx.commit()?;
    Ok(changed)
}

fn merge_in(conn: &Connection, r: &Conv) -> AppResult<bool> {
    let Some(l) = full(conn, &r.id)? else {
        insert_whole(conn, r)?;
        return Ok(true);
    };
    if l.deleted {
        return Ok(false);
    }
    if r.deleted {
        delete_in(conn, &r.id)?;
        return Ok(true);
    }
    let p = l
        .messages
        .iter()
        .zip(&r.messages)
        .take_while(|(a, b)| a.uid == b.uid)
        .count();
    if p == r.messages.len() {
        return Ok(false);
    }
    let updated = l.updated_at.max(r.updated_at);
    if p < l.messages.len() {
        // Both went on from message `p`: the copy whose next message has the smaller id keeps the conversation, the
        // other becomes a branch (the same choice and the same branch id on both computers).
        let (lt, rt) = (&l.messages[p], &r.messages[p]);
        let (loser, first) = if lt.uid < rt.uid {
            (r, &rt.uid)
        } else {
            (&l, &lt.uid)
        };
        let branch = Conv {
            id: branch_id(&r.id, first),
            branch_of: Some(r.id.clone()),
            ..loser.clone()
        };
        merge_in(conn, &branch)?;
        if lt.uid < rt.uid {
            return Ok(true);
        }
        conn.execute(
            "DELETE FROM local_messages WHERE conversation_id = ?1 AND seq >= ?2",
            params![l.id, p as i64],
        )?;
    }
    for (i, m) in r.messages.iter().enumerate().skip(p) {
        insert(conn, &r.id, i as i64, m)?;
    }
    conn.execute(
        "UPDATE local_conversations SET updated_at = ?2 WHERE id = ?1",
        params![r.id, updated],
    )?;
    Ok(true)
}

/// The project set by hand for a channel, if any.
pub fn channel_project(conn: &Connection, channel: i64) -> AppResult<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT project FROM local_channel_project WHERE channel_id = ?1",
            [channel],
            |r| r.get(0),
        )
        .optional()?)
}

/// Set (or, with an empty text, clear) the project of a channel by hand.
pub fn set_channel_project(conn: &Connection, channel: i64, project: &str) -> AppResult<()> {
    if project.trim().is_empty() {
        conn.execute(
            "DELETE FROM local_channel_project WHERE channel_id = ?1",
            [channel],
        )?;
    } else {
        conn.execute(
            "INSERT INTO local_channel_project(channel_id, project) VALUES (?1, ?2) \
             ON CONFLICT(channel_id) DO UPDATE SET project = excluded.project",
            params![channel, project.trim()],
        )?;
    }
    Ok(())
}

/// A channel was removed: its hand-set project goes. Its conversations stay with the project (they may belong to the
/// same project's channel on another computer) and show again when a channel of the project is added.
pub fn forget_channel(conn: &Connection, channel: i64) -> AppResult<()> {
    set_channel_project(conn, channel, "")
}

#[cfg(test)]
mod tests;
