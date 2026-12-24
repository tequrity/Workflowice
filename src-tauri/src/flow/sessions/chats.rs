//! Conversations from a web chat's own data export: ChatGPT ("Settings → Data controls → Export data", a `.zip` with
//! `conversations.json` or, since 2026, `conversations-000.json`… and the conversation files), Claude.ai (its export
//! `.zip`, possibly holding one `.zip` per kind of data) and Gemini through Google Takeout (see `gemini`). One chosen
//! conversation becomes a [`Conversation`] with its pictures and sound, to be written as a pack.
//!
//! Neither format is documented by its service: every field is optional here, a record that can't be read is skipped,
//! and an archive with nothing readable is reported as such rather than half-imported.

use std::io::Read;
use std::path::Path;

use chrono::{DateTime, Local, TimeZone};
use serde::Serialize;
use serde_json::Value;

use crate::flow::transcripts::{Conversation, Media, Turn, Who};

/// Larger files in the archive are not loaded (a conversation file is never this big; a video might be).
const MAX_ENTRY: u64 = 512 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    ChatGpt,
    ClaudeAi,
    Gemini,
}

impl Source {
    pub fn name(self) -> &'static str {
        match self {
            Source::ChatGpt => "ChatGPT",
            Source::ClaudeAi => "Claude.ai",
            Source::Gemini => "Gemini",
        }
    }
}

/// One conversation of the archive, for the list to pick from.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Chat {
    pub id: String,
    pub title: String,
    /// Unix time, ms.
    pub updated: Option<i64>,
    pub messages: usize,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Listing {
    pub source: Source,
    pub chats: Vec<Chat>,
}

pub enum Error {
    /// Not a zip, or no `conversations.json` in it.
    NotAnExport,
    /// `conversations.json` is there, but nothing in it could be read.
    Unreadable,
    NotFound,
    Io(String),
}

type Zip = zip::ZipArchive<std::fs::File>;

fn open(path: &Path) -> Result<Zip, Error> {
    let f = std::fs::File::open(path).map_err(|e| Error::Io(e.to_string()))?;
    zip::ZipArchive::new(f).map_err(|_| Error::NotAnExport)
}

/// Names of the files in the archive (folders left out).
fn names(z: &Zip) -> Vec<String> {
    z.file_names()
        .flatten()
        .map(|n| n.into_owned())
        .filter(|n| !n.ends_with('/'))
        .collect()
}

fn entry(z: &mut Zip, name: &str) -> Option<Vec<u8>> {
    read_zip_entry(z, name)
}

fn read_zip_entry<R: Read + std::io::Seek>(
    z: &mut zip::ZipArchive<R>,
    name: &str,
) -> Option<Vec<u8>> {
    let mut e = z.by_name(name).ok()?;
    if e.size() > MAX_ENTRY {
        return None;
    }
    let mut buf = Vec::with_capacity(e.size() as usize);
    e.read_to_end(&mut buf).ok()?;
    Some(buf)
}

/// A conversations file: `conversations.json` or `conversations-000.json`…, not the ones of projects' pages and spaces.
fn is_conversations_file(name: &str) -> bool {
    let base = name.rsplit('/').next().unwrap_or(name);
    let numbered = base
        .strip_prefix("conversations-")
        .and_then(|r| r.strip_suffix(".json"))
        .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
    (base == "conversations.json" || numbered)
        && !name.contains("pages/")
        && !name.contains("spaces/")
}

/// The conversations of one JSON file: a bare array, or `{"conversations": [...]}`.
fn records(bytes: &[u8]) -> Option<Vec<Value>> {
    let v: Value = serde_json::from_slice(bytes).ok()?;
    match v {
        Value::Array(a) => Some(a),
        Value::Object(mut o) => match o.remove("conversations") {
            Some(Value::Array(a)) => Some(a),
            _ => None,
        },
        _ => None,
    }
}

