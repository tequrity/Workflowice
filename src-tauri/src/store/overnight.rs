//! Work left unfinished the day before: a task timer stayed on past midnight — the app was
//! closed, the computer went to sleep or the user went home. Next time the app asks when the work actually
//! ended and closes the time at that moment rather than "now" — otherwise the night counts as working hours.

use crate::tr;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::error::{AppError, AppResult};
use crate::store::{settings, tasks};

/// "Still working" for these tasks today — don't ask again until the next day.
const KEPT_SETTING: &str = "overnightKept";

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Overnight {
    pub id: i64,
    pub title: String,
    pub day: String,
    /// When the still-running time segment started.
    pub since: i64,
}

/// What to do with the task: pause or finish it — both with the actual time — or leave it as is.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Pause,
    Done,
    Keep,
}

fn kept(conn: &Connection, day: &str) -> AppResult<Vec<i64>> {
    let v = settings::get(conn, KEPT_SETTING)?.unwrap_or_default();
    if v.get("day").and_then(|d| d.as_str()) != Some(day) {
        return Ok(vec![]);
    }
    Ok(v.get("ids")
        .and_then(|i| i.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_i64()).collect())
        .unwrap_or_default())
}

/// The user's (not agents') tasks whose timer has been running since a previous day; `day_start` is today's midnight.
pub fn pending(conn: &Connection, today: &str, day_start: i64) -> AppResult<Vec<Overnight>> {
    let keep = kept(conn, today)?;
    let mut st = conn.prepare(
        "SELECT t.id, t.title, t.day, i.start_at FROM tasks t JOIN task_intervals i ON i.task_id = t.id
         WHERE t.state = 'running' AND t.channel_id IS NULL AND i.end_at IS NULL AND i.start_at < ?1
         ORDER BY i.start_at",
    )?;
    let rows = st.query_map([day_start], |r| {
        Ok(Overnight {
            id: r.get(0)?,
            title: r.get(1)?,
            day: r.get(2)?,
            since: r.get(3)?,
        })
    })?;
    Ok(rows
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .filter(|o| !keep.contains(&o.id))
        .collect())
}

/// Suggested end time: the user's last action in the app between `since` and `before` (a chat entry, a step, starting
/// or stopping another timer). If there was none — the moment the timer started.
pub fn suggested_end(conn: &Connection, since: i64, before: i64) -> AppResult<i64> {
    let last: Option<i64> = conn.query_row(
        "SELECT max(x) FROM (
            SELECT created_at AS x FROM messages WHERE created_at >= ?1 AND created_at < ?2
            UNION ALL SELECT created_at FROM process_steps WHERE created_at >= ?1 AND created_at < ?2
            UNION ALL SELECT updated_at FROM process_steps WHERE updated_at >= ?1 AND updated_at < ?2
            UNION ALL SELECT start_at FROM task_intervals WHERE start_at > ?1 AND start_at < ?2
            UNION ALL SELECT end_at FROM task_intervals WHERE end_at >= ?1 AND end_at < ?2)",
        params![since, before],
        |r| r.get(0),
    )?;
    Ok(last.unwrap_or(since))
}

