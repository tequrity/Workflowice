//! A conversation of the own agent (kept in the app's database, see `store::local_messages`) as a [`Conversation`],
//! for the same export as the CLI agents' sessions.

use serde_json::Value;

use crate::flow::transcripts::{Conversation, Turn, Who};

/// Messages in the model's chat format: the person's, the agent's (with the tools it called) and tool results (left
/// out: what the tools returned is the agent's working material, not part of what was said).
pub fn conversation(id: &str, messages: &[Value]) -> Conversation {
    let mut turns: Vec<Turn> = vec![];
    for m in messages {
        let who = match m["role"].as_str() {
            Some("user") => Who::Person,
            Some("assistant") => Who::Agent,
            _ => continue,
        };
        let text = m["content"].as_str().unwrap_or("").trim().to_string();
        let actions: Vec<String> = m["tool_calls"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| {
                let name = c.pointer("/function/name")?.as_str()?;
                let args = c
                    .pointer("/function/arguments")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let short: String = args.chars().take(120).collect();
                Some(if short.is_empty() {
                    name.to_string()
                } else {
                    format!("{name} {short}")
                })
            })
            .collect();
        if text.is_empty() && actions.is_empty() {
            continue;
        }
        match turns.last_mut() {
            Some(last) if last.who == Who::Agent && who == Who::Agent => {
                if !text.is_empty() {
                    if !last.text.is_empty() {
                        last.text.push_str("\n\n");
                    }
                    last.text.push_str(&text);
                }
                last.actions.extend(actions);
            }
            _ => turns.push(Turn {
                who,
                at: None,
                text,
                actions,
                media: vec![],
            }),
        }
    }
    Conversation {
        session: id.to_string(),
        started: None,
        turns,
    }
}
