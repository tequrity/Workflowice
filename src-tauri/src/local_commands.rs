//! Commands of the own agent: its settings, Start and Stop of the model on this computer, and the conversation in a
//! Flow channel whose agent is [`LOCAL_AGENT`]. The model server is one per app, whatever profile is open; a turn runs
//! in the background and reports to the window through the `local-agent` event, the server through `local-status`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::error::{AppError, AppResult};
use crate::flow::agents;
use crate::flow::events::{self, FlowEvent};
use crate::flow_service::Flow;
use crate::local::agent::{self, Ask, Decision, Event, Host, Setup};
use crate::local::client::{self, Endpoint};
use crate::local::server::{self, Running, Status};
use crate::local::{project, runtime, tools::Workspace};
use crate::state::AppState;
use crate::store::{agent_keys, channels, local_messages, settings};

/// The agent id of a Flow channel that talks to the own agent.
pub const LOCAL_AGENT: &str = agents::LOCAL;
const SETTING: &str = "localAgent";
/// Where the key of a server elsewhere is kept (`agent_keys`).
const REMOTE_KEY: &str = "local-remote";
const STATUS_EVENT: &str = "local-status";
const AGENT_EVENT: &str = "local-agent";
/// Context when nothing else is known: what agents need (their instructions and tools alone take thousands of tokens).
/// llama.cpp keeps what does not fit in video memory in main memory.
pub const DEFAULT_CONTEXT: u64 = 65536;

/// The own agent's settings (profile setting `localAgent`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    /// `local`: the model on this computer; `remote`: a server elsewhere.
    pub source: String,
    pub model_dir: String,
    /// A file in `model_dir`; empty: the first model there.
    pub model_file: String,
    /// Context in tokens for the model on this computer; 0: as much as fits.
    pub context: u64,
    /// llama.cpp build: `cuda`, `vulkan`, `cpu`; empty: chosen by the video card.
    pub variant: String,
    /// The user's own `llama-server`; empty: the official build the app downloads.
    pub server_path: String,
    /// Extra llama.cpp arguments, separated by spaces.
    pub extra: String,
    pub remote_url: String,
    pub remote_model: String,
    pub remote_context: u64,
    pub allow_writes: bool,
    pub allow_commands: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            source: "local".into(),
            model_dir: String::new(),
            model_file: String::new(),
            context: DEFAULT_CONTEXT,
            variant: String::new(),
            server_path: String::new(),
            extra: String::new(),
            remote_url: String::new(),
            remote_model: String::new(),
            remote_context: DEFAULT_CONTEXT,
            allow_writes: false,
            allow_commands: false,
        }
    }
}

impl Config {
    /// The model file to load.
    pub fn model(&self) -> Option<PathBuf> {
        let dir = Path::new(self.model_dir.trim());
        if self.model_dir.trim().is_empty() {
            return None;
        }
        let models = server::models_in(dir);
        if self.model_file.is_empty() {
            return models.into_iter().next();
        }
        models.into_iter().find(|m| {
            m.file_name()
                .is_some_and(|n| n.to_string_lossy() == self.model_file)
        })
    }
}

/// The app's own-agent state: the server and the running turns.
#[derive(Default)]
pub struct LocalState {
    server: Mutex<Option<Running>>,
    status: Mutex<Option<Status>>,
    /// Each Start or Stop gets a new number; a start that is no longer the latest gives up.
    generation: AtomicU64,
    context: AtomicU64,
    /// Per channel: the stop signal and the conversation of the turn running there.
    turns: Mutex<HashMap<i64, (tokio::sync::watch::Sender<bool>, String)>>,
    asks: Mutex<HashMap<u64, Pending>>,
}

struct Pending {
    channel: i64,
    ask: Ask,
    answer: tokio::sync::oneshot::Sender<Decision>,
}

impl LocalState {
    fn status(&self) -> Status {
        self.status
            .lock()
            .ok()
            .and_then(|s| s.clone())
            .unwrap_or(Status::Stopped)
    }

    fn set(&self, app: &AppHandle, s: Status) {
        if let Ok(mut g) = self.status.lock() {
            *g = Some(s.clone());
        }
        let _ = app.emit(STATUS_EVENT, s);
    }

