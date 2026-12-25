use std::collections::BTreeSet;

use super::*;

/// One of each operation, all of them well-formed. A test below keeps the list complete.
pub(in crate::remote) fn every_op(channel: &str) -> Vec<Op> {
    let ch = || channel.to_string();
    let s = |v: &str| v.to_string();
    vec![
        Op::Status {},
        Op::Challenge {},
        Op::Confirm {
            signature: s("AA=="),
        },
        Op::Channels {},
        Op::Agents {},
        Op::Sessions { channel: ch() },
        Op::Feed {
            channel: ch(),
            session: None,
            stamp: None,
            have: 0,
            before: None,
        },
        Op::FeedImage {
            channel: ch(),
            session: s("abc"),
            reference: s("1:0"),
            offset: 0,
        },
        Op::Screen { channel: ch() },
        Op::Files { path: s("") },
        Op::ReadFile {
            path: s("a.md"),
            offset: 0,
        },
        Op::Git {
            path: s(""),
            remotes: false,
        },
        Op::Diff {
            channel: ch(),
            offset: 0,
        },
        Op::Usage {
            channel: ch(),
            days: 7,
        },
        Op::Search {
            query: s("слово")
        },
        Op::Conversation {
            id: s("abc"),
            from: 0,
        },
        Op::OwnConversations { channel: ch() },
        Op::OwnHistory {
            channel: ch(),
            conversation: s("abc"),
            from: 0,
        },
        Op::OwnBusy {},
        Op::CreateChannel {
            name: s("Новий"),
            agent: None,
            folder: s(""),
        },
        Op::RenameChannel {
            channel: ch(),
            name: s("Інший"),
        },
        Op::ReorderChannels {
            channels: vec![ch()],
        },
        Op::DeleteChannel { channel: ch() },
        Op::Start {
            channel: ch(),
            cols: 80,
            rows: 24,
            from: From::Continue {},
            restart: false,
        },
        Op::Stop { channel: ch() },
        Op::Compact { channel: ch() },
        Op::SendMessage {
            channel: ch(),
            text: s("привіт"),
            files: vec![],
        },
        Op::PasteFiles {
            channel: ch(),
            files: vec![],
        },
        Op::PressKey {
            channel: ch(),
            key: s("enter"),
            screen: s("0"),
        },
        Op::Interrupt {
            channel: ch(),
            hard: true,
        },
        Op::MakeFolder {
            path: s(""),
            name: s("нова"),
        },
        Op::NewNote {
            path: s(""),
            name: s("нотатка"),
        },
        Op::RenameFile {
            path: s("a.md"),
            name: s("b.md"),
        },
        Op::TrashFile { path: s("a.md") },
        Op::OwnSend {
            channel: ch(),
            conversation: None,
            text: s("привіт"),
        },
        Op::OwnAnswer {
            channel: ch(),
            ask: 1,
            verdict: Verdict::Allow,
        },
        Op::OwnStop { channel: ch() },
    ]
}

pub(in crate::remote) fn name(op: &Op) -> String {
    let v = serde_json::to_value(op).unwrap();
    v.as_object().unwrap().keys().next().unwrap().clone()
}

fn message(json: &str) -> Vec<u8> {
    [&[VERSION], json.as_bytes()].concat()
}

