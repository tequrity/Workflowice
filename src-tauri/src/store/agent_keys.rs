//! Flow agent API keys: stored in the encrypted profile database; passed to the agent as an environment variable only
//! at launch. The key is never returned to the UI — only "a key is set".

use crate::tr;
use rusqlite::{Connection, OptionalExtension, params};

use crate::error::{AppError, AppResult};

/// The secret of this computer's own identity in conversation sync (`local::peers`); a copied profile must not keep it.
pub const PEER_SECRET: &str = "peer_secret";

pub fn get(conn: &Connection, agent: &str) -> AppResult<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT api_key FROM agent_keys WHERE agent = ?1",
            [agent],
            |r| r.get(0),
        )
        .optional()?)
}

pub fn has(conn: &Connection, agent: &str) -> AppResult<bool> {
    Ok(get(conn, agent)?.is_some())
}

/// Save (`Some`) or remove (`None` or empty) the key.
pub fn set(conn: &Connection, agent: &str, key: Option<&str>) -> AppResult<()> {
    match key.map(str::trim).filter(|k| !k.is_empty()) {
        Some(k) => {
            if k.len() > 4096 || k.chars().any(char::is_control) {
                return Err(AppError::Invalid(tr!(KeyOneLine)));
            }
            conn.execute(
                "INSERT INTO agent_keys(agent, api_key, updated_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT(agent) DO UPDATE SET api_key = excluded.api_key, updated_at = excluded.updated_at",
                params![agent, k, super::now_ms()],
            )?;
        }
        None => {
            conn.execute("DELETE FROM agent_keys WHERE agent = ?1", [agent])?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_is_stored_replaced_and_removed() {
        let c = crate::db::open_memory_for_tests();
        assert!(!has(&c, "claude").unwrap());
        set(&c, "claude", Some(" sk-test-AAAA ")).unwrap();
        assert_eq!(get(&c, "claude").unwrap().as_deref(), Some("sk-test-AAAA"));
        set(&c, "claude", Some("sk-test-BBBB")).unwrap();
        assert_eq!(get(&c, "claude").unwrap().as_deref(), Some("sk-test-BBBB"));
        assert!(matches!(
            set(&c, "claude", Some("a\nb")),
            Err(AppError::Invalid(_))
        ));
        set(&c, "claude", Some("  ")).unwrap();
        assert!(!has(&c, "claude").unwrap());
    }
}