    /// Conversations with a turn running here: not merged from another computer meanwhile, and announced as busy.
    pub fn busy_conversations(&self) -> HashSet<String> {
        self.turns
            .lock()
            .map(|t| t.values().map(|(_, c)| c.clone()).collect())
            .unwrap_or_default()
    }

    /// Stops the model and frees its memory (on Stop and when the app quits).
    pub fn shutdown(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        if let Ok(turns) = self.turns.lock() {
            for (t, _) in turns.values() {
                let _ = t.send(true);
            }
        }
        let running = self.server.lock().ok().and_then(|mut s| s.take());
        if let Some(r) = running {
            r.stop();
        }
    }
}

type S<'a> = State<'a, AppState>;
type L<'a> = State<'a, LocalState>;

fn config(state: &AppState) -> AppResult<Config> {
    state.with(|s| {
        Ok(settings::get(&s.conn, SETTING)?
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default())
    })
}

fn other(e: impl std::fmt::Display) -> AppError {
    AppError::Other(e.to_string().into())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalInfo {
    config: Config,
    status: Status,
    /// Model files in the chosen folder.
    models: Vec<String>,
    /// The llama.cpp build this computer would use, and whether it is already downloaded.
    variant: String,
    variant_size: u64,
    installed: bool,
    remote_key: bool,
}

#[tauri::command]
pub async fn local_info(state: S<'_>, local: L<'_>) -> AppResult<LocalInfo> {
    let config = config(&state)?;
    let models = if config.model_dir.trim().is_empty() {
        Vec::new()
    } else {
        server::models_in(Path::new(config.model_dir.trim()))
            .iter()
            .filter_map(|m| m.file_name().map(|n| n.to_string_lossy().into_owned()))
            .collect()
    };
    let v = chosen_variant(&config);
    let installed =
        !config.server_path.trim().is_empty() || runtime::installed(&state.data_dir, v).is_some();
    let remote_key = state.with(|s| agent_keys::has(&s.conn, REMOTE_KEY))?;
    Ok(LocalInfo {
        status: local.status(),
        models,
        variant: v.id.into(),
        variant_size: v.size(),
        installed,
        remote_key,
        config,
    })
}

fn chosen_variant(c: &Config) -> &'static runtime::Variant {
    runtime::variant(&c.variant).unwrap_or_else(runtime::pick)
}

#[tauri::command]
pub async fn local_config_save(state: S<'_>, config: Config) -> AppResult<()> {
    let v = serde_json::to_value(&config)?;
    state.with(|s| settings::set(&s.conn, SETTING, &v))
}

#[tauri::command]
pub async fn local_key_set(state: S<'_>, key: Option<String>) -> AppResult<()> {
    state.with(|s| agent_keys::set(&s.conn, REMOTE_KEY, key.as_deref()))
}

/// Model files in a folder, for the picker before the folder is saved.
#[tauri::command]
pub async fn local_models(dir: String) -> AppResult<Vec<String>> {
    Ok(server::models_in(Path::new(&dir))
        .iter()
        .filter_map(|m| m.file_name().map(|n| n.to_string_lossy().into_owned()))
        .collect())
}

