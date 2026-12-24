//! Agent sessions of a channel: list them, export one as a pack, import a conversation (a pack, a `.md`, a web chat's
//! export archive) into the channel, and keep files given to it. Starting a new or a chosen session is
//! [`Flow::start`].

use std::path::{Path, PathBuf};

use serde::Serialize;

use super::service::Flow;
use crate::error::{AppError, AppResult};
use crate::flow::sessions::{self, chats, pack};
use crate::flow::transcripts::{Conversation, Meta};
use crate::flow::{agents, drops};
use crate::store::{channels, local_messages};
use crate::tr;

fn agent_name(agent: &str) -> String {
    match agent {
        agents::LOCAL => "Workflowice".into(),
        a => agents::find(a).map_or_else(|| a.to_string(), |x| x.name.to_string()),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionsView {
    /// Whether the app can read this agent's sessions (otherwise only "new" and "continue" are offered).
    pub supported: bool,
    pub sessions: Vec<sessions::Session>,
    /// Context the latest session used at its last reply, tokens (for the "long conversation" hint).
    pub context_tokens: Option<u64>,
}

fn write_pack(
    c: &Conversation,
    ch: &channels::Channel,
    agent: &str,
    original: Option<&Path>,
    dest: &Path,
    name: &str,
) -> AppResult<PathBuf> {
    let meta = Meta {
        channel: &ch.name,
        agent,
        dir: &ch.dir,
    };
    pack::write(c, &meta, crate::i18n::current(), original, dest, name).map_err(AppError::from)
}

fn pack_name(c: &Conversation, ch: &channels::Channel) -> String {
    let when = c
        .started
        .map(|d| d.format("%Y-%m-%d %H-%M ").to_string())
        .unwrap_or_default();
    format!("{when}{}", ch.name)
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Imported {
    /// The same agent's session file: it became one of the agent's sessions; the UI resumes it.
    Session { id: String },
    /// Text for the agent of the current session to take the conversation over (typed into the channel by the UI).
    Prompt { text: String },
    /// A web chat's export archive: the UI lets the person pick a conversation (`flow_chat_take`).
    Archive { listing: chats::Listing },
}

/// What importing `path` into a channel of `agent` means (see [`Imported`]).
pub(super) fn import(
    agent: &str,
    cwd: &Path,
    path: &Path,
    env: &std::collections::HashMap<String, String>,
) -> AppResult<Imported> {
    // A pack exported from this same agent carries the original session: take it back as is. The pack is its folder
    // or, picked in a file dialog, its `conversation.md`.
    let pack_dir = if path.file_name().is_some_and(|n| n == pack::TEXT) {
        path.parent().unwrap_or(path)
    } else {
        path
    };
    let original = pack_dir.join("original");
    if let Some(store) = sessions::store(agent)
        && original.is_dir()
        && let Some(file) = std::fs::read_dir(&original)
            .ok()
            .and_then(|rd| rd.flatten().map(|e| e.path()).next())
    {
        match store.import(cwd, env, &file) {
            Ok(id) => return Ok(Imported::Session { id }),
            // Already among the sessions (imported before, or exported on this computer): resume that one.
            Err(e) if e == "exists" => {
                if let Some(id) = file
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .filter(|s| sessions::valid_id(s))
                {
                    return Ok(Imported::Session { id: id.to_string() });
                }
            }
            Err(_) => {} // another agent's session, or unreadable: hand over the text instead
        }
    }
    if let Some(text) = pack::text_of(path) {
        return Ok(Imported::Prompt {
            text: pack::prompt(crate::i18n::current(), &text),
        });
    }
    if path.is_file() {
        return match chats::list(path) {
            Ok(listing) => Ok(Imported::Archive { listing }),
            Err(chats::Error::Unreadable) => Err(AppError::Invalid(tr!(FlowExportUnreadable))),
            Err(chats::Error::Io(e)) => Err(AppError::Other(e.into())),
            Err(_) => Err(AppError::Invalid(tr!(FlowNothingToImport))),
        };
    }
    Err(AppError::Invalid(tr!(FlowNothingToImport)))
}

impl Flow {
    /// The agent's sessions in the channel folder, the latest first.
    pub fn sessions(&self, id: i64) -> AppResult<SessionsView> {
        let ch = self.channel(id)?;
        let env = agents::shell_env();
        let Some(store) = sessions::store(&ch.agent) else {
            return Ok(SessionsView {
                supported: false,
                sessions: vec![],
                context_tokens: None,
            });
        };
        let cwd = Path::new(&ch.dir);
        let list = store.list(cwd, &env);
        let context_tokens = list
            .first()
            .and_then(|s| store.context_tokens(cwd, &env, &s.id));
        Ok(SessionsView {
            supported: true,
            sessions: list,
            context_tokens,
        })
    }

    /// Export a session of the channel's agent (or, for the own agent, its conversation) into a new folder in `dest`.
    /// Returns the folder.
    pub fn export_session(&self, id: i64, session: &str, dest: &Path) -> AppResult<PathBuf> {
        let ch = self.channel(id)?;
        if !dest.is_dir() {
            return Err(AppError::Invalid(tr!(FolderMissing, path = dest.display())));
        }
        let name = agent_name(&ch.agent);
        if ch.agent == agents::LOCAL {
            let msgs = self
                .state()
                .with(|s| local_messages::list(&s.conn, session))?;
            let c = sessions::local::conversation(session, &msgs);
            if c.turns.is_empty() {
                return Err(AppError::NotFound(tr!(FlowSessionGone)));
            }
            return write_pack(&c, &ch, &name, None, dest, &pack_name(&c, &ch));
        }
        let store = sessions::store(&ch.agent)
            .ok_or_else(|| AppError::Invalid(tr!(FlowNoSessionHistory)))?;
        let (c, file) = store
            .export(Path::new(&ch.dir), &agents::shell_env(), session)
            .ok_or_else(|| AppError::NotFound(tr!(FlowSessionGone)))?;
        write_pack(&c, &ch, &name, file.as_deref(), dest, &pack_name(&c, &ch))
    }

    /// Import a conversation into the channel: a Workflowice export folder, a `.md` file, or a chat export archive.
    pub fn import_session(&self, id: i64, path: &Path) -> AppResult<Imported> {
        let ch = self.channel(id)?;
        import(&ch.agent, Path::new(&ch.dir), path, &agents::shell_env())
    }

    /// The folder for files given to the channel (see `drops::dir`).
    fn files_dir(&self, id: i64) -> AppResult<PathBuf> {
        let state = self.state();
        let profile = state.with(|s| Ok(s.meta.id.clone()))?;
        let cache = state.temp_dir.parent().unwrap_or(&state.temp_dir);
        Ok(drops::dir(cache, &profile, id)?)
    }

    /// Take one conversation of a chat export archive into the channel: it is written as a pack into the channel's
    /// files folder, and the returned text hands it to the agent.
    pub fn take_chat(&self, id: i64, path: &Path, chat: &str) -> AppResult<String> {
        let ch = self.channel(id)?;
        let dir = self.files_dir(id)?;
        let (source, title, c) = chats::conversation(path, chat).map_err(|e| match e {
            chats::Error::NotFound => AppError::NotFound(tr!(FlowSessionGone)),
            chats::Error::NotAnExport => AppError::Invalid(tr!(FlowExportNotRecognized)),
            chats::Error::Io(e) => AppError::Other(e.into()),
            chats::Error::Unreadable => AppError::Invalid(tr!(FlowExportUnreadable)),
        })?;
        let name = if title.is_empty() {
            source.name().to_string()
        } else {
            format!("{} — {title}", source.name())
        };
        let folder = write_pack(&c, &ch, source.name(), None, &dir, &name)?;
        Ok(pack::prompt(
            crate::i18n::current(),
            &folder.join(pack::TEXT),
        ))
    }

    /// Keep a file given to the channel and return its path, quoted for the agent's prompt. Old ones are removed on the
    /// way.
    pub fn keep_file(&self, id: i64, name: &str, bytes: &[u8]) -> AppResult<String> {
        if bytes.len() > drops::MAX_BYTES {
            return Err(AppError::Invalid(tr!(FlowFileTooBig)));
        }
        self.channel(id)?;
        if let Some(cache) = self.state().temp_dir.parent() {
            drops::prune(cache, std::time::SystemTime::now());
        }
        let dir = self.files_dir(id)?;
        Ok(drops::quoted(&drops::save(&dir, name, bytes)?))
    }
}