/// The archive's conversations and which service made it. Gemini's activity is looked for first (its folder may
/// hold other JSON), then the conversations files at the shallowest folder they are in, then zips inside the zip.
fn conversations(z: &mut Zip) -> Result<(Source, Vec<Value>), Error> {
    let all_names = names(z);
    if let Some(found) = gemini_activity(z, &all_names) {
        return Ok((Source::Gemini, found));
    }
    let mut files: Vec<&String> = all_names
        .iter()
        .filter(|n| is_conversations_file(n))
        .collect();
    let depth = files.iter().map(|n| n.matches('/').count()).min();
    files.retain(|n| Some(n.matches('/').count()) == depth);
    files.sort();
    let mut all = vec![];
    let mut seen_any = !files.is_empty();
    for f in files {
        let bytes = entry(z, f).ok_or(Error::Unreadable)?;
        all.extend(records(&bytes).ok_or(Error::Unreadable)?);
    }
    if !seen_any {
        // Claude.ai: one zip per kind of data (`conversations-000.zip`…) inside the download.
        for inner in all_names.iter().filter(|n| n.ends_with(".zip")) {
            let Some(bytes) = entry(z, inner) else {
                continue;
            };
            let Ok(mut iz) = zip::ZipArchive::new(std::io::Cursor::new(bytes)) else {
                continue;
            };
            let inner_names: Vec<String> =
                iz.file_names().flatten().map(|n| n.into_owned()).collect();
            for n in inner_names.iter().filter(|n| is_conversations_file(n)) {
                seen_any = true;
                if let Some(r) = read_zip_entry(&mut iz, n).and_then(|b| records(&b)) {
                    all.extend(r);
                }
            }
        }
    }
    if !seen_any {
        return Err(Error::NotAnExport);
    }
    let source = if all.iter().any(|c| c.get("mapping").is_some()) {
        Source::ChatGpt
    } else if all.iter().any(|c| c.get("chat_messages").is_some()) {
        Source::ClaudeAi
    } else {
        return Err(Error::Unreadable);
    };
    Ok((source, all))
}

/// Gemini's activity file anywhere in the archive (its name is translated): the first JSON or HTML file in a folder
/// whose name mentions Gemini (or Bard) that reads as Gemini activity.
fn gemini_activity(z: &mut Zip, names: &[String]) -> Option<Vec<Value>> {
    let candidates: Vec<&String> = names
        .iter()
        .filter(|n| {
            let (dir, base) = n.rsplit_once('/').unwrap_or(("", n));
            (dir.contains("Gemini") || dir.contains("Bard"))
                && !base.starts_with(|c: char| c.is_ascii_digit())
                && (base.ends_with(".json") || base.ends_with(".html"))
        })
        .collect();
    for n in candidates {
        let Some(bytes) = entry(z, n) else { continue };
        let text = String::from_utf8_lossy(&bytes);
        let dir = n.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
        if let Some(c) = super::gemini::conversations(&text, dir, n.ends_with(".html")) {
            return Some(c);
        }
    }
    None
}

fn secs(v: Option<&Value>) -> Option<DateTime<Local>> {
    let s = v?.as_f64()?;
    Local.timestamp_millis_opt((s * 1000.0) as i64).single()
}

fn iso(v: Option<&Value>) -> Option<DateTime<Local>> {
    DateTime::parse_from_rfc3339(v?.as_str()?)
        .ok()
        .map(|d| d.with_timezone(&Local))
}

fn str_of<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