/// Starts the model on this computer: downloads llama.cpp the first time, then loads the model. Returns at once; the
/// progress comes as `local-status`.
#[tauri::command]
pub async fn local_start(app: AppHandle, state: S<'_>, local: L<'_>) -> AppResult<()> {
    let c = config(&state)?;
    let model = c
        .model()
        .ok_or_else(|| AppError::Invalid(crate::tr!(LocalNoModel)))?;
    if matches!(
        local.status(),
        Status::Loading | Status::Installing { .. } | Status::Ready { .. }
    ) {
        return Ok(());
    }
    let generation = local.generation.fetch_add(1, Ordering::SeqCst) + 1;
    let data = state.data_dir.clone();
    tauri::async_runtime::spawn(async move {
        let local = app.state::<LocalState>();
        let fail = |message: String, log: Vec<String>| {
            let local = app.state::<LocalState>();
            if local.generation.load(Ordering::SeqCst) == generation {
                local.set(&app, Status::Failed { message, log });
            }
        };
        let server_path = if !c.server_path.trim().is_empty() {
            PathBuf::from(c.server_path.trim())
        } else {
            let v = chosen_variant(&c);
            match runtime::installed(&data, v) {
                Some(p) => p,
                None => {
                    local.set(
                        &app,
                        Status::Installing {
                            done: 0,
                            total: Some(v.size()),
                        },
                    );
                    let mut last = 0;
                    let r = runtime::install(&data, v, |done, total| {
                        // About a hundred updates for the whole download, not one per packet.
                        if done - last >= total / 100 || done == total {
                            last = done;
                            app.state::<LocalState>().set(
                                &app,
                                Status::Installing {
                                    done,
                                    total: Some(total),
                                },
                            );
                        }
                    })
                    .await;
                    match r {
                        Ok(p) => p,
                        Err(e) => {
                            return fail(
                                crate::tr!(LocalDownloadFailed, error = e).to_string(),
                                Vec::new(),
                            );
                        }
                    }
                }
            }
        };
        if local.generation.load(Ordering::SeqCst) != generation {
            return;
        }
        local.set(&app, Status::Loading);
        let opts = server::Options {
            server: server_path,
            model,
            context: c.context,
            extra: c.extra.split_whitespace().map(str::to_string).collect(),
        };
        let app2 = app.clone();
        let started = tokio::task::spawn_blocking(move || {
            server::start(&opts, || {
                app2.state::<LocalState>().generation.load(Ordering::SeqCst) == generation
            })
        })
        .await;
        let running = match started {
            Ok(Ok(r)) => r,
            Ok(Err((m, _))) if m == "stopped" => return,
            Ok(Err((m, log))) => return fail(m, log),
            Err(e) => return fail(e.to_string(), Vec::new()),
        };
        let ep = Endpoint {
            base: running.base(),
            key: Some(running.key.clone()),
            model: running.model.clone(),
        };
        let context = props_context(&ep).await.unwrap_or(if c.context > 0 {
            c.context
        } else {
            DEFAULT_CONTEXT
        });
        let model = running.model.clone();
        {
            let Ok(mut slot) = local.server.lock() else {
                return;
            };
            if local.generation.load(Ordering::SeqCst) != generation {
                drop(slot);
                running.stop();
                return;
            }
            *slot = Some(running);
        }
        local.context.store(context, Ordering::SeqCst);
        local.set(&app, Status::Ready { model, context });
        watch(app.clone(), generation);
    });
    Ok(())
}

/// The context size the server really has (`GET /props`), which differs from the setting when it is "as much as
/// fits".
async fn props_context(ep: &Endpoint) -> Option<u64> {
    let http = client::http().ok()?;
    let root = ep.base.trim_end_matches("/v1");
    let mut req = http.get(format!("{root}/props"));
    if let Some(k) = &ep.key {
        req = req.bearer_auth(k);
    }
    let v: Value = req.send().await.ok()?.json().await.ok()?;
    v.get("default_generation_settings")
        .and_then(|g| g.get("n_ctx"))
        .or_else(|| v.get("n_ctx"))
        .and_then(Value::as_u64)
}

/// Notices a server that died on its own (out of memory, a driver error) and says so.
fn watch(app: AppHandle, generation: u64) {
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(std::time::Duration::from_secs(2));
            let local = app.state::<LocalState>();
            if local.generation.load(Ordering::SeqCst) != generation {
                return;
            }
            let Ok(mut slot) = local.server.lock() else {
                return;
            };
            let Some(r) = slot.as_mut() else { return };
            if !r.alive() {
                let log = r.log();
                *slot = None;
                drop(slot);
                local.set(
                    &app,
                    Status::Failed {
                        message: server::failure(&log, false),
                        log,
                    },
                );
                return;
            }
        }
    });
}

#[tauri::command]
pub async fn local_stop(app: AppHandle, local: L<'_>) -> AppResult<()> {
    let l = local.inner();
    tauri::async_runtime::spawn_blocking({
        let app = app.clone();
        move || app.state::<LocalState>().shutdown()
    })
    .await
    .map_err(other)?;
    l.set(&app, Status::Stopped);
    Ok(())
}

/// Model names of a server elsewhere, to choose one.
#[tauri::command]
pub async fn local_remote_models(state: S<'_>, url: String) -> AppResult<Vec<String>> {
    let key = state.with(|s| agent_keys::get(&s.conn, REMOTE_KEY))?;
    let ep = Endpoint {
        base: Endpoint::base_of(&url),
        key,
        model: String::new(),
    };
    client::models(&client::http().map_err(other)?, &ep)
        .await
        .map_err(other)
}

