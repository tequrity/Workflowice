//! Gemini (the website) conversations from Google Takeout: "My Activity → Gemini Apps", as `MyActivity.json` or
//! `MyActivity.html` (folder and file names are translated in other languages, so the file is recognized by what is
//! in it). Takeout keeps single prompts with their answers, not conversations: they are put together by the
//! conversation link most entries carry (`gemini.google.com/app/<id>`), and entries without one by time (a pause of
//! [`GAP_MS`] or more starts a new conversation). Files lie next to the activity file.
//!
//! The result is a plain JSON value per conversation (`id`, `title`, `updated`, `turns[]` with `who`, `text`, `time`,
//! `files` = archive entry names), read by `chats` like the other services' records.

use std::collections::BTreeMap;

use serde_json::{Value, json};

/// Entries without a conversation link further apart than this are separate conversations.
pub const GAP_MS: i64 = 30 * 60 * 1000;

/// What a title starts with before the prompt, in the languages seen in real exports. Other languages: see
/// [`common_prefix`].
const PREFIXES: &[&str] = &[
    "Prompted: ",
    "Prompted ",
    "Live Prompt ",
    "Branched ",
    "Eingegebener Prompt: ",
    "Prompt eingegeben: ",
    "Prompt saisi : ",
    "Has enviado la petición ",
    "Prompt inserito: ",
    "Отправлен запрос ",
];

/// One prompt with its answer.
#[derive(Debug, Clone)]
struct Entry {
    prompt: String,
    answer: String,
    time: Option<i64>,
    link: Option<String>,
    /// Files the person attached, then files Gemini made (names as in the archive, without the folder).
    mine: Vec<String>,
    made: Vec<String>,
}

/// The conversation id in a link: `https://gemini.google.com/app/0a1b?target=agent` → `0a1b`.
fn app_id(url: &str) -> Option<String> {
    let rest = url.split("gemini.google.com/app/").nth(1)?;
    let id: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric())
        .collect();
    (!id.is_empty()).then_some(id)
}

/// The prefix most titles share, for languages not in [`PREFIXES`]: the longest run of 1–3 leading words found in at
/// least 60% of the titles of entries that have an answer.
fn common_prefix(titles: &[&str]) -> Option<String> {
    if titles.is_empty() {
        return None;
    }
    let mut best: Option<String> = None;
    for words in 1..=3 {
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for t in titles {
            let p: Vec<&str> = t.splitn(words + 1, ' ').collect();
            if p.len() > words {
                *counts
                    .entry(format!("{} ", p[..words].join(" ")))
                    .or_default() += 1;
            }
        }
        if let Some((p, n)) = counts.into_iter().max_by_key(|(_, n)| *n)
            && n * 10 >= titles.len() * 6
        {
            best = Some(p);
        }
    }
    best
}

fn strip_prefix(title: &str, common: Option<&str>) -> Option<String> {
    for p in PREFIXES {
        if let Some(rest) = title.strip_prefix(p) {
            return Some(rest.to_string());
        }
    }
    common
        .and_then(|c| title.strip_prefix(c))
        .map(str::to_string)
}

/// Text of an HTML fragment: paragraphs and line breaks become new lines, list items `- `, tags are dropped and
/// entities decoded.
pub fn html_text(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(lt) = rest.find('<') {
        out.push_str(&rest[..lt]);
        let Some(gt) = rest[lt..].find('>') else {
            rest = "";
            break;
        };
        let tag = rest[lt + 1..lt + gt].trim().to_ascii_lowercase();
        let name: String = tag
            .trim_start_matches('/')
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect();
        match name.as_str() {
            "br" => out.push('\n'),
            "p" | "div" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "pre" | "table" | "tr"
            | "ul" | "ol" => {
                if !out.ends_with("\n\n") {
                    out.push_str(if out.ends_with('\n') { "\n" } else { "\n\n" });
                }
            }
            "li" if !tag.starts_with('/') => out.push_str("\n- "),
            "td" | "th" if !tag.starts_with('/') => out.push_str(" | "),
            _ => {}
        }
        rest = &rest[lt + gt + 1..];
    }
    out.push_str(rest);
    let text = decode_entities(&out);
    let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    let mut s = lines.join("\n");
    while s.contains("\n\n\n") {
        s = s.replace("\n\n\n", "\n\n");
    }
    s.trim().to_string()
}

fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        let end = after.find(';').filter(|e| *e <= 10);
        let decoded = end.and_then(|e| {
            let ent = &after[..e];
            let c = match ent {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" | "emsp" | "ensp" | "thinsp" => Some(' '),
                _ => ent
                    .strip_prefix("#x")
                    .or_else(|| ent.strip_prefix("#X"))
                    .and_then(|h| u32::from_str_radix(h, 16).ok())
                    .or_else(|| ent.strip_prefix('#').and_then(|d| d.parse().ok()))
                    .and_then(char::from_u32)
                    .map(|c| if c == '\u{202f}' { ' ' } else { c }),
            }?;
            Some((c, e))
        });
        match decoded {
            Some((c, e)) => {
                out.push(c);
                rest = &after[e + 1..];
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

fn local_name(n: &str) -> Option<String> {
    let n = n.trim();
    (!n.is_empty() && !n.contains("://") && !n.contains('/')).then(|| n.to_string())
}

/// Entries of `MyActivity.json`: an array of activity records; `None` if this isn't Gemini's.
fn json_entries(v: &Value) -> Option<Vec<Entry>> {
    let all = v.as_array()?;
    let is_gemini = |e: &Value| {
        e.get("header")
            .and_then(Value::as_str)
            .is_some_and(|h| h.contains("Gemini"))
            || e.get("products")
                .and_then(Value::as_array)
                .is_some_and(|p| {
                    p.iter()
                        .any(|x| x.as_str().is_some_and(|s| s.contains("Gemini")))
                })
    };
    if !all.iter().any(is_gemini) {
        return None;
    }
    let answer_of = |e: &Value| -> String {
        e.get("safeHtmlItem")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|i| i.get("html").and_then(Value::as_str))
                    .map(html_text)
                    .collect::<Vec<_>>()
                    .join("\n\n")
            })
            .unwrap_or_default()
    };
    let titles: Vec<&str> = all
        .iter()
        .filter(|e| e.get("safeHtmlItem").is_some())
        .filter_map(|e| e.get("title").and_then(Value::as_str))
        .collect();
    let common = common_prefix(&titles);
    let mut out = vec![];
    for e in all.iter().filter(|e| is_gemini(e)) {
        let Some(title) = e.get("title").and_then(Value::as_str) else {
            continue;
        };
        let answer = answer_of(e);
        let mut files: Vec<String> = e
            .get("attachedFiles")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|f| f.as_str().and_then(local_name))
            .collect();
        if let Some(f) = e
            .get("imageFile")
            .and_then(Value::as_str)
            .and_then(local_name)
            && !files.contains(&f)
        {
            files.push(f);
        }
        // An upload is shown as a subtitle with the file's name as its link; other files are what Gemini made.
        let uploads: Vec<String> = e
            .get("subtitles")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|s| s.get("url").and_then(Value::as_str).and_then(local_name))
            .collect();
        let Some(prompt) = strip_prefix(title, common.as_deref()) else {
            continue; // feedback, canvas, "used Gemini": not a prompt
        };
        if prompt.trim().is_empty() && answer.is_empty() && files.is_empty() {
            continue;
        }
        let (mine, made): (Vec<String>, Vec<String>) =
            files.into_iter().partition(|f| uploads.contains(f));
        let link = e
            .get("details")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|d| {
                d.get("url")
                    .or_else(|| d.get("name"))
                    .and_then(Value::as_str)
            })
            .find_map(app_id);
        let time = e
            .get("time")
            .and_then(Value::as_str)
            .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok())
            .map(|d| d.timestamp_millis());
        out.push(Entry {
            prompt,
            answer,
            time,
            link,
            mine,
            made,
        });
    }
    Some(out)
}

/// Entries of `MyActivity.html`: `div.outer-cell` blocks; the body cell holds the prompt, a line with the time and the
/// answer; the caption holds the conversation link. The time is in the account's language, so only document order is
/// kept (newest first, as in the JSON).
fn html_entries(html: &str) -> Option<Vec<Entry>> {
    if !html.contains("outer-cell") || !html.contains("Gemini") {
        return None;
    }
    let cells: Vec<&str> = html.split("class=\"outer-cell").skip(1).collect();
    let bodies: Vec<(String, String, String)> = cells
        .iter()
        .filter_map(|c| {
            let body_at = c.find("mdl-typography--body-1")?;
            let body = &c[body_at..];
            let body = &body[body.find('>')? + 1..];
            let end = body.find("</div>").unwrap_or(body.len());
            let caption = c
                .find("mdl-typography--caption")
                .map(|i| &c[i..])
                .unwrap_or("");
            Some((body[..end].to_string(), caption.to_string(), c.to_string()))
        })
        .collect();
    // The header part is everything before the answer's first block; its first `<br>`-separated piece starts with
    // the prefix, its last piece is the time.
    let heads: Vec<String> = bodies
        .iter()
        .map(|(b, _, _)| {
            let cut = ["<p", "<div", "<ul", "<ol", "<pre", "<h", "<table"]
                .iter()
                .filter_map(|t| b.find(t))
                .min()
                .unwrap_or(b.len());
            b[..cut].to_string()
        })
        .collect();
    let firsts: Vec<String> = heads
        .iter()
        .map(|h| decode_entities(h.split("<br>").next().unwrap_or("")))
        .collect();
    let refs: Vec<&str> = firsts.iter().map(String::as_str).collect();
    let common = common_prefix(&refs);
    let mut out = vec![];
    for ((body, caption, cell), head) in bodies.iter().zip(&heads) {
        let pieces: Vec<String> = head
            .split("<br>")
            .map(html_text)
            .filter(|p| !p.is_empty())
            .collect();
        if pieces.len() < 2 {
            continue;
        }
        let joined = pieces[..pieces.len() - 1].join("\n");
        let Some(prompt) = strip_prefix(&decode_entities(&joined), common.as_deref()) else {
            continue;
        };
        let answer_html = &body[head.len()..];
        let files: Vec<String> = cell
            .split("href=\"")
            .skip(1)
            .filter_map(|s| s.split('"').next())
            .filter_map(local_name)
            .collect();
        let link = caption
            .split("href=\"")
            .skip(1)
            .filter_map(|s| s.split('"').next())
            .find_map(app_id)
            .or_else(|| {
                cell.split("href=\"")
                    .skip(1)
                    .filter_map(|s| s.split('"').next())
                    .find_map(app_id)
            });
        out.push(Entry {
            prompt,
            answer: html_text(answer_html.split("Attached ").next().unwrap_or(answer_html)),
            time: None,
            link,
            mine: files,
            made: vec![],
        });
    }
    Some(out)
}

