use super::*;

const CLAUDE: &str = r#"{"type":"user","sessionId":"s1","timestamp":"2026-12-24T10:00:00Z","origin":{"kind":"human"},"message":{"role":"user","content":"Fix the greeting"}}
{"type":"assistant","timestamp":"2026-12-24T10:00:02Z","message":{"role":"assistant","content":[{"type":"thinking","thinking":"Look at hello.py"},{"type":"text","text":"Let me look."},{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"cat hello.py"}}]}}
{"type":"user","timestamp":"2026-12-24T10:00:03Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","content":"print('helo')"}]}}
{"type":"assistant","timestamp":"2026-12-24T10:00:04Z","message":{"role":"assistant","content":[{"type":"tool_use","id":"t2","name":"Edit","input":{"file_path":"/work/hello.py","old_string":"print('helo')\n","new_string":"print('hello')\n"}}]}}
{"type":"user","timestamp":"2026-12-24T10:00:05Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t2","content":"The file has been updated."}]}}
{"type":"assistant","timestamp":"2026-12-24T10:00:06Z","message":{"role":"assistant","content":[{"type":"tool_use","id":"t3","name":"Bash","input":{"command":"python hello.py --bad"}}]}}
{"type":"user","timestamp":"2026-12-24T10:00:07Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t3","is_error":true,"content":"Exit code 2"}]}}
{"type":"assistant","timestamp":"2026-12-24T10:00:08Z","message":{"role":"assistant","content":[{"type":"text","text":"Fixed the typo."}]}}
{"type":"user","timestamp":"2026-12-24T10:01:00Z","origin":{"kind":"human"},"message":{"role":"user","content":[{"type":"text","text":"[Request interrupted by user]"}]}}
{"type":"user","isCompactSummary":true,"message":{"role":"user","content":"summary"}}
{"type":"assistant","isSidechain":true,"message":{"role":"assistant","content":[{"type":"text","text":"subagent"}]}}
"#;

#[test]
fn claude_shows_words_answers_and_actions_in_order() {
    let items = claude(CLAUDE);
    let kinds: Vec<&str> = items
        .iter()
        .map(|i| match i {
            Item::Person { .. } => "person",
            Item::Agent { .. } => "agent",
            Item::Thinking { .. } => "thinking",
            Item::Action { .. } => "action",
            Item::Note { .. } => "note",
        })
        .collect();
    assert_eq!(
        kinds,
        [
            "person", "thinking", "agent", "action", "action", "action", "agent", "note", "note"
        ]
    );
}

