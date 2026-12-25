//! What each operation does. Whoever calls has already checked the device; nothing here grants or widens anything.
//! Runs on a blocking thread.

use std::path::Path;

use serde_json::Value;

use super::super::wire::{self, Answer, Code, Fault, From, MAX_NAME, Op, PART, Upload, Verdict};
use super::core::{Core, Given};
use super::view::{self, Root, local_path};
use crate::error::{AppError, AppResult};
use crate::flow::caller::Caller;
use crate::flow::feed::page;
use crate::flow::projects::{Entry, MAX_TEXT_BYTES};
use crate::flow::screen::Key;
use crate::flow::{agents, sessions};
use crate::flow_service::{FeedAsk, StartFrom};
use crate::local::agent::Decision;
use crate::store::channels::Channel;
use crate::tr;

const ME: Caller = Caller::Remote;

type Out = Result<Answer, Fault>;

fn never() -> Fault {
    Code::Never.into()
}

/// The word an operation leaves in the log; `None`: only looking.
pub fn log_word(op: &Op) -> Option<&'static str> {
    match op {
        Op::Status {}
        | Op::Challenge {}
        | Op::Confirm { .. }
        | Op::Channels {}
        | Op::Agents {}
        | Op::Sessions { .. }
        | Op::Feed { .. }
        | Op::FeedImage { .. }
        | Op::Screen { .. }
        | Op::Files { .. }
        | Op::Git { .. }
        | Op::Diff { .. }
        | Op::Usage { .. }
        | Op::OwnConversations { .. }
        | Op::OwnHistory { .. }
        | Op::OwnBusy {} => None,
        Op::ReadFile { .. } => Some("read"),
        Op::Search { .. } | Op::Conversation { .. } => Some("search"),
        Op::CreateChannel { .. }
        | Op::RenameChannel { .. }
        | Op::ReorderChannels { .. }
        | Op::DeleteChannel { .. } => Some("channels"),
        Op::Start { .. } => Some("start"),
        Op::Stop { .. } | Op::OwnStop { .. } => Some("stop"),
        Op::Compact { .. } | Op::SendMessage { .. } | Op::OwnSend { .. } => Some("message"),
        Op::PasteFiles { .. } | Op::PressKey { .. } | Op::Interrupt { .. } => Some("key"),
        Op::OwnAnswer { .. } => Some("answer"),
        Op::MakeFolder { .. }
        | Op::NewNote { .. }
        | Op::RenameFile { .. }
        | Op::TrashFile { .. } => Some("files"),
    }
}