/// Conversations from the activity file `text` that lies in folder `dir` of the archive (`""` at the top); `None` if
/// it isn't Gemini's activity.
pub fn conversations(text: &str, dir: &str, html: bool) -> Option<Vec<Value>> {
    let mut entries = if html {
        html_entries(text)?
    } else {
        json_entries(&serde_json::from_str(text).ok()?)?
    };
    // Oldest first; the files are newest first, and HTML has no times, so reversing keeps the order there too.
    entries.reverse();
    entries.sort_by_key(|e| e.time.unwrap_or(i64::MIN));
    let mut groups: Vec<(String, Vec<Entry>)> = vec![];
    let mut by_link: BTreeMap<String, usize> = BTreeMap::new();
    let mut last_loose: Option<(usize, Option<i64>)> = None;
    for e in entries {
        let slot = match &e.link {
            Some(l) => *by_link.entry(l.clone()).or_insert_with(|| {
                groups.push((l.clone(), vec![]));
                groups.len() - 1
            }),
            None => match last_loose {
                Some((i, Some(t))) if e.time.is_some_and(|now| now - t < GAP_MS) => i,
                _ => {
                    groups.push((format!("t{}-{}", e.time.unwrap_or(0), groups.len()), vec![]));
                    groups.len() - 1
                }
            },
        };
        if e.link.is_none() {
            last_loose = Some((slot, e.time));
        }
        groups[slot].1.push(e);
    }
    let at = |name: &str| {
        if dir.is_empty() {
            name.to_string()
        } else {
            format!("{dir}/{name}")
        }
    };
    Some(
        groups
            .into_iter()
            .map(|(id, es)| {
                let title = es.iter().map(|e| e.prompt.as_str()).find(|p| !p.trim().is_empty()).unwrap_or("");
                let updated = es.iter().filter_map(|e| e.time).max();
                let mut turns = vec![];
                for e in &es {
                    turns.push(json!({"who":"person","text":e.prompt,"time":e.time,
                        "files": e.mine.iter().map(|f| at(f)).collect::<Vec<_>>()}));
                    if !e.answer.is_empty() || !e.made.is_empty() {
                        turns.push(json!({"who":"agent","text":e.answer,"time":e.time,
                            "files": e.made.iter().map(|f| at(f)).collect::<Vec<_>>()}));
                    }
                }
                json!({"id": id, "title": super::short_title(title, 90), "updated": updated, "turns": turns})
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn html_becomes_readable_text() {
        assert_eq!(
            html_text(
                "<p>A hiking trail &amp;amp; two lakes.</p><ul><li>one</li><li>two</li></ul>"
            ),
            "A hiking trail &amp; two lakes.\n\n- one\n- two"
        );
        assert_eq!(html_text("a<br>b&#8239;c &lt;x&gt;"), "a\nb c <x>");
    }

    fn entry(title: &str, time: &str, link: Option<&str>, answer: &str) -> Value {
        let mut e = json!({"header":"Gemini Apps","title":title,"time":time,"products":["Gemini Apps"],
            "safeHtmlItem":[{"html":answer}]});
        if let Some(l) = link {
            e["details"] = json!([{"name": l, "url": format!("{l}?target=agent")}]);
        }
        e
    }

    #[test]
    fn prompts_are_grouped_by_conversation_link_and_by_time_without_one() {
        let a = "https://gemini.google.com/app/0a1b2c";
        let all = json!([
            entry(
                "Prompted and the CSS?",
                "2026-11-09T10:05:00Z",
                Some(a),
                "<p>Here</p>"
            ),
            entry(
                "Prompted Make a button",
                "2026-11-09T10:00:00Z",
                Some(a),
                "<p>Done</p>"
            ),
            entry("Prompted loose 2", "2026-11-09T12:10:00Z", None, "<p>x</p>"),
            entry("Prompted loose 1", "2026-11-09T12:00:00Z", None, "<p>y</p>"),
            entry(
                "Prompted much later",
                "2026-11-10T12:00:00Z",
                None,
                "<p>z</p>"
            ),
            json!({"header":"Gemini Apps","title":"Gave feedback: Good response","time":"2026-11-09T10:06:00Z"}),
        ]);
        let got =
            conversations(&all.to_string(), "Takeout/My Activity/Gemini Apps", false).unwrap();
        assert_eq!(got.len(), 3);
        assert_eq!(got[0]["id"], "0a1b2c");
        assert_eq!(got[0]["title"], "Make a button");
        let texts: Vec<&str> = got[0]["turns"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["text"].as_str().unwrap())
            .collect();
        assert_eq!(texts, ["Make a button", "Done", "and the CSS?", "Here"]);
        assert_eq!(
            got[1]["turns"].as_array().unwrap().len(),
            4,
            "two loose prompts 10 min apart: one conversation"
        );
    }

    #[test]
    fn a_translated_prefix_is_found_from_the_titles_themselves() {
        let all = json!([
            entry(
                "Надіслано запит Перший",
                "2026-11-09T10:00:00Z",
                None,
                "<p>1</p>"
            ),
            entry(
                "Надіслано запит Другий",
                "2026-11-09T10:01:00Z",
                None,
                "<p>2</p>"
            ),
            entry(
                "Надіслано запит Третій",
                "2026-11-09T10:02:00Z",
                None,
                "<p>3</p>"
            ),
        ]);
        let got = conversations(&all.to_string(), "", false).unwrap();
        assert_eq!(got[0]["turns"][0]["text"], "Перший");
    }

    #[test]
    fn uploads_go_with_the_prompt_and_made_files_with_the_answer() {
        let mut e = entry(
            "Prompted What is here?",
            "2026-11-09T10:00:00Z",
            None,
            "<p>Lakes</p>",
        );
        e["subtitles"] = json!([{"name":"trail.png","url":"trail-0123456789abcdef.png"}]);
        e["attachedFiles"] = json!(["trail-0123456789abcdef.png", "gen-1.png"]);
        let got = conversations(&json!([e]).to_string(), "G", false).unwrap();
        assert_eq!(
            got[0]["turns"][0]["files"],
            json!(["G/trail-0123456789abcdef.png"])
        );
        assert_eq!(got[0]["turns"][1]["files"], json!(["G/gen-1.png"]));
    }

    #[test]
    fn the_html_variant_gives_prompts_answers_and_links() {
        let cell = |prompt: &str, answer: &str, id: &str| {
            format!(
                r#"<div class="outer-cell mdl-cell mdl-cell--12-col mdl-shadow--2dp"><div class="mdl-grid"><div class="header-cell mdl-cell mdl-cell--12-col"><p class="mdl-typography--title">Gemini Apps<br></p></div><div class="content-cell mdl-cell mdl-cell--6-col mdl-typography--body-1">Prompted&nbsp;{prompt}<br>Nov 9, 2026, 9:15:42&#8239;PM PST<br><p>{answer}</p></div><div class="content-cell mdl-cell mdl-cell--6-col mdl-typography--body-1 mdl-typography--text-right"></div><div class="content-cell mdl-cell mdl-cell--12-col mdl-typography--caption"><b>Products:</b><br>&emsp;Gemini Apps<br><b>Details:</b><br>&emsp;<a href="https://gemini.google.com/app/{id}">x</a><br></div></div></div>"#
            )
        };
        let html = format!(
            "<html><head><title>My Activity History</title></head><body>{}{}</body></html>",
            cell("second", "B", "c1"),
            cell("first &amp; one", "A", "c1")
        );
        let got = conversations(&html, "", true).unwrap();
        assert_eq!(got.len(), 1);
        let texts: Vec<&str> = got[0]["turns"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["text"].as_str().unwrap())
            .collect();
        assert_eq!(texts, ["first & one", "A", "second", "B"]);
    }

    #[test]
    fn other_activity_is_not_taken_for_gemini() {
        assert!(
            conversations(
                &json!([{"header":"YouTube","title":"Watched x"}]).to_string(),
                "",
                false
            )
            .is_none()
        );
        assert!(conversations("<html>nothing</html>", "", true).is_none());
    }
}
