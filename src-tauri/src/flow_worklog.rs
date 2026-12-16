//! When to count agent time: timers every 30 s, details (prompts and commits) every 5 minutes.
//! Application layer over `flow::worklog` (the accounting itself): application state and UI events live here.

use std::path::Path;
use std::time::Duration;

use tauri::{AppHandle, Manager};

use crate::error::AppResult;
use crate::flow::worklog::{Detail, enabled, live_agents, ms_to_system, requests, tick};
use crate::flow::{agents, git, logs, transcripts};
use crate::state::AppState;
use crate::store::{self, channels, stats, tasks};

const TICK: Duration = Duration::from_secs(30);

/// Refresh "what was done" for today's agent tasks.
fn refresh_details(state: &AppState, now: i64) -> AppResult<()> {
    let today = store::day_of(now);
    let Some((day_start, _)) = stats::day_bounds(&today) else {
        return Ok(());
    };
    let work: Vec<(i64, channels::Channel)> = state.with(|s| {
        let mut v = vec![];
        for ch in channels::list(&s.conn)? {
            if let Some(t) = tasks::for_channel(&s.conn, ch.id, &today)? {
                v.push((t.id, ch));
            }
        }
        Ok(v)
    })?;
    let env = agents::shell_env();
    for (task, ch) in work {
        let dir = Path::new(&ch.dir);
        let convs: Vec<_> = logs::session_files(&ch.agent, dir, ms_to_system(day_start), &env)
            .iter()
            .filter_map(|f| std::fs::read_to_string(f).ok())
            .map(|t| transcripts::parse_claude(&t))
            .collect();
        let (requests, more) = requests(&convs, &today);
        let d = Detail {
            requests,
            more,
            commits: git::commits_since(dir, day_start).unwrap_or(0),
        };
        let json = (d != Detail::default()).then(|| serde_json::to_string(&d).unwrap_or_default());
        state.with(|s| tasks::set_detail(&s.conn, task, json.as_deref()))?;
    }
    Ok(())
}

fn run_once(app: &AppHandle, details: bool) -> AppResult<()> {
    let state = app.state::<AppState>();
    let now = store::now_ms();
    let statuses = state.terminals.statuses();
    let changed = state.with(|s| {
        let chans = channels::list(&s.conn)?;
        let live = live_agents(
            &chans,
            statuses.iter().map(|st| (st.id, st.running, st.act)),
        );
        let before = tasks::active(&s.conn)?
            .iter()
            .map(|t| (t.id, t.state.clone()))
            .collect::<Vec<_>>();
        tick(&s.conn, now, &live, enabled(&s.conn)?)?;
        let after = tasks::active(&s.conn)?
            .iter()
            .map(|t| (t.id, t.state.clone()))
            .collect::<Vec<_>>();
        Ok(before != after)
    })?;
    if details {
        refresh_details(&state, now)?;
    }
    if changed || details {
        use tauri::Emitter;
        let _ = app.emit("planner-changed", ());
    }
    Ok(())
}

pub fn start(app: AppHandle) {
    std::thread::spawn(move || {
        let mut n: u32 = 0;
        loop {
            std::thread::sleep(TICK);
            // Details (reading conversations and git) every 5 minutes, timers every 30 s.
            match run_once(&app, n.is_multiple_of(10)) {
                Err(e) if !matches!(e, crate::error::AppError::Locked) => {
                    log::warn!("Flow: agent time tracking: {}", e.log_line())
                }
                _ => {}
            }
            n = n.wrapping_add(1);
        }
    });
}
