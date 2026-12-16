//! Recurring events: daily, on weekdays, weekly, monthly — until a date or forever.
//!
//! A series is a rule plus a template (title, time, reminders). Its events are created ahead of time as ordinary
//! `events` rows for [`HORIZON_DAYS`] days, so reminders, states and comments work for them unchanged.
//! Editing "this event only" changes just that one; "this and following" ends the old series the day before and
//! starts a new one from this event.

use crate::tr;
use chrono::{Datelike, Duration, Local, NaiveDate, NaiveTime, TimeZone, Timelike, Weekday};
use rusqlite::{Connection, OptionalExtension, params};

use super::events::{self, Event};
use crate::error::{AppError, AppResult};

pub const RULES: [&str; 4] = ["daily", "weekdays", "weekly", "monthly"];
/// How many days ahead series events are created.
pub const HORIZON_DAYS: i64 = 60;

fn parse_day(day: &str) -> AppResult<NaiveDate> {
    NaiveDate::parse_from_str(day, "%Y-%m-%d")
        .map_err(|_| AppError::Invalid(tr!(BadDate, day = day)))
}

fn fmt_day(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

fn validate_rule(rule: &str) -> AppResult<()> {
    if RULES.contains(&rule) {
        Ok(())
    } else {
        Err(AppError::Invalid(tr!(UnknownRepeat, rule = rule)))
    }
}

fn days_in_month(y: i32, m: u32) -> u32 {
    let next = if m == 12 {
        NaiveDate::from_ymd_opt(y + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(y, m + 1, 1)
    };
    next.and_then(|d| d.pred_opt())
        .map(|d| d.day())
        .unwrap_or(28)
}

/// Whether a series that started on `first` has an event on day `d`. Monthly means the same day number; if the month
/// lacks it (the 31st in April), the last day of the month: "end of month" is never skipped.
pub fn occurs(rule: &str, first: NaiveDate, d: NaiveDate) -> bool {
    if d < first {
        return false;
    }
    match rule {
        "daily" => true,
        "weekdays" => !matches!(d.weekday(), Weekday::Sat | Weekday::Sun),
        "weekly" => d.weekday() == first.weekday(),
        "monthly" => d.day() == first.day().min(days_in_month(d.year(), d.month())),
        _ => false,
    }
}

/// Timestamp for a day and local time. On a DST switch a non-existent time is shifted one hour forward.
fn local_ms(d: NaiveDate, t: NaiveTime) -> i64 {
    let naive = d.and_time(t);
    Local
        .from_local_datetime(&naive)
        .earliest()
        .or_else(|| {
            Local
                .from_local_datetime(&(naive + Duration::hours(1)))
                .earliest()
        })
        .map(|x| x.timestamp_millis())
        .unwrap_or_else(|| naive.and_utc().timestamp_millis())
}

fn local_time(ms: i64) -> NaiveTime {
    Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|d| d.time())
        .unwrap_or_default()
}

struct Row {
    rule: String,
    title: String,
    first: NaiveDate,
    time: NaiveTime,
    until: Option<NaiveDate>,
    offsets: Vec<i64>,
    filled_to: NaiveDate,
}

fn row(conn: &Connection, id: i64) -> AppResult<Row> {
    let (rule, title, first, time, until, offsets, filled): (String, String, String, String, Option<String>, String, String) = conn
        .query_row(
            "SELECT rule, title, first_day, time, until_day, offsets, filled_to FROM event_series WHERE id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)),
        )
        .optional()?
        .ok_or_else(|| AppError::NotFound(tr!(WhatSeries)))?;
    Ok(Row {
        rule,
        title,
        first: parse_day(&first)?,
        time: NaiveTime::parse_from_str(&time, "%H:%M").unwrap_or_default(),
        until: until.as_deref().map(parse_day).transpose()?,
        offsets: serde_json::from_str(&offsets).unwrap_or_default(),
        filled_to: parse_day(&filled)?,
    })
}

/// A new series whose first event is `start_at` (it is always created, even if it doesn't match
/// the rule itself — the user chose that date deliberately). Returns the first event.
pub fn create(
    conn: &Connection,
    title: &str,
    start_at: i64,
    offsets: &[i64],
    rule: &str,
    until: Option<&str>,
    now: i64,
) -> AppResult<Event> {
    validate_rule(rule)?;
    let title = events::validate_title(title)?;
    let offsets = events::validate_offsets(offsets)?;
    let first = parse_day(&super::day_of(start_at))?;
    let until = until.filter(|u| !u.is_empty()).map(parse_day).transpose()?;
    if until.is_some_and(|u| u < first) {
        return Err(AppError::Invalid(tr!(RepeatUntilBeforeFirst)));
    }
    let t = local_time(start_at);
    super::atomic(conn, || {
        conn.execute(
            "INSERT INTO event_series(rule, title, first_day, time, until_day, offsets, filled_to) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?3)",
            params![rule, title, fmt_day(first), format!("{:02}:{:02}", t.hour(), t.minute()), until.map(fmt_day), serde_json::to_string(&offsets).unwrap_or_default()],
        )?;
        let sid = conn.last_insert_rowid();
        let e = events::insert_in(conn, &title, "event", start_at, &offsets, Some(sid), now)?;
        fill_one(conn, sid, now)?;
        events::get(conn, e.id)
    })
}

fn fill_one(conn: &Connection, sid: i64, now: i64) -> AppResult<usize> {
    let s = row(conn, sid)?;
    let today = parse_day(&super::day_of(now))?;
    let mut end = today + Duration::days(HORIZON_DAYS);
    if let Some(u) = s.until {
        end = end.min(u);
    }
    // Days when the app was closed are not backfilled: past "planned" events would only get in the way.
    let mut d = (s.filled_to + Duration::days(1)).max(today);
    let mut added = 0;
    while d <= end {
        if occurs(&s.rule, s.first, d) {
            events::insert_in(
                conn,
                &s.title,
                "event",
                local_ms(d, s.time),
                &s.offsets,
                Some(sid),
                now,
            )?;
            added += 1;
        }
        d += Duration::days(1);
    }
    if end > s.filled_to {
        conn.execute(
            "UPDATE event_series SET filled_to = ?2 WHERE id = ?1",
            params![sid, fmt_day(end)],
        )?;
    }
    Ok(added)
}

/// Tops up all series to the horizon (once a minute from the reminder check and after changes). Returns how many were
/// added.
pub fn fill(conn: &Connection, now: i64) -> AppResult<usize> {
    let horizon = fmt_day(parse_day(&super::day_of(now))? + Duration::days(HORIZON_DAYS));
    let ids: Vec<i64> = conn
        .prepare("SELECT id FROM event_series WHERE filled_to < ?1 AND (until_day IS NULL OR filled_to < until_day)")?
        .query_map([horizon], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let mut n = 0;
    for id in ids {
        n += fill_one(conn, id, now)?;
    }
    Ok(n)
}

/// Ends the series the day before `from`: its future events from `from` on are removed if the user hasn't touched them
/// (planned, no comments or steps); touched ones stay as standalone events. `keep` is the event currently
/// being worked on (it is not deleted).
fn end_before(conn: &Connection, sid: i64, from: NaiveDate, keep: i64) -> AppResult<()> {
    let s = row(conn, sid)?;
    let from_s = fmt_day(from);
    conn.execute(
        "DELETE FROM events WHERE series_id = ?1 AND day >= ?2 AND id <> ?3 AND status = 'planned'
           AND NOT EXISTS (SELECT 1 FROM event_comments c WHERE c.event_id = events.id)
           AND NOT EXISTS (SELECT 1 FROM process_steps p WHERE p.ref_type = 'event' AND p.ref_id = events.id)",
        params![sid, from_s, keep],
    )?;
    conn.execute(
        "UPDATE events SET series_id = NULL WHERE series_id = ?1 AND day >= ?2",
        params![sid, from_s],
    )?;
    let last = from - Duration::days(1);
    if last < s.first {
        conn.execute("DELETE FROM event_series WHERE id = ?1", [sid])?;
    } else {
        conn.execute(
            "UPDATE event_series SET until_day = ?2, filled_to = min(filled_to, ?2) WHERE id = ?1",
            params![sid, fmt_day(last)],
        )?;
    }
    Ok(())
}

/// "This and following" edit: the old series ends the day before this event, and a new one starts from it —
/// with the new title, time, reminders and rule (`rule = None` means stop repeating).
#[allow(clippy::too_many_arguments)]
pub fn update_following(
    conn: &Connection,
    id: i64,
    title: &str,
    start_at: i64,
    offsets: &[i64],
    rule: Option<&str>,
    until: Option<&str>,
    now: i64,
) -> AppResult<Event> {
    // Validate everything possible before the first change; the rest (the title) is caught by `atomic`, rolling
    // everything back.
    if let Some(rule) = rule {
        validate_rule(rule)?;
        let first = parse_day(&super::day_of(start_at))?;
        let until = until.filter(|u| !u.is_empty()).map(parse_day).transpose()?;
        if until.is_some_and(|u| u < first) {
            return Err(AppError::Invalid(tr!(RepeatUntilBeforeFirst)));
        }
    }
    events::validate_title(title)?;
    events::validate_offsets(offsets)?;
    super::atomic(conn, || {
        update_following_inner(conn, id, title, start_at, offsets, rule, until, now)
    })
}

#[allow(clippy::too_many_arguments)]
fn update_following_inner(
    conn: &Connection,
    id: i64,
    title: &str,
    start_at: i64,
    offsets: &[i64],
    rule: Option<&str>,
    until: Option<&str>,
    now: i64,
) -> AppResult<Event> {
    let e = events::get(conn, id)?;
    if let Some(sid) = e.series_id {
        end_before(conn, sid, parse_day(&e.day)?, id)?;
    }
    match rule {
        Some(rule) => {
            // New series from this event: the event itself moves into it, so no duplicates appear on its day.
            let updated = events::update(conn, id, title, start_at, offsets, now)?;
            validate_rule(rule)?;
            let first = parse_day(&updated.day)?;
            let until = until.filter(|u| !u.is_empty()).map(parse_day).transpose()?;
            if until.is_some_and(|u| u < first) {
                return Err(AppError::Invalid(tr!(RepeatUntilBeforeFirst)));
            }
            let t = local_time(start_at);
            let offsets = events::validate_offsets(offsets)?;
            conn.execute(
                "INSERT INTO event_series(rule, title, first_day, time, until_day, offsets, filled_to) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?3)",
                params![rule, updated.title, fmt_day(first), format!("{:02}:{:02}", t.hour(), t.minute()), until.map(fmt_day), serde_json::to_string(&offsets).unwrap_or_default()],
            )?;
            let sid = conn.last_insert_rowid();
            conn.execute(
                "UPDATE events SET series_id = ?2 WHERE id = ?1",
                params![id, sid],
            )?;
            fill_one(conn, sid, now)?;
            events::get(conn, id)
        }
        None => {
            conn.execute("UPDATE events SET series_id = NULL WHERE id = ?1", [id])?;
            events::update(conn, id, title, start_at, offsets, now)
        }
    }
}

/// Deleting "this and following": the event is deleted and the series ends the day before.
pub fn delete_following(conn: &Connection, id: i64) -> AppResult<()> {
    super::atomic(conn, || {
        let e = events::get(conn, id)?;
        if let Some(sid) = e.series_id {
            end_before(conn, sid, parse_day(&e.day)?, id)?;
        }
        events::delete(conn, id)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(s: &str) -> NaiveDate {
        parse_day(s).unwrap()
    }
    /// 09:30 local time on day `s`.
    fn at(s: &str) -> i64 {
        local_ms(day(s), NaiveTime::from_hms_opt(9, 30, 0).unwrap())
    }
    fn days(c: &Connection, sid: i64) -> Vec<String> {
        c.prepare("SELECT day FROM events WHERE series_id = ?1 ORDER BY day")
            .unwrap()
            .query_map([sid], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    #[test]
    fn rules_pick_the_right_days() {
        let first = day("2026-12-01"); // Tuesday
        assert!(occurs("daily", first, day("2026-12-06")));
        assert!(
            !occurs("daily", first, day("2026-11-30")),
            "nothing before the first event"
        );
        assert!(
            occurs("weekdays", first, day("2026-12-04"))
                && !occurs("weekdays", first, day("2026-12-05"))
        );
        assert!(
            occurs("weekly", first, day("2026-12-08"))
                && !occurs("weekly", first, day("2026-12-09"))
        );
        assert!(
            occurs("monthly", first, day("2027-01-01"))
                && !occurs("monthly", first, day("2027-01-02"))
        );
    }

    #[test]
    fn monthly_on_31st_falls_to_last_day_of_short_month() {
        let first = day("2027-01-31");
        assert!(occurs("monthly", first, day("2027-02-28")));
        assert!(occurs("monthly", first, day("2027-04-30")));
        assert!(
            occurs("monthly", first, day("2027-05-31"))
                && !occurs("monthly", first, day("2027-05-30"))
        );
    }

    #[test]
    fn series_is_filled_ahead_up_to_horizon_and_until() {
        let c = crate::db::open_memory_for_tests();
        let now = at("2026-12-01");
        let e = create(&c, "Планірка", at("2026-12-01"), &[15], "weekly", None, now).unwrap();
        assert_eq!(e.repeat.as_deref(), Some("weekly"));
        let v = days(&c, e.series_id.unwrap());
        assert_eq!(v.first().map(String::as_str), Some("2026-12-01"));
        assert_eq!(v.len(), 9, "Dec 1 + 8 Tuesdays within 60 days");
        let e2 = create(
            &c,
            "Звіт",
            at("2026-12-01"),
            &[],
            "daily",
            Some("2026-12-05"),
            now,
        )
        .unwrap();
        assert_eq!(
            days(&c, e2.series_id.unwrap()),
            vec![
                "2026-12-01",
                "2026-12-02",
                "2026-12-03",
                "2026-12-04",
                "2026-12-05"
            ]
        );
    }

    #[test]
    fn every_occurrence_has_time_title_and_reminders_of_the_series() {
        let c = crate::db::open_memory_for_tests();
        let e = create(
            &c,
            "Планірка",
            at("2026-12-01"),
            &[15, 0],
            "daily",
            Some("2026-12-03"),
            at("2026-12-01"),
        )
        .unwrap();
        for ev in events::list_range(&c, "2026-12-02", "2026-12-03").unwrap() {
            assert_eq!(ev.title, "Планірка");
            assert_eq!(super::super::hhmm(ev.start_at), "09:30");
            assert_eq!(ev.reminders.len(), 2);
            assert_eq!(ev.series_id, e.series_id);
        }
    }

    #[test]
    fn fill_adds_new_days_as_time_goes_by_but_not_in_the_past() {
        let c = crate::db::open_memory_for_tests();
        let e = create(
            &c,
            "Щодня",
            at("2026-12-01"),
            &[],
            "daily",
            None,
            at("2026-12-01"),
        )
        .unwrap();
        let sid = e.series_id.unwrap();
        assert_eq!(fill(&c, at("2026-12-01")).unwrap(), 0, "already filled");
        // The app is opened 100 days later: the gap is not backfilled.
        assert_eq!(fill(&c, at("2027-03-11")).unwrap(), 61);
        let v = days(&c, sid);
        assert!(!v.contains(&"2027-02-15".to_string()));
        assert_eq!(v.last().map(String::as_str), Some("2027-05-10"));
    }

    #[test]
    fn invalid_rule_or_until_is_rejected() {
        let c = crate::db::open_memory_for_tests();
        assert!(matches!(
            create(&c, "x", at("2026-12-01"), &[], "hourly", None, 0),
            Err(AppError::Invalid(_))
        ));
        assert!(matches!(
            create(
                &c,
                "x",
                at("2026-12-10"),
                &[],
                "daily",
                Some("2026-12-01"),
                0
            ),
            Err(AppError::Invalid(_))
        ));
    }

    #[test]
    fn editing_one_occurrence_changes_only_it() {
        let c = crate::db::open_memory_for_tests();
        let now = at("2026-12-01");
        let e = create(
            &c,
            "Планірка",
            at("2026-12-01"),
            &[],
            "daily",
            Some("2026-12-04"),
            now,
        )
        .unwrap();
        let second = events::list_range(&c, "2026-12-02", "2026-12-02")
            .unwrap()
            .remove(0);
        events::update(
            &c,
            second.id,
            "Перенесена",
            at("2026-12-02") + 3_600_000,
            &[],
            now,
        )
        .unwrap();
        let titles: Vec<String> = events::list_range(&c, "2026-12-01", "2026-12-04")
            .unwrap()
            .into_iter()
            .map(|e| e.title)
            .collect();
        assert_eq!(
            titles,
            vec!["Планірка", "Перенесена", "Планірка", "Планірка"]
        );
        assert_eq!(
            events::get(&c, second.id).unwrap().series_id,
            e.series_id,
            "the event stays in the series"
        );
    }

    #[test]
    fn editing_following_splits_the_series() {
        let c = crate::db::open_memory_for_tests();
        let now = at("2026-12-01");
        let e = create(
            &c,
            "Планірка",
            at("2026-12-01"),
            &[],
            "daily",
            Some("2026-12-05"),
            now,
        )
        .unwrap();
        let third = events::list_range(&c, "2026-12-03", "2026-12-03")
            .unwrap()
            .remove(0);
        let moved = update_following(
            &c,
            third.id,
            "Нова планірка",
            at("2026-12-03") + 3_600_000,
            &[5],
            Some("daily"),
            Some("2026-12-05"),
            now,
        )
        .unwrap();
        assert_ne!(moved.series_id, e.series_id);
        assert_eq!(
            days(&c, e.series_id.unwrap()),
            vec!["2026-12-01", "2026-12-02"],
            "the old series ended the day before"
        );
        assert_eq!(
            events::get(&c, e.id).unwrap().repeat_until.as_deref(),
            Some("2026-12-02")
        );
        let after = events::list_range(&c, "2026-12-03", "2026-12-05").unwrap();
        assert_eq!(after.len(), 3, "no duplicates on the edited day");
        assert!(after.iter().all(|x| x.title == "Нова планірка"
            && x.series_id == moved.series_id
            && super::super::hhmm(x.start_at) == "10:30"));
    }

    #[test]
    fn stop_repeating_from_an_occurrence_keeps_touched_future_events() {
        let c = crate::db::open_memory_for_tests();
        let now = at("2026-12-01");
        create(
            &c,
            "Планірка",
            at("2026-12-01"),
            &[],
            "daily",
            Some("2026-12-05"),
            now,
        )
        .unwrap();
        let v = events::list_range(&c, "2026-12-01", "2026-12-05").unwrap();
        events::add_comment(&c, v[4].id, "важливе", now).unwrap();
        update_following(&c, v[2].id, "Планірка", v[2].start_at, &[], None, None, now).unwrap();
        let left: Vec<String> = events::list_range(&c, "2026-12-01", "2026-12-05")
            .unwrap()
            .into_iter()
            .map(|e| e.day)
            .collect();
        assert_eq!(
            left,
            vec!["2026-12-01", "2026-12-02", "2026-12-03", "2026-12-05"],
            "the event with a comment remained"
        );
        assert_eq!(events::get(&c, v[2].id).unwrap().series_id, None);
        assert_eq!(events::get(&c, v[4].id).unwrap().series_id, None);
    }

    #[test]
    fn delete_following_from_first_removes_whole_series() {
        let c = crate::db::open_memory_for_tests();
        let now = at("2026-12-01");
        let e = create(&c, "Планірка", at("2026-12-01"), &[], "weekdays", None, now).unwrap();
        delete_following(&c, e.id).unwrap();
        assert!(
            events::list_range(&c, "2026-01-01", "2027-12-31")
                .unwrap()
                .is_empty()
        );
        let n: i64 = c
            .query_row("SELECT count(*) FROM event_series", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0);
        assert_eq!(
            fill(&c, at("2027-06-01")).unwrap(),
            0,
            "a deleted series is no longer topped up"
        );
    }

    #[test]
    fn deleting_one_occurrence_does_not_bring_it_back() {
        let c = crate::db::open_memory_for_tests();
        let now = at("2026-12-01");
        create(&c, "Планірка", at("2026-12-01"), &[], "daily", None, now).unwrap();
        let second = events::list_range(&c, "2026-12-02", "2026-12-02")
            .unwrap()
            .remove(0);
        events::delete(&c, second.id).unwrap();
        fill(&c, at("2026-12-20")).unwrap();
        assert!(
            events::list_range(&c, "2026-12-02", "2026-12-02")
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn a_rejected_following_edit_leaves_the_series_untouched() {
        let c = crate::db::open_memory_for_tests();
        let now = at("2026-12-01");
        let e = create(
            &c,
            "Планірка",
            at("2026-12-01"),
            &[],
            "daily",
            Some("2026-12-05"),
            now,
        )
        .unwrap();
        let sid = e.series_id.unwrap();
        let before = days(&c, sid);
        let third = events::list_range(&c, "2026-12-03", "2026-12-03")
            .unwrap()
            .remove(0);
        // "Until" before the event, an invalid rule, an empty title — each is rejected and nothing changes.
        let bad: [(&str, Option<&str>, Option<&str>); 3] = [
            ("Планірка", Some("daily"), Some("2026-12-02")),
            ("Планірка", Some("щомиті"), None),
            ("   ", Some("daily"), None),
        ];
        for (title, rule, until) in bad {
            assert!(
                update_following(&c, third.id, title, third.start_at, &[], rule, until, now)
                    .is_err(),
                "{title:?} {rule:?} {until:?}"
            );
            assert_eq!(
                days(&c, sid),
                before,
                "series intact after {rule:?} {until:?}"
            );
            assert_eq!(events::get(&c, third.id).unwrap().series_id, Some(sid));
            assert_eq!(
                events::get(&c, e.id).unwrap().repeat_until.as_deref(),
                Some("2026-12-05")
            );
        }
        // An empty title with "stop repeating" — also no changes.
        assert!(update_following(&c, third.id, "", third.start_at, &[], None, None, now).is_err());
        assert_eq!(days(&c, sid), before);
    }
}
