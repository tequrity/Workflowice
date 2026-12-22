//! One turn of the own agent: the user's message goes to the model with the conversation and the tools; the model
//! answers, possibly asking for tool calls; reads are carried out at once, writes and commands after the user's
//! consent; the results go back to the model until it answers without a call. Everything the model sends and gets is
//! stored, so the conversation survives a restart.

use std::collections::HashMap;
use std::sync::Arc;

use serde::Serialize;
use serde_json::{Value, json};

use super::client::{self, Delta, Endpoint, Usage};
use super::tools::{Call, Effect, Workspace};

/// Calls the model may make in one turn before the turn is ended: a model in a loop would otherwise run forever.
pub const MAX_STEPS: usize = 60;
/// Tokens kept free for the answer.
const ANSWER_RESERVE: u64 = 4096;
/// Most recent messages whose tool results are never shortened to fit the context.
const KEEP_RECENT: usize = 8;

/// What the screen is told while a turn runs.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Event {
    /// The answer as it arrives.
    Text {
        text: String,
    },
    Reasoning {
        text: String,
    },
    /// The model is writing a call of this tool.
    Tool {
        name: String,
    },
    /// A message was added to the conversation (the stored form; the screen re-reads nothing).
    Message {
        message: Value,
    },
    /// A write or a command waits for the user (see [`Decision`]).
    Ask {
        id: u64,
        ask: Ask,
    },
    /// The turn ended. `stopped`: by the user.
    Done {
        stopped: bool,
        usage: Option<UsageView>,
    },
    Error {
        message: String,
    },
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UsageView {
    pub prompt: u64,
    pub completion: u64,
    pub speed: Option<f64>,
    pub context: u64,
}

