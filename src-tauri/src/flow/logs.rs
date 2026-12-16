//! Which agent session files belong to a channel run. When to write the logs is decided in `crate::flow_logs`; the
//! logs themselves and their rotation live in `transcripts.rs`.

use std::path::Path;
use std::time::{Duration, SystemTime};

use super::agents;

/// A session file counts as part of the run if it changed after the channel started (with slack for imprecise FS time).
const SLACK: Duration = Duration::from_secs(60);

/// Agent session files in the channel folder modified after `since` (Claude Code only for now; other agents once their
/// format has been checked against an installed CLI).
pub fn session_files(
    agent: &str,
    cwd: &Path,
    since: SystemTime,
    env: &std::collections::HashMap<String, String>,
) -> Vec<std::path::PathBuf> {
    if agent != "claude" {
        return vec![];
    }
    let Some(cfg) = agents::claude_config_dir(env) else {
        return vec![];
    };
    let dir = cfg.join("projects").join(agents::claude_project_key(cwd));
    let from = since.checked_sub(SLACK).unwrap_or(SystemTime::UNIX_EPOCH);
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "jsonl"))
        .filter(|e| {
            e.metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|m| m >= from)
        })
        .map(|e| e.path())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_sessions_of_this_run_and_folder_are_taken() {
        let cfg = tempfile::tempdir().unwrap();
        let work = tempfile::tempdir().unwrap();
        let env: std::collections::HashMap<String, String> = [(
            "CLAUDE_CONFIG_DIR".to_string(),
            cfg.path().to_string_lossy().into_owned(),
        )]
        .into();
        let proj = cfg
            .path()
            .join("projects")
            .join(agents::claude_project_key(work.path()));
        std::fs::create_dir_all(&proj).unwrap();
        let old = proj.join("old.jsonl");
        std::fs::write(&old, "{}").unwrap();
        std::fs::File::options()
            .write(true)
            .open(&old)
            .unwrap()
            .set_modified(SystemTime::now() - Duration::from_secs(3600))
            .unwrap();
        std::fs::write(proj.join("new.jsonl"), "{}").unwrap();
        std::fs::write(proj.join("notes.txt"), "").unwrap();
        let since = SystemTime::now() - Duration::from_secs(10);
        let got = session_files("claude", work.path(), since, &env);
        assert_eq!(got, vec![proj.join("new.jsonl")]);
        assert!(session_files("codex", work.path(), since, &env).is_empty());
    }
}