/// Do it. `allowed` is asked again between the steps of an operation that takes several.
pub fn run(core: &Core, op: Op, allowed: &dyn Fn() -> Result<(), Code>) -> Out {
    let flow = &core.flow;
    let state = |uid: &str| flow.channel_by_uid(uid);
    match op {
        // Answered by the gate, before any work.
        Op::Status {} | Op::Challenge {} | Op::Confirm { .. } => Err(Code::Malformed.into()),

        Op::Channels {} => {
            let root = root(core).ok();
            Ok(Answer::Channels {
                channels: flow
                    .channels()?
                    .iter()
                    .map(|v| view::channel_view(v, root.as_ref()))
                    .collect(),
            })
        }
        Op::Agents {} => Ok(Answer::Agents {
            agents: agents::AGENTS
                .iter()
                .map(|a| (a.id, a.name))
                .chain([(agents::LOCAL, "")])
                .map(|(id, name)| wire::AgentInfo {
                    id: id.into(),
                    name: name.into(),
                    compacts: agents::compact_command(id).is_some(),
                })
                .collect(),
        }),
        Op::Sessions { channel } => {
            let s = flow.sessions(state(&channel)?.id)?;
            Ok(Answer::Sessions {
                supported: s.supported,
                sessions: view::fill(s.sessions.into_iter().map(view::session)),
                context_tokens: s.context_tokens,
            })
        }
        Op::Feed {
            channel,
            session,
            stamp,
            have,
            before,
        } => {
            let ask = FeedAsk {
                session,
                stamp,
                page: page::Ask {
                    have: have as usize,
                    all: false,
                    before: before.map(|b| b as usize),
                    max_bytes: Some(PART),
                    image_refs: true,
                },
            };
            let f = flow.feed(state(&channel)?.id, &ask)?;
            Ok(Answer::Feed {
                supported: f.supported,
                session: f.session,
                stamp: f.stamp,
                total: f.total as u32,
                start: f.start as u32,
                items: f
                    .items
                    .map(|i| i.into_iter().map(view::feed_item).collect()),
            })
        }
        Op::FeedImage {
            channel,
            session,
            reference,
            offset,
        } => {
            let url = flow
                .feed_image(state(&channel)?.id, &session, &reference)?
                .ok_or(Code::NotFound)?;
            Ok(Answer::Text {
                part: view::part(&url, offset)?,
            })
        }
        Op::Screen { channel } => Ok(view::screen(flow.screen_snapshot(state(&channel)?.id)?)),

        Op::Files { path } => {
            let dir = local_path(&path)?;
            let all = flow.projects(ME)?.list(&dir)?;
            let count = all.len();
            let entries = view::fill(all.into_iter().map(|e| entry(&path, e)));
            Ok(Answer::Files {
                cut: entries.len() < count,
                entries,
            })
        }
        Op::ReadFile { path, offset } => {
            let text = flow.projects(ME)?.read_text(&local_path(&path)?)?;
            Ok(Answer::Text {
                part: view::part(&text, offset)?,
            })
        }
        Op::Git { path, remotes } => {
            let dir = flow.projects(ME)?.confine(&local_path(&path)?)?;
            Ok(view::git_state(
                flow.git_in_root(&dir.to_string_lossy(), remotes)?,
            ))
        }
        Op::Diff { channel, offset } => diff(core, &state(&channel)?, offset),
        Op::Usage { channel, days } => Ok(Answer::Usage {
            rows: view::fill(
                flow.usage(state(&channel)?.id, days)?
                    .into_iter()
                    .map(view::usage_row),
            ),
        }),
        Op::Search { query } => {
            let root = root(core)?;
            let hits = flow.search_in_root(&query)?;
            Ok(Answer::Hits {
                hits: view::fill(hits.into_iter().map(|h| {
                    let id = core.found.keep(h.file.clone());
                    view::hit(h, id, &root)
                })),
            })
        }
        Op::Conversation { id, from } => {
            let file = core.found.get(&id).ok_or(Code::NotFound)?;
            let c = flow.conversation_in_root(&file)?;
            Ok(Answer::Conversation {
                project: root(core)?.relative(&c.project).unwrap_or_default(),
                started: c.started,
                total: c.turns.len() as u32,
                turns: view::fill(c.turns.into_iter().skip(from as usize).map(view::turn)),
            })
        }

        Op::CreateChannel {
            name,
            agent,
            folder,
        } => create(core, &name, agent.as_deref(), &folder),
        Op::RenameChannel { channel, name } => {
            let ch = flow.rename_channel(state(&channel)?.id, &name)?;
            Ok(one(core, &ch))
        }
        Op::ReorderChannels { channels } => {
            let ids = channels
                .iter()
                .map(|u| Ok(state(u)?.id))
                .collect::<AppResult<Vec<i64>>>()?;
            flow.reorder_channels(&ids)?;
            Ok(Answer::Done {})
        }
        Op::DeleteChannel { channel } => {
            flow.delete_channel(state(&channel)?.id)?;
            Ok(Answer::Done {})
        }
        Op::Start {
            channel,
            cols,
            rows,
            from,
            restart,
        } => {
            let ch = state(&channel)?;
            if view::has_own_command(&ch) {
                return Err(never());
            }
            let from = match from {
                From::Continue {} => StartFrom::Continue,
                From::New {} => StartFrom::New,
                From::Session { id } if sessions::valid_id(&id) => StartFrom::Session { id },
                From::Session { .. } => return Err(Code::Invalid.into()),
            };
            let running = flow
                .channels()?
                .iter()
                .any(|c| c.channel.id == ch.id && c.running);
            if running {
                // Another conversation means another run of the agent.
                if !restart && from == StartFrom::Continue {
                    return Ok(Answer::Done {});
                }
                flow.stop(ch.id, true)?;
                allowed()?;
            }
            flow.start(ch.id, size(cols, rows), from)?;
            Ok(Answer::Done {})
        }
        Op::Stop { channel } => {
            flow.stop(state(&channel)?.id, false)?;
            Ok(Answer::Done {})
        }
        Op::Compact { channel } => {
            let ch = state(&channel)?;
            let command = agents::compact_command(&ch.agent).ok_or(Code::Invalid)?;
            flow.send_message(ch.id, ME, command)?;
            Ok(Answer::Done {})
        }
        Op::SendMessage {
            channel,
            text,
            files,
        } => {
            let ch = state(&channel)?;
            let paths = given(core, &ch, &files)?;
            let text = match paths.is_empty() {
                true => text,
                false => format!("{paths} {text}"),
            };
            flow.send_message(ch.id, ME, &text)?;
            Ok(Answer::Done {})
        }
        Op::PasteFiles { channel, files } => {
            let ch = state(&channel)?;
            let paths = given(core, &ch, &files)?;
            if !paths.is_empty() {
                flow.input(ch.id, ME, format!("{paths} ").as_bytes())?;
            }
            Ok(Answer::Done {})
        }
        Op::PressKey {
            channel,
            key,
            screen,
        } => {
            let key: Key =
                serde_json::from_value(Value::String(key)).map_err(|_| Code::Malformed)?;
            flow.press_key(state(&channel)?.id, ME, key, Some(&screen))?;
            Ok(Answer::Done {})
        }
        Op::Interrupt { channel, hard } => {
            let key = if hard { Key::CtrlC } else { Key::Esc };
            flow.press_key(state(&channel)?.id, ME, key, None)?;
            Ok(Answer::Done {})
        }
        Op::MakeFolder { path, name } => {
            let e = flow.projects(ME)?.mkdir(&local_path(&path)?, &name)?;
            Ok(Answer::Entry {
                entry: entry(&path, e),
            })
        }
        Op::NewNote { path, name } => {
            let e = flow.projects(ME)?.new_md(&local_path(&path)?, &name)?;
            Ok(Answer::Entry {
                entry: entry(&path, e),
            })
        }
        Op::RenameFile { path, name } => {
            let e = flow.projects(ME)?.rename(&local_path(&path)?, &name)?;
            let parent = path.rsplit_once('/').map_or("", |(p, _)| p);
            Ok(Answer::Entry {
                entry: entry(parent, e),
            })
        }
        Op::TrashFile { path } => {
            flow.projects(ME)?.trash(&local_path(&path)?)?;
            Ok(Answer::Done {})
        }

        Op::OwnConversations { channel } => {
            let c = core.own.conversations(own_channel(core, &channel)?)?;
            Ok(Answer::OwnConversations {
                // The project may be named by its folder.
                project: Path::new(&c.project)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                conversations: view::fill(c.list.into_iter().map(|c| wire::OwnConversation {
                    id: c.info.id,
                    title: c.info.title,
                    updated: c.info.updated_at,
                    count: c.info.count,
                    busy_elsewhere: c.busy_elsewhere,
                })),
            })
        }
        Op::OwnHistory {
            channel,
            conversation,
            from,
        } => {
            let all = core
                .own
                .history(own_channel(core, &channel)?, &conversation)?;
            Ok(Answer::OwnHistory {
                total: all.len() as u32,
                messages: view::fill(all.into_iter().skip(from as usize).map(view::cut_texts)),
            })
        }
        Op::OwnBusy {} => {
            let busy = core.own.busy();
            let list = core.with(|s| crate::store::channels::list(&s.conn))?;
            let uids = view::uids(&list);
            Ok(Answer::OwnBusy {
                turns: busy
                    .conversations
                    .into_iter()
                    .filter_map(|(id, conversation)| {
                        Some(wire::OwnTurn {
                            channel: uids.get(&id)?.clone(),
                            conversation,
                        })
                    })
                    .collect(),
                asks: view::fill(busy.asks.into_iter().filter_map(|a| {
                    Some(wire::OwnAsk {
                        channel: uids.get(&a.channel)?.clone(),
                        id: a.id,
                        ask: view::cut_texts(serde_json::to_value(a.ask).ok()?),
                    })
                })),
            })
        }
        Op::OwnSend {
            channel,
            conversation,
            text,
        } => Ok(Answer::OwnSent {
            conversation: core
                .own
                .send(own_channel(core, &channel)?, conversation, &text)?,
        }),
        Op::OwnAnswer {
            channel,
            ask,
            verdict,
        } => {
            let decision = match verdict {
                Verdict::Allow => Decision::Allow,
                Verdict::AllowAll => Decision::AllowAll,
                Verdict::Deny => Decision::Deny,
            };
            core.own
                .answer(own_channel(core, &channel)?, ask, decision)?;
            Ok(Answer::Done {})
        }
        Op::OwnStop { channel } => {
            core.own.stop(own_channel(core, &channel)?)?;
            Ok(Answer::Done {})
        }
    }
}

