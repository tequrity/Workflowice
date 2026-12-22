//! Talks to the model over the OpenAI-compatible chat API that llama.cpp, vLLM, LM Studio and Ollama all serve
//! (`POST /v1/chat/completions` with `stream: true`). The answer arrives as server-sent events; [`Reply`] collects the
//! pieces: text, the model's reasoning, and tool calls whose arguments come in fragments.

use std::time::Duration;

use futures_util::StreamExt;
use serde_json::{Value, json};

/// Where the model is.
#[derive(Debug, Clone, PartialEq)]
pub struct Endpoint {
    /// Up to and including `/v1`, e.g. `http://127.0.0.1:8080/v1`.
    pub base: String,
    pub key: Option<String>,
    /// The model name; llama.cpp serves one model and ignores it, other servers need it.
    pub model: String,
}

impl Endpoint {
    /// The address the user typed (`host:port`, `http://host:port`, `…/v1`) as the API base.
    pub fn base_of(address: &str) -> String {
        let a = address.trim().trim_end_matches('/');
        let a = if a.contains("://") {
            a.to_string()
        } else {
            format!("http://{a}")
        };
        if a.ends_with("/v1") {
            a
        } else {
            format!("{a}/v1")
        }
    }
}

/// A piece of the answer as it arrives, for the screen.
#[derive(Debug, Clone, PartialEq)]
pub enum Delta {
    Text(String),
    Reasoning(String),
    /// The model started writing a call of this tool (its arguments follow, not shown while they arrive).
    Tool(String),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct RawCall {
    pub id: String,
    pub name: String,
    pub arguments: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Usage {
    /// Tokens of the whole conversation sent this time.
    pub prompt: u64,
    pub completion: u64,
    /// Generation speed reported by llama.cpp, tokens per second.
    pub speed: Option<f64>,
}

/// The whole answer.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reply {
    pub content: String,
    pub reasoning: String,
    pub calls: Vec<RawCall>,
    pub finish: Option<String>,
    pub usage: Option<Usage>,
}

impl Reply {
    /// Takes one `data:` payload of the stream. Returns what to show; `None` for `[DONE]` and for chunks with nothing
    /// visible.
    pub fn feed(&mut self, data: &str) -> Result<Vec<Delta>, String> {
        let data = data.trim();
        if data.is_empty() || data == "[DONE]" {
            return Ok(Vec::new());
        }
        let v: Value = serde_json::from_str(data)
            .map_err(|e| crate::tr!(LocalServerUnreadable, error = e).to_string())?;
        if let Some(err) = v.get("error") {
            return Err(error_text(err));
        }
        let mut out = Vec::new();
        if let Some(u) = v.get("usage").filter(|u| !u.is_null()) {
            let speed = v
                .get("timings")
                .and_then(|t| t.get("predicted_per_second"))
                .and_then(Value::as_f64);
            self.usage = Some(Usage {
                prompt: u.get("prompt_tokens").and_then(Value::as_u64).unwrap_or(0),
                completion: u
                    .get("completion_tokens")
                    .and_then(Value::as_u64)
                    .unwrap_or(0),
                speed,
            });
        }
        let Some(choice) = v.get("choices").and_then(|c| c.get(0)) else {
            return Ok(out);
        };
        if let Some(f) = choice.get("finish_reason").and_then(Value::as_str) {
            self.finish = Some(f.to_string());
        }
        let Some(delta) = choice.get("delta") else {
            return Ok(out);
        };
        // llama.cpp and vLLM call it reasoning_content, Ollama and some others reasoning.
        for key in ["reasoning_content", "reasoning"] {
            if let Some(r) = delta
                .get(key)
                .and_then(Value::as_str)
                .filter(|r| !r.is_empty())
            {
                self.reasoning.push_str(r);
                out.push(Delta::Reasoning(r.to_string()));
            }
        }
        if let Some(t) = delta
            .get("content")
            .and_then(Value::as_str)
            .filter(|t| !t.is_empty())
        {
            self.content.push_str(t);
            out.push(Delta::Text(t.to_string()));
        }
        for tc in delta
            .get("tool_calls")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let index = tc
                .get("index")
                .and_then(Value::as_u64)
                .unwrap_or(self.calls.len() as u64) as usize;
            while self.calls.len() <= index {
                self.calls.push(RawCall::default());
            }
            let call = &mut self.calls[index];
            if let Some(id) = tc.get("id").and_then(Value::as_str) {
                call.id.push_str(id);
            }
            if let Some(f) = tc.get("function") {
                if let Some(n) = f
                    .get("name")
                    .and_then(Value::as_str)
                    .filter(|n| !n.is_empty())
                {
                    let first = call.name.is_empty();
                    call.name.push_str(n);
                    if first {
                        out.push(Delta::Tool(call.name.clone()));
                    }
                }
                if let Some(a) = f.get("arguments").and_then(Value::as_str) {
                    call.arguments.push_str(a);
                }
            }
        }
        Ok(out)
    }
}