/// What the user is asked to allow.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Ask {
    Write {
        path: String,
        diff: String,
        created: bool,
    },
    Command {
        command: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Decision {
    Allow,
    /// Allow this kind (writes, or commands) for the rest of the conversation in this window.
    AllowAll,
    Deny,
}

/// What the turn needs from the app: storage, the screen and the user's answers.
pub trait Host: Send + Sync {
    fn save(&self, message: &Value) -> Result<(), String>;
    fn emit(&self, event: Event);
    /// Waits for the user's decision on `ask`; `None` if the turn was stopped meanwhile.
    fn ask(&self, ask: Ask) -> impl std::future::Future<Output = Option<Decision>> + Send;
}

/// The settings of one turn.
pub struct Setup {
    pub ws: Workspace,
    pub ep: Endpoint,
    /// The model's context size in tokens.
    pub context: u64,
    pub env: Arc<HashMap<String, String>>,
    /// Writes and commands without asking.
    pub allow_writes: bool,
    pub allow_commands: bool,
}

/// Runs one turn: `history` is the conversation so far (already stored), `text` the user's new message. `stop`
/// resolves when the user presses Stop.
pub async fn turn<H: Host>(
    setup: &mut Setup,
    host: &H,
    mut history: Vec<Value>,
    text: &str,
    stop: tokio::sync::watch::Receiver<bool>,
) {
    let user = json!({"role": "user", "content": text});
    if let Err(e) = host.save(&user) {
        host.emit(Event::Error { message: e });
        return;
    }
    host.emit(Event::Message {
        message: user.clone(),
    });
    history.push(user);
    let http = match client::http() {
        Ok(h) => h,
        Err(e) => {
            host.emit(Event::Error { message: e });
            return;
        }
    };
    let tools = super::tools::schema();
    let system = system_prompt(setup.ws.root());
    let mut usage: Option<Usage> = None;
    for _ in 0..MAX_STEPS {
        let sent = fit(
            &system,
            &history,
            setup.context.saturating_sub(ANSWER_RESERVE),
        );
        let mut stop_rx = stop.clone();
        let stopped = async move {
            let _ = stop_rx.wait_for(|s| *s).await;
        };
        let reply = client::complete(
            &http,
            &setup.ep,
            &sent,
            &tools,
            |d| {
                host.emit(match d {
                    Delta::Text(text) => Event::Text { text },
                    Delta::Reasoning(text) => Event::Reasoning { text },
                    Delta::Tool(name) => Event::Tool { name },
                })
            },
            stopped,
        )
        .await;
        let reply = match reply {
            Ok(r) => r,
            Err(message) => {
                host.emit(Event::Error { message });
                return;
            }
        };
        if reply.usage.is_some() {
            usage = reply.usage.clone();
        }
        let was_stopped = reply.finish.as_deref() == Some("stopped");
        let calls: Vec<Value> = reply
            .calls
            .iter()
            .enumerate()
            .filter(|(_, c)| !c.name.is_empty())
            .map(|(i, c)| {
                let id = if c.id.is_empty() { format!("call_{i}") } else { c.id.clone() };
                json!({"id": id, "type": "function", "function": {"name": c.name, "arguments": c.arguments}})
            })
            .collect();
        // A stopped answer's half-written calls are dropped: they would be carried out without a complete request.
        let calls = if was_stopped { Vec::new() } else { calls };
        let mut message = json!({"role": "assistant", "content": reply.content});
        if !reply.reasoning.is_empty() {
            message["reasoning_content"] = json!(reply.reasoning);
        }
        if !calls.is_empty() {
            message["tool_calls"] = json!(calls);
        }
        if !reply.content.is_empty() || !calls.is_empty() || !reply.reasoning.is_empty() {
            if let Err(e) = host.save(&message) {
                host.emit(Event::Error { message: e });
                return;
            }
            host.emit(Event::Message {
                message: message.clone(),
            });
            history.push(message);
        }
        if was_stopped || calls.is_empty() {
            if !was_stopped && reply.finish.as_deref() == Some("length") {
                host.emit(Event::Error {
                    message: "The answer was cut: the model reached its length limit.".into(),
                });
            }
            host.emit(Event::Done {
                stopped: was_stopped,
                usage: view(&usage, setup.context),
            });
            return;
        }
        for c in &calls {
            let id = c["id"].as_str().unwrap_or_default().to_string();
            let name = c["function"]["name"]
                .as_str()
                .unwrap_or_default()
                .to_string();
            let raw = c["function"]["arguments"].as_str().unwrap_or_default();
            let (result, end) = match parse_args(raw) {
                Err(e) => (format!("Error: {e}"), false),
                Ok(args) => {
                    let call = Call { name, args };
                    carry_out(setup, host, &call).await
                }
            };
            let tool = json!({"role": "tool", "tool_call_id": id, "content": result});
            if let Err(e) = host.save(&tool) {
                host.emit(Event::Error { message: e });
                return;
            }
            host.emit(Event::Message {
                message: tool.clone(),
            });
            history.push(tool);
            if end || *stop.borrow() {
                host.emit(Event::Done {
                    stopped: true,
                    usage: view(&usage, setup.context),
                });
                return;
            }
        }
    }
    host.emit(Event::Error {
        message: crate::tr!(LocalTooManySteps, steps = MAX_STEPS).to_string(),
    });
    host.emit(Event::Done {
        stopped: false,
        usage: view(&usage, setup.context),
    });
}

/// Carries out one call. `true` in the result ends the turn: the user declined, or the turn was stopped while asking.
async fn carry_out<H: Host>(setup: &mut Setup, host: &H, call: &Call) -> (String, bool) {
    let effect = match setup.ws.effect(call) {
        Ok(e) => e,
        Err(e) => return (format!("Error: {e}"), false),
    };
    let ask = match &effect {
        Effect::Read => None,
        Effect::Write { .. } if setup.allow_writes => None,
        Effect::Command { .. } if setup.allow_commands => None,
        Effect::Write {
            path,
            before,
            after,
        } => Some(Ask::Write {
            path: path.clone(),
            diff: diff(before.as_deref().unwrap_or(""), after),
            created: before.is_none(),
        }),
        Effect::Command { command } => Some(Ask::Command {
            command: command.clone(),
        }),
    };
    if let Some(ask) = ask {
        let command = matches!(ask, Ask::Command { .. });
        match host.ask(ask).await {
            None => return ("The user stopped the turn before answering.".into(), true),
            Some(Decision::Deny) => {
                return (
                    "The user declined this. Wait for their instructions.".into(),
                    true,
                );
            }
            Some(Decision::AllowAll) if command => setup.allow_commands = true,
            Some(Decision::AllowAll) => setup.allow_writes = true,
            Some(Decision::Allow) => {}
        }
    }
    let ws = setup.ws.clone();
    let env = setup.env.clone();
    let call = call.clone();
    let out = tokio::task::spawn_blocking(move || ws.run(&call, &env))
        .await
        .unwrap_or_else(|e| format!("Error: {e}"));
    (out, false)
}

/// The model's arguments as a JSON object. Some models send an empty string for a call without arguments.
fn parse_args(raw: &str) -> Result<Value, String> {
    if raw.trim().is_empty() {
        return Ok(json!({}));
    }
    match serde_json::from_str::<Value>(raw) {
        Ok(v @ Value::Object(_)) => Ok(v),
        Ok(_) => Err("the arguments must be a JSON object".into()),
        Err(e) => Err(format!(
            "the arguments are not valid JSON ({e}); send the call again"
        )),
    }
}

/// A unified diff of a write, for the consent card.
pub fn diff(before: &str, after: &str) -> String {
    similar::TextDiff::from_lines(before, after)
        .unified_diff()
        .context_radius(3)
        .to_string()
}

fn view(u: &Option<Usage>, context: u64) -> Option<UsageView> {
    u.as_ref().map(|u| UsageView {
        prompt: u.prompt,
        completion: u.completion,
        speed: u.speed,
        context,
    })
}

/// The instructions the model gets before the conversation. The project's own instructions for agents
/// (`AGENTS.md`, `CLAUDE.md`), if any, are added: they say how this project is built and tested.
pub fn system_prompt(root: &std::path::Path) -> String {
    let os = if cfg!(windows) {
        "Windows"
    } else if cfg!(target_os = "macos") {
        "macOS"
    } else {
        "Linux"
    };
    let today = chrono::Local::now().format("%Y-%m-%d");
    let mut s = format!(
        "You are a coding agent working in the project folder {root} on {os}. Today is {today}.\n\
         You help the user with their project: read and search its files with the tools, change files with edit_file \
         or write_file, and run commands with run_command. Paths are relative to the project folder; you cannot reach \
         files outside it.\n\
         Work like this:\n\
         - Look before you change: read the relevant files and search for usages first.\n\
         - Prefer small, exact edits with edit_file; copy old_text exactly from what you read.\n\
         - After a change, check it when you can (build, tests, linters) with run_command.\n\
         - The user approves each write and command; if they decline, stop and ask what they want instead.\n\
         - Be concise. Answer in the language the user writes in. Use Markdown for code.\n\
         - Do not guess file contents; read them.",
        root = root.display()
    );
    for name in ["AGENTS.md", "CLAUDE.md"] {
        let p = root.join(name);
        if let Ok(text) = std::fs::read_to_string(&p) {
            let text = super::tools::head_tail(&text, 20_000);
            s.push_str(&format!(
                "\n\nThe project's instructions from {name}:\n{text}"
            ));
            break;
        }
    }
    s
}

/// A rough token count: about three characters per token for code and mixed languages. Erring high keeps the request
/// inside the context.
fn tokens(v: &Value) -> u64 {
    (v.to_string().len() as u64).div_ceil(3)
}

/// The messages to send: the system prompt and as much of the conversation as fits in `budget` tokens. Old tool
/// results are shortened first, then the oldest exchanges are left out whole (a tool result is never sent without the
/// call it answers). Only the fields the model needs are sent: its earlier reasoning is not.
pub fn fit(system: &str, history: &[Value], budget: u64) -> Vec<Value> {
    let mut msgs: Vec<Value> = history.iter().map(clean).collect();
    let total = |m: &[Value]| -> u64 { tokens(&json!(system)) + m.iter().map(tokens).sum::<u64>() };
    let recent = msgs.len().saturating_sub(KEEP_RECENT);
    let mut i = 0;
    while total(&msgs) > budget && i < recent {
        if msgs[i]["role"] == "tool" && msgs[i]["content"].as_str().is_some_and(|c| c.len() > 200) {
            msgs[i]["content"] = json!("[old output left out to save context]");
        }
        i += 1;
    }
    // Leave out the oldest exchanges: everything up to the next user message.
    while total(&msgs) > budget && msgs.len() > 1 {
        let next_user = msgs
            .iter()
            .skip(1)
            .position(|m| m["role"] == "user")
            .map(|p| p + 1);
        match next_user {
            Some(n) if n < msgs.len() => {
                msgs.drain(..n);
            }
            _ => break,
        }
    }
    let mut out = vec![json!({"role": "system", "content": system})];
    out.extend(msgs);
    out
}

fn clean(m: &Value) -> Value {
    let mut c =
        json!({"role": m["role"], "content": m.get("content").cloned().unwrap_or(json!(""))});
    if c["content"].is_null() {
        c["content"] = json!("");
    }
    for k in ["tool_calls", "tool_call_id"] {
        if let Some(v) = m.get(k) {
            c[k] = v.clone();
        }
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Fake {
        saved: Mutex<Vec<Value>>,
        events: Mutex<Vec<Event>>,
        answers: Mutex<Vec<Option<Decision>>>,
    }

    impl Host for Fake {
        fn save(&self, m: &Value) -> Result<(), String> {
            self.saved.lock().unwrap().push(m.clone());
            Ok(())
        }
        fn emit(&self, e: Event) {
            self.events.lock().unwrap().push(e);
        }
        async fn ask(&self, ask: Ask) -> Option<Decision> {
            self.events.lock().unwrap().push(Event::Ask { id: 0, ask });
            self.answers.lock().unwrap().remove(0)
        }
    }

    /// A model server that answers each request with the next scripted stream, and records the requests.
    async fn model(script: Vec<String>) -> (String, Arc<Mutex<Vec<Value>>>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let rec = seen.clone();
        tokio::spawn(async move {
            for body in script {
                let (mut s, _) = l.accept().await.unwrap();
                let mut req = Vec::new();
                let mut buf = vec![0u8; 65536];
                loop {
                    let n = s.read(&mut buf).await.unwrap();
                    req.extend_from_slice(&buf[..n]);
                    let t = String::from_utf8_lossy(&req).to_string();
                    if let Some((head, rest)) = t.split_once("\r\n\r\n") {
                        let len = head
                            .lines()
                            .find_map(|l| {
                                l.to_ascii_lowercase()
                                    .strip_prefix("content-length:")
                                    .map(|v| v.trim().parse::<usize>().unwrap())
                            })
                            .unwrap_or(0);
                        if rest.len() >= len {
                            rec.lock()
                                .unwrap()
                                .push(serde_json::from_str(rest).unwrap());
                            break;
                        }
                    }
                }
                let head = "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n";
                s.write_all(head.as_bytes()).await.unwrap();
                s.write_all(body.as_bytes()).await.unwrap();
            }
        });
        (format!("http://{addr}/v1"), seen)
    }

    fn says(text: &str) -> String {
        format!(
            "data: {}\n\ndata: {}\n\ndata: [DONE]\n\n",
            json!({"choices":[{"delta":{"content": text}}]}),
            json!({"choices":[{"delta":{},"finish_reason":"stop"}],"usage":{"prompt_tokens":50,"completion_tokens":5}})
        )
    }

    fn calls(name: &str, args: Value) -> String {
        format!(
            "data: {}\n\ndata: {}\n\ndata: [DONE]\n\n",
            json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":"c1","function":{"name": name,"arguments": args.to_string()}}]}}]}),
            json!({"choices":[{"delta":{},"finish_reason":"tool_calls"}]})
        )
    }

    async fn run(
        script: Vec<String>,
        answers: Vec<Option<Decision>>,
    ) -> (tempfile::TempDir, Fake, Vec<Value>) {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("a.txt"), "old\n").unwrap();
        let (base, seen) = model(script).await;
        let mut setup = Setup {
            ws: Workspace::new(d.path()).unwrap(),
            ep: Endpoint {
                base,
                key: None,
                model: "m".into(),
            },
            context: 32768,
            env: Arc::new(std::env::vars().collect()),
            allow_writes: false,
            allow_commands: false,
        };
        let host = Fake {
            answers: Mutex::new(answers),
            ..Default::default()
        };
        let (_tx, rx) = tokio::sync::watch::channel(false);
        turn(&mut setup, &host, Vec::new(), "hello", rx).await;
        let seen = seen.lock().unwrap().clone();
        (d, host, seen)
    }

    #[tokio::test]
    async fn a_plain_answer_is_stored_and_ends_the_turn() {
        let (_d, host, seen) = run(vec![says("Hi there")], vec![]).await;
        let saved = host.saved.lock().unwrap();
        assert_eq!(saved.len(), 2);
        assert_eq!(saved[1]["content"], "Hi there");
        assert_eq!(seen[0]["messages"][0]["role"], "system");
        assert_eq!(seen[0]["messages"][1]["content"], "hello");
        assert!(seen[0]["tools"].as_array().unwrap().len() == 6);
        let ev = host.events.lock().unwrap();
        assert!(
            matches!(ev.last(), Some(Event::Done { stopped: false, usage: Some(u) }) if u.prompt == 50)
        );
    }

    #[tokio::test]
    async fn a_read_runs_without_asking_and_its_result_goes_back_to_the_model() {
        let (_d, host, seen) = run(
            vec![
                calls("read_file", json!({"path": "a.txt"})),
                says("It says old"),
            ],
            vec![],
        )
        .await;
        assert!(
            !host
                .events
                .lock()
                .unwrap()
                .iter()
                .any(|e| matches!(e, Event::Ask { .. }))
        );
        let second = &seen[1]["messages"];
        let tool = second
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["role"] == "tool")
            .unwrap();
        assert!(tool["content"].as_str().unwrap().contains("1\told"));
        assert_eq!(tool["tool_call_id"], "c1");
    }

    #[tokio::test]
    async fn an_edit_waits_for_consent_and_shows_a_diff() {
        let edit = calls(
            "edit_file",
            json!({"path": "a.txt", "old_text": "old", "new_text": "new"}),
        );
        let (d, host, _) = run(vec![edit, says("Done")], vec![Some(Decision::Allow)]).await;
        assert_eq!(
            std::fs::read_to_string(d.path().join("a.txt")).unwrap(),
            "new\n"
        );
        let ev = host.events.lock().unwrap();
        let ask = ev
            .iter()
            .find_map(|e| match e {
                Event::Ask {
                    ask: Ask::Write { diff, .. },
                    ..
                } => Some(diff.clone()),
                _ => None,
            })
            .unwrap();
        assert!(ask.contains("-old") && ask.contains("+new"), "{ask}");
    }

    #[tokio::test]
    async fn a_declined_edit_changes_nothing_and_ends_the_turn() {
        let edit = calls(
            "edit_file",
            json!({"path": "a.txt", "old_text": "old", "new_text": "new"}),
        );
        let (d, host, seen) = run(vec![edit], vec![Some(Decision::Deny)]).await;
        assert_eq!(
            std::fs::read_to_string(d.path().join("a.txt")).unwrap(),
            "old\n"
        );
        assert_eq!(
            seen.len(),
            1,
            "the model is not asked again after a refusal"
        );
        let saved = host.saved.lock().unwrap();
        assert!(
            saved.last().unwrap()["content"]
                .as_str()
                .unwrap()
                .contains("declined")
        );
        assert!(matches!(
            host.events.lock().unwrap().last(),
            Some(Event::Done { stopped: true, .. })
        ));
    }

    #[tokio::test]
    async fn allow_all_is_not_asked_again_for_the_same_kind() {
        let e1 = calls("write_file", json!({"path": "b.txt", "content": "1"}));
        let e2 = calls("write_file", json!({"path": "c.txt", "content": "2"}));
        let (d, host, _) = run(vec![e1, e2, says("ok")], vec![Some(Decision::AllowAll)]).await;
        assert!(d.path().join("b.txt").exists() && d.path().join("c.txt").exists());
        let asks = host
            .events
            .lock()
            .unwrap()
            .iter()
            .filter(|e| matches!(e, Event::Ask { .. }))
            .count();
        assert_eq!(asks, 1);
    }

    #[tokio::test]
    async fn broken_arguments_go_back_to_the_model_as_an_error() {
        let bad = format!(
            "data: {}\n\ndata: {}\n\n",
            json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":"c1","function":{"name":"read_file","arguments":"{\"path\": "}}]}}]}),
            json!({"choices":[{"delta":{},"finish_reason":"tool_calls"}]})
        );
        let (_d, _host, seen) = run(vec![bad, says("sorry")], vec![]).await;
        let tool = seen[1]["messages"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["role"] == "tool")
            .unwrap()
            .clone();
        assert!(tool["content"].as_str().unwrap().contains("not valid JSON"));
    }

    #[test]
    fn earlier_reasoning_is_not_sent_back() {
        let h =
            vec![json!({"role":"assistant","content":"a","reasoning_content":"secret thoughts"})];
        let out = fit("sys", &h, 100_000);
        assert!(out[1].get("reasoning_content").is_none());
    }

    #[test]
    fn a_long_conversation_is_cut_to_fit_without_orphan_tool_results() {
        let mut h = Vec::new();
        for i in 0..30 {
            h.push(json!({"role":"user","content": format!("question {i}")}));
            h.push(json!({"role":"assistant","content":"","tool_calls":[{"id":format!("c{i}"),"type":"function","function":{"name":"read_file","arguments":"{}"}}]}));
            h.push(
                json!({"role":"tool","tool_call_id":format!("c{i}"),"content":"x".repeat(3000)}),
            );
            h.push(json!({"role":"assistant","content":"answer"}));
        }
        let out = fit("sys", &h, 3000);
        assert!(out.iter().map(tokens).sum::<u64>() <= 3000 + 200);
        assert_eq!(
            out[1]["role"], "user",
            "it starts with a user message, not a tool result"
        );
        assert_eq!(out.last().unwrap()["content"], "answer");
        let all = fit("sys", &h, 10_000_000);
        assert_eq!(all.len(), h.len() + 1, "nothing is cut when it fits");
    }

    #[test]
    fn the_project_instructions_are_part_of_the_system_prompt() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("AGENTS.md"), "Run make check").unwrap();
        assert!(system_prompt(d.path()).contains("Run make check"));
    }
}