/// A terminal size a program can live with.
pub fn size(cols: u16, rows: u16) -> (u16, u16) {
    (cols.clamp(20, 500), rows.clamp(5, 200))
}

fn root(core: &Core) -> Result<Root, Fault> {
    Root::new(core.flow.projects(ME)?).ok_or(Code::NotFound.into())
}

fn one(core: &Core, ch: &Channel) -> Answer {
    Answer::Channel {
        channel: view::channel(ch, root(core).ok().as_ref()),
    }
}

/// `parent` is the folder as the device named it.
fn entry(parent: &str, e: Entry) -> wire::Entry {
    wire::Entry {
        path: match parent.is_empty() {
            true => e.name.clone(),
            false => format!("{parent}/{}", e.name),
        },
        name: e.name,
        dir: e.dir,
    }
}

fn own_channel(core: &Core, uid: &str) -> Result<i64, Fault> {
    let ch = core.flow.channel_by_uid(uid)?;
    (ch.agent == agents::LOCAL)
        .then_some(ch.id)
        .ok_or(Code::Invalid.into())
}

/// The paths of uploaded files, as they are typed. One uploaded into another channel isn't taken.
fn given(core: &Core, ch: &Channel, files: &[String]) -> Result<String, Fault> {
    let paths = files
        .iter()
        .map(|f| {
            core.given
                .get(f)
                .filter(|g| g.channel == ch.uid)
                .map(|g| g.quoted)
        })
        .collect::<Option<Vec<_>>>()
        .ok_or(Code::NotFound)?;
    Ok(paths.join(" "))
}

