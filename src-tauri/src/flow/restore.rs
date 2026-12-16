//! Restoring channels after a restart: channels that were running when the app was closed, the profile locked or the
//! computer shut down are started again after signing in to the profile. Live tmux sessions are reattached, the rest
//! start by continuing the last conversation. Not restored: what the user stopped themselves, and an agent that
//! exited on its own (`/exit`, an error).

use rusqlite::Connection;
use serde_json::Value;

use crate::error::AppResult;
use crate::store::settings;

/// Channels to restore (list of ids in the profile settings).
pub const IDS_SETTING: &str = "flowRestoreIds";
/// The "Settings → Flow → Restore agents after restart" switch (on by default).
pub const ENABLED_SETTING: &str = "flowRestore";

fn ids(conn: &Connection) -> AppResult<Vec<i64>> {
    Ok(settings::get(conn, IDS_SETTING)?
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default()
        .iter()
        .filter_map(Value::as_i64)
        .collect())
}

fn save(conn: &Connection, ids: &[i64]) -> AppResult<()> {
    settings::set(conn, IDS_SETTING, &Value::from(ids.to_vec()))
}

/// Channel started: restore it if the app closes before the agent does.
pub fn mark(conn: &Connection, id: i64) -> AppResult<()> {
    let mut v = ids(conn)?;
    if !v.contains(&id) {
        v.push(id);
        save(conn, &v)?;
    }
    Ok(())
}

/// The agent exited on its own, or the user stopped or deleted the channel: no longer restore it.
pub fn forget(conn: &Connection, id: i64) -> AppResult<()> {
    let mut v = ids(conn)?;
    let before = v.len();
    v.retain(|x| *x != id);
    if v.len() != before {
        save(conn, &v)?;
    }
    Ok(())
}

/// What to restore now: marked channels that still exist and aren't running yet. Disabled: nothing (marks are kept).
pub fn pending(conn: &Connection, existing: &[i64], running: &[i64]) -> AppResult<Vec<i64>> {
    let on = settings::get(conn, ENABLED_SETTING)?
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    if !on {
        return Ok(vec![]);
    }
    Ok(ids(conn)?
        .into_iter()
        .filter(|id| existing.contains(id) && !running.contains(id))
        .collect())
}

/// Why the channel's client process ended, and whether to forget the channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    /// The agent in tmux exited on its own (or after "Stop").
    AgentDied,
    /// The tmux session is gone (tmux server stopped): the agent didn't exit on its own.
    SessionGone,
    /// Without tmux: the agent process ended while the channel was open in the app (on its own or via "Stop").
    ExitedWhileOpen,
    /// Without tmux: the app closed the terminal itself (quitting, profile lock).
    ClosedByApp,
}

pub fn forget_on(end: End) -> bool {
    matches!(end, End::AgentDied | End::ExitedWhileOpen)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn running_channels_are_remembered_until_they_end_by_themselves() {
        let c = crate::db::open_memory_for_tests();
        mark(&c, 1).unwrap();
        mark(&c, 2).unwrap();
        mark(&c, 1).unwrap();
        assert_eq!(
            pending(&c, &[1, 2, 3], &[]).unwrap(),
            vec![1, 2],
            "no duplicates"
        );
        forget(&c, 1).unwrap();
        assert_eq!(pending(&c, &[1, 2, 3], &[]).unwrap(), vec![2]);
    }

    #[test]
    fn only_existing_and_not_running_channels_are_restored() {
        let c = crate::db::open_memory_for_tests();
        for id in [1, 2, 3] {
            mark(&c, id).unwrap();
        }
        assert_eq!(
            pending(&c, &[1, 2], &[2]).unwrap(),
            vec![1],
            "3 deleted, 2 already running"
        );
    }

    #[test]
    fn restore_can_be_turned_off_without_losing_marks() {
        let c = crate::db::open_memory_for_tests();
        mark(&c, 1).unwrap();
        settings::set(&c, ENABLED_SETTING, &Value::Bool(false)).unwrap();
        assert!(pending(&c, &[1], &[]).unwrap().is_empty());
        settings::set(&c, ENABLED_SETTING, &Value::Bool(true)).unwrap();
        assert_eq!(pending(&c, &[1], &[]).unwrap(), vec![1]);
    }

    #[test]
    fn closing_the_app_or_losing_tmux_keeps_the_channel_but_agent_exit_forgets_it() {
        assert!(
            forget_on(End::AgentDied),
            "agent exited on its own or after \"Stop\""
        );
        assert!(forget_on(End::ExitedWhileOpen));
        assert!(
            !forget_on(End::ClosedByApp),
            "quitting the app, profile lock"
        );
        assert!(!forget_on(End::SessionGone), "tmux server gone — restore");
    }
}