/// A turn against a real model server, for checking a model by hand:
/// `WF_LIVE_MODEL=http://127.0.0.1:PORT/v1 WF_LIVE_KEY=… cargo test --lib live_model -- --ignored --nocapture`.
#[cfg(test)]
mod live {
    use super::*;
    use std::sync::Mutex;

    struct Print(Mutex<Vec<Value>>);
    impl Host for Print {
        fn save(&self, m: &Value) -> Result<(), String> {
            self.0.lock().unwrap().push(m.clone());
            Ok(())
        }
        fn emit(&self, e: Event) {
            match e {
                Event::Message { message } if message["role"] != "user" => {
                    let calls = message
                        .get("tool_calls")
                        .map(|c| c.to_string())
                        .unwrap_or_default();
                    let content = message["content"].as_str().unwrap_or_default();
                    println!(
                        "[{}] {} {}",
                        message["role"],
                        super::super::tools::head_tail(content, 300),
                        calls
                    );
                }
                Event::Done { usage, .. } => println!("[done] {usage:?}"),
                Event::Error { message } => println!("[error] {message}"),
                _ => {}
            }
        }
        async fn ask(&self, _: Ask) -> Option<Decision> {
            Some(Decision::Allow)
        }
    }

    #[tokio::test]
    #[ignore]
    async fn live_model() {
        let Ok(base) = std::env::var("WF_LIVE_MODEL") else {
            return;
        };
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("src")).unwrap();
        std::fs::write(
            d.path().join("src/greet.py"),
            "def greet(name):\n    return 'Helo, ' + name\n\nprint(greet('world'))\n",
        )
        .unwrap();
        std::fs::write(d.path().join("README.md"), "A tiny greeting script.\n").unwrap();
        let mut setup = Setup {
            ws: Workspace::new(d.path()).unwrap(),
            ep: Endpoint {
                base,
                key: std::env::var("WF_LIVE_KEY").ok(),
                model: "m".into(),
            },
            context: 65536,
            env: Arc::new(std::env::vars().collect()),
            allow_writes: false,
            allow_commands: false,
        };
        let host = Print(Mutex::new(Vec::new()));
        let (_tx, rx) = tokio::sync::watch::channel(false);
        let t = std::time::Instant::now();
        turn(&mut setup, &host, Vec::new(), "The greeting is misspelled somewhere in this project. Find it, fix it, and run the script to check.", rx).await;
        println!("took {:?}", t.elapsed());
        println!(
            "file now: {}",
            std::fs::read_to_string(d.path().join("src/greet.py")).unwrap()
        );
    }
}