#[test]
fn the_list_of_operations_in_the_tests_is_complete() {
    let e = serde_json::from_str::<Op>(r#"{"nothing":{}}"#)
        .unwrap_err()
        .to_string();
    let known: BTreeSet<_> = e
        .split_once("expected one of")
        .unwrap()
        .1
        .split('`')
        .skip(1)
        .step_by(2)
        .map(str::to_string)
        .collect();
    let listed: BTreeSet<_> = every_op("c").iter().map(name).collect();
    assert_eq!(known, listed);
}

#[test]
fn every_operation_survives_the_wire_and_an_extra_field_does_not() {
    for op in every_op("abc") {
        assert_eq!(parse_op(&encode(&op)), Ok(op.clone()));
        let mut v = serde_json::to_value(&op).unwrap();
        v.as_object_mut().unwrap()[&name(&op)]["extra"] = 1.into();
        assert_eq!(parse_op(&encode(&v)), Err(Code::Malformed), "{v}");
    }
}

#[test]
fn what_is_outside_the_set_is_refused() {
    for bad in [
        "",
        "{}",
        "null",
        "[]",
        r#""status""#,
        r#"{"settings":{}}"#,
        r#"{"status":{},"channels":{}}"#,
        r#"{"status":{}} x"#,
        r#"{"status":null}"#,
        r#"{"screen":{}}"#,
        r#"{"screen":{"channel":5}}"#,
        // A number of this computer's database isn't accepted instead of the uid.
        r#"{"screen":{"id":5}}"#,
        r#"{"screen":{"channel":""}}"#,
        r#"{"screen":{"channel":"../x"}}"#,
        r#"{"createChannel":{"name":"a","agent":"custom","folder":"","command":"id"}}"#,
        r#"{"createChannel":{"name":"a\u001bb","agent":null,"folder":""}}"#,
        r#"{"ownAnswer":{"channel":"a","ask":1,"verdict":"always"}}"#,
        r#"{"diff":{"channel":"a","offset":-1}}"#,
    ] {
        assert_eq!(parse_op(&message(bad)), Err(Code::Malformed), "{bad}");
    }
    let long = |op: Op| assert_eq!(parse_op(&encode(&op)), Err(Code::Malformed));
    long(Op::Search {
        query: "a".repeat(MAX_QUERY + 1),
    });
    long(Op::Files {
        path: "a".repeat(MAX_PATH + 1),
    });
    long(Op::SendMessage {
        channel: "a".into(),
        text: "a".repeat(MAX_MESSAGE + 1),
        files: vec![],
    });
    long(Op::PasteFiles {
        channel: "a".into(),
        files: vec!["f".into(); MAX_FILES + 1],
    });
}

#[test]
fn another_version_is_named_as_such() {
    let mut b = encode(&Op::Status {});
    b[0] = VERSION + 1;
    assert_eq!(parse_op(&b), Err(Code::Version));
    assert_eq!(parse_attach(&b), Err(Code::Version));
    assert_eq!(parse_reply(&b), Err(Code::Version));
    assert_eq!(parse_op(&[]), Err(Code::Malformed));
}

#[test]
fn other_first_frames_are_as_strict() {
    assert!(parse_watch(&message("{}")).is_ok());
    assert!(parse_watch(&message(r#"{"a":1}"#)).is_err());
    assert!(parse_attach(&message(r#"{"channel":"a","seen":null}"#)).is_ok());
    assert!(parse_attach(&message(r#"{"channel":"a/b","seen":null}"#)).is_err());
    assert!(parse_attach(&message(r#"{"channel":"a","seen":null,"id":1}"#)).is_err());
    assert!(parse_upload(&message(r#"{"channel":{"channel":"a","name":"x.png"}}"#)).is_ok());
    assert!(parse_upload(&message(r#"{"channel":{"channel":"","name":"x.png"}}"#)).is_err());
    assert!(parse_upload(&message(r#"{"path":{"path":"/etc/passwd"}}"#)).is_err());
}

/// Random bytes and damaged messages: an answer or a refusal, never a panic (which would end the whole app).
#[test]
fn damaged_input_never_breaks_a_parser() {
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let mut random = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let ops: Vec<Vec<u8>> = every_op("abc").iter().map(encode).collect();
    for round in 0..60_000 {
        let mut b = if round % 3 == 0 {
            (0..random() % 64).map(|_| random() as u8).collect()
        } else {
            ops[random() as usize % ops.len()].clone()
        };
        for _ in 0..random() % 4 {
            if b.is_empty() {
                break;
            }
            let at = random() as usize % b.len();
            match random() % 4 {
                0 => b[at] = random() as u8,
                1 => b.truncate(at),
                2 => b.insert(at, br#"{}[]",:0"#[random() as usize % 8]),
                _ => drop(b.remove(at)),
            }
        }
        // Whatever is accepted means the same when said again.
        if let Ok(op) = parse_op(&b) {
            assert_eq!(parse_op(&encode(&op)), Ok(op));
        }
        let _ = (parse_attach(&b), parse_watch(&b), parse_upload(&b));
        let _ = (parse_reply(&b), parse_event(&b), term::parse_size(&b));
    }
    let deep = message(&"[".repeat(200_000));
    assert!(parse_op(&deep).is_err() && parse_event(&deep).is_err());
}

/// The Android check of the package looks for these; the wire is compiled into it.
#[test]
fn the_sources_for_the_phone_have_no_text_the_package_check_refuses() {
    for text in [
        include_str!("../wire.rs"),
        include_str!("../client/mod.rs"),
        include_str!("../client/terminal.rs"),
        include_str!("../client_commands.rs"),
    ] {
        for bad in [
            "dangerously",
            "/dev/ptmx",
            ".credentials",
            "install.sh",
            "| sh",
            "| bash",
        ] {
            assert!(!text.contains(bad), "{bad}");
        }
    }
}

#[test]
fn a_text_is_cut_by_its_size_in_json() {
    assert_eq!(fitting("abc", 2), "ab");
    assert_eq!(fitting("їїї", 5), "її");
    assert_eq!(fitting("\n\n", 3), "\n");
    assert_eq!(fitting("\u{1}\u{1}", 11), "\u{1}");
    let all: String = (0..0x300).filter_map(char::from_u32).collect();
    let json = serde_json::to_string(&all).unwrap().len() - 2;
    assert_eq!(fitting(&all, json), all);
    assert!(fitting(&all, json - 1).len() < all.len());
}
