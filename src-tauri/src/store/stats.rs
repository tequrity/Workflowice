//! Statistics: "task time" is the sum over tasks (parallel tasks each count in full), "working time" is the union of
//! intervals (no double counting). These are the user's stats; agent work in Flow channels is counted separately
//! (`agents_for_days`).

use rusqlite::Connection;
use serde::Serialize;

use super::tasks::{self, Interval};
use crate::error::AppResult;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DayStats {
    pub day: String,
    pub tasks_created: i64,
    pub tasks_done: i64,
    pub messages: i64,
    pub task_time_ms: i64,
    pub work_time_ms: i64,
    pub events_done: i64,
    pub events_missed: i64,
    pub events_planned: i64,
}

/// The parts of intervals that fall into [from, to); open intervals extend to `now`.
pub fn clip(intervals: &[Interval], from: i64, to: i64, now: i64) -> Vec<(i64, i64)> {
    intervals
        .iter()
        .filter_map(|i| {
            let s = i.start.max(from);
            let e = i.end.unwrap_or(now).min(to);
            (e > s).then_some((s, e))
        })
        .collect()
}

pub fn sum(parts: &[(i64, i64)]) -> i64 {
    parts.iter().map(|(s, e)| e - s).sum()
}

/// Length of the union of segments.
pub fn union_len(parts: &[(i64, i64)]) -> i64 {
    let mut v = parts.to_vec();
    v.sort();
    let mut total = 0;
    let mut cur: Option<(i64, i64)> = None;
    for (s, e) in v {
        match cur {
            Some((cs, ce)) if s <= ce => cur = Some((cs, ce.max(e))),
            Some((cs, ce)) => {
                total += ce - cs;
                cur = Some((s, e));
            }
            None => cur = Some((s, e)),
        }
    }
    if let Some((cs, ce)) = cur {
        total += ce - cs;
    }
    total
}

/// Local day bounds in milliseconds.
pub fn day_bounds(day: &str) -> Option<(i64, i64)> {
    day_bounds_in(&chrono::Local, day)
}

/// Day bounds in time zone `tz`. Where clocks change at midnight (00:00 does not exist), the day starts at the first
/// minute that exists — otherwise that day's stats would be empty.
pub fn day_bounds_in<Tz: chrono::TimeZone>(tz: &Tz, day: &str) -> Option<(i64, i64)> {
    use chrono::NaiveDate;
    let start_of = |d: NaiveDate| {
        let midnight = d.and_hms_opt(0, 0, 0)?;
        (0..=24 * 60)
            .step_by(15)
            .find_map(|m| {
                tz.from_local_datetime(&(midnight + chrono::Duration::minutes(m)))
                    .earliest()
            })
            .map(|t| t.timestamp_millis())
    };
    let d = NaiveDate::parse_from_str(day, "%Y-%m-%d").ok()?;
    Some((start_of(d)?, start_of(d.succ_opt()?)?))
}

pub fn for_days(conn: &Connection, days: &[String], now: i64) -> AppResult<Vec<DayStats>> {
    let mut out = Vec::with_capacity(days.len());
    for day in days {
        super::validate_day(day)?;
        let (from, to) = day_bounds(day).unwrap_or((0, 0));
        let ts: Vec<tasks::Task> = tasks::for_range(conn, from, to)?
            .into_iter()
            .filter(|t| t.channel_id.is_none())
            .collect();
        let mut all_parts = Vec::new();
        let mut task_time = 0;
        for t in &ts {
            let parts = clip(&t.intervals, from, to, now);
            task_time += sum(&parts);
            all_parts.extend(parts);
        }
        let count = |sql: &str| -> AppResult<i64> { Ok(conn.query_row(sql, [day], |r| r.get(0))?) };
        out.push(DayStats {
            day: day.clone(),
            tasks_created: ts.iter().filter(|t| &t.day == day).count() as i64,
            tasks_done: ts
                .iter()
                .filter(|t| !t.cancelled && t.done_at.is_some_and(|d| d >= from && d < to))
                .count() as i64,
            messages: count("SELECT count(*) FROM messages WHERE day = ?1 AND kind = 'text'")?,
            task_time_ms: task_time,
            work_time_ms: union_len(&all_parts),
            events_done: count("SELECT count(*) FROM events WHERE day = ?1 AND status = 'done'")?,
            events_missed: count(
                "SELECT count(*) FROM events WHERE day = ?1 AND status = 'missed'",
            )?,
            events_planned: count(
                "SELECT count(*) FROM events WHERE day = ?1 AND status = 'planned'",
            )?,
        });
    }
    Ok(out)
}

