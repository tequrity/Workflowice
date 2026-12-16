//! When to write conversation logs: after the agent finishes, every 5 minutes for running channels, and rotation once
//! an hour. Application layer over `flow::logs` (which session files belong to a run) and `flow::transcripts`.

use std::path::Path;
use std::time::{Duration, SystemTime};

use tauri::{AppHandle, Manager};

use crate::error::AppResult;
use crate::flow::logs::session_files;
use crate::flow::{agents, transcripts};
use crate::state::AppState;
use crate::store::{channels, settings};

pub const SETTING: &str = "flowLogs";
const TICK: Duration = Duration::from_secs(300);

pub fn log_settings(state: &AppState) -> AppResult<(transcripts::LogSettings, crate::i18n::Lang)> {
    state.with(|s| {
        let v = settings::get(&s.conn, SETTING)?;
        let lang = settings::get(&s.conn, "lang")?
            .and_then(|l| l.as_str().map(crate::i18n::Lang::parse))
            .unwrap_or_else(crate::i18n::current);
        Ok((
            v.and_then(|v| serde_json::from_value(v).ok())
                .unwrap_or_default(),
            lang,
        ))
    })
}

/// Write the channel's logs for the current run. Returns the number of files written.
pub fn sync_channel(state: &AppState, id: i64, since: SystemTime) -> AppResult<usize> {
    let (ls, lang) = log_settings(state)?;
    if ls.dir.is_empty() {
        return Ok(0);
    }
    let ch = state.with(|s| channels::get(&s.conn, id))?;
    let cwd = Path::new(&ch.dir);
    let project = cwd
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| ch.name.clone());
    let agent = agents::AGENTS
        .iter()
        .find(|a| a.id == ch.agent)
        .map(|a| a.name)
        .unwrap_or("Agent");
    let mut n = 0;
    for f in session_files(&ch.agent, cwd, since, &agents::shell_env()) {
        let Ok(text) = std::fs::read_to_string(&f) else {
            continue;
        };
        let c = transcripts::parse_claude(&text);
        let meta = transcripts::Meta {
            channel: &ch.name,
            agent,
            dir: &ch.dir,
        };
        if transcripts::write(&ls, &project, &c, &meta, lang)?.is_some() {
            n += 1;
        }
    }
    Ok(n)
}

pub fn rotate(state: &AppState) -> AppResult<transcripts::Rotated> {
    let (ls, _) = log_settings(state)?;
    transcripts::rotate(&ls, SystemTime::now())
}

pub fn start(app: AppHandle) {
    std::thread::spawn(move || {
        let mut n: u32 = 0;
        loop {
            std::thread::sleep(TICK);
            let state = app.state::<AppState>();
            for s in state.terminals.statuses().into_iter().filter(|s| s.running) {
                if let Err(e) = sync_channel(&state, s.id, s.started) {
                    log::warn!(
                        "Flow: channel {} log was not written: {}",
                        s.id,
                        e.log_line()
                    );
                }
            }
            if n.is_multiple_of(12) {
                match rotate(&state) {
                    Ok(r) if r.deleted + r.compressed > 0 => {
                        log::info!("Flow: log rotation — {r:?}")
                    }
                    Err(e) if !matches!(e, crate::error::AppError::Locked) => {
                        log::warn!("Flow: log rotation: {}", e.log_line())
                    }
                    _ => {}
                }
            }
            n = n.wrapping_add(1);
        }
    });
}
