//! The own agent's conversation in a Flow channel: each message as the OpenAI chat JSON the model is sent, in the
//! encrypted profile database. Not synced: the channel and its project folder exist only on this computer.

use rusqlite::{Connection, params};
use serde_json::Value;

use crate::error::AppResult;

pub fn list(conn: &Connection, channel: i64) -> AppResult<Vec<Value>> {
    let mut st =
        conn.prepare("SELECT body FROM local_messages WHERE channel_id = ?1 ORDER BY id")?;
    let rows = st.query_map([channel], |r| r.get::<_, String>(0))?;
    let mut out = Vec::new();
    for body in rows {
        // A row that no longer parses is skipped rather than losing the whole conversation.
        if let Ok(v) = serde_json::from_str(&body?) {
            out.push(v);
        }
    }
    Ok(out)
}

pub fn add(conn: &Connection, channel: i64, message: &Value) -> AppResult<()> {
    conn.execute(
        "INSERT INTO local_messages(channel_id, body, created_at) VALUES (?1, ?2, ?3)",
        params![
            channel,
            message.to_string(),
            chrono::Utc::now().timestamp_millis()
        ],
    )?;
    Ok(())
}

pub fn clear(conn: &Connection, channel: i64) -> AppResult<()> {
    conn.execute(
        "DELETE FROM local_messages WHERE channel_id = ?1",
        [channel],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_conversation_is_kept_in_order_per_channel_and_cleared_with_it() {
        let c = crate::db::open_memory_for_tests();
        add(&c, 1, &json!({"role": "user", "content": "a"})).unwrap();
        add(&c, 2, &json!({"role": "user", "content": "other"})).unwrap();
        add(&c, 1, &json!({"role": "assistant", "content": "b"})).unwrap();
        let l = list(&c, 1).unwrap();
        assert_eq!(
            l.iter()
                .map(|m| m["content"].as_str().unwrap())
                .collect::<Vec<_>>(),
            ["a", "b"]
        );
        clear(&c, 1).unwrap();
        assert!(list(&c, 1).unwrap().is_empty());
        assert_eq!(list(&c, 2).unwrap().len(), 1);
    }
}
