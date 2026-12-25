//! A channel's conversation as a chat, read from the agent's own session file.

use std::path::Path;
use std::sync::Arc;

use serde::Serialize;

use super::service::{Chat, Flow, lock};
use crate::error::AppResult;
use crate::flow::feed::{self, page};
use crate::flow::{agents, sessions};

/// The part of a channel's chat the page doesn't have yet.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FeedView {
    /// Whether the app can show this agent's conversation as a chat.
    pub supported: bool,
    /// The session shown: the one asked for, or the folder's latest.
    pub session: Option<String>,
    /// What the session looked like when read; the page sends it back so an unchanged session costs nothing.
    pub stamp: Option<String>,
    /// All the items the chat has.
    pub total: usize,
    /// `items` replace the page's items from this index on; `None` when nothing changed.
    pub start: usize,
    pub items: Option<Vec<feed::Item>>,
}

#[derive(Debug, Clone, Default)]
pub struct FeedAsk {
    /// The session to show; `None`: the folder's latest.
    pub session: Option<String>,
    /// What the client got last time for this session.
    pub stamp: Option<String>,
    /// Which items.
    pub page: page::Ask,
}

/// How many chats stay in memory: more than a person looks at side by side.
const CHATS: usize = 8;

/// Put a chat last, as the one used most recently, and drop the ones over the limit.
fn keep<K: PartialEq, V>(chats: &mut Vec<(K, V)>, key: K, chat: V) {
    chats.retain(|(k, _)| *k != key);
    chats.push((key, chat));
    let extra = chats.len().saturating_sub(CHATS);
    chats.drain(..extra);
}

enum Read {
    Unsupported,
    /// The agent has no such conversation (yet).
    Nothing,
    Chat(String, Chat),
}

impl Flow {
    /// A channel's session, from the cache if its file is the same.
    fn chat(&self, id: i64, session: Option<&str>) -> AppResult<Read> {
        let ch = self.channel(id)?;
        let env = agents::shell_env();
        let Some(store) = sessions::store(&ch.agent) else {
            return Ok(Read::Unsupported);
        };
        let cwd = Path::new(&ch.dir);
        let session = match session.filter(|s| sessions::valid_id(s)) {
            Some(s) => s.to_string(),
            None => match sessions::latest(&ch.agent, cwd, &env) {
                Some(s) => s.id,
                None => return Ok(Read::Nothing),
            },
        };
        let chats = &self.inner().chats;
        let key = (ch.agent.clone(), session.clone());
        let cached = lock(chats)
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, c)| c.clone());
        let Some(chat) = store.chat(cwd, &env, &session, cached.as_ref().map(|c| c.0.as_str()))
        else {
            return Ok(Read::Nothing);
        };
        let items = match (chat.items, cached) {
            (Some(items), _) => {
                let items = Arc::new(items);
                keep(&mut lock(chats), key, (chat.stamp.clone(), items.clone()));
                items
            }
            (None, Some((stamp, items))) => {
                keep(&mut lock(chats), key, (stamp, items.clone()));
                items
            }
            (None, None) => return Ok(Read::Nothing),
        };
        Ok(Read::Chat(session, (chat.stamp, items)))
    }

    pub fn feed(&self, id: i64, ask: &FeedAsk) -> AppResult<FeedView> {
        let none = |supported| FeedView {
            supported,
            session: None,
            stamp: None,
            total: 0,
            start: 0,
            items: None,
        };
        let (session, (stamp, items)) = match self.chat(id, ask.session.as_deref())? {
            Read::Unsupported => return Ok(none(false)),
            Read::Nothing => return Ok(none(true)),
            Read::Chat(session, chat) => (session, chat),
        };
        let total = items.len();
        let unchanged = ask.stamp.as_deref() == Some(stamp.as_str())
            && ask.page.have == total
            && ask.page.before.is_none();
        let (start, items) = if unchanged {
            (total, None)
        } else {
            let (start, items) = page::page(&items, &ask.page);
            (start, Some(items))
        };
        Ok(FeedView {
            supported: true,
            session: Some(session),
            stamp: Some(stamp),
            total,
            start,
            items,
        })
    }

    /// The picture behind a reference from a feed asked for with `image_refs`, as a `data:` URL; `None` if the
    /// conversation no longer has it.
    pub fn feed_image(&self, id: i64, session: &str, reference: &str) -> AppResult<Option<String>> {
        Ok(match self.chat(id, Some(session))? {
            Read::Chat(s, (_, items)) if s == session => {
                page::image(&items, reference).map(str::to_string)
            }
            _ => None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_chats_used_last_stay_in_memory() {
        let mut chats = vec![];
        for i in 0..CHATS {
            keep(&mut chats, i, "");
        }
        keep(&mut chats, 0, "read again");
        keep(&mut chats, 100, "");
        assert_eq!(chats.len(), CHATS);
        assert!(!chats.iter().any(|(k, _)| *k == 1), "the oldest is gone");
        assert_eq!(chats[CHATS - 2], (0, "read again"));
    }
}
