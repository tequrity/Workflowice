//! Agent work as a task with a timer ("active time").
//! Time runs while the agent outputs something or the user types; a pause longer than 5 minutes isn't counted. One
//! task per channel and day, titled "channel · agent"; the report lists your prompts to the agent that day and the
//! commit count under it.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use super::{agents, transcripts};
use crate::error::AppResult;
use crate::store::{self, channels, settings, stats, tasks};

pub const SETTING: &str = "flowWorklog";
/// A longer pause isn't work.
pub const IDLE_MS: i64 = 5 * 60_000;
/// A screen redraw after a resize or reattach isn't agent work.
const QUIET_MS: i64 = 3_000;
const MAX_REQUESTS: usize = 6;
const REQUEST_CHARS: usize = 80;

/// When something last happened in the channel.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Activity {
    /// Start of the current work interval (after a pause longer than [`IDLE_MS`]).
    pub since: Option<i64>,
    pub last: Option<i64>,
    quiet_until: i64,
}

impl Activity {
    pub fn input(&mut self, now: i64) {
        self.touch(now);
    }
    pub fn output(&mut self, now: i64) {
        if now >= self.quiet_until {
            self.touch(now);
        }
    }
    pub fn quiet(&mut self, now: i64) {
        self.quiet_until = now + QUIET_MS;
    }
    fn touch(&mut self, now: i64) {
        if self.last.is_none_or(|l| now - l > IDLE_MS) {
            self.since = Some(now);
        }
        self.last = Some(now);
    }
    pub fn active(&self, now: i64) -> bool {
        self.last.is_some_and(|l| now - l <= IDLE_MS)
    }
}

/// A running channel at the time of the check.
pub struct Live {
    pub channel: i64,
    pub title: String,
    pub act: Activity,
}

/// Sync agent task timers with channel state. `enabled = false`: only stop running time.
pub fn tick(conn: &Connection, now: i64, live: &[Live], enabled: bool) -> AppResult<()> {
    let today = store::day_of(now);
    let Some((day_start, _)) = stats::day_bounds(&today) else {
        return Ok(());
    };
    for t in tasks::running_channel_tasks(conn)? {
        let l = live.iter().find(|l| Some(l.channel) == t.channel_id);
        let open = t
            .intervals
            .iter()
            .rev()
            .find(|i| i.end.is_none())
            .map(|i| i.start)
            .unwrap_or(now);
        let last = l.and_then(|l| l.act.last).unwrap_or(now).max(open);
        if t.day != today {
            // The day is over: yesterday's work ended at midnight or earlier; today's is a new task.
            let end = stats::day_bounds(&t.day).map(|(_, e)| e).unwrap_or(now);
            tasks::finish(conn, t.id, last.min(end))?;
        } else if !enabled || !l.is_some_and(|l| l.act.active(now)) {
            tasks::pause(conn, t.id, last)?;
        }
    }
    if !enabled {
        return Ok(());
    }
    for l in live.iter().filter(|l| l.act.active(now)) {
        let since = l.act.since.unwrap_or(now).max(day_start);
        match tasks::for_channel(conn, l.channel, &today)? {
            None => {
                tasks::create_for_channel(conn, l.channel, &l.title, &today, since)?;
            }
            Some(t) if t.state == "paused" => {
                let last_end = t
                    .intervals
                    .iter()
                    .filter_map(|i| i.end)
                    .max()
                    .unwrap_or(since);
                tasks::resume(conn, t.id, since.max(last_end))?;
            }
            // Running, or the user finished the task themselves: this channel isn't counted until the end of the day.
            _ => {}
        }
    }
    Ok(())
}

/// What was done: your prompts to the agent for the day and commits. Stored in the task; the report renders the text
/// in its own language.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Detail {
    pub requests: Vec<String>,
    #[serde(default)]
    pub more: usize,
    #[serde(default)]
    pub commits: u32,
}

/// Commit count in the stored agent task description; a corrupted or old description gives 0.
pub fn commits_in(detail: &str) -> u32 {
    serde_json::from_str::<Detail>(detail).map_or(0, |d| d.commits)
}

fn short(text: &str) -> Option<String> {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty())?;
    if line.starts_with('/') {
        return None; // the agent's service commands (`/compact`, `/clear`) aren't work
    }
    let mut s: String = line.chars().take(REQUEST_CHARS).collect();
    if line.chars().count() > REQUEST_CHARS {
        s.push('…');
    }
    Some(s)
}