/// The project of a channel: set by hand, or found from its folder.
fn project_of(state: &AppState, channel: i64) -> AppResult<(String, String, bool)> {
    let (ch, manual) = state.with(|s| {
        Ok((
            channels::get(&s.conn, channel)?,
            local_messages::channel_project(&s.conn, channel)?,
        ))
    })?;
    let auto = project::auto(Path::new(&ch.dir));
    Ok(match manual {
        Some(m) => (m, auto, true),
        None => (auto.clone(), auto, false),
    })
}

/// The conversations of a channel's project.
#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Conversations {
    pub project: String,
    /// The project found from the folder (shown when the project was set by hand).
    auto: String,
    manual: bool,
    pub list: Vec<ConvItem>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConvItem {
    #[serde(flatten)]
    pub info: local_messages::ConvInfo,
    /// A turn is running in it on another of the person's computers.
    pub busy_elsewhere: bool,
}

#[tauri::command]
pub async fn local_conversations(state: S<'_>, channel: i64) -> AppResult<Conversations> {
    conversations(&state, channel)
}

pub fn conversations(state: &AppState, channel: i64) -> AppResult<Conversations> {
    let (project, auto, manual) = project_of(state, channel)?;
    let list = state.with(|s| {
        local_messages::adopt(&s.conn, channel, &project)?;
        local_messages::conversations(&s.conn, &project)
    })?;
    let elsewhere = crate::local_peers::busy_elsewhere();
    Ok(Conversations {
        project,
        auto,
        manual,
        list: list
            .into_iter()
            .map(|info| ConvItem {
                busy_elsewhere: elsewhere.contains(&info.id),
                info,
            })
            .collect(),
    })
}

/// Set the project of a channel by hand (empty: found from the folder again).
#[tauri::command]
pub async fn local_project_set(state: S<'_>, channel: i64, project: String) -> AppResult<()> {
    state.with(|s| local_messages::set_channel_project(&s.conn, channel, &project))
}

#[tauri::command]
pub async fn local_history(state: S<'_>, conversation: String) -> AppResult<Vec<Value>> {
    state.with(|s| local_messages::list(&s.conn, &conversation))
}

/// Another device names a channel and a conversation: the conversation must be one of the channel's project.
pub fn check_in(state: &AppState, channel: i64, conversation: &str) -> AppResult<()> {
    let (project, ..) = project_of(state, channel)?;
    let of = state.with(|s| local_messages::project_of(&s.conn, conversation))?;
    match of == Some(project) {
        true => Ok(()),
        false => Err(AppError::NotFound(crate::tr!(WhatConversation))),
    }
}

/// Delete a conversation here and on the person's other computers.
#[tauri::command]
pub async fn local_delete(state: S<'_>, local: L<'_>, conversation: String) -> AppResult<()> {
    if local.busy_conversations().contains(&conversation) {
        return Err(AppError::Conflict(crate::tr!(LocalStillWorking)));
    }
    state.with(|s| local_messages::delete(&s.conn, &conversation))?;
    crate::local_peers::nudge();
    Ok(())
}

/// Channels with a turn in progress, and the questions waiting for an answer (after the window was reloaded).
#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Busy {
    channels: Vec<i64>,
    /// Per channel with a turn running: its conversation.
    pub conversations: HashMap<i64, String>,
    pub asks: Vec<AskView>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct AskView {
    pub id: u64,
    pub channel: i64,
    pub ask: Ask,
}

#[tauri::command]
pub async fn local_busy(local: L<'_>) -> AppResult<Busy> {
    Ok(busy(&local))
}

pub fn busy(local: &LocalState) -> Busy {
    let (channels, conversations) = local
        .turns
        .lock()
        .map(|t| {
            (
                t.keys().copied().collect(),
                t.iter().map(|(k, (_, c))| (*k, c.clone())).collect(),
            )
        })
        .unwrap_or_default();
    let asks = local
        .asks
        .lock()
        .map(|a| {
            a.iter()
                .map(|(id, p)| AskView {
                    id: *id,
                    channel: p.channel,
                    ask: p.ask.clone(),
                })
                .collect()
        })
        .unwrap_or_default();
    Busy {
        channels,
        conversations,
        asks,
    }
}

