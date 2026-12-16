//! Daily report: Markdown filled from the chat and edited by the user. Each edit keeps the previous
//! version with its date; frequent autosaves are merged into one version per 5 minutes.

use crate::tr;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use super::attachments::Attachment;
use crate::error::{AppError, AppResult};

/// Edits closer to each other than this interval do not create separate versions.
pub const VERSION_COALESCE_MS: i64 = 5 * 60 * 1000;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub day: String,
    pub content: String,
    pub updated_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ReportVersion {
    pub id: i64,
    pub day: String,
    pub content: String,
    pub saved_at: i64,
}

pub fn get(conn: &Connection, day: &str) -> AppResult<Report> {
    super::validate_day(day)?;
    let r = conn
        .query_row(
            "SELECT content, updated_at FROM reports WHERE day = ?1",
            [day],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)),
        )
        .optional()?;
    Ok(match r {
        Some((content, at)) => Report {
            day: day.into(),
            content,
            updated_at: Some(at),
        },
        None => Report {
            day: day.into(),
            content: String::new(),
            updated_at: None,
        },
    })
}

/// Report line for a chat message: `- text`, following lines indented, attachments as `att:ID` links.
pub fn line_for_message(body: &str, attachments: &[Attachment]) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut first = true;
    for l in body.trim().lines() {
        lines.push(if first {
            format!("- {l}")
        } else {
            format!("  {l}")
        });
        first = false;
    }
    for a in attachments {
        let link = attachment_link(a);
        lines.push(if first {
            format!("- {link}")
        } else {
            format!("  {link}")
        });
        first = false;
    }
    lines.join("\n")
}

/// A Markdown reference to an attachment: image, link or file (`att:ID`).
pub fn attachment_link(a: &Attachment) -> String {
    match a.kind.as_str() {
        "image" => format!("![{}](att:{})", a.name, a.id),
        "link" => format!("[{}]({})", a.name, a.url.clone().unwrap_or_default()),
        _ => format!("[{}](att:{})", a.name, a.id),
    }
}

/// An entry's title changed in the chat or "Processes": update its lines in the report, but only where the user
/// has not edited them (the old text is still there). First look for the whole entry block, then only the first line.
pub fn replace_entry(
    conn: &Connection,
    day: &str,
    old_block: &str,
    new_block: &str,
    at: i64,
) -> AppResult<bool> {
    let cur = get(conn, day)?;
    let lines: Vec<&str> = cur.content.lines().collect();
    let old: Vec<&str> = old_block.lines().collect();
    let new: Vec<&str> = new_block.lines().collect();
    if old.is_empty() || new.is_empty() || old == new {
        return Ok(false);
    }
    let found = (0..lines.len())
        .find(|&i| lines[i..].starts_with(&old))
        .map(|i| (i, old.len(), new.clone()));
    // Fallback: only the entry's first line (`- …`) and only if the report has exactly one such line: with two
    // identical ones there is no telling which belongs to this entry.
    let found = found.or_else(|| {
        let hits: Vec<usize> = (0..lines.len()).filter(|&i| lines[i] == old[0]).collect();
        (old[0] != new[0] && old[0].starts_with("- ") && hits.len() == 1)
            .then(|| (hits[0], 1, vec![new[0]]))
    });
    let Some((i, n, with)) = found else {
        return Ok(false);
    };
    let mut out: Vec<&str> = lines[..i].to_vec();
    out.extend(with);
    out.extend(&lines[i + n..]);
    let mut content = out.join("\n");
    if cur.content.ends_with('\n') {
        content.push('\n');
    }
    conn.execute(
        "UPDATE reports SET content = ?2, updated_at = ?3 WHERE day = ?1",
        params![day, content, at],
    )?;
    Ok(true)
}