/// The user's prompts for day `day` from the conversations (deduplicated, in time order).
pub fn requests(convs: &[transcripts::Conversation], day: &str) -> (Vec<String>, usize) {
    let mut turns: Vec<_> = convs
        .iter()
        .flat_map(|c| &c.turns)
        .filter(|t| {
            t.who == transcripts::Who::Person
                && t.at
                    .is_some_and(|a| a.format("%Y-%m-%d").to_string() == day)
        })
        .collect();
    turns.sort_by_key(|t| t.at);
    let mut out: Vec<String> = vec![];
    for t in turns {
        if let Some(s) = short(&t.text)
            && !out.contains(&s)
        {
            out.push(s);
        }
    }
    let more = out.len().saturating_sub(MAX_REQUESTS);
    out.truncate(MAX_REQUESTS);
    (out, more)
}

pub fn ms_to_system(ms: i64) -> SystemTime {
    UNIX_EPOCH + Duration::from_millis(ms.max(0) as u64)
}

pub fn enabled(conn: &Connection) -> AppResult<bool> {
    Ok(settings::get(conn, SETTING)?
        .and_then(|v| v.as_bool())
        .unwrap_or(true))
}

/// Running agent channels for time tracking: `(id, running, activity)`. A terminal is the user's work, not the agent's,
/// so it isn't tracked.
pub fn live_agents(
    chans: &[channels::Channel],
    statuses: impl Iterator<Item = (i64, bool, Activity)>,
) -> Vec<Live> {
    statuses
        .filter(|(_, running, _)| *running)
        .filter_map(|(id, _, act)| {
            let ch = chans.iter().find(|c| c.id == id && !c.is_terminal())?;
            let agent = agents::AGENTS
                .iter()
                .find(|a| a.id == ch.agent)
                .map(|a| a.name)
                .unwrap_or("Agent");
            Some(Live {
                channel: ch.id,
                title: format!("{} · {agent}", ch.name),
                act,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_memory_for_tests;

    const MIN: i64 = 60_000;

    #[test]
    fn commits_in_reads_saved_detail_and_gives_zero_for_broken() {
        assert_eq!(commits_in(r#"{"requests":[],"commits":3}"#), 3);
        assert_eq!(commits_in(r#"{"requests":["x"]}"#), 0);
        assert_eq!(commits_in("not json"), 0);
    }

    #[test]
    fn terminal_is_not_counted_as_agent_work() {
        let c = open_memory_for_tests();
        let agent = channels::create(&c, "Проєкт", "/tmp", "claude", "").unwrap();
        let term = channels::create(&c, "Термінал 1", "/tmp", "custom", "").unwrap();
        let chans = channels::list(&c).unwrap();
        let act = Activity::default();
        let live = live_agents(
            &chans,
            [(agent.id, true, act), (term.id, true, act)].into_iter(),
        );
        assert_eq!(
            live.iter().map(|l| l.channel).collect::<Vec<_>>(),
            vec![agent.id]
        );
        assert_eq!(live[0].title, "Проєкт · Claude Code");
    }

    fn noon() -> i64 {
        stats::day_bounds("2026-12-02").unwrap().0 + 12 * 60 * MIN
    }

    fn live(channel: i64, act: Activity) -> Live {
        Live {
            channel,
            title: "Workflowice · Claude Code".into(),
            act,
        }
    }

    #[test]
    fn activity_counts_work_and_ignores_redraws_and_long_pauses() {
        let t0 = noon();
        let mut a = Activity::default();
        a.quiet(t0);
        a.output(t0 + 1000);
        assert_eq!(a.last, None, "a redraw after reattach isn't work");
        a.input(t0 + 5000);
        a.output(t0 + 60_000);
        assert_eq!((a.since, a.last), (Some(t0 + 5000), Some(t0 + 60_000)));
        assert!(a.active(t0 + 60_000 + IDLE_MS));
        assert!(!a.active(t0 + 60_001 + IDLE_MS));
        a.output(t0 + 60_000 + IDLE_MS + 10_000);
        assert_eq!(
            a.since,
            Some(t0 + 60_000 + IDLE_MS + 10_000),
            "after a long pause: a new interval"
        );
    }

    #[test]
    fn agent_work_becomes_a_task_that_pauses_on_idle_and_resumes() {
        let c = open_memory_for_tests();
        let t0 = noon();
        let mut a = Activity::default();
        a.input(t0);
        for m in (2..=20).step_by(2) {
            a.output(t0 + m * MIN); // the agent is working, outputting something several times a minute
        }
        tick(&c, t0 + 21 * MIN, &[live(1, a)], true).unwrap();
        let t = tasks::for_channel(&c, 1, "2026-12-02").unwrap().unwrap();
        assert_eq!(
            (t.state.as_str(), t.title.as_str(), t.intervals[0].start),
            ("running", "Workflowice · Claude Code", t0)
        );
        // The agent went quiet: time stops at the last action, not at the moment of the check.
        tick(&c, t0 + 30 * MIN, &[live(1, a)], true).unwrap();
        let t = tasks::get(&c, t.id).unwrap();
        assert_eq!(t.state, "paused");
        assert_eq!(t.total_ms(t0 + 30 * MIN), 20 * MIN);
        // Working again: the same task, a new interval.
        a.input(t0 + 40 * MIN);
        tick(&c, t0 + 41 * MIN, &[live(1, a)], true).unwrap();
        let t = tasks::get(&c, t.id).unwrap();
        assert_eq!(
            (t.state.as_str(), t.intervals.len(), t.intervals[1].start),
            ("running", 2, t0 + 40 * MIN)
        );
        // The channel was stopped: time stopped.
        tick(&c, t0 + 42 * MIN, &[], true).unwrap();
        assert_eq!(tasks::get(&c, t.id).unwrap().state, "paused");
    }

    #[test]
    fn finished_by_person_is_not_restarted_and_switching_off_stops_time() {
        let c = open_memory_for_tests();
        let t0 = noon();
        let mut a = Activity::default();
        a.input(t0);
        tick(&c, t0 + MIN, &[live(1, a), live(2, a)], true).unwrap();
        let one = tasks::for_channel(&c, 1, "2026-12-02").unwrap().unwrap();
        tasks::finish(&c, one.id, t0 + 2 * MIN).unwrap();
        a.input(t0 + 3 * MIN);
        tick(&c, t0 + 4 * MIN, &[live(1, a), live(2, a)], true).unwrap();
        assert_eq!(tasks::get(&c, one.id).unwrap().state, "done");
        tick(&c, t0 + 5 * MIN, &[live(1, a), live(2, a)], false).unwrap();
        assert_eq!(
            tasks::for_channel(&c, 2, "2026-12-02")
                .unwrap()
                .unwrap()
                .state,
            "paused"
        );
    }

    #[test]
    fn work_across_midnight_ends_yesterday_and_starts_a_new_task() {
        let c = open_memory_for_tests();
        let (_, midnight) = stats::day_bounds("2026-12-02").unwrap();
        let mut a = Activity::default();
        a.input(midnight - 10 * MIN);
        tick(&c, midnight - 9 * MIN, &[live(1, a)], true).unwrap();
        for m in (-8..=5).step_by(1) {
            a.output(midnight + m * MIN);
        }
        tick(&c, midnight + 6 * MIN, &[live(1, a)], true).unwrap();
        let old = tasks::for_channel(&c, 1, "2026-12-02").unwrap().unwrap();
        assert_eq!(old.state, "done");
        assert_eq!(old.intervals[0].end, Some(midnight));
        let new = tasks::for_channel(&c, 1, "2026-12-03").unwrap().unwrap();
        assert_eq!(
            (new.state.as_str(), new.intervals[0].start),
            ("running", midnight)
        );
    }

    #[test]
    fn requests_of_the_day_are_short_unique_and_skip_commands() {
        use chrono::TimeZone;
        let at = |h| {
            Some(
                chrono::Local
                    .with_ymd_and_hms(2026, 12, 2, h, 0, 0)
                    .unwrap(),
            )
        };
        let turn = |text: &str, h| transcripts::Turn {
            who: transcripts::Who::Person,
            at: at(h),
            text: text.into(),
            actions: vec![],
        };
        let conv = transcripts::Conversation {
            session: "s".into(),
            started: at(9),
            turns: vec![
                turn("Bake cookies for the fair\ndetails…", 10),
                turn("/compact", 11),
                turn(&"д".repeat(100), 12),
                turn("Bake cookies for the fair", 13),
                transcripts::Turn {
                    who: transcripts::Who::Agent,
                    at: at(10),
                    text: "Готово".into(),
                    actions: vec![],
                },
            ],
        };
        let (r, more) = requests(&[conv], "2026-12-02");
        assert_eq!(r.len(), 2);
        assert_eq!(r[0], "Bake cookies for the fair");
        assert!(r[1].ends_with('…') && r[1].chars().count() == REQUEST_CHARS + 1);
        assert_eq!(more, 0);
    }
}
