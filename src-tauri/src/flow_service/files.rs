//! The projects folder and what is known about it: files, git, changes, conversations. The person at the computer sees
//! all their git folders and conversations; the `_in_root` variants show only what belongs to the projects folder.

use std::path::{Path, PathBuf};

use serde::Serialize;

use super::launch::BASE_SETTING;
use super::service::Flow;
use crate::error::{AppError, AppResult};
use crate::flow::caller::Caller;
use crate::flow::projects::{Entry, Projects, ROOT_SETTING};
use crate::flow::{agents, git, search, usage};
use crate::store::{channels, settings};
use crate::tr;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Listing {
    pub root: String,
    pub dir: String,
    pub entries: Vec<Entry>,
}

/// Claude Code's folder of conversations.
fn conversations() -> Option<PathBuf> {
    Some(agents::claude_config_dir(&agents::shell_env())?.join("projects"))
}

impl Flow {
    /// The projects folder as set by the user.
    pub fn root(&self) -> AppResult<PathBuf> {
        self.state()
            .with(|s| settings::get(&s.conn, ROOT_SETTING))?
            .as_ref()
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .ok_or_else(|| AppError::Invalid(tr!(ChooseProjectsDir)))
    }

    /// The projects folder, with what `caller` may do in it.
    pub fn projects(&self, caller: Caller) -> AppResult<Projects> {
        Projects::open(&self.root()?, caller)
    }

    /// Folder contents (no `path`: the root).
    pub fn list_files(&self, caller: Caller, path: Option<&str>) -> AppResult<Listing> {
        let root = self.root()?;
        let dir = path
            .filter(|p| !p.is_empty())
            .map_or_else(|| root.clone(), PathBuf::from);
        let entries = Projects::open(&root, caller)?.list(&dir)?;
        Ok(Listing {
            root: root.to_string_lossy().into_owned(),
            dir: dir.to_string_lossy().into_owned(),
            entries,
        })
    }

    /// Git state of a folder inside the projects folder, for another device. `remotes`: also ask the servers (up to
    /// 10 s; nothing is written to the repository).
    pub fn git_in_root(&self, dir: &str, remotes: bool) -> AppResult<git::GitState> {
        let projects = self.projects(Caller::Remote)?;
        let root = projects.confine(Path::new(""))?;
        let real = projects.confine(Path::new(dir))?;
        let mut state = git::state_within(&root, &real, remotes);
        // Under the name it was asked by, or the client wouldn't find it.
        state.dir = dir.to_string();
        Ok(state)
    }

    /// Changes in the channel folder during the agent session. `None`: the folder isn't in git.
    pub fn diff(&self, id: i64) -> AppResult<Option<git::Diff>> {
        let (dir, base) = self.state().with(|s| {
            let dir = channels::get(&s.conn, id)?.dir;
            let base = settings::get(&s.conn, BASE_SETTING)?
                .and_then(|v| v.get(id.to_string())?.as_str().map(str::to_string));
            Ok((dir, base))
        })?;
        Ok(git::diff(Path::new(&dir), base.as_deref()))
    }

    /// The channel agent's tokens over the last `days` days by day and model.
    pub fn usage(&self, id: i64, days: u32) -> AppResult<Vec<usage::Usage>> {
        let ch = self.channel(id)?;
        Ok(usage::channel(
            &ch.agent,
            Path::new(&ch.dir),
            days.clamp(1, 366),
            &agents::shell_env(),
        ))
    }

    /// Search in Claude Code conversations.
    pub fn search(&self, query: &str) -> Vec<search::Hit> {
        conversations().map_or_else(Vec::new, |dir| search::search(&dir, query, search::LIMIT))
    }

    /// The same among the conversations started in the projects folder.
    pub fn search_in_root(&self, query: &str) -> AppResult<Vec<search::Hit>> {
        let projects = self.projects(Caller::Remote)?;
        Ok(conversations().map_or_else(Vec::new, |dir| search_of(&projects, &dir, query)))
    }

