//! Claude Code folder from the profile settings: Claude's cache, logs, login and conversations live where the user
//! chose (for example a private removable drive), without environment variables in the system. Application layer over
//! `flow::agents` (the `CLAUDE_CONFIG_DIR` override) and `flow::claude_sync` (conversations across systems).

use crate::tr;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use rusqlite::Connection;
use serde::Serialize;

use crate::error::{AppError, AppResult};
use crate::flow::projects::ROOT_SETTING;
use crate::flow::{agents, claude_sync};
use crate::store::{channels, settings};

pub const SETTING: &str = "flowClaudeDir";
const VAR: &str = "CLAUDE_CONFIG_DIR";

fn text(conn: &Connection, key: &str) -> AppResult<Option<String>> {
    Ok(settings::get(conn, key)?
        .and_then(|v| v.as_str().map(str::to_string))
        .filter(|s| !s.trim().is_empty()))
}

/// Apply the profile settings: if a folder is set, agents and the app see it as `CLAUDE_CONFIG_DIR`; if not, whatever
/// the system has. Also remember this system's project keys (so conversations are found on another system).
pub fn apply(conn: &Connection) -> AppResult<()> {
    agents::set_override(VAR, text(conn, SETTING)?.as_deref());
    if let (Some(cfg), Some(root)) = (available_dir(), text(conn, ROOT_SETTING)?) {
        let dirs: Vec<PathBuf> = channels::list(conn)?
            .into_iter()
            .filter(|c| c.agent == "claude")
            .map(|c| PathBuf::from(c.dir))
            .collect();
        if let Err(e) = claude_sync::register(&cfg, Path::new(&root), &dirs) {
            log::warn!("Flow: Claude project registry not updated: {e}");
        }
    }
    Ok(())
}

/// Profile closed: no override.
pub fn clear() {
    agents::set_override(VAR, None);
}

/// The Claude folder, if it exists on disk.
fn available_dir() -> Option<PathBuf> {
    agents::claude_config_dir(&agents::shell_env()).filter(|d| d.is_dir())
}

/// Before launching a Claude channel: if the folder is set explicitly but missing (drive not connected), don't launch,
/// since Claude would start with an empty folder; if present, gather this project's conversations from other systems.
pub fn before_launch(
    env: &HashMap<String, String>,
    conn_root: Option<String>,
    dir: &Path,
) -> AppResult<()> {
    let explicit = env.get(VAR).filter(|d| !d.trim().is_empty());
    let Some(cfg) = agents::claude_config_dir(env) else {
        return Ok(());
    };
    if !cfg.is_dir() {
        if let Some(d) = explicit {
            return Err(AppError::Invalid(tr!(ClaudeDirUnavailable, d = d)));
        }
        return Ok(());
    }
    if let Some(root) = conn_root {
        match claude_sync::sync(&cfg, Path::new(&root), dir, SystemTime::now()) {
            Ok(r) if r != claude_sync::Report::default() => {
                log::info!("Flow: Claude conversations from other systems — {r:?}")
            }
            Ok(_) => {}
            Err(e) => log::warn!("Flow: Claude conversations from other systems not merged: {e}"),
        }
    }
    Ok(())
}

/// Root of the projects folder (for merging conversations).
pub fn root(conn: &Connection) -> AppResult<Option<String>> {
    text(conn, ROOT_SETTING)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    /// Folder chosen in the app (empty means whatever the system has).
    chosen: String,
    /// Folder Claude will work with.
    effective: String,
    /// It exists on disk.
    available: bool,
}

pub fn info(conn: &Connection) -> AppResult<Info> {
    let chosen = text(conn, SETTING)?.unwrap_or_default();
    let effective = agents::claude_config_dir(&agents::shell_env());
    Ok(Info {
        chosen,
        available: effective.as_ref().is_some_and(|d| d.is_dir()),
        effective: effective
            .map(|d| d.to_string_lossy().into_owned())
            .unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Folder set and present: launch proceeds; drive disconnected: the Claude channel doesn't start and the user sees
    /// why.
    #[test]
    fn a_missing_claude_folder_stops_the_launch_with_a_reason() {
        let disk = tempfile::tempdir().unwrap();
        let cfg = disk.path().join("claude-data");
        std::fs::create_dir_all(&cfg).unwrap();
        let env = HashMap::from([(VAR.to_string(), cfg.to_string_lossy().into_owned())]);
        assert!(before_launch(&env, None, disk.path()).is_ok());
        std::fs::remove_dir_all(&cfg).unwrap();
        let e = before_launch(&env, None, disk.path())
            .unwrap_err()
            .to_string();
        assert!(e.contains("недоступна") && e.contains("claude-data"), "{e}");
    }

    /// No variable in the system and no `~/.claude` folder is not an error: Claude creates it itself.
    #[test]
    fn default_folder_that_does_not_exist_yet_is_not_an_error() {
        let home = tempfile::tempdir().unwrap();
        let env = HashMap::from([(
            "HOME".to_string(),
            home.path().to_string_lossy().into_owned(),
        )]);
        assert!(before_launch(&env, None, home.path()).is_ok());
    }
}