/// "Old line → new line" pairs the user changed in the report (the remaining lines matched via LCS).
/// Removed and added lines at the same spot are paired in order — only when their counts are equal: otherwise some
/// lines were removed or added, and in-order pairing would rename the wrong entry.
pub fn changed_lines(old: &str, new: &str) -> Vec<(String, String)> {
    let a: Vec<&str> = old.lines().collect();
    let b: Vec<&str> = new.lines().collect();
    let (n, m) = (a.len(), b.len());
    let mut l = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            l[i][j] = if a[i] == b[j] {
                l[i + 1][j + 1] + 1
            } else {
                l[i + 1][j].max(l[i][j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let (mut del, mut ins): (Vec<&str>, Vec<&str>) = (vec![], vec![]);
    let mut out = vec![];
    let mut flush = |del: &mut Vec<&str>, ins: &mut Vec<&str>| {
        if del.len() == ins.len() {
            out.extend(
                del.iter()
                    .zip(ins.iter())
                    .map(|(x, y)| (x.to_string(), y.to_string())),
            );
        }
        del.clear();
        ins.clear();
    };
    while i < n || j < m {
        if i < n && j < m && a[i] == b[j] {
            flush(&mut del, &mut ins);
            i += 1;
            j += 1;
        } else if j < m && (i == n || l[i][j + 1] >= l[i + 1][j]) {
            ins.push(b[j]);
            j += 1;
        } else {
            del.push(a[i]);
            i += 1;
        }
    }
    flush(&mut del, &mut ins);
    out
}

/// Appends a line to the end of the daily report (no version is created — it's not a user edit).
pub fn append(conn: &Connection, day: &str, line: &str, at: i64) -> AppResult<()> {
    if line.trim().is_empty() {
        return Ok(());
    }
    let cur = get(conn, day)?;
    let content = if cur.content.trim().is_empty() {
        line.to_string()
    } else {
        format!("{}\n{}", cur.content.trim_end(), line)
    };
    conn.execute(
        "INSERT INTO reports(day, content, updated_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(day) DO UPDATE SET content = excluded.content, updated_at = excluded.updated_at",
        params![day, content, at],
    )?;
    Ok(())
}

/// Saves a user edit. The previous content goes into version history (dated when it was saved)
/// if at least [`VERSION_COALESCE_MS`] has passed since the previous save: this way continuous
/// editing with autosave yields one version, not a hundred.
pub fn save(conn: &Connection, day: &str, content: &str, at: i64) -> AppResult<Report> {
    let cur = get(conn, day)?;
    if cur.content == content {
        return Ok(cur);
    }
    if let Some(prev_at) = cur.updated_at
        && at - prev_at >= VERSION_COALESCE_MS
        && !cur.content.trim().is_empty()
    {
        conn.execute(
            "INSERT INTO report_versions(day, content, saved_at) VALUES (?1, ?2, ?3)",
            params![day, cur.content, prev_at],
        )?;
    }
    conn.execute(
        "INSERT INTO reports(day, content, updated_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(day) DO UPDATE SET content = excluded.content, updated_at = excluded.updated_at",
        params![day, content, at],
    )?;
    get(conn, day)
}

pub fn versions(conn: &Connection, day: &str) -> AppResult<Vec<ReportVersion>> {
    let mut s = conn.prepare("SELECT id, day, content, saved_at FROM report_versions WHERE day = ?1 ORDER BY saved_at DESC")?;
    let v = s
        .query_map([day], |r| {
            Ok(ReportVersion {
                id: r.get(0)?,
                day: r.get(1)?,
                content: r.get(2)?,
                saved_at: r.get(3)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(v)
}

/// Restoring a version is an edit too: the current content goes into history.
pub fn restore(conn: &Connection, version_id: i64, at: i64) -> AppResult<Report> {
    let (day, content): (String, String) = conn
        .query_row(
            "SELECT day, content FROM report_versions WHERE id = ?1",
            [version_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .ok_or_else(|| AppError::NotFound(tr!(WhatReportVersion)))?;
    // The current content always goes into history, even if it was just edited.
    let cur = get(conn, &day)?;
    if !cur.content.trim().is_empty() && cur.content != content {
        let saved = cur.updated_at.unwrap_or(at);
        conn.execute(
            "INSERT INTO report_versions(day, content, saved_at) VALUES (?1, ?2, ?3)",
            params![day, cur.content, saved],
        )?;
    }
    conn.execute(
        "UPDATE reports SET content = ?2, updated_at = ?3 WHERE day = ?1",
        params![day, content, at],
    )?;
    get(conn, &day)
}

/// Days with a non-empty report in the range — for calendar marks.
pub fn days_with_content(conn: &Connection, from: &str, to: &str) -> AppResult<Vec<String>> {
    let mut s = conn.prepare(
        "SELECT day FROM reports WHERE day BETWEEN ?1 AND ?2 AND trim(content) <> '' ORDER BY day",
    )?;
    let v = s
        .query_map(params![from, to], |r| r.get(0))?
        .collect::<Result<Vec<String>, _>>()?;
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;
    const D: &str = "2026-11-30";

    #[test]
    fn line_for_message_indents_continuation_and_links_attachments() {
        let a = Attachment {
            id: "abc".into(),
            message_id: None,
            day: D.into(),
            name: "скрін.png".into(),
            mime: "image/png".into(),
            size: 1,
            kind: "image".into(),
            url: None,
            created_at: 0,
        };
        assert_eq!(
            line_for_message("Задача\nдеталь", &[a]),
            "- Задача\n  деталь\n  ![скрін.png](att:abc)"
        );
    }

    #[test]
    fn append_adds_lines_in_order() {
        let c = crate::db::open_memory_for_tests();
        append(&c, D, "- перша", 1).unwrap();
        append(&c, D, "- друга", 2).unwrap();
        assert_eq!(get(&c, D).unwrap().content, "- перша\n- друга");
        assert!(
            versions(&c, D).unwrap().is_empty(),
            "appending from the chat is not a user edit"
        );
    }

    #[test]
    fn edit_keeps_previous_version_with_date() {
        let c = crate::db::open_memory_for_tests();
        append(&c, D, "- було", 1_000).unwrap();
        save(&c, D, "- стало", 10 * 60_000).unwrap();
        let v = versions(&c, D).unwrap();
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].content, "- було");
        assert_eq!(get(&c, D).unwrap().content, "- стало");
    }

    #[test]
    fn frequent_autosaves_coalesce_into_one_version() {
        let c = crate::db::open_memory_for_tests();
        append(&c, D, "- v0", 0).unwrap();
        save(&c, D, "- v1", 10 * 60_000).unwrap();
        save(&c, D, "- v2", 11 * 60_000).unwrap();
        save(&c, D, "- v3", 12 * 60_000).unwrap();
        assert_eq!(versions(&c, D).unwrap().len(), 1);
        save(&c, D, "- v4", 30 * 60_000).unwrap();
        let v = versions(&c, D).unwrap();
        assert_eq!(v.len(), 2);
        assert_eq!(
            (v[0].content.as_str(), v[0].saved_at),
            ("- v3", 12 * 60_000),
            "a version carries the date it was saved"
        );
    }

    #[test]
    fn restore_brings_back_old_content_and_keeps_current_in_history() {
        let c = crate::db::open_memory_for_tests();
        append(&c, D, "- старе", 0).unwrap();
        save(&c, D, "- нове", 10 * 60_000).unwrap();
        let old = versions(&c, D).unwrap()[0].id;
        let r = restore(&c, old, 20 * 60_000).unwrap();
        assert_eq!(r.content, "- старе");
        assert!(
            versions(&c, D)
                .unwrap()
                .iter()
                .any(|v| v.content == "- нове")
        );
    }

    #[test]
    fn days_with_content_skips_empty_reports() {
        let c = crate::db::open_memory_for_tests();
        append(&c, "2026-11-02", "- x", 0).unwrap();
        append(&c, "2026-11-03", "- y", 0).unwrap();
        save(&c, "2026-11-03", "   ", 20 * 60_000).unwrap();
        assert_eq!(
            versions(&c, "2026-11-03").unwrap().len(),
            1,
            "deleted content stays in history"
        );
        assert_eq!(
            days_with_content(&c, "2026-11-01", "2026-11-30").unwrap(),
            vec!["2026-11-02"]
        );
    }

    #[test]
    fn invalid_day_is_rejected() {
        let c = crate::db::open_memory_for_tests();
        assert!(get(&c, "30.11.2026").is_err());
    }

    #[test]
    fn changed_lines_pairs_edited_lines_only() {
        let old = "- А\n- Б\n- В";
        assert_eq!(
            changed_lines(old, "- А\n- Б2\n- В"),
            vec![("- Б".to_string(), "- Б2".to_string())]
        );
        assert!(
            changed_lines(old, "- А\n- В").is_empty(),
            "a deletion is not a rename"
        );
        assert!(
            changed_lines(old, "- А\n- Б\n- Г\n- В").is_empty(),
            "an insertion is not a rename"
        );
    }

    // The fallback search uses only an unambiguous entry line.
    #[test]
    fn replace_entry_skips_ambiguous_first_line() {
        let c = crate::db::open_memory_for_tests();
        save(&c, "2026-11-30", "- Пошта\n- Пошта", 1).unwrap();
        assert!(
            !replace_entry(
                &c,
                "2026-11-30",
                "- Пошта\n  деталі",
                "- Пошта (вхідна)\n  деталі",
                2
            )
            .unwrap()
        );
        assert_eq!(get(&c, "2026-11-30").unwrap().content, "- Пошта\n- Пошта");
    }

    #[test]
    fn replace_entry_fallback_touches_only_entry_lines() {
        let c = crate::db::open_memory_for_tests();
        save(&c, "2026-11-30", "  - Пошта\n- Інше", 1).unwrap();
        assert!(!replace_entry(&c, "2026-11-30", "- Пошта\n  x", "- Нове\n  x", 2).unwrap());
    }

    #[test]
    fn unequal_hunk_is_not_treated_as_rename() {
        assert!(changed_lines("- А\n- Б", "- Б2").is_empty());
        assert_eq!(changed_lines("- А\n- Б", "- А2\n- Б2").len(), 2);
    }
}