    /// Prepare search: parse conversations in advance while the user types the query.
    pub fn warm_search(&self) {
        if let Some(dir) = conversations() {
            search::warm(&dir);
        }
    }

    /// A conversation for viewing. Claude Code session files only; nothing else can be read this way.
    pub fn conversation(&self, file: &str) -> AppResult<search::ConversationView> {
        conversation(&conversations().ok_or_else(gone)?, file)
    }

    /// The same, if the conversation was started in the projects folder.
    pub fn conversation_in_root(&self, file: &str) -> AppResult<search::ConversationView> {
        let projects = self.projects(Caller::Remote)?;
        conversation_of(&projects, self.conversation(file)?)
    }
}

fn gone() -> AppError {
    AppError::NotFound(tr!(WhatConversation))
}

fn conversation(dir: &Path, file: &str) -> AppResult<search::ConversationView> {
    let dir = dir.canonicalize().map_err(|_| gone())?;
    let path = Path::new(file).canonicalize().map_err(|_| gone())?;
    if !path.starts_with(&dir) || path.extension().is_none_or(|x| x != "jsonl") {
        return Err(AppError::Invalid(tr!(NotAConversationFile)));
    }
    search::conversation(&path)
        .map(|c| (*c).clone())
        .ok_or_else(gone)
}

/// The conversation, unless it was started outside the projects folder.
fn conversation_of(
    projects: &Projects,
    c: search::ConversationView,
) -> AppResult<search::ConversationView> {
    if is_project(projects, Path::new(&c.project)) {
        Ok(c)
    } else {
        Err(gone())
    }
}

fn search_of(projects: &Projects, dir: &Path, query: &str) -> Vec<search::Hit> {
    search::search_in(dir, query, search::LIMIT, |p| is_project(projects, p))
}

/// Whether a conversation's folder belongs to the projects folder; it may be deleted by now.
fn is_project(projects: &Projects, dir: &Path) -> bool {
    dir.is_absolute() && projects.confine(dir).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_device_finds_only_conversations_of_the_projects_folder() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("projects");
        std::fs::create_dir_all(root.join("site")).unwrap();
        let store = d.path().join("claude");
        let mut files = vec![];
        for (i, cwd) in [
            root.join("site"),
            root.join("deleted since"),
            d.path().join("private"),
            root.join("../private"),
            PathBuf::new(),
        ]
        .iter()
        .enumerate()
        {
            let dir = store.join(format!("p{i}"));
            std::fs::create_dir_all(&dir).unwrap();
            let line = serde_json::json!({"type": "user", "cwd": cwd, "sessionId": "s",
                "timestamp": "2026-12-20T10:00:00Z", "message": {"role": "user", "content": "спільне слово"}});
            let f = dir.join("s.jsonl");
            std::fs::write(&f, line.to_string()).unwrap();
            files.push(f.to_string_lossy().into_owned());
        }
        assert_eq!(search::search(&store, "спільне", 100).len(), 5, "at the PC");
        let projects = Projects::open(&root, Caller::Remote).unwrap();
        let mut found: Vec<_> = search_of(&projects, &store, "спільне")
            .into_iter()
            .map(|h| h.file)
            .collect();
        found.sort();
        assert_eq!(found, files[..2]);
        for (i, f) in files.iter().enumerate() {
            let got = conversation(&store, f).and_then(|c| conversation_of(&projects, c));
            assert_eq!(got.is_ok(), i < 2, "{f}");
        }
        // Nothing but conversations can be read.
        let other = d.path().join("x.jsonl");
        std::fs::write(&other, "{}").unwrap();
        assert!(matches!(
            conversation(&store, &other.to_string_lossy()),
            Err(AppError::Invalid(_))
        ));
        assert!(matches!(
            conversation(&store, "/none.jsonl"),
            Err(AppError::NotFound(_))
        ));
    }
}
