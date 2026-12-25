//! Profile data access. Each module is one domain area; all functions take a `&Connection`, so they are easy to test
//! against an in-memory database.

pub mod agent_keys;
pub mod attachments;
pub mod cancel;
pub mod channels;
pub mod events;
pub mod local_messages;
pub mod messages;
pub mod overnight;
pub mod processes;
pub mod remote;
pub mod reports;
pub mod series;
pub mod settings;
pub mod stats;
pub mod tasks;

use crate::tr;
use chrono::{Local, TimeZone};

/// Maximum text length of a chat entry or process step (in characters).
pub const MAX_TEXT: usize = 20_000;

/// Several changes as one: a failure midway rolls everything back (SAVEPOINT — works inside an already open transaction
/// too).
pub fn atomic<T>(
    conn: &rusqlite::Connection,
    f: impl FnOnce() -> crate::error::AppResult<T>,
) -> crate::error::AppResult<T> {
    conn.execute_batch("SAVEPOINT wf_atomic")?;
    match f() {
        Ok(v) => {
            conn.execute_batch("RELEASE wf_atomic")?;
            Ok(v)
        }
        Err(e) => {
            let _ = conn.execute_batch("ROLLBACK TO wf_atomic; RELEASE wf_atomic");
            Err(e)
        }
    }
}

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// Local date (YYYY-MM-DD) for a point in time.
pub fn day_of(ms: i64) -> String {
    Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|d| d.format("%Y-%m-%d").to_string())
        .unwrap_or_default()
}

pub fn today() -> String {
    day_of(now_ms())
}

pub fn hhmm(ms: i64) -> String {
    Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|d| d.format("%H:%M").to_string())
        .unwrap_or_default()
}

pub fn validate_day(day: &str) -> crate::error::AppResult<()> {
    chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d")
        .map(|_| ())
        .map_err(|_| crate::error::AppError::Invalid(tr!(BadDate, day = day)))
}

/// A Markdown line → plain text for titles (tasks, entries in "Processes"): no formatting markers,
/// links as text only, no leading list, quote or heading marker.
pub fn plain_line(md: &str) -> String {
    let mut s = md.trim();
    loop {
        let before = s;
        for p in ["- ", "* ", "+ ", "> ", "#"] {
            s = s.strip_prefix(p).unwrap_or(s).trim_start();
        }
        let digits = s.chars().take_while(char::is_ascii_digit).count();
        if digits > 0 && s[digits..].starts_with(". ") {
            s = s[digits + 2..].trim_start();
        }
        if s == before {
            break;
        }
    }
    // [text](url) and ![alt](url) → text
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(open) = rest.find('[') {
        let (head, tail) = rest.split_at(open);
        let close = tail
            .find("](")
            .and_then(|c| tail[c..].find(')').map(|e| (c, c + e)));
        match close {
            Some((c, e)) => {
                // An image mid-text — its caption becomes a separate word, not glued to its neighbours.
                let image = head.ends_with('!');
                out.push_str(head.strip_suffix('!').unwrap_or(head));
                if image {
                    out.push(' ');
                }
                out.push_str(&tail[1..c]);
                if image {
                    out.push(' ');
                }
                rest = &tail[e + 1..];
            }
            None => {
                out.push_str(head);
                out.push('[');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    let mut out = out
        .replace("<u>", "")
        .replace("</u>", "")
        .replace("**", "")
        .replace("__", "")
        .replace("~~", "")
        .replace('`', "");
    // single _ and * — only those wrapping words (snake_case inside a word stays)
    out = out
        .split(' ')
        .map(|w| {
            w.trim_start_matches(['_', '*'])
                .trim_end_matches(['_', '*'])
        })
        .collect::<Vec<_>>()
        .join(" ");
    unescape_md(&out.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// `\_` → `_`: the escaping added by the report editor is not needed in plain text (a task title).
pub fn unescape_md(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(ch) = it.next() {
        if ch == '\\' && it.peek().is_some_and(|n| n.is_ascii_punctuation()) {
            continue;
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod plain_tests {
    #[test]
    fn plain_line_strips_markdown_for_titles() {
        assert_eq!(
            super::plain_line("Почала: **3 нові рулети** від _пекарів_"),
            "Почала: 3 нові рулети від пекарів"
        );
        assert_eq!(
            super::plain_line("Інструкція: [порядок випічки](https://example.org/z)"),
            "Інструкція: порядок випічки"
        );
        assert_eq!(
            super::plain_line("- > 1. ~~старе~~ <u>нове</u> `код`"),
            "старе нове код"
        );
        assert_eq!(
            super::plain_line("## Заголовок ![скрін](att:1)"),
            "Заголовок скрін"
        );
        assert_eq!(
            super::plain_line("Зробив![pic.png](att:2)макет екрана"),
            "Зробив pic.png макет екрана"
        );
        assert_eq!(
            super::plain_line("файл report_final.xlsx [не посилання"),
            "файл report_final.xlsx [не посилання"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_rolls_back_everything_on_error_also_inside_an_open_transaction() {
        let c = rusqlite::Connection::open_in_memory().unwrap();
        c.execute_batch("CREATE TABLE t(x INTEGER)").unwrap();
        let r: crate::error::AppResult<()> = atomic(&c, || {
            c.execute("INSERT INTO t VALUES (1)", [])?;
            Err(crate::error::AppError::Invalid("збій".into()))
        });
        assert!(r.is_err());
        let n: i64 = c
            .query_row("SELECT count(*) FROM t", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0, "what was written before the failure is rolled back");
        let tx = c.unchecked_transaction().unwrap();
        atomic(&c, || {
            c.execute("INSERT INTO t VALUES (2)", [])?;
            Ok(())
        })
        .unwrap();
        let _ = atomic(&c, || -> crate::error::AppResult<()> {
            c.execute("INSERT INTO t VALUES (3)", [])?;
            Err(crate::error::AppError::Invalid("збій".into()))
        });
        tx.commit().unwrap();
        let v: Vec<i64> = c
            .prepare("SELECT x FROM t")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(|x| x.unwrap())
            .collect();
        assert_eq!(v, vec![2]);
    }
}
