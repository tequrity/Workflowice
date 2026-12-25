//! What two devices say to each other in remote Flow: a closed set of operations, answers and events. Compiled on every
//! platform. Anything outside the set — an unknown operation, an extra field, another version — is refused as a whole.
//!
//! A message is one version byte and JSON. Channels are named only by their permanent `uid`, paths are relative to the
//! projects folder with `/` between names, and no answer carries a full path of the computer where that can be avoided.
//! Every operation names the level it needs in [`Op::needs`], a match without a wildcard: a new one doesn't compile
//! until somebody decides.

use std::collections::BTreeMap;
use std::net::SocketAddr;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use crate::store::remote::Level;

/// Both sides must speak the same one. Raised with every change of the types below.
pub const VERSION: u8 = 1;

/// What a text part of a long answer takes at most as JSON; an answer may take 1 MiB in all.
pub const PART: usize = 512 << 10;
pub const MAX_MESSAGE: usize = 100 << 10;
pub const MAX_NAME: usize = 200;
const MAX_PATH: usize = 4096;
const MAX_ID: usize = 200;
pub const MAX_FILES: usize = 20;
const MAX_ORDER: usize = 1000;
const MAX_QUERY: usize = 500;

/// What a device must have for an operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Need {
    /// Only an admitted device, confirmed or not.
    Session,
    View,
    Control,
}

/// How a started channel begins its conversation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum From {
    /// The latest conversation in the folder.
    Continue {},
    New {},
    Session {
        id: String,
    },
}

/// Answer to a question of the own agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Verdict {
    Allow,
    AllowAll,
    Deny,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Op {
    // The session itself.
    /// What this device may do now, and whether the person has to confirm their presence first.
    Status {},
    /// A fresh number to sign (see [`super::confirm`]).
    Challenge {},
    /// The signature, Base64 (DER).
    Confirm {
        signature: String,
    },

    // Looking.
    Channels {},
    /// What a new channel can run.
    Agents {},
    Sessions {
        channel: String,
    },
    Feed {
        channel: String,
        session: Option<String>,
        stamp: Option<String>,
        have: u32,
        before: Option<u32>,
    },
    /// A picture of the chat, in parts.
    FeedImage {
        channel: String,
        session: String,
        reference: String,
        offset: u64,
    },
    /// The agent's screen as text.
    Screen {
        channel: String,
    },
    Files {
        path: String,
    },
    /// A text file, in parts.
    ReadFile {
        path: String,
        offset: u64,
    },
    Git {
        path: String,
        /// Also ask the servers, up to 10 s.
        remotes: bool,
    },
    /// What changed in the channel's folder; the patch comes in parts.
    Diff {
        channel: String,
        offset: u64,
    },
    Usage {
        channel: String,
        days: u32,
    },
    Search {
        query: String,
    },
    /// A conversation found by a search, `id` from its answer.
    Conversation {
        id: String,
        from: u32,
    },
    OwnConversations {
        channel: String,
    },
    OwnHistory {
        channel: String,
        conversation: String,
        from: u32,
    },
    /// Turns of the own agent running now, and its open questions.
    OwnBusy {},

    // Acting.
    /// A channel with an agent from [`Op::Agents`], or a plain terminal (no agent).
    CreateChannel {
        name: String,
        agent: Option<String>,
        folder: String,
    },
    RenameChannel {
        channel: String,
        name: String,
    },
    ReorderChannels {
        channels: Vec<String>,
    },
    DeleteChannel {
        channel: String,
    },
    Start {
        channel: String,
        cols: u16,
        rows: u16,
        from: From,
        /// Stop what runs there first.
        restart: bool,
    },
    Stop {
        channel: String,
    },
    /// Ask the agent to compact its conversation.
    Compact {
        channel: String,
    },
    /// Refused while the agent asks a question.
    SendMessage {
        channel: String,
        text: String,
        /// Files uploaded into this channel, by the names the uploads returned.
        files: Vec<String>,
    },
    /// The same files typed into the terminal, without Enter.
    PasteFiles {
        channel: String,
        files: Vec<String>,
    },
    /// `screen` is the hash of the screen the person answers.
    PressKey {
        channel: String,
        key: String,
        screen: String,
    },
    /// Ctrl+C or Esc, whatever the screen shows.
    Interrupt {
        channel: String,
        hard: bool,
    },
    MakeFolder {
        path: String,
        name: String,
    },
    NewNote {
        path: String,
        name: String,
    },
    RenameFile {
        path: String,
        name: String,
    },
    TrashFile {
        path: String,
    },
    /// Text for the own agent; an empty one only begins a conversation.
    OwnSend {
        channel: String,
        conversation: Option<String>,
        text: String,
    },
    OwnAnswer {
        channel: String,
        ask: u64,
        verdict: Verdict,
    },
    OwnStop {
        channel: String,
    },
}