/// An agent's work in a channel for a day: active time (the channel's task) and the day's commits.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AgentDay {
    pub day: String,
    pub channel_id: i64,
    /// Channel name taken from the task ("Bakery · Claude Code" → "Bakery"): the channel may have been renamed or closed.
    pub name: String,
    pub active_ms: i64,
    pub commits: u32,
}

/// `commits` counts commits in the stored task description. The description format belongs to Flow
/// (`flow::worklog::commits_in`) and is passed in, so that `store` and `flow` don't depend on each other.
pub fn agents_for_days(
    conn: &Connection,
    days: &[String],
    now: i64,
    commits: impl Fn(&str) -> u32,
) -> AppResult<Vec<AgentDay>> {
    let mut out = Vec::new();
    for day in days {
        super::validate_day(day)?;
        let (from, to) = day_bounds(day).unwrap_or((0, 0));
        let mut by: Vec<AgentDay> = Vec::new();
        for t in tasks::for_range(conn, from, to)? {
            let Some(channel_id) = t.channel_id else {
                continue;
            };
            let active_ms = sum(&clip(&t.intervals, from, to, now));
            // Commits are recorded for the task's own day (from the start of that day).
            let commits = if &t.day == day {
                t.detail.as_deref().map_or(0, &commits)
            } else {
                0
            };
            let name = t
                .title
                .rsplit_once(" · ")
                .map_or(t.title.as_str(), |(n, _)| n)
                .to_string();
            match by.iter_mut().find(|a| a.channel_id == channel_id) {
                Some(a) => {
                    a.active_ms += active_ms;
                    a.commits += commits;
                }
                None => by.push(AgentDay {
                    day: day.clone(),
                    channel_id,
                    name,
                    active_ms,
                    commits,
                }),
            }
        }
        out.extend(by.into_iter().filter(|a| a.active_ms > 0 || a.commits > 0));
    }
    Ok(out)
}

/// A task on a single-day timeline: its segments within the day and their total. Flow channel tasks have `channel_id`;
/// the UI shows them on the "Agents" tab.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DayTask {
    pub id: i64,
    pub title: String,
    pub channel_id: Option<i64>,
    pub done: bool,
    pub parts: Vec<[i64; 2]>,
    pub total_ms: i64,
}

/// Tasks that ran on this day (including those started earlier that crossed midnight), longest first.
pub fn day_tasks(conn: &Connection, day: &str, now: i64) -> AppResult<Vec<DayTask>> {
    super::validate_day(day)?;
    let (from, to) = day_bounds(day).unwrap_or((0, 0));
    let mut out: Vec<DayTask> = tasks::for_range(conn, from, to)?
        .into_iter()
        .filter_map(|t| {
            let parts = clip(&t.intervals, from, to, now);
            let total_ms = sum(&parts);
            (total_ms > 0).then(|| DayTask {
                id: t.id,
                done: t.state == "done" && !t.cancelled,
                title: t.title,
                channel_id: t.channel_id,
                parts: parts.into_iter().map(|(s, e)| [s, e]).collect(),
                total_ms,
            })
        })
        .collect();
    out.sort_by(|a, b| b.total_ms.cmp(&a.total_ms).then(a.id.cmp(&b.id)));
    Ok(out)
}