/// The user's answer for one task. The end time is no earlier than the segment start and no later than `now`.
pub fn resolve(
    conn: &Connection,
    id: i64,
    action: Action,
    at: i64,
    today: &str,
    now: i64,
) -> AppResult<()> {
    if action == Action::Keep {
        let mut ids = kept(conn, today)?;
        if !ids.contains(&id) {
            ids.push(id);
        }
        return settings::set(conn, KEPT_SETTING, &json!({ "day": today, "ids": ids }));
    }
    let t = tasks::get(conn, id)?;
    let since = t
        .intervals
        .iter()
        .find(|i| i.end.is_none())
        .map(|i| i.start)
        .ok_or_else(|| AppError::Conflict(tr!(TimerAlreadyStopped)))?;
    let at = at.clamp(since, now);
    let t = match action {
        Action::Pause => tasks::pause(conn, id, at)?,
        Action::Done => tasks::finish(conn, id, at)?,
        Action::Keep => unreachable!(),
    };
    tasks::sync_event(conn, &t, now)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{messages, processes, stats};

    const H: i64 = 3_600_000;

    fn days() -> (i64, i64) {
        let (y, _) = stats::day_bounds("2026-12-02").unwrap();
        let (t, _) = stats::day_bounds("2026-12-03").unwrap();
        (y, t)
    }

    #[test]
    fn only_persons_timers_running_since_an_earlier_day_are_asked_about() {
        let c = crate::db::open_memory_for_tests();
        let (y, t) = days();
        let forgot = tasks::create(&c, "Bakery", "2026-12-02", None, y + 9 * H).unwrap();
        let paused = tasks::create(&c, "Пауза", "2026-12-02", None, y + 9 * H).unwrap();
        tasks::pause(&c, paused.id, y + 10 * H).unwrap();
        tasks::create(&c, "Сьогоднішня", "2026-12-03", None, t + 8 * H).unwrap();
        tasks::create_for_channel(&c, 1, "Workflowice · Claude Code", "2026-12-02", y + 20 * H)
            .unwrap();
        let p = pending(&c, "2026-12-03", t).unwrap();
        assert_eq!(
            p,
            vec![Overnight {
                id: forgot.id,
                title: "Bakery".into(),
                day: "2026-12-02".into(),
                since: y + 9 * H
            }]
        );
    }

    #[test]
    fn suggested_end_is_the_last_thing_done_before_midnight() {
        let c = crate::db::open_memory_for_tests();
        let (y, t) = days();
        let task = tasks::create(&c, "Bakery", "2026-12-02", None, y + 9 * H).unwrap();
        assert_eq!(
            suggested_end(&c, y + 9 * H, t).unwrap(),
            y + 9 * H,
            "nothing was done — the start moment"
        );
        messages::add_text(&c, "2026-12-02", "Evening bake", &[], y + 18 * H).unwrap();
        processes::add(&c, "task", task.id, None, "menu rewritten", "", y + 19 * H).unwrap();
        messages::add_text(&c, "2026-12-03", "Ранок", &[], t + 8 * H).unwrap();
        assert_eq!(suggested_end(&c, y + 9 * H, t).unwrap(), y + 19 * H);
    }

    #[test]
    fn ending_closes_time_at_the_given_moment_within_the_running_stretch() {
        let c = crate::db::open_memory_for_tests();
        let (y, t) = days();
        let a = tasks::create(&c, "Bakery", "2026-12-02", None, y + 9 * H).unwrap();
        let b = tasks::create(&c, "Baking", "2026-12-02", None, y + 17 * H).unwrap();
        let now = t + 9 * H;
        resolve(&c, a.id, Action::Pause, y + 19 * H, "2026-12-03", now).unwrap();
        resolve(&c, b.id, Action::Done, y + 12 * H, "2026-12-03", now).unwrap();
        let a = tasks::get(&c, a.id).unwrap();
        assert_eq!((a.state.as_str(), a.total_ms(now)), ("paused", 10 * H));
        let b = tasks::get(&c, b.id).unwrap();
        assert_eq!(
            (b.state.as_str(), b.total_ms(now)),
            ("done", 0),
            "earlier than the start is impossible: clamped to the start"
        );
        assert!(pending(&c, "2026-12-03", t).unwrap().is_empty());
        assert!(
            resolve(&c, a.id, Action::Done, y + 20 * H, "2026-12-03", now).is_err(),
            "the timer is already stopped"
        );
    }

    #[test]
    fn still_working_is_not_asked_again_today_but_is_asked_tomorrow() {
        let c = crate::db::open_memory_for_tests();
        let (y, t) = days();
        let a = tasks::create(&c, "Нічна зміна", "2026-12-02", None, y + 22 * H).unwrap();
        resolve(&c, a.id, Action::Keep, 0, "2026-12-03", t + H).unwrap();
        assert!(pending(&c, "2026-12-03", t).unwrap().is_empty());
        assert_eq!(
            tasks::get(&c, a.id).unwrap().state,
            "running",
            "the timer keeps running"
        );
        let (next, _) = stats::day_bounds("2026-12-04").unwrap();
        assert_eq!(pending(&c, "2026-12-04", next).unwrap().len(), 1);
    }
}