impl Op {
    pub fn needs(&self) -> Need {
        match self {
            Op::Status {} | Op::Challenge {} | Op::Confirm { .. } => Need::Session,
            Op::Channels {}
            | Op::Agents {}
            | Op::Sessions { .. }
            | Op::Feed { .. }
            | Op::FeedImage { .. }
            | Op::Screen { .. }
            | Op::Files { .. }
            | Op::ReadFile { .. }
            | Op::Git { .. }
            | Op::Diff { .. }
            | Op::Usage { .. }
            | Op::Search { .. }
            | Op::Conversation { .. }
            | Op::OwnConversations { .. }
            | Op::OwnHistory { .. }
            | Op::OwnBusy {} => Need::View,
            Op::CreateChannel { .. }
            | Op::RenameChannel { .. }
            | Op::ReorderChannels { .. }
            | Op::DeleteChannel { .. }
            | Op::Start { .. }
            | Op::Stop { .. }
            | Op::Compact { .. }
            | Op::SendMessage { .. }
            | Op::PasteFiles { .. }
            | Op::PressKey { .. }
            | Op::Interrupt { .. }
            | Op::MakeFolder { .. }
            | Op::NewNote { .. }
            | Op::RenameFile { .. }
            | Op::TrashFile { .. }
            | Op::OwnSend { .. }
            | Op::OwnAnswer { .. }
            | Op::OwnStop { .. } => Need::Control,
        }
    }

    /// Whether only a person does this, never a page by itself: it puts off the next confirmation. A view-level device
    /// that merely stays open has to confirm again.
    pub fn by_person(&self) -> bool {
        match self {
            Op::Files { .. }
            | Op::ReadFile { .. }
            | Op::Search { .. }
            | Op::Conversation { .. } => true,
            Op::Status {}
            | Op::Challenge {}
            | Op::Confirm { .. }
            | Op::Channels {}
            | Op::Agents {}
            | Op::Sessions { .. }
            | Op::Feed { .. }
            | Op::FeedImage { .. }
            | Op::Screen { .. }
            | Op::Git { .. }
            | Op::Diff { .. }
            | Op::Usage { .. }
            | Op::OwnConversations { .. }
            | Op::OwnHistory { .. }
            | Op::OwnBusy {} => false,
            Op::CreateChannel { .. }
            | Op::RenameChannel { .. }
            | Op::ReorderChannels { .. }
            | Op::DeleteChannel { .. }
            | Op::Start { .. }
            | Op::Stop { .. }
            | Op::Compact { .. }
            | Op::SendMessage { .. }
            | Op::PasteFiles { .. }
            | Op::PressKey { .. }
            | Op::Interrupt { .. }
            | Op::MakeFolder { .. }
            | Op::NewNote { .. }
            | Op::RenameFile { .. }
            | Op::TrashFile { .. }
            | Op::OwnSend { .. }
            | Op::OwnAnswer { .. }
            | Op::OwnStop { .. } => true,
        }
    }