/// A channel with one of the app's agents or a plain terminal. There is no way to name a command.
fn create(core: &Core, name: &str, agent: Option<&str>, folder: &str) -> Out {
    let agent = match agent {
        Some(agents::CUSTOM) => return Err(never()),
        Some(a) if a == agents::LOCAL || agents::find(a).is_some() => a,
        Some(a) => return Err(AppError::Invalid(tr!(UnknownAgent, agent = a)).into()),
        None => agents::CUSTOM,
    };
    let folder = local_path(folder)?;
    if !core.flow.projects(ME)?.confine(&folder)?.is_dir() {
        return Err(AppError::NotFound(tr!(WhatFolder, path = folder.display())).into());
    }
    let dir = core.flow.root()?.join(folder);
    let ch = core
        .flow
        .create_channel(name, &dir.to_string_lossy(), agent, "")?;
    Ok(one(core, &ch))
}

/// Only for a folder and a repository inside the projects folder.
fn diff(core: &Core, ch: &Channel, offset: u64) -> Out {
    let none = Answer::Diff {
        base: None,
        commits: 0,
        files: vec![],
        truncated: false,
        patch: None,
    };
    if core.flow.git_in_root(&ch.dir, false)?.local.is_none() {
        return Ok(none);
    }
    let Some(d) = core.flow.diff(ch.id)? else {
        return Ok(none);
    };
    let patch = view::part(&d.patch, offset)?;
    Ok(Answer::Diff {
        base: d.base,
        commits: d.commits,
        truncated: d.truncated,
        files: match offset {
            // Room for both in one answer.
            0 => view::fill(d.files.into_iter().map(view::diff_file)),
            _ => vec![],
        },
        patch: Some(patch),
    })
}

/// Whether an upload can be taken, before its bytes are.
pub fn may_upload(core: &Core, up: &Upload, size: u64) -> Result<(), Fault> {
    match up {
        Upload::Channel { channel, .. } => {
            core.flow.channel_by_uid(channel)?;
        }
        Upload::Text { path, .. } => {
            if size > MAX_TEXT_BYTES {
                return Err(Code::TooLarge.into());
            }
            core.flow.projects(ME)?.confine(&local_path(path)?)?;
        }
    }
    Ok(())
}

pub fn take_upload(core: &Core, up: Upload, bytes: Vec<u8>) -> Out {
    match up {
        Upload::Channel { channel, name } => {
            let ch = core.flow.channel_by_uid(&channel)?;
            debug_assert!(name.len() <= MAX_NAME);
            let quoted = core.flow.keep_file(ch.id, &name, &bytes)?;
            Ok(Answer::Uploaded {
                file: core.given.keep(Given { channel, quoted }),
            })
        }
        Upload::Text { path, hash } => {
            let text = String::from_utf8(bytes).map_err(|_| Code::Invalid)?;
            let projects = core.flow.projects(ME)?;
            let path = local_path(&path)?;
            if view::hash(&projects.read_text(&path)?) != hash {
                return Err(AppError::Conflict(tr!(FileChangedMeanwhile)).into());
            }
            projects.write_text(&path, &text)?;
            Ok(Answer::Saved {
                hash: view::hash(&text),
            })
        }
    }
}

impl std::convert::From<rusqlite::Error> for Fault {
    fn from(e: rusqlite::Error) -> Self {
        AppError::from(e).into()
    }
}