/// The user's message: starts a turn in the background.
#[tauri::command]
pub async fn local_send(
    app: AppHandle,
    channel: i64,
    conversation: Option<String>,
    text: String,
) -> AppResult<String> {
    send(&app, channel, conversation, &text)
}

pub fn send(
    app: &AppHandle,
    channel: i64,
    conversation: Option<String>,
    text: &str,
) -> AppResult<String> {
    let app = app.clone();
    let (state, local) = (app.state::<AppState>(), app.state::<LocalState>());
    let text = text.trim().to_string();
    if let Some(conv) = conversation.as_ref()
        && crate::local_peers::busy_elsewhere().contains(conv)
    {
        return Err(AppError::Conflict(crate::tr!(LocalBusyElsewhere)));
    }
    let c = config(&state)?;
    let (project, ..) = project_of(&state, channel)?;
    // A new conversation, or the given one if it is still there (it may have been deleted on another computer).
    let conv = state.with(|s| {
        Ok(match conversation {
            Some(id) if local_messages::project_of(&s.conn, &id)?.is_some() => id,
            _ => local_messages::create(&s.conn, &project)?,
        })
    })?;
    if text.is_empty() {
        return Ok(conv);
    }
    let (ch, history, remote_key) = state.with(|s| {
        Ok((
            channels::get(&s.conn, channel)?,
            local_messages::list(&s.conn, &conv)?,
            agent_keys::get(&s.conn, REMOTE_KEY)?,
        ))
    })?;
    let (ep, context) = if c.source == "remote" {
        if c.remote_url.trim().is_empty() {
            return Err(AppError::Invalid(crate::tr!(LocalNoAddress)));
        }
        let ctx = if c.remote_context > 0 {
            c.remote_context
        } else {
            DEFAULT_CONTEXT
        };
        (
            Endpoint {
                base: Endpoint::base_of(&c.remote_url),
                key: remote_key,
                model: c.remote_model.clone(),
            },
            ctx,
        )
    } else {
        let slot = local.server.lock().map_err(other)?;
        let r = slot
            .as_ref()
            .ok_or_else(|| other("the model is not running; start it in Settings → Own agent"))?;
        (
            Endpoint {
                base: r.base(),
                key: Some(r.key.clone()),
                model: r.model.clone(),
            },
            local.context.load(Ordering::SeqCst).max(4096),
        )
    };
    let ws = Workspace::new(Path::new(&ch.dir)).map_err(other)?;
    let (tx, rx) = tokio::sync::watch::channel(false);
    {
        let mut turns = local.turns.lock().map_err(other)?;
        if turns.contains_key(&channel) {
            return Err(AppError::Conflict(crate::tr!(LocalAlreadyWorking)));
        }
        turns.insert(channel, (tx, conv.clone()));
    }
    let mut setup = Setup {
        ws,
        ep,
        context,
        env: agents::shell_env(),
        allow_writes: c.allow_writes,
        allow_commands: c.allow_commands,
    };
    let conv_turn = conv.clone();
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let host = TauriHost {
            app: app.clone(),
            channel,
            uid: ch.uid,
            conversation: conv_turn.clone(),
            stop: rx.clone(),
        };
        agent::turn(&mut setup, &host, history, &text, rx).await;
        let local = app.state::<LocalState>();
        if let Ok(mut t) = local.turns.lock() {
            t.remove(&channel);
        }
        if let Ok(mut a) = local.asks.lock() {
            a.retain(|_, p| p.channel != channel);
        }
        crate::local_peers::nudge();
    });
    Ok(conv)
}

#[tauri::command]
pub async fn local_turn_stop(local: L<'_>, channel: i64) -> AppResult<()> {
    stop_turn(&local, channel)
}

pub fn stop_turn(local: &LocalState, channel: i64) -> AppResult<()> {
    if let Some((t, _)) = local.turns.lock().map_err(other)?.get(&channel) {
        let _ = t.send(true);
    }
    Ok(())
}

#[tauri::command]
pub async fn local_answer(local: L<'_>, id: u64, decision: Decision) -> AppResult<()> {
    let p = local.asks.lock().map_err(other)?.remove(&id);
    if let Some(p) = p {
        let _ = p.answer.send(decision);
    }
    Ok(())
}