#[cfg(test)]
mod tests {
    /// A zone where on 2026-03-08 clocks jump from 00:00 to 01:00 (as in Cuba): that day has no midnight.
    #[derive(Clone)]
    struct GapAtMidnight;
    impl chrono::TimeZone for GapAtMidnight {
        type Offset = chrono::FixedOffset;
        fn from_offset(_: &chrono::FixedOffset) -> Self {
            GapAtMidnight
        }
        fn offset_from_local_date(
            &self,
            _: &chrono::NaiveDate,
        ) -> chrono::LocalResult<chrono::FixedOffset> {
            unimplemented!()
        }
        fn offset_from_local_datetime(
            &self,
            l: &chrono::NaiveDateTime,
        ) -> chrono::LocalResult<chrono::FixedOffset> {
            let switch = chrono::NaiveDate::from_ymd_opt(2026, 3, 8)
                .unwrap()
                .and_hms_opt(0, 0, 0)
                .unwrap();
            if *l >= switch && *l < switch + chrono::Duration::hours(1) {
                chrono::LocalResult::None
            } else if *l < switch {
                chrono::LocalResult::Single(chrono::FixedOffset::west_opt(5 * 3600).unwrap())
            } else {
                chrono::LocalResult::Single(chrono::FixedOffset::west_opt(4 * 3600).unwrap())
            }
        }
        fn offset_from_utc_date(&self, _: &chrono::NaiveDate) -> chrono::FixedOffset {
            unimplemented!()
        }
        fn offset_from_utc_datetime(&self, _: &chrono::NaiveDateTime) -> chrono::FixedOffset {
            chrono::FixedOffset::west_opt(4 * 3600).unwrap()
        }
    }

    #[test]
    fn a_day_without_midnight_starts_at_its_first_existing_minute() {
        let (s, e) = day_bounds_in(&GapAtMidnight, "2026-03-08")
            .expect("the day exists even without a midnight");
        assert_eq!(e - s, 23 * 3_600_000, "the day is one hour shorter");
        let (_, prev_end) = day_bounds_in(&GapAtMidnight, "2026-03-07").unwrap();
        assert_eq!(prev_end, s, "days join without a gap");
    }

    use super::*;
    const H: i64 = 3_600_000;

    #[test]
    fn union_does_not_double_count_overlaps() {
        assert_eq!(union_len(&[(0, 2 * H), (H, 3 * H), (5 * H, 6 * H)]), 4 * H);
        assert_eq!(union_len(&[]), 0);
    }

    #[test]
    fn clip_cuts_intervals_to_day_and_extends_open_ones_to_now() {
        let iv = vec![
            Interval {
                start: -H,
                end: Some(H),
            },
            Interval {
                start: 2 * H,
                end: None,
            },
        ];
        assert_eq!(clip(&iv, 0, 10 * H, 3 * H), vec![(0, H), (2 * H, 3 * H)]);
    }

    #[test]
    fn parallel_tasks_give_double_task_time_but_single_work_time() {
        let c = crate::db::open_memory_for_tests();
        let day = "2026-11-30".to_string();
        let (from, _) = day_bounds(&day).unwrap();
        let a = tasks::create(&c, "A", &day, None, from + 9 * H).unwrap();
        let b = tasks::create(&c, "B", &day, None, from + 9 * H).unwrap();
        tasks::finish(&c, a.id, from + 11 * H).unwrap();
        tasks::pause(&c, b.id, from + 10 * H).unwrap();
        let s = &for_days(&c, std::slice::from_ref(&day), from + 20 * H).unwrap()[0];
        assert_eq!(s.task_time_ms, 3 * H);
        assert_eq!(s.work_time_ms, 2 * H);
        assert_eq!((s.tasks_created, s.tasks_done), (2, 1));
    }