/// Id of a conversation in either format.
fn id_of(source: Source, c: &Value) -> String {
    match source {
        Source::ChatGpt => c
            .get("conversation_id")
            .or_else(|| c.get("id"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        Source::ClaudeAi => str_of(c, "uuid").to_string(),
        Source::Gemini => str_of(c, "id").to_string(),
    }
}

/// MIME type from a file's first bytes: ChatGPT names many of its files `.dat`, and Takeout sometimes gives a wrong
/// extension.
fn sniff(bytes: &[u8]) -> Option<&'static str> {
    let at = |i: usize, sig: &[u8]| bytes.get(i..i + sig.len()) == Some(sig);
    Some(if at(0, b"\x89PNG") {
        "image/png"
    } else if at(0, b"\xFF\xD8\xFF") {
        "image/jpeg"
    } else if at(0, b"GIF8") {
        "image/gif"
    } else if at(0, b"RIFF") && at(8, b"WEBP") {
        "image/webp"
    } else if at(0, b"RIFF") && at(8, b"WAVE") {
        "audio/wav"
    } else if at(0, b"OggS") {
        "audio/ogg"
    } else if at(0, b"ID3") || at(0, b"\xFF\xFB") || at(0, b"\xFF\xF3") {
        "audio/mpeg"
    } else if at(0, b"%PDF") {
        "application/pdf"
    } else if at(0, b"\x1A\x45\xDF\xA3") {
        "video/webm"
    } else if at(4, b"ftyp") {
        if at(8, b"M4A") {
            "audio/mp4"
        } else {
            "video/mp4"
        }
    } else {
        return None;
    })
}

/// A file of the archive as conversation media: type from its content, or from its name.
fn media_file(z: &mut Zip, name: &str) -> Option<Media> {
    let bytes = entry(z, name)?;
    let mime = sniff(&bytes)
        .map(str::to_string)
        .unwrap_or_else(|| mime_of(name));
    Some(Media { mime, bytes })
}

/// The messages of a ChatGPT conversation in order: from the shown branch's last message (`current_node`) back up
/// through `parent` (edits and regenerations leave other branches; the user saw this one).
fn chatgpt_path(c: &Value) -> Vec<&Value> {
    let Some(map) = c.get("mapping").and_then(Value::as_object) else {
        return vec![];
    };
    let mut node = c
        .get("current_node")
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| {
            // Without `current_node`: the last message that has no children.
            map.iter()
                .filter(|(_, n)| {
                    n.get("children")
                        .and_then(Value::as_array)
                        .is_none_or(|a| a.is_empty())
                })
                .max_by(|a, b| {
                    let t = |n: &Value| {
                        n.pointer("/message/create_time")
                            .and_then(Value::as_f64)
                            .unwrap_or(0.0)
                    };
                    t(a.1).total_cmp(&t(b.1))
                })
                .map(|(k, _)| k.clone())
        });
    let mut out = vec![];
    let mut guard = 0;
    while let Some(id) = node {
        guard += 1;
        let Some(n) = map.get(&id) else { break };
        if guard > map.len() + 1 {
            break; // a loop in a broken file
        }
        if let Some(m) = n.get("message").filter(|m| !m.is_null()) {
            out.push(m);
        }
        node = n.get("parent").and_then(Value::as_str).map(str::to_string);
    }
    out.reverse();
    out
}

/// File id inside a ChatGPT asset pointer: `file-service://file-AbC` → `file-AbC`, `sediment://file_00ab` → `file_00ab`.
fn asset_id(pointer: &str) -> Option<&str> {
    let id = pointer.rsplit("://").next()?;
    (!id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
    .then_some(id)
}

fn mime_of(name: &str) -> String {
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "pdf" => "application/pdf",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" | "oga" => "audio/ogg",
        "m4a" => "audio/mp4",
        "webm" => "video/webm",
        "mp4" => "video/mp4",
        _ => "application/octet-stream",
    }
    .to_string()
}

/// The archive entry of a file id: its name starts with the id followed by `-`, `.` or nothing
/// (`file-AbC-photo.png`, `file-AbC.webp`, `<folder>/file_00ab-1f2e.wav`).
fn asset_entry<'a>(names: &'a [String], id: &str) -> Option<&'a String> {
    names.iter().find(|n| {
        let base = n.rsplit('/').next().unwrap_or(n);
        base.strip_prefix(id)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(['-', '.']))
    })
}

/// A ChatGPT message's text and file ids. Parts may be text, pictures, sound, or a voice-mode record holding both.
fn chatgpt_parts(m: &Value, text: &mut Vec<String>, files: &mut Vec<String>) {
    let content = m.get("content");
    let kind = content.map(|c| str_of(c, "content_type")).unwrap_or("");
    if !matches!(kind, "text" | "multimodal_text") {
        return; // code runs, tool output, hidden context, reasoning: not part of what was said
    }
    let Some(parts) = content
        .and_then(|c| c.get("parts"))
        .and_then(Value::as_array)
    else {
        return;
    };
    let mut pointer = |p: &Value| {
        if let Some(id) = p
            .get("asset_pointer")
            .and_then(Value::as_str)
            .and_then(asset_id)
        {
            files.push(id.to_string());
        }
    };
    for p in parts {
        match p {
            Value::String(s) if !s.trim().is_empty() => text.push(s.clone()),
            Value::Object(_) => match str_of(p, "content_type") {
                "audio_transcription" => {
                    let t = str_of(p, "text");
                    if !t.trim().is_empty() {
                        text.push(t.to_string());
                    }
                }
                "real_time_user_audio_video_asset_pointer" => {
                    for k in ["audio_asset_pointer", "video_container_asset_pointer"] {
                        if let Some(inner) = p.get(k) {
                            pointer(inner);
                        }
                    }
                    if let Some(frames) = p.get("frames_asset_pointers").and_then(Value::as_array) {
                        frames.iter().for_each(&mut pointer);
                    }
                }
                _ => pointer(p),
            },
            _ => {}
        }
    }
}

