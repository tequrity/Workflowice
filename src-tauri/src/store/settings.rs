//! Profile settings (appearance, language, sounds, folders) — key → JSON pairs in the encrypted database.

use rusqlite::{Connection, params};
use serde_json::{Map, Value};

use crate::error::AppResult;

pub fn all(conn: &Connection) -> AppResult<Map<String, Value>> {
    let mut stmt = conn.prepare("SELECT key, value FROM settings")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    let mut out = Map::new();
    for row in rows {
        let (k, v) = row?;
        out.insert(k, serde_json::from_str(&v).unwrap_or(Value::Null));
    }
    Ok(out)
}

pub fn get(conn: &Connection, key: &str) -> AppResult<Option<Value>> {
    let v: Option<String> = conn
        .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| {
            r.get(0)
        })
        .ok();
    Ok(v.and_then(|s| serde_json::from_str(&s).ok()))
}

pub fn set(conn: &Connection, key: &str, value: &Value) -> AppResult<()> {
    conn.execute(
        "INSERT INTO settings(key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, serde_json::to_string(value)?],
    )?;
    Ok(())
}

/// A path inside `old` → the same path inside `new` (whole path components only: `/a/b` does not affect `/a/bc`).
fn rebase(path: &str, old: &str, new: &str) -> Option<String> {
    let old = old.trim_end_matches(['/', '\\']);
    let rest = path.strip_prefix(old)?;
    (rest.is_empty() || rest.starts_with(['/', '\\']))
        .then(|| format!("{}{rest}", new.trim_end_matches(['/', '\\'])))
}

fn rebase_value(v: &mut Value, old: &str, new: &str) -> bool {
    match v {
        Value::String(s) => match rebase(s, old, new) {
            Some(n) => {
                *s = n;
                true
            }
            None => false,
        },
        Value::Array(a) => a
            .iter_mut()
            .fold(false, |ch, x| rebase_value(x, old, new) | ch),
        Value::Object(o) => o
            .values_mut()
            .fold(false, |ch, x| rebase_value(x, old, new) | ch),
        _ => false,
    }
}

/// After the storage folder moves: settings paths that pointed inside the old folder (report export folder,
/// `.md` notes folder, etc.) now point to the same subfolder of the new one. Returns the number of changed settings.
pub fn rebase_paths(conn: &Connection, old: &str, new: &str) -> AppResult<usize> {
    let mut n = 0;
    for (k, mut v) in all(conn)? {
        if rebase_value(&mut v, old, new) {
            set(conn, &k, &v)?;
            n += 1;
        }
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_overwrites_and_all_returns_values() {
        let c = crate::db::open_memory_for_tests();
        set(&c, "theme", &Value::from("dark")).unwrap();
        set(&c, "theme", &Value::from("light")).unwrap();
        set(&c, "fontSize", &Value::from(16)).unwrap();
        let a = all(&c).unwrap();
        assert_eq!(a["theme"], "light");
        assert_eq!(a["fontSize"], 16);
        assert_eq!(get(&c, "missing").unwrap(), None);
    }

    #[test]
    fn paths_inside_moved_folder_follow_it() {
        let c = crate::db::open_memory_for_tests();
        set(
            &c,
            "exportDir",
            &serde_json::json!("/data/workflowice/old/Reports"),
        )
        .unwrap();
        set(
            &c,
            "notesStorage",
            &serde_json::json!({"mode": "folder", "path": "/data/workflowice/old/Notes"}),
        )
        .unwrap();
        set(&c, "other", &serde_json::json!("/data/workflowice/old2/x")).unwrap();
        set(&c, "theme", &serde_json::json!("dark")).unwrap();
        assert_eq!(
            rebase_paths(
                &c,
                "/data/workflowice/old/",
                "/data/workflowice/profiles/p1"
            )
            .unwrap(),
            2
        );
        assert_eq!(
            get(&c, "exportDir").unwrap().unwrap(),
            "/data/workflowice/profiles/p1/Reports"
        );
        assert_eq!(
            get(&c, "notesStorage").unwrap().unwrap()["path"],
            "/data/workflowice/profiles/p1/Notes"
        );
        assert_eq!(
            get(&c, "other").unwrap().unwrap(),
            "/data/workflowice/old2/x",
            "a sibling folder is not affected"
        );
    }
}