fn error_text(err: &Value) -> String {
    err.get("message")
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| err.to_string())
}

/// Splits a byte stream into `data:` payloads of server-sent events.
#[derive(Default)]
pub struct Events {
    buf: Vec<u8>,
}

impl Events {
    pub fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        self.buf.extend_from_slice(bytes);
        let mut out = Vec::new();
        while let Some(i) = self.buf.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = self.buf.drain(..=i).collect();
            let line = String::from_utf8_lossy(&line);
            let line = line.trim_end_matches(['\n', '\r']);
            if let Some(d) = line.strip_prefix("data:") {
                out.push(d.trim_start().to_string());
            }
        }
        out
    }
}

/// No byte from the server for this long: it hung. Processing a long prompt on a slow machine can take minutes, and
/// llama.cpp sends nothing meanwhile, so the limit is generous.
const SILENCE: Duration = Duration::from_secs(600);

pub fn http() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .use_preconfigured_tls(crate::github_update::tls().map_err(|e| e.to_string())?)
        .connect_timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())
}

/// One answer of the model. `on` gets the pieces as they arrive. `stop` resolving ends the answer early: dropping the
/// connection makes llama.cpp stop generating too. A stopped answer keeps what arrived, with `finish` = `"stopped"`.
pub async fn complete(
    http: &reqwest::Client,
    ep: &Endpoint,
    messages: &[Value],
    tools: &Value,
    mut on: impl FnMut(Delta),
    stop: impl std::future::Future<Output = ()>,
) -> Result<Reply, String> {
    let body = json!({
        "model": ep.model,
        "messages": messages,
        "tools": tools,
        "stream": true,
        "stream_options": {"include_usage": true},
    });
    let mut req = http
        .post(format!("{}/chat/completions", ep.base))
        .json(&body);
    if let Some(k) = ep.key.as_deref().filter(|k| !k.is_empty()) {
        req = req.bearer_auth(k);
    }
    tokio::pin!(stop);
    let resp = tokio::select! {
        r = req.send() => r.map_err(|e| unreachable(&ep.base, e))?,
        () = &mut stop => return Ok(Reply { finish: Some("stopped".into()), ..Default::default() }),
    };
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        let msg = serde_json::from_str::<Value>(&text)
            .ok()
            .and_then(|v| v.get("error").map(error_text))
            .unwrap_or(text);
        return Err(
            crate::tr!(LocalServerAnswered, status = status, detail = msg.trim()).to_string(),
        );
    }
    let mut reply = Reply::default();
    let mut events = Events::default();
    let mut body = resp.bytes_stream();
    loop {
        let next = tokio::select! {
            n = tokio::time::timeout(SILENCE, body.next()) => n,
            () = &mut stop => {
                reply.finish = Some("stopped".into());
                return Ok(reply);
            }
        };
        let chunk = match next {
            Err(_) => {
                return Err(
                    crate::tr!(LocalServerSilent, minutes = SILENCE.as_secs() / 60).to_string(),
                );
            }
            Ok(None) => break,
            Ok(Some(c)) => c.map_err(|e| crate::tr!(LocalServerBroke, error = e).to_string())?,
        };
        for data in events.push(&chunk) {
            for d in reply.feed(&data)? {
                on(d);
            }
        }
    }
    Ok(reply)
}

fn unreachable(base: &str, e: reqwest::Error) -> String {
    if e.is_connect() || e.is_timeout() {
        crate::tr!(LocalServerDown, address = base).to_string()
    } else {
        format!("the model server at {base}: {e}")
    }
}