/// An answer from another device: only to a question of this channel, and an error if it is no longer open.
pub fn answer_in(local: &LocalState, channel: i64, id: u64, decision: Decision) -> AppResult<()> {
    let mut asks = local.asks.lock().map_err(other)?;
    let gone = || AppError::Conflict(crate::tr!(AgentScreenChanged));
    if asks.get(&id).is_none_or(|p| p.channel != channel) {
        return Err(gone());
    }
    let p = asks.remove(&id).ok_or_else(gone)?;
    p.answer.send(decision).map_err(|_| gone())
}

struct TauriHost {
    app: AppHandle,
    channel: i64,
    /// The channel's permanent name.
    uid: String,
    conversation: String,
    stop: tokio::sync::watch::Receiver<bool>,
}

#[derive(Serialize, Clone)]
struct Out<'a> {
    channel: i64,
    conversation: &'a str,
    #[serde(flatten)]
    event: &'a Event,
}

impl Host for TauriHost {
    fn save(&self, message: &Value) -> Result<(), String> {
        self.app
            .state::<AppState>()
            .with(|s| local_messages::add(&s.conn, &self.conversation, message))
            .map_err(|e| e.to_string())
    }

    fn emit(&self, event: Event) {
        if let Some(flow) = self.app.try_state::<Flow>() {
            flow.events()
                .emit(&FlowEvent::OwnAgent(events::OwnAgentEvent {
                    uid: self.uid.clone(),
                    conversation: self.conversation.clone(),
                    event: serde_json::to_value(&event).unwrap_or_default(),
                }));
        }
        let _ = self.app.emit(
            AGENT_EVENT,
            Out {
                channel: self.channel,
                conversation: &self.conversation,
                event: &event,
            },
        );
    }

    async fn ask(&self, ask: Ask) -> Option<Decision> {
        let local = self.app.state::<LocalState>();
        // Another device may still show a question from before a restart: its number must not come up again.
        let id = crate::flow::pty::next_epoch();
        let (tx, rx) = tokio::sync::oneshot::channel();
        if let Ok(mut a) = local.asks.lock() {
            a.insert(
                id,
                Pending {
                    channel: self.channel,
                    ask: ask.clone(),
                    answer: tx,
                },
            );
        }
        self.emit(Event::Ask { id, ask });
        let mut stop = self.stop.clone();
        let answer = tokio::select! {
            a = rx => a.ok(),
            _ = stop.wait_for(|s| *s) => None,
        };
        if let Ok(mut a) = self.app.state::<LocalState>().asks.lock() {
            a.remove(&id);
        }
        answer
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_default_to_the_model_on_this_computer_with_prompts() {
        let c: Config = serde_json::from_value(serde_json::json!({})).unwrap();
        assert_eq!(c.source, "local");
        assert_eq!(c.context, DEFAULT_CONTEXT);
        assert!(!c.allow_writes && !c.allow_commands);
    }

    #[test]
    fn another_device_answers_only_an_open_question_of_the_channel_it_names() {
        let local = LocalState::default();
        let (tx, mut rx) = tokio::sync::oneshot::channel();
        local.asks.lock().unwrap().insert(
            7,
            Pending {
                channel: 1,
                ask: Ask::Command {
                    command: "ls".into(),
                },
                answer: tx,
            },
        );
        assert!(
            answer_in(&local, 2, 7, Decision::Allow).is_err(),
            "another channel"
        );
        assert!(
            answer_in(&local, 1, 8, Decision::Allow).is_err(),
            "no such question"
        );
        assert!(rx.try_recv().is_err());
        answer_in(&local, 1, 7, Decision::Deny).unwrap();
        assert_eq!(rx.try_recv(), Ok(Decision::Deny));
        assert!(
            answer_in(&local, 1, 7, Decision::Allow).is_err(),
            "answered already"
        );
    }

    #[test]
    fn the_model_is_the_chosen_file_or_the_first_one() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("b.gguf"), "x").unwrap();
        std::fs::write(d.path().join("a.gguf"), "x").unwrap();
        let mut c = Config {
            model_dir: d.path().to_string_lossy().into_owned(),
            ..Config::default()
        };
        assert!(c.model().unwrap().ends_with("a.gguf"));
        c.model_file = "b.gguf".into();
        assert!(c.model().unwrap().ends_with("b.gguf"));
        c.model_file = "gone.gguf".into();
        assert!(c.model().is_none());
        assert!(Config::default().model().is_none());
    }
}