    /// Whether every field has a sensible size and form.
    fn is_sane(&self) -> bool {
        match self {
            Op::Status {} | Op::Challenge {} | Op::Channels {} | Op::Agents {} | Op::OwnBusy {} => {
                true
            }
            Op::Confirm { signature } => signature.len() <= 200,
            Op::Sessions { channel }
            | Op::Screen { channel }
            | Op::Diff { channel, .. }
            | Op::Usage { channel, .. }
            | Op::OwnConversations { channel }
            | Op::DeleteChannel { channel }
            | Op::Stop { channel }
            | Op::Compact { channel }
            | Op::Interrupt { channel, .. }
            | Op::OwnAnswer { channel, .. }
            | Op::OwnStop { channel } => is_id(channel),
            Op::Feed {
                channel,
                session,
                stamp,
                ..
            } => {
                is_id(channel)
                    && session.as_deref().is_none_or(is_id)
                    && stamp.as_ref().is_none_or(|s| s.len() <= MAX_ID)
            }
            Op::FeedImage {
                channel,
                session,
                reference,
                ..
            } => is_id(channel) && is_id(session) && reference.len() <= MAX_ID,
            Op::Files { path }
            | Op::ReadFile { path, .. }
            | Op::Git { path, .. }
            | Op::TrashFile { path } => path.len() <= MAX_PATH,
            Op::Search { query } => query.len() <= MAX_QUERY,
            Op::Conversation { id, .. } => is_id(id),
            Op::OwnHistory {
                channel,
                conversation,
                ..
            } => is_id(channel) && is_id(conversation),
            Op::CreateChannel {
                name,
                agent,
                folder,
            } => is_name(name) && agent.as_deref().is_none_or(is_id) && folder.len() <= MAX_PATH,
            Op::RenameChannel { channel, name } => is_id(channel) && is_name(name),
            Op::ReorderChannels { channels } => {
                channels.len() <= MAX_ORDER && channels.iter().all(|c| is_id(c))
            }
            Op::Start { channel, from, .. } => {
                is_id(channel)
                    && match from {
                        From::Continue {} | From::New {} => true,
                        From::Session { id } => is_id(id),
                    }
            }
            Op::SendMessage {
                channel,
                text,
                files,
            } => is_id(channel) && text.len() <= MAX_MESSAGE && are_files(files),
            Op::PasteFiles { channel, files } => is_id(channel) && are_files(files),
            Op::PressKey {
                channel,
                key,
                screen,
            } => is_id(channel) && key.len() <= 16 && screen.len() <= 64,
            Op::MakeFolder { path, name }
            | Op::NewNote { path, name }
            | Op::RenameFile { path, name } => path.len() <= MAX_PATH && is_name(name),
            Op::OwnSend {
                channel,
                conversation,
                text,
            } => {
                is_id(channel)
                    && conversation.as_deref().is_none_or(is_id)
                    && text.len() <= MAX_MESSAGE
            }
        }
    }
}

fn is_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= MAX_ID
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

fn is_name(s: &str) -> bool {
    !s.trim().is_empty() && s.len() <= MAX_NAME && !s.chars().any(char::is_control)
}

fn are_files(f: &[String]) -> bool {
    f.len() <= MAX_FILES && f.iter().all(|f| is_id(f))
}

/// The first frame of a terminal stream. Needs [`Need::View`]; every piece of input needs [`Need::Control`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Attach {
    pub channel: String,
    /// What the viewer already has.
    pub seen: Option<Seen>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Seen {
    pub epoch: u64,
    pub end: u64,
}

/// The first frame of an event stream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Watch {}

/// The first frame of an upload. Needs [`Need::Control`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Upload {
    /// A file for the channel's agent.
    Channel { channel: String, name: String },
    /// New text of a file; `hash` of the text the person edited, so another change isn't lost.
    Text { path: String, hash: String },
}