#[test]
fn claude_action_results_land_on_their_calls() {
    let items = claude(CLAUDE);
    let actions: Vec<_> = items
        .iter()
        .filter_map(|i| match i {
            Item::Action {
                tool,
                detail,
                output,
                failed,
                diff,
                ..
            } => Some((*tool, detail.clone(), output.clone(), *failed, diff.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(actions[0].0, Tool::Run);
    assert_eq!(actions[0].1, "cat hello.py");
    assert_eq!(actions[0].2.as_deref(), Some("print('helo')"));
    assert_eq!(actions[1].0, Tool::Edit);
    let d = actions[1].4.as_deref().unwrap();
    assert!(
        d.contains("-print('helo')") && d.contains("+print('hello')"),
        "{d}"
    );
    assert!(actions[2].3, "a failed command is marked");
}

#[test]
fn claude_unanswered_call_is_still_running() {
    let first_two: String = CLAUDE.lines().take(2).collect::<Vec<_>>().join("\n");
    let items = claude(&first_two);
    assert!(matches!(
        items.last(),
        Some(Item::Action { output: None, .. })
    ));
}

#[test]
fn long_output_keeps_its_end() {
    let long = format!("start\n{}\nend", "x".repeat(OUTPUT_MAX * 2));
    let s = shorten(&long);
    assert!(s.starts_with('…') && s.ends_with("end"));
    assert!(s.chars().count() <= OUTPUT_MAX + 2);
}

// Sessions recorded from the real CLIs (see tests/fixtures/feed/FORMATS.md): the same script for every agent.

const CLAUDE_REAL: &str = include_str!("../../../tests/fixtures/feed/claude.jsonl");
const CODEX_REAL: &str = include_str!("../../../tests/fixtures/feed/codex.jsonl");
const GEMINI_REAL: &str = include_str!("../../../tests/fixtures/feed/gemini.jsonl");
const OPENCODE_REAL: &str = include_str!("../../../tests/fixtures/feed/opencode.sql");

fn opencode_real() -> Vec<Item> {
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    conn.execute_batch(OPENCODE_REAL).unwrap();
    let id: String = conn
        .query_row("SELECT id FROM session", [], |r| r.get(0))
        .unwrap();
    opencode(&crate::flow::sessions::opencode::parts(&conn, &id))
}

fn people(items: &[Item]) -> Vec<&str> {
    items
        .iter()
        .filter_map(|i| match i {
            Item::Person { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

fn answers(items: &[Item]) -> Vec<&str> {
    items
        .iter()
        .filter_map(|i| match i {
            Item::Agent { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

fn notes(items: &[Item]) -> Vec<Note> {
    items
        .iter()
        .filter_map(|i| match i {
            Item::Note { note } => Some(*note),
            _ => None,
        })
        .collect()
}

/// (tool, detail, output, diff, failed) of every action.
type Act<'a> = (Tool, &'a str, Option<&'a str>, Option<&'a str>, bool);

fn acts(items: &[Item]) -> Vec<Act<'_>> {
    items
        .iter()
        .filter_map(|i| match i {
            Item::Action {
                tool,
                detail,
                output,
                diff,
                failed,
                ..
            } => Some((
                *tool,
                detail.as_str(),
                output.as_deref(),
                diff.as_deref(),
                *failed,
            )),
            _ => None,
        })
        .collect()
}

const PROMPT: &str = "Please modernise greet() in hello.py, note the change, and run the tests. The screenshot shows the old output.";
const DONE: &str = "Done. `greet()` now uses an f-string, I added NOTES.md, and there is no test_greet.py yet (the last command failed with exit code 2).";

/// What every agent's session holds: the commands with their outputs, the failed one marked, the edit's diff, the
/// new file, the final answer, a compaction and an interruption.
fn assert_script(items: &[Item]) {
    let a = acts(items);
    let run = a
        .iter()
        .find(|x| x.0 == Tool::Run && x.1 == "ls && python3 hello.py")
        .unwrap_or_else(|| panic!("no run in {a:?}"));
    assert!(run.2.unwrap().contains("Hello, world"), "{run:?}");
    assert!(!run.4, "a command that exited 0 is not failed");
    let failed = a
        .iter()
        .find(|x| x.0 == Tool::Run && x.1 == "python3 test_greet.py")
        .unwrap();
    assert!(failed.4, "exit code 2 is failed: {failed:?}");
    assert!(failed.2.unwrap().contains("can't open file"), "{failed:?}");
    let edit = a.iter().find(|x| x.0 == Tool::Edit).unwrap();
    assert!(edit.1.ends_with("hello.py"), "{edit:?}");
    let d = edit.3.unwrap();
    assert!(
        d.contains("-    return \"Hello, \" + name")
            && d.contains("+    return f\"Hello, {name}!\""),
        "{d}"
    );
    let write = a.iter().find(|x| x.0 == Tool::Write).unwrap();
    assert!(write.1.ends_with("NOTES.md"), "{write:?}");
    assert!(write.3.unwrap().contains("+# Notes"), "{write:?}");
    assert!(answers(items).contains(&DONE), "{:?}", answers(items));
    let n = notes(items);
    assert!(
        n.contains(&Note::Compacted) && n.contains(&Note::Interrupted),
        "{n:?}"
    );
    // Every call happened once.
    assert_eq!(
        a.iter().filter(|x| x.1 == "ls && python3 hello.py").count(),
        1
    );
    assert_eq!(a.iter().filter(|x| x.0 == Tool::Edit).count(), 1);
}

#[test]
fn claude_real_session_reads_as_the_chat_the_person_saw() {
    let items = claude(CLAUDE_REAL);
    assert_eq!(
        people(&items),
        [PROMPT, "/compact", "SLOW: run the slow job please"]
    );
    assert_script(&items);
    assert!(
        matches!(&items[0], Item::Person { images, .. } if images.len() == 1 && images[0].starts_with("data:image/png;base64,"))
    );
    assert_eq!(notes(&items), [Note::Compacted, Note::Interrupted]);
    let slow = acts(&items)
        .into_iter()
        .find(|x| x.1 == "sleep 30 && echo finished")
        .unwrap();
    assert!(
        slow.2.is_some() && slow.4,
        "a command stopped by the person is done and failed"
    );
}

#[test]
fn codex_real_session_reads_as_the_chat_the_person_saw() {
    let items = codex(CODEX_REAL);
    assert_eq!(
        people(&items),
        [
            PROMPT,
            "SLOW: run the slow job please",
            "THANKS, that is all"
        ]
    );
    assert_script(&items);
    assert!(matches!(&items[0], Item::Person { images, .. } if images.len() == 1));
    assert!(
        matches!(&items[1], Item::Thinking { text } if text.contains("look at the project first"))
    );
    assert_eq!(
        answers(&items).first(),
        Some(&"Let me look at the project first.")
    );
    assert_eq!(answers(&items).last(), Some(&"You're welcome."));
    assert!(
        !answers(&items).iter().any(|t| t.starts_with("Summary:")),
        "the compaction summary is the note, not an answer"
    );
    assert_eq!(notes(&items), [Note::Interrupted, Note::Compacted]);
    let a = acts(&items);
    let read = a.iter().find(|x| x.1 == "cat hello.py").unwrap();
    assert!(read.2.unwrap().starts_with("def greet(name):"), "{read:?}");
    let write = a.iter().find(|x| x.0 == Tool::Write).unwrap();
    assert!(
        !write.3.unwrap().contains("*** "),
        "the patch envelope is gone"
    );
}

#[test]
fn gemini_real_session_reads_as_the_chat_the_person_saw() {
    let items = gemini(GEMINI_REAL);
    assert_eq!(
        people(&items),
        [
            "Please modernise greet() in hello.py, note the change, and run the tests. The screenshot shows the old output. @/work/screenshot.png",
            "SLOW: run the slow job please",
            "THANKS, that is all"
        ]
    );
    assert_script(&items);
    assert!(
        matches!(&items[1], Item::Thinking { text } if text.starts_with("**Inspecting the project**"))
    );
    assert_eq!(
        answers(&items).first(),
        Some(&"Let me look at the project first.")
    );
    assert_eq!(answers(&items).last(), Some(&"You're welcome."));
    assert!(
        !answers(&items).iter().any(|t| t.starts_with("Got it")),
        "the compression's own records are the note"
    );
    assert_eq!(notes(&items), [Note::Interrupted, Note::Compacted]);
    let a = acts(&items);
    assert_eq!(
        a.iter()
            .filter(|x| x.1 == "sleep 30 && echo finished")
            .count(),
        1
    );
    let slow = a
        .iter()
        .find(|x| x.1 == "sleep 30 && echo finished")
        .unwrap();
    assert!(
        slow.4 && slow.2.unwrap().contains("interrupted"),
        "{slow:?}"
    );
    let read = a.iter().find(|x| x.0 == Tool::Read).unwrap();
    assert!(read.2.unwrap().starts_with("def greet(name):"), "{read:?}");
}

#[test]
fn gemini_removed_records_are_gone_and_rewritten_ones_replaced() {
    let log = r#"{"sessionId":"s","kind":"main"}
{"id":"u1","type":"user","content":[{"text":"first"}]}
{"id":"g1","type":"gemini","content":"draft"}
{"id":"g1","type":"gemini","content":"final"}
{"id":"u2","type":"user","content":[{"text":"second"}]}
{"$patch":{"removeIds":["u2"]}}
{"$patch":{"updates":[{"id":"g1","content":[{"text":"patched"}]}]}}
"#;
    let items = gemini(log);
    assert_eq!(people(&items), ["first"]);
    assert_eq!(answers(&items), ["patched"]);
}

#[test]
fn opencode_real_session_reads_as_the_chat_the_person_saw() {
    let items = opencode_real();
    let p = people(&items);
    assert_eq!(p.len(), 2, "{p:?}");
    assert_eq!(
        p[0].trim_matches('"'),
        PROMPT,
        "the CLI's synthetic text is not the person's"
    );
    assert_eq!(p[1], "SLOW: run the slow job please");
    assert!(matches!(&items[0], Item::Person { images, .. } if images.len() == 1));
    assert_script(&items);
    assert!(
        matches!(&items[1], Item::Thinking { text } if text.contains("look at the project first"))
    );
    assert!(
        !answers(&items).iter().any(|t| t.starts_with("Summary:")),
        "the compaction summary is the note, not an answer"
    );
    assert_eq!(notes(&items), [Note::Compacted, Note::Interrupted]);
    let slow = acts(&items)
        .into_iter()
        .find(|x| x.1 == "sleep 30 && echo finished")
        .unwrap();
    assert!(slow.4, "an aborted command is failed");
}

#[test]
fn opencode_tool_still_running_has_no_output() {
    let part = serde_json::json!({"type":"tool","tool":"bash","callID":"c1",
        "state":{"status":"running","input":{"command":"sleep 30"},"metadata":{}}});
    let items = opencode(&[("assistant".into(), Some(1), part)]);
    assert!(
        matches!(
            &items[..],
            [Item::Action {
                output: None,
                failed: false,
                ..
            }]
        ),
        "{items:?}"
    );
}

/// What the person writes while the agent works goes through a queue and never becomes a record of its own kind "user".
const QUEUED: &str = r#"{"type":"user","timestamp":"2026-12-24T10:00:00Z","origin":{"kind":"human"},"message":{"role":"user","content":"Begin"}}
{"type":"queue-operation","operation":"enqueue","timestamp":"2026-12-24T10:00:01Z","content":"Also the tests"}
{"type":"queue-operation","operation":"enqueue","timestamp":"2026-12-24T10:00:02Z","content":"<task-notification>done</task-notification>"}
{"type":"queue-operation","operation":"remove","timestamp":"2026-12-24T10:00:03Z","content":"Also the tests"}
{"type":"queue-operation","operation":"remove","timestamp":"2026-12-24T10:00:03Z","content":"<task-notification>done</task-notification>"}
{"type":"attachment","timestamp":"2026-12-24T10:00:03Z","attachment":{"type":"queued_command","prompt":"Also the tests","commandMode":"prompt","origin":{"kind":"human"}}}
{"type":"attachment","timestamp":"2026-12-24T10:00:03Z","attachment":{"type":"queued_command","prompt":"<task-notification>done</task-notification>","commandMode":"task-notification","origin":{"kind":"task-notification"}}}
{"type":"attachment","timestamp":"2026-12-24T10:00:03Z","attachment":{"type":"queued_command","prompt":"from another agent","commandMode":"prompt","isMeta":true,"origin":{"kind":"peer"}}}
{"type":"assistant","timestamp":"2026-12-24T10:00:04Z","message":{"role":"assistant","content":[{"type":"text","text":"Both, then."}]}}
"#;

fn said(items: &[Item]) -> Vec<&str> {
    items
        .iter()
        .filter_map(|i| match i {
            Item::Person { text, .. } | Item::Agent { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

#[test]
fn claude_shows_what_was_written_while_it_worked() {
    assert_eq!(
        said(&claude(QUEUED)),
        ["Begin", "Also the tests", "Both, then."]
    );
}

#[test]
fn claude_shows_a_message_that_still_waits_at_the_end() {
    let wait = r#"{"type":"queue-operation","operation":"enqueue","timestamp":"2026-12-24T10:00:05Z","content":"And the docs"}"#;
    let waiting = format!("{QUEUED}{wait}\n");
    assert_eq!(
        said(&claude(&waiting)),
        ["Begin", "Also the tests", "Both, then.", "And the docs"]
    );
    // Taken from the queue as a message of its own: once, not twice.
    let taken = format!(
        "{waiting}{}\n{}\n",
        r#"{"type":"queue-operation","operation":"dequeue","timestamp":"2026-12-24T10:00:06Z"}"#,
        r#"{"type":"user","timestamp":"2026-12-24T10:00:06Z","origin":{"kind":"human"},"message":{"role":"user","content":"And the docs"}}"#
    );
    assert_eq!(said(&claude(&taken)).len(), 4);
    // The turn is over and nobody took it: left from a run that was closed.
    let closed = format!(
        "{waiting}{}\n",
        r#"{"type":"system","subtype":"turn_duration"}"#
    );
    assert_eq!(said(&claude(&closed)).len(), 3);
}

#[test]
fn claude_keeps_the_words_after_a_command() {
    let line = r#"{"type":"user","message":{"role":"user","content":"<command-message>goal</command-message>\n<command-name>/goal</command-name>\n<command-args>ship the release</command-args>"}}"#;
    assert_eq!(said(&claude(line)), ["/goal ship the release"]);
}

#[test]
fn claude_shows_what_it_asked_and_the_options() {
    let line = r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"q","name":"AskUserQuestion","input":{"questions":[{"question":"Which one?","header":"Way","options":[{"label":"Fast","description":"less checked"},{"label":"Safe"}]}]}}]}}
{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"q","content":"Safe"}]}}"#;
    let items = claude(line);
    assert_eq!(
        said(&items),
        ["**Which one?**\n\n- **Fast**: less checked\n- **Safe**"]
    );
    assert!(
        matches!(&items[1], Item::Action { output: Some(o), detail, .. } if o == "Safe" && detail == "Which one?")
    );
}

#[test]
fn claude_shows_the_answer_of_its_own_command() {
    let items = claude(
        r#"{"type":"system","subtype":"local_command","content":"<command-name>/cost</command-name>\n<command-message>cost</command-message>\n<command-args></command-args>"}
{"type":"system","subtype":"local_command","content":"<local-command-stdout>Total:  5</local-command-stdout>"}
{"type":"system","subtype":"informational","content":"Update ready"}
{"type":"system","subtype":"turn_duration","durationMs":5}"#,
    );
    let said: Vec<_> = items
        .iter()
        .map(|i| match i {
            Item::Person { text, .. } => format!("person {text}"),
            Item::Agent { text, .. } => format!("agent {text}"),
            _ => "other".into(),
        })
        .collect();
    assert_eq!(
        said,
        [
            "person /cost",
            "agent ~~~~\nTotal:  5\n~~~~",
            "agent Update ready"
        ]
    );
}