fn chatgpt(z: &mut Zip, c: &Value) -> Conversation {
    let names = names(z);
    let mut turns: Vec<Turn> = vec![];
    for m in chatgpt_path(c) {
        if m.pointer("/metadata/is_visually_hidden_from_conversation")
            .and_then(Value::as_bool)
            == Some(true)
        {
            continue;
        }
        let role = m
            .pointer("/author/role")
            .and_then(Value::as_str)
            .unwrap_or("");
        let who = match role {
            "user" => Who::Person,
            // A picture a tool made (image generation) is the assistant's answer too.
            "assistant" | "tool" => Who::Agent,
            _ => continue,
        };
        let mut text = vec![];
        let mut ids = vec![];
        chatgpt_parts(m, &mut text, &mut ids);
        if role == "tool" {
            text.clear(); // tool chatter; only its pictures are shown
        }
        let media: Vec<Media> = ids
            .iter()
            .filter_map(|id| {
                let name = asset_entry(&names, id)?.clone();
                media_file(z, &name)
            })
            .collect();
        let text = text.join("\n\n").trim().to_string();
        if text.is_empty() && media.is_empty() {
            continue;
        }
        let at = secs(m.get("create_time"));
        match turns.last_mut() {
            Some(last) if last.who == who && who == Who::Agent => {
                if !text.is_empty() {
                    if !last.text.is_empty() {
                        last.text.push_str("\n\n");
                    }
                    last.text.push_str(&text);
                }
                last.media.extend(media);
            }
            _ => turns.push(Turn {
                who,
                at,
                text,
                actions: vec![],
                media,
            }),
        }
    }
    Conversation {
        session: id_of(Source::ChatGpt, c),
        started: secs(c.get("create_time")),
        turns,
    }
}

/// The messages of a Claude.ai conversation in order. Edits and regenerations make a tree through
/// `parent_message_uuid`; the branch shown is the one ending at `current_leaf_message_uuid`, or at the last message.
/// Without parent links (older exports) the messages are already in order.
fn claude_ai_path(c: &Value) -> Vec<&Value> {
    let all: Vec<&Value> = c
        .get("chat_messages")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .collect();
    if !all
        .iter()
        .any(|m| !str_of(m, "parent_message_uuid").is_empty())
    {
        return all;
    }
    let by_id: std::collections::HashMap<&str, &Value> =
        all.iter().map(|m| (str_of(m, "uuid"), *m)).collect();
    let leaf = c
        .get("current_leaf_message_uuid")
        .and_then(Value::as_str)
        .and_then(|id| by_id.get(id).copied())
        .or_else(|| all.last().copied());
    let mut out = vec![];
    let mut node = leaf;
    while let Some(m) = node {
        if out.len() > all.len() {
            break; // a loop in a broken file
        }
        out.push(m);
        node = by_id.get(str_of(m, "parent_message_uuid")).copied();
    }
    out.reverse();
    out
}

/// Claude.ai: messages with text; attached documents come with their extracted text (added under the message),
/// pictures only as names (the export has no picture files).
fn claude_ai(c: &Value) -> Conversation {
    let mut turns = vec![];
    for m in claude_ai_path(c) {
        let who = match str_of(m, "sender") {
            "human" => Who::Person,
            "assistant" => Who::Agent,
            _ => continue,
        };
        let mut text: Vec<String> = m
            .get("content")
            .and_then(Value::as_array)
            .map(|blocks| {
                blocks
                    .iter()
                    .filter(|b| matches!(str_of(b, "type"), "text" | "voice_note"))
                    .map(|b| str_of(b, "text").to_string())
                    .filter(|t| !t.trim().is_empty())
                    .collect()
            })
            .unwrap_or_default();
        if text.is_empty() && !str_of(m, "text").trim().is_empty() {
            text.push(str_of(m, "text").to_string());
        }
        for a in m
            .get("attachments")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let body = str_of(a, "extracted_content");
            if !body.trim().is_empty() {
                text.push(format!(
                    "📎 {}\n\n```\n{}\n```",
                    str_of(a, "file_name"),
                    body.trim_end()
                ));
            }
        }
        for f in m
            .get("files")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let n = str_of(f, "file_name");
            if !n.is_empty() {
                text.push(format!("📎 {n}"));
            }
        }
        let text = text.join("\n\n").trim().to_string();
        if text.is_empty() {
            continue;
        }
        turns.push(Turn {
            who,
            at: iso(m.get("created_at")),
            text,
            actions: vec![],
            media: vec![],
        });
    }
    Conversation {
        session: id_of(Source::ClaudeAi, c),
        started: iso(c.get("created_at")),
        turns,
    }
}

