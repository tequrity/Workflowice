//! The channel list: reading it together with what runs, and every change of it.

use serde::Serialize;

use super::service::{Flow, lock, set};
use crate::error::{AppError, AppResult};
use crate::flow::agents;
use crate::flow::events::Change;
use crate::store::channels::{self, Channel};
use crate::tr;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelView {
    #[serde(flatten)]
    pub channel: Channel,
    pub running: bool,
    pub unread: bool,
    /// The agent is waiting for the user.
    pub waiting: bool,
    /// Running in a tmux session.
    pub tmux: bool,
    /// Exit code, if the process ended but the screen is still kept.
    pub exit: Option<u32>,
    /// Whether Claude Code in the channel draws with a dark (`true`) or light theme; `None`: not Claude Code or
    /// unknown.
    pub agent_dark: Option<bool>,
    /// An agent installer is running: when it started (ms), for the time shown above the terminal.
    pub installing_since: Option<i64>,
}

/// A channel in tmux: the session already exists, or the channel is running and was started in tmux (session still
/// being created).
pub(super) fn tmux_flag(live_session: bool, running: bool, launched: bool) -> bool {
    live_session || (running && launched)
}

/// The agent comes from the app's list; the channel store itself doesn't know the list.
pub(super) fn known_agent(agent: &str) -> AppResult<()> {
    if agents::is_known(agent) {
        Ok(())
    } else {
        Err(AppError::Invalid(tr!(UnknownAgent, agent = agent)))
    }
}

/// The user's home folder, where terminals and installers start.
fn home() -> Option<String> {
    let env = agents::shell_env();
    env.get("HOME")
        .or_else(|| env.get("USERPROFILE"))
        .filter(|h| !h.is_empty())
        .cloned()
}

impl Flow {
    pub fn channels(&self) -> AppResult<Vec<ChannelView>> {
        let list = self.state().with(|s| channels::list(&s.conn))?;
        let in_tmux = self.reattach(&list);
        let st = self.state().terminals.statuses();
        let dark = lock(&self.inner().agent_dark).clone();
        Ok(list
            .into_iter()
            .map(|channel| {
                let s = st.iter().find(|s| s.id == channel.id);
                ChannelView {
                    running: s.is_some_and(|s| s.running),
                    unread: s.is_some_and(|s| s.unread),
                    waiting: s.is_some_and(|s| s.waiting),
                    tmux: tmux_flag(
                        in_tmux.contains(&channel.id),
                        s.is_some_and(|s| s.running),
                        self.launched_in_tmux(channel.id),
                    ),
                    exit: s.and_then(|s| s.exit),
                    agent_dark: dark.get(&channel.id).copied(),
                    installing_since: s
                        .filter(|s| s.running && agents::installed_by(&channel.command).is_some())
                        .and_then(|s| s.started.duration_since(std::time::UNIX_EPOCH).ok())
                        .map(|d| d.as_millis() as i64),
                    channel,
                }
            })
            .collect())
    }

    fn created(&self, ch: AppResult<Channel>) -> AppResult<Channel> {
        let ch = ch?;
        self.emit_change(Change::Created, Some(&ch));
        Ok(ch)
    }

    pub fn create_channel(
        &self,
        name: &str,
        dir: &str,
        agent: &str,
        command: &str,
    ) -> AppResult<Channel> {
        known_agent(agent)?;
        self.created(
            self.state()
                .with(|s| channels::create(&s.conn, name, dir, agent, command)),
        )
    }

    /// Agent or folder changes take effect from the next launch. `revision` is the one the person was editing; if the
    /// channel has changed since, the edit is refused with a conflict.
    pub fn edit_channel(
        &self,
        id: i64,
        revision: i64,
        name: &str,
        dir: &str,
        agent: &str,
        command: &str,
    ) -> AppResult<Channel> {
        known_agent(agent)?;
        let ch = self
            .state()
            .with(|s| channels::update(&s.conn, id, revision, name, dir, agent, command))?;
        self.emit_change(Change::Edited, Some(&ch));
        Ok(ch)
    }

    pub fn rename_channel(&self, id: i64, name: &str) -> AppResult<Channel> {
        let ch = self.state().with(|s| channels::rename(&s.conn, id, name))?;
        self.emit_change(Change::Renamed, Some(&ch));
        Ok(ch)
    }

    pub fn reorder_channels(&self, ids: &[i64]) -> AppResult<Vec<Channel>> {
        let list = self.state().with(|s| channels::reorder(&s.conn, ids))?;
        self.emit_change(Change::Reordered, None);
        Ok(list)
    }

    /// Stop whatever runs in the channel and remove it. One that is already gone isn't an error.
    pub fn delete_channel(&self, id: i64) -> AppResult<()> {
        let op = self.op(id);
        let _turn = lock(&op);
        let ch = match self.channel(id) {
            Ok(ch) => Some(ch),
            Err(AppError::NotFound(_)) => None,
            Err(e) => return Err(e),
        };
        if let Some((tm, name)) = self.tmux_for(id)
            && self.session_exists(id, &tm, &name)
        {
            tm.kill(&name);
        }
        self.state().terminals.close(id);
        self.state().with(|s| {
            crate::flow::restore::forget(&s.conn, id)?;
            crate::store::tasks::unlink_channel(&s.conn, id, crate::store::now_ms())?;
            channels::delete(&s.conn, id)
        })?;
        // The id may be given to a new channel.
        let inner = self.inner();
        lock(&inner.in_tmux).remove(&id);
        set(&inner.agent_dark, id, None);
        set(&inner.scrolled, id, None);
        if ch.is_some() {
            self.emit_change(Change::Deleted, ch.as_ref());
        }
        Ok(())
    }

    /// New terminal: the user's regular shell in the home folder, in tmux like the agents. Name is
    /// "<base> N" with the first free number; the UI supplies `base` in its language.
    pub fn create_terminal(&self, base: &str) -> AppResult<Channel> {
        let home = home().ok_or_else(|| AppError::Invalid(tr!(NoHomeDir)))?;
        self.created(self.state().with(|s| {
            let name = channels::terminal_name(&channels::list(&s.conn)?, base.trim());
            channels::create(&s.conn, &name, &home, agents::CUSTOM, "")
        }))
    }

    /// "Install": an "Installing …" channel with the official command in the home folder. The user sees all output and
    /// presses "Start" themselves (consent is given in the plan dialog beforehand).
    pub fn create_installer(&self, agent: &str) -> AppResult<Channel> {
        let a = agents::find(agent)
            .ok_or_else(|| AppError::Invalid(tr!(UnknownAgent, agent = agent)))?;
        let cmd = a
            .install_command()
            .ok_or_else(|| AppError::Invalid(tr!(AgentManualInstall, agent = a.name)))?;
        let home = home().ok_or_else(|| AppError::Other(tr!(NoHomeDir)))?;
        let command = if cfg!(windows) && cmd.contains("irm ") {
            let note = tr!(InstallDownloading, agent = a.name).to_string();
            crate::flow::windows::install_line(cmd, &note)
        } else {
            cmd.to_string()
        };
        let name = tr!(InstallChannelName, agent = a.name).to_string();
        self.created(
            self.state()
                .with(|s| channels::create(&s.conn, &name, &home, agents::CUSTOM, &command)),
        )
    }
}