/// Terminal frames: the first byte says what the rest is.
pub mod term {
    /// To the computer: typed bytes; or columns and rows (2 bytes each, little-endian).
    pub const INPUT: u8 = 0;
    pub const RESIZE: u8 = 1;
    /// What the terminal itself answers to a program that asks it something. Nobody typed it, so it doesn't prolong
    /// the person's confirmation.
    pub const REPLY: u8 = 2;
    /// From the computer. The screen: how long it is (4 bytes, little-endian), its header (see
    /// `flow::pty::HEADER_BYTES`) and the first bytes; the rest comes as output.
    pub const SCREEN: u8 = 0;
    pub const OUTPUT: u8 = 1;
    /// Columns and rows.
    pub const SIZE: u8 = 2;
    /// Input wasn't taken: the device may only watch.
    pub const REFUSED: u8 = 3;
    /// The channel was closed or started again.
    pub const END: u8 = 4;
    /// Only to the page, from its own app. No connection: it is being restored.
    pub const WAITING: u8 = 5;
    /// The person has to confirm their presence; then the terminal goes on by itself.
    pub const CONFIRM: u8 = 6;
    /// The computer ended the session: nothing more will come.
    pub const CLOSED: u8 = 7;

    pub fn size(cols: u16, rows: u16) -> [u8; 4] {
        let (c, r) = (cols.to_le_bytes(), rows.to_le_bytes());
        [c[0], c[1], r[0], r[1]]
    }

    pub fn parse_size(b: &[u8]) -> Option<(u16, u16)> {
        let [a, b, c, d] = *<&[u8; 4]>::try_from(b).ok()?;
        Some((u16::from_le_bytes([a, b]), u16::from_le_bytes([c, d])))
    }
}

// ── Answers ─────────────────────────────────────────────────────────────────