/// Gemini: the turns `gemini` put together, with their files from the archive (a file Takeout named with the wrong
/// extension is found by its name without one).
fn gemini(z: &mut Zip, c: &Value) -> Conversation {
    let names = names(z);
    let find = |want: &str| -> Option<String> {
        if names.iter().any(|n| n == want) {
            return Some(want.to_string());
        }
        let stem = want.rsplit_once('.').map(|(s, _)| s).unwrap_or(want);
        names
            .iter()
            .find(|n| n.rsplit_once('.').is_some_and(|(s, _)| s == stem))
            .cloned()
    };
    let mut turns = vec![];
    for t in c
        .get("turns")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let who = if str_of(t, "who") == "person" {
            Who::Person
        } else {
            Who::Agent
        };
        let media: Vec<Media> = t
            .get("files")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter_map(&find)
            .filter_map(|f| media_file(z, &f))
            .collect();
        let text = str_of(t, "text").trim().to_string();
        if text.is_empty() && media.is_empty() {
            continue;
        }
        let at = t
            .get("time")
            .and_then(Value::as_i64)
            .and_then(|ms| Local.timestamp_millis_opt(ms).single());
        turns.push(Turn {
            who,
            at,
            text,
            actions: vec![],
            media,
        });
    }
    Conversation {
        session: id_of(Source::Gemini, c),
        started: turns.first().and_then(|t| t.at),
        turns,
    }
}

fn title_of(source: Source, c: &Value) -> String {
    let t = match source {
        Source::ChatGpt | Source::Gemini => str_of(c, "title"),
        Source::ClaudeAi => str_of(c, "name"),
    };
    super::short_title(t, 90)
}

fn count(source: Source, c: &Value) -> usize {
    match source {
        Source::ChatGpt => chatgpt_path(c)
            .iter()
            .filter(|m| {
                matches!(
                    m.pointer("/author/role").and_then(Value::as_str),
                    Some("user" | "assistant")
                )
            })
            .count(),
        Source::ClaudeAi => claude_ai_path(c).len(),
        Source::Gemini => c.get("turns").and_then(Value::as_array).map_or(0, Vec::len),
    }
}

/// The conversations of an export archive, the most recently updated first.
pub fn list(path: &Path) -> Result<Listing, Error> {
    let mut z = open(path)?;
    let (source, all) = conversations(&mut z)?;
    let mut chats: Vec<Chat> = all
        .iter()
        .filter_map(|c| {
            let id = id_of(source, c);
            if id.is_empty() {
                return None;
            }
            let updated = match source {
                Source::ChatGpt => secs(c.get("update_time")).or(secs(c.get("create_time"))),
                Source::ClaudeAi => iso(c.get("updated_at")).or(iso(c.get("created_at"))),
                Source::Gemini => c
                    .get("updated")
                    .and_then(Value::as_i64)
                    .and_then(|ms| Local.timestamp_millis_opt(ms).single()),
            };
            let messages = count(source, c);
            (messages > 0).then(|| Chat {
                id,
                title: title_of(source, c),
                updated: updated.map(|d| d.timestamp_millis()),
                messages,
            })
        })
        .collect();
    if chats.is_empty() {
        return Err(Error::Unreadable);
    }
    chats.sort_by_key(|s| std::cmp::Reverse(s.updated));
    Ok(Listing { source, chats })
}

/// One conversation of the archive with its files, and its title.
pub fn conversation(path: &Path, id: &str) -> Result<(Source, String, Conversation), Error> {
    let mut z = open(path)?;
    let (source, all) = conversations(&mut z)?;
    let c = all
        .iter()
        .find(|c| id_of(source, c) == id)
        .ok_or(Error::NotFound)?;
    let conv = match source {
        Source::ChatGpt => chatgpt(&mut z, c),
        Source::ClaudeAi => claude_ai(c),
        Source::Gemini => gemini(&mut z, c),
    };
    if conv.turns.is_empty() {
        return Err(Error::Unreadable);
    }
    Ok((source, title_of(source, c), conv))
}