/// The model names a server offers (`GET /v1/models`), to pick one for a server elsewhere.
pub async fn models(http: &reqwest::Client, ep: &Endpoint) -> Result<Vec<String>, String> {
    let mut req = http
        .get(format!("{}/models", ep.base))
        .timeout(Duration::from_secs(10));
    if let Some(k) = ep.key.as_deref().filter(|k| !k.is_empty()) {
        req = req.bearer_auth(k);
    }
    let resp = req.send().await.map_err(|e| unreachable(&ep.base, e))?;
    if !resp.status().is_success() {
        return Err(
            crate::tr!(LocalServerAnswered, status = resp.status(), detail = "").to_string(),
        );
    }
    let v: Value = resp.json().await.map_err(|e| e.to_string())?;
    Ok(v.get("data")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|m| m.get("id").and_then(Value::as_str).map(str::to_string))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_becomes_an_api_base() {
        assert_eq!(
            Endpoint::base_of("10.0.0.5:8080"),
            "http://10.0.0.5:8080/v1"
        );
        assert_eq!(Endpoint::base_of("https://gpu.lan/"), "https://gpu.lan/v1");
        assert_eq!(Endpoint::base_of(" http://h:1/v1 "), "http://h:1/v1");
    }

    #[test]
    fn events_are_split_across_chunks() {
        let mut e = Events::default();
        assert!(e.push(b"data: {\"a\"").is_empty());
        assert_eq!(
            e.push(b":1}\r\n\r\ndata: [DONE]\n"),
            vec!["{\"a\":1}", "[DONE]"]
        );
        assert!(e.push(b": keep-alive\n").is_empty());
    }

    #[test]
    fn text_reasoning_and_tool_calls_are_collected() {
        let mut r = Reply::default();
        let chunks = [
            r#"{"choices":[{"delta":{"reasoning_content":"think"}}]}"#,
            r#"{"choices":[{"delta":{"content":"Hel"}}]}"#,
            r#"{"choices":[{"delta":{"content":"lo"}}]}"#,
            r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"c1","function":{"name":"read_file","arguments":"{\"pa"}}]}}]}"#,
            r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"th\":\"a\"}"}}]}}]}"#,
            r#"{"choices":[{"delta":{"tool_calls":[{"index":1,"id":"c2","function":{"name":"search","arguments":"{}"}}]}}]}"#,
            r#"{"choices":[{"delta":{},"finish_reason":"tool_calls"}]}"#,
            r#"{"choices":[],"usage":{"prompt_tokens":100,"completion_tokens":7},"timings":{"predicted_per_second":15.5}}"#,
            "[DONE]",
        ];
        let mut shown = Vec::new();
        for c in chunks {
            shown.extend(r.feed(c).unwrap());
        }
        assert_eq!(
            shown,
            [
                Delta::Reasoning("think".into()),
                Delta::Text("Hel".into()),
                Delta::Text("lo".into()),
                Delta::Tool("read_file".into()),
                Delta::Tool("search".into()),
            ]
        );
        assert_eq!(r.content, "Hello");
        assert_eq!(
            r.calls[0],
            RawCall {
                id: "c1".into(),
                name: "read_file".into(),
                arguments: r#"{"path":"a"}"#.into()
            }
        );
        assert_eq!(r.calls[1].name, "search");
        assert_eq!(r.finish.as_deref(), Some("tool_calls"));
        assert_eq!(
            r.usage,
            Some(Usage {
                prompt: 100,
                completion: 7,
                speed: Some(15.5)
            })
        );
    }

    #[test]
    fn a_server_error_in_the_stream_is_an_error() {
        let mut r = Reply::default();
        let e = r
            .feed(r#"{"error":{"message":"context size exceeded"}}"#)
            .unwrap_err();
        assert_eq!(e, "context size exceeded");
        assert!(r.feed("not json").is_err());
    }

    /// A one-shot HTTP server that answers with `body` as an event stream.
    async fn serve(body: &'static str) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut s, _) = l.accept().await.unwrap();
            let mut buf = vec![0u8; 65536];
            let _ = s.read(&mut buf).await;
            let head =
                "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n";
            s.write_all(head.as_bytes()).await.unwrap();
            s.write_all(body.as_bytes()).await.unwrap();
        });
        format!("http://{addr}/v1")
    }

    #[tokio::test]
    async fn an_answer_streams_from_a_server() {
        let base = serve(concat!(
            "data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
            "data: [DONE]\n\n"
        ))
        .await;
        let ep = Endpoint {
            base,
            key: Some("k".into()),
            model: "m".into(),
        };
        let mut got = Vec::new();
        let r = complete(
            &http().unwrap(),
            &ep,
            &[json!({"role":"user","content":"x"})],
            &json!([]),
            |d| got.push(d),
            std::future::pending(),
        )
        .await
        .unwrap();
        assert_eq!(r.content, "Hi");
        assert_eq!(r.finish.as_deref(), Some("stop"));
        assert_eq!(got, [Delta::Text("Hi".into())]);
    }

    #[tokio::test]
    async fn a_server_that_is_not_there_is_explained() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        drop(l);
        let ep = Endpoint {
            base: format!("http://{addr}/v1"),
            key: None,
            model: String::new(),
        };
        let e = complete(
            &http().unwrap(),
            &ep,
            &[],
            &json!([]),
            |_| {},
            std::future::pending(),
        )
        .await
        .unwrap_err();
        assert_eq!(
            e,
            crate::tr!(LocalServerDown, address = format!("http://{addr}/v1")).to_string()
        );
    }

    #[tokio::test]
    async fn stopping_ends_the_answer_and_keeps_what_arrived() {
        let ep = Endpoint {
            base: serve("").await,
            key: None,
            model: String::new(),
        };
        let r = complete(&http().unwrap(), &ep, &[], &json!([]), |_| {}, async {})
            .await
            .unwrap();
        assert_eq!(r.finish.as_deref(), Some("stopped"));
    }
}