/// Declares an answer type with the attributes all of them share.
macro_rules! answers {
    ($($(#[$m:meta])* $name:ident { $($(#[$f:meta])* $field:ident: $t:ty),* $(,)? })*) => {$(
        $(#[$m])*
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        pub struct $name { $($(#[$f])* pub $field: $t),* }
    )*};
}

answers! {
    Channel {
        uid: String,
        name: String,
        /// Its id in [`Op::Agents`]; `None`: a plain terminal or a command of the person's own.
        agent: Option<String>,
        /// A command of the person's own: it can be watched and stopped from afar, but not started.
        own_command: bool,
        /// Relative to the projects folder; `None`: outside of it.
        folder: Option<String>,
        running: bool,
        unread: bool,
        waiting: bool,
        exit: Option<u32>,
    }
    AgentInfo {
        id: String,
        /// Empty for the own agent: the page names it.
        name: String,
        compacts: bool,
    }
    Session {
        id: String,
        title: String,
        started: Option<i64>,
        updated: Option<i64>,
        bytes: u64,
    }
    Entry {
        name: String,
        path: String,
        dir: bool,
    }
    /// A piece of a text; the next one is asked for with `offset` = `next`.
    Part {
        text: String,
        next: Option<u64>,
        /// Of the whole text: if it differs between parts, it changed meanwhile.
        hash: String,
    }
    GitLocal {
        branch: Option<String>,
        head: Option<String>,
        changed: u32,
        untracked: u32,
        tags: Vec<String>,
    }
    GitRemote {
        name: String,
        url: String,
        reachable: bool,
        missing_branch: bool,
        ahead: Option<u32>,
        behind: Option<u32>,
        newer_unknown: bool,
        missing_tags: Vec<String>,
    }
    DiffFile {
        path: String,
        added: Option<u32>,
        removed: Option<u32>,
        untracked: bool,
    }
    UsageRow {
        day: String,
        model: String,
        requests: u64,
        input: u64,
        output: u64,
        cache_write_5m: u64,
        cache_write_1h: u64,
        cache_read: u64,
    }
    Hit {
        /// For [`Op::Conversation`]; valid until the computer forgets the search.
        id: String,
        project: String,
        started: Option<String>,
        at: Option<String>,
        person: bool,
        turn: u32,
        snippet: String,
        mark: (u32, u32),
    }
    Turn {
        person: bool,
        at: Option<String>,
        text: String,
        actions: Vec<String>,
    }
    OwnConversation {
        id: String,
        title: String,
        updated: i64,
        count: i64,
        busy_elsewhere: bool,
    }
    OwnTurn {
        channel: String,
        conversation: String,
    }
    OwnAsk {
        channel: String,
        id: u64,
        /// `local::agent::Ask`, as the page knows it.
        ask: Value,
    }
}

/// An item of the chat, as `flow::feed::Item` gives it to the page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum FeedItem {
    Person {
        text: String,
        at: Option<i64>,
        images: Vec<String>,
    },
    Agent {
        text: String,
        at: Option<i64>,
    },
    Thinking {
        text: String,
    },
    Action {
        id: String,
        tool: String,
        name: String,
        detail: String,
        output: Option<String>,
        diff: Option<String>,
        failed: bool,
        at: Option<i64>,
    },
    Note {
        note: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Answer {
    Done {},
    Status {
        level: Level,
        /// The person must confirm their presence before anything else.
        confirm: bool,
        /// Where the computer can be reached now; empty until the presence is confirmed. Only hints: its key is what
        /// is checked.
        addrs: Vec<SocketAddr>,
    },
    Challenge {
        /// 32 bytes, Base64.
        nonce: String,
    },
    Channels {
        channels: Vec<Channel>,
    },
    Channel {
        channel: Channel,
    },
    Agents {
        agents: Vec<AgentInfo>,
    },
    Sessions {
        supported: bool,
        sessions: Vec<Session>,
        context_tokens: Option<u64>,
    },
    Feed {
        supported: bool,
        session: Option<String>,
        stamp: Option<String>,
        total: u32,
        start: u32,
        items: Option<Vec<FeedItem>>,
    },
    Text {
        part: Part,
    },
    Screen {
        cols: u16,
        rows: u16,
        cursor: Option<(u16, u16)>,
        lines: Vec<String>,
        hash: String,
        /// A question is open: a message wouldn't be taken.
        asks: bool,
    },
    Files {
        entries: Vec<Entry>,
        /// There are more than fit.
        cut: bool,
    },
    Entry {
        entry: Entry,
    },
    Git {
        local: Option<GitLocal>,
        remotes: Option<Vec<GitRemote>>,
    },
    /// Not in git: no `patch`. The files come with the first part.
    Diff {
        base: Option<String>,
        commits: u32,
        files: Vec<DiffFile>,
        truncated: bool,
        patch: Option<Part>,
    },
    Usage {
        rows: Vec<UsageRow>,
    },
    Hits {
        hits: Vec<Hit>,
    },
    Conversation {
        project: String,
        started: Option<String>,
        total: u32,
        turns: Vec<Turn>,
    },
    OwnConversations {
        project: String,
        conversations: Vec<OwnConversation>,
    },
    OwnHistory {
        total: u32,
        /// In the stored form, as the page knows it; long texts are cut.
        messages: Vec<Value>,
    },
    OwnBusy {
        turns: Vec<OwnTurn>,
        asks: Vec<OwnAsk>,
    },
    /// The conversation the message went to.
    OwnSent {
        conversation: String,
    },
    /// An uploaded file, for [`Op::SendMessage`].
    Uploaded {
        file: String,
    },
    /// The hash of the text now in the file.
    Saved {
        hash: String,
    },
}

/// Why something wasn't done.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Code {
    /// The two devices speak different versions.
    Version,
    /// Not in the set of operations.
    Malformed,
    /// The device may only watch.
    NotAllowed,
    /// The device has no access (any more).
    NoAccess,
    /// The person has to confirm their presence.
    Confirm,
    BadConfirmation,
    /// Only at the computer itself.
    Never,
    NotFound,
    Invalid,
    Conflict,
    /// The screen shows something else than what the person answered.
    ScreenChanged,
    /// The agent waits for an answer, not for a message.
    AgentAsks,
    TooLarge,
    Busy,
    /// The profile is locked.
    Locked,
    Failed,
}

/// `key` and `params` name a text of `i18n/texts.rs`, so that each device shows it in its own language.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Fault {
    pub code: Code,
    pub key: Option<String>,
    pub params: BTreeMap<String, String>,
}

impl std::convert::From<Code> for Fault {
    fn from(code: Code) -> Self {
        Self {
            code,
            key: None,
            params: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum Reply {
    Ok(Answer),
    Fault(Fault),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Happened {
    Start,
    Exit,
    Unread,
    Waiting,
    Seen,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Event {
    Channel {
        channel: String,
        what: Happened,
        code: Option<u32>,
        message: Option<String>,
    },
    /// The list changed.
    Channels {},
    OwnAgent {
        channel: String,
        conversation: String,
        /// `local::agent::Event`, as the page knows it. `None`: too large to send, read the conversation again.
        event: Option<Value>,
    },
    /// The device's level is now this.
    Level { level: Level },
    /// The stream has begun, or some events were lost: read everything again.
    Reload {},
}

// ── Bytes ───────────────────────────────────────────────────────────────────

pub fn encode<T: Serialize>(v: &T) -> Vec<u8> {
    let mut out = vec![VERSION];
    // The types above always make valid JSON (string keys, no custom serializers).
    if serde_json::to_writer(&mut out, v).is_err() {
        out.truncate(1);
    }
    out
}

fn decode<T: DeserializeOwned>(b: &[u8]) -> Result<T, Code> {
    let (version, json) = b.split_first().ok_or(Code::Malformed)?;
    if *version != VERSION {
        return Err(Code::Version);
    }
    serde_json::from_slice(json).map_err(|_| Code::Malformed)
}

pub fn parse_op(b: &[u8]) -> Result<Op, Code> {
    decode::<Op>(b).and_then(|op| op.is_sane().then_some(op).ok_or(Code::Malformed))
}

pub fn parse_attach(b: &[u8]) -> Result<Attach, Code> {
    decode::<Attach>(b).and_then(|a| is_id(&a.channel).then_some(a).ok_or(Code::Malformed))
}

pub fn parse_watch(b: &[u8]) -> Result<Watch, Code> {
    decode(b)
}

pub fn parse_upload(b: &[u8]) -> Result<Upload, Code> {
    let u: Upload = decode(b)?;
    let sane = match &u {
        Upload::Channel { channel, name } => is_id(channel) && name.len() <= MAX_NAME,
        Upload::Text { path, hash } => path.len() <= MAX_PATH && hash.len() <= 64,
    };
    sane.then_some(u).ok_or(Code::Malformed)
}

pub fn parse_reply(b: &[u8]) -> Result<Reply, Code> {
    decode(b)
}

pub fn parse_event(b: &[u8]) -> Result<Event, Code> {
    decode(b)
}

/// How many bytes `c` takes inside a JSON string.
fn json_len(c: char) -> usize {
    match c {
        '"' | '\\' | '\n' | '\r' | '\t' | '\u{8}' | '\u{c}' => 2,
        c if (c as u32) < 0x20 => 6,
        c => c.len_utf8(),
    }
}

/// The beginning of `s` that takes at most `max` bytes as JSON.
pub fn fitting(s: &str, max: usize) -> &str {
    let mut left = max;
    for (i, c) in s.char_indices() {
        match left.checked_sub(json_len(c)) {
            Some(n) => left = n,
            None => return &s[..i],
        }
    }
    s
}

#[cfg(test)]
pub(super) mod tests;