    #[test]
    fn agent_work_is_not_the_persons_work_time() {
        let c = crate::db::open_memory_for_tests();
        let day = "2026-12-02".to_string();
        let (from, _) = day_bounds(&day).unwrap();
        let own = tasks::create(&c, "Baking", &day, None, from + 9 * H).unwrap();
        tasks::pause(&c, own.id, from + 10 * H).unwrap();
        let agent =
            tasks::create_for_channel(&c, 1, "Bakery · Claude Code", &day, from + 9 * H).unwrap();
        tasks::pause(&c, agent.id, from + 15 * H).unwrap();
        let s = &for_days(&c, std::slice::from_ref(&day), from + 20 * H).unwrap()[0];
        assert_eq!((s.work_time_ms, s.task_time_ms, s.tasks_created), (H, H, 1));
    }

    #[test]
    fn agent_stats_give_time_and_commits_per_channel_and_day() {
        let c = crate::db::open_memory_for_tests();
        let days = ["2026-12-01".to_string(), "2026-12-02".to_string()];
        let (d1, _) = day_bounds(&days[0]).unwrap();
        let (d2, _) = day_bounds(&days[1]).unwrap();
        let a =
            tasks::create_for_channel(&c, 1, "Bakery · Claude Code", &days[0], d1 + 9 * H).unwrap();
        tasks::pause(&c, a.id, d1 + 11 * H).unwrap();
        tasks::set_detail(&c, a.id, Some(r#"{"requests":[],"commits":3}"#)).unwrap();
        let b = tasks::create_for_channel(&c, 2, "Workflowice · Claude Code", &days[1], d2 + 9 * H)
            .unwrap();
        tasks::pause(&c, b.id, d2 + 10 * H).unwrap();
        tasks::create(&c, "своя задача", &days[1], None, d2 + 9 * H).unwrap();
        let rows =
            agents_for_days(&c, &days, d2 + 20 * H, crate::flow::worklog::commits_in).unwrap();
        assert_eq!(
            rows,
            vec![
                AgentDay {
                    day: days[0].clone(),
                    channel_id: 1,
                    name: "Bakery".into(),
                    active_ms: 2 * H,
                    commits: 3
                },
                AgentDay {
                    day: days[1].clone(),
                    channel_id: 2,
                    name: "Workflowice".into(),
                    active_ms: H,
                    commits: 0
                },
            ]
        );
    }

    #[test]
    fn day_tasks_give_clipped_intervals_longest_first_people_and_agents_apart() {
        let c = crate::db::open_memory_for_tests();
        let day = "2026-12-02".to_string();
        let (from, to) = day_bounds(&day).unwrap();
        // A task from yesterday runs past midnight — only its part after 00:00 is on the day's timeline.
        let night = tasks::create(&c, "Нічна", "2026-12-01", None, from - H).unwrap();
        tasks::pause(&c, night.id, from + H).unwrap();
        let a = tasks::create(&c, "Baking", &day, None, from + 9 * H).unwrap();
        tasks::finish(&c, a.id, from + 12 * H).unwrap();
        let ag =
            tasks::create_for_channel(&c, 1, "Bakery · Claude Code", &day, from + 10 * H).unwrap();
        tasks::pause(&c, ag.id, from + 11 * H).unwrap();
        tasks::create(&c, "Без часу", &day, None, from + 13 * H)
            .map(|t| tasks::pause(&c, t.id, from + 13 * H))
            .unwrap()
            .unwrap();
        let list = day_tasks(&c, &day, to + H).unwrap();
        let brief: Vec<_> = list
            .iter()
            .map(|t| (t.title.as_str(), t.channel_id, t.total_ms / H, t.done))
            .collect();
        assert_eq!(
            brief,
            vec![
                ("Baking", None, 3, true),
                ("Нічна", None, 1, false),
                ("Bakery · Claude Code", Some(1), 1, false)
            ]
        );
        assert_eq!(list[1].parts, vec![[from, from + H]]);
    }
}
