use super::*;
use crate::flow::agents;
use std::io::Write;

fn env_for(cfg: &Path) -> HashMap<String, String> {
    HashMap::from([(
        "CLAUDE_CONFIG_DIR".to_string(),
        cfg.to_string_lossy().into_owned(),
    )])
}

fn claude_dir(cfg: &Path, cwd: &Path) -> PathBuf {
    let d = cfg.join("projects").join(agents::claude_project_key(cwd));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn user(session: &str, ts: &str, text: &str) -> String {
    serde_json::json!({"type":"user","sessionId":session,"timestamp":ts,"message":{"role":"user","content":text}})
        .to_string()
}

fn reply(ctx: u64) -> String {
    serde_json::json!({"type":"assistant","message":{"content":[{"type":"text","text":"ok"}],
        "usage":{"input_tokens":2,"cache_read_input_tokens":ctx,"cache_creation_input_tokens":10,"output_tokens":5}}})
    .to_string()
}

#[test]
fn claude_sessions_are_listed_newest_first_with_the_first_words_as_title() {
    let (cfg, cwd) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let d = claude_dir(cfg.path(), cwd.path());
    std::fs::write(
        d.join("old-1.jsonl"),
        user("old-1", "2026-12-01T10:00:00Z", "Полагодь вхід\nдеталі"),
    )
    .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::write(
        d.join("new-2.jsonl"),
        user("new-2", "2026-12-20T10:00:00Z", "Додай темну тему"),
    )
    .unwrap();
    // An empty session the CLI left behind and a file that isn't a session are not listed.
    std::fs::write(
        d.join("empty-3.jsonl"),
        "{\"type\":\"summary\",\"summary\":\"x\"}\n",
    )
    .unwrap();
    std::fs::write(d.join("notes.txt"), "x").unwrap();
    let got = store("claude")
        .unwrap()
        .list(cwd.path(), &env_for(cfg.path()));
    let ids: Vec<&str> = got.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, ["new-2", "old-1"]);
    assert_eq!(got[1].title, "Полагодь вхід");
    assert!(got[1].started.is_some() && got[0].bytes > 0);
}

#[test]
fn a_folder_without_sessions_lists_nothing_and_unknown_agents_have_no_store() {
    let (cfg, cwd) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    assert!(
        store("claude")
            .unwrap()
            .list(cwd.path(), &env_for(cfg.path()))
            .is_empty()
    );
    assert!(store("custom").is_none());
}

#[test]
fn the_context_used_is_taken_from_the_last_reply() {
    let (cfg, cwd) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let d = claude_dir(cfg.path(), cwd.path());
    let f = d.join("s.jsonl");
    std::fs::write(
        &f,
        [
            user("s", "2026-12-20T10:00:00Z", "hi"),
            reply(1000),
            reply(150_000),
        ]
        .join("\n"),
    )
    .unwrap();
    let env = env_for(cfg.path());
    assert_eq!(
        store("claude")
            .unwrap()
            .context_tokens(cwd.path(), &env, "s"),
        Some(150_012)
    );
}

#[test]
fn ids_that_could_be_options_or_paths_are_refused() {
    for bad in ["", "--continue", "../x", "a b", "a/b", &"x".repeat(200)] {
        assert!(!valid_id(bad), "{bad}");
    }
    assert!(valid_id("2f1c9a0e-7d1b-4b7e-9a51-0c3b8f6a1d2e") && valid_id("file_00ab"));
    let (cfg, cwd) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    claude_dir(cfg.path(), cwd.path());
    assert!(
        store("claude")
            .unwrap()
            .export(cwd.path(), &env_for(cfg.path()), "../../x")
            .is_none()
    );
}

#[test]
fn an_exported_session_imports_as_a_new_resumable_one_and_never_overwrites() {
    let (cfg, cwd, tmp) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    let src = tmp.path().join("x.jsonl");
    std::fs::write(&src, user("abc-1", "2026-12-20T10:00:00Z", "привіт")).unwrap();
    let s = store("claude").unwrap();
    let env = env_for(cfg.path());
    assert_eq!(s.import(cwd.path(), &env, &src).unwrap(), "abc-1");
    assert_eq!(s.list(cwd.path(), &env)[0].id, "abc-1");
    assert_eq!(s.import(cwd.path(), &env, &src).unwrap_err(), "exists");
    let junk = tmp.path().join("j.jsonl");
    std::fs::write(&junk, "not a session").unwrap();
    assert!(s.import(cwd.path(), &env, &junk).is_err());
}

#[test]
fn an_export_pack_has_the_text_its_pictures_and_the_original() {
    let (cfg, cwd, out) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    let d = claude_dir(cfg.path(), cwd.path());
    let png = data_encoding::BASE64.encode(b"\x89PNG fake");
    let pasted = serde_json::json!({"type":"user","sessionId":"p1","timestamp":"2026-12-20T10:00:00Z",
        "message":{"role":"user","content":[{"type":"text","text":"Ось баг"},
        {"type":"image","source":{"type":"base64","media_type":"image/png","data":png}}]}});
    let f = d.join("p1.jsonl");
    std::fs::write(&f, [pasted.to_string(), reply(10)].join("\n")).unwrap();
    let s = store("claude").unwrap();
    let (c, original) = s.export(cwd.path(), &env_for(cfg.path()), "p1").unwrap();
    assert_eq!(original.as_deref(), Some(f.as_path()));
    let meta = crate::flow::transcripts::Meta {
        channel: "Сайт",
        agent: "Claude Code",
        dir: "/p",
    };
    let dir = pack::write(
        &c,
        &meta,
        crate::i18n::Lang::Uk,
        Some(&f),
        out.path(),
        "Сайт",
    )
    .unwrap();
    let md = std::fs::read_to_string(dir.join(pack::TEXT)).unwrap();
    assert!(
        md.contains("Ось баг") && md.contains("](media/001-1.png)"),
        "{md}"
    );
    assert_eq!(
        std::fs::read(dir.join("media/001-1.png")).unwrap(),
        b"\x89PNG fake"
    );
    assert!(dir.join("original/p1.jsonl").is_file());
    // A second export of the same name gets its own folder.
    let again = pack::write(&c, &meta, crate::i18n::Lang::Uk, None, out.path(), "Сайт").unwrap();
    assert_ne!(again, dir);
    // The prompt for another agent names the text and the media folder.
    let p = pack::prompt(crate::i18n::Lang::En, &dir.join(pack::TEXT));
    assert!(
        p.contains("conversation.md") && p.contains("media") && !p.contains('\n'),
        "{p}"
    );
}

fn zip_of(files: &[(&str, &[u8])]) -> tempfile::NamedTempFile {
    let f = tempfile::NamedTempFile::new().unwrap();
    let mut z = zip::ZipWriter::new(f.reopen().unwrap());
    for (name, bytes) in files {
        z.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        z.write_all(bytes).unwrap();
    }
    z.finish().unwrap();
    f
}

/// A ChatGPT export in the shape it has: a tree of messages, the shown branch ending at `current_node`, pictures as
/// asset pointers to files in the archive.
fn chatgpt_export() -> serde_json::Value {
    serde_json::json!([{
        "title": "Анімація кнопки", "create_time": 1766000000.0, "update_time": 1766003600.0,
        "conversation_id": "c-1", "current_node": "m3",
        "mapping": {
            "root": {"id":"root","message":null,"parent":null,"children":["m0"]},
            "m0": {"id":"m0","parent":"root","children":["m1"],"message":{"author":{"role":"system"},
                "content":{"content_type":"text","parts":[""]}}},
            "m1": {"id":"m1","parent":"m0","children":["m2","old"],"message":{"author":{"role":"user"},"create_time":1766000001.0,
                "content":{"content_type":"multimodal_text","parts":[
                    {"content_type":"image_asset_pointer","asset_pointer":"file-service://file-AbC1"},"Зроби таку саму"]}}},
            "old": {"id":"old","parent":"m1","children":[],"message":{"author":{"role":"assistant"},
                "content":{"content_type":"text","parts":["відкинута відповідь"]}}},
            "m2": {"id":"m2","parent":"m1","children":["m3"],"message":{"author":{"role":"assistant"},
                "content":{"content_type":"code","text":"print(1)"}}},
            "m3": {"id":"m3","parent":"m2","children":[],"message":{"author":{"role":"assistant"},
                "content":{"content_type":"text","parts":["Ось CSS"]}}}
        }
    }])
}

#[test]
fn a_chatgpt_export_gives_its_conversations_and_the_shown_branch_with_pictures() {
    let json = chatgpt_export().to_string();
    let z = zip_of(&[
        ("conversations.json", json.as_bytes()),
        ("file-AbC1-shot.png", b"PNGDATA"),
    ]);
    let l = chats::list(z.path()).ok().unwrap();
    assert_eq!(l.source, chats::Source::ChatGpt);
    assert_eq!(l.chats.len(), 1);
    assert_eq!(l.chats[0].title, "Анімація кнопки");
    let (src, _, c) = chats::conversation(z.path(), "c-1").ok().unwrap();
    assert_eq!(src, chats::Source::ChatGpt);
    let texts: Vec<&str> = c.turns.iter().map(|t| t.text.as_str()).collect();
    assert_eq!(
        texts,
        ["Зроби таку саму", "Ось CSS"],
        "system, code runs and the dropped branch are left out"
    );
    assert_eq!(c.turns[0].media[0].bytes, b"PNGDATA");
    assert_eq!(c.turns[0].media[0].mime, "image/png");
}

#[test]
fn a_claude_ai_export_keeps_attachment_text_and_names() {
    let json = serde_json::json!([{"uuid":"u-1","name":"Таблиця","created_at":"2026-12-01T10:00:00Z",
        "updated_at":"2026-12-02T10:00:00Z","chat_messages":[
        {"sender":"human","created_at":"2026-12-01T10:00:00Z","text":"Упорядкуй",
         "attachments":[{"file_name":"t.csv","extracted_content":"a,b\n1,2"}],"files":[{"file_name":"photo.jpg"}]},
        {"sender":"assistant","created_at":"2026-12-01T10:00:05Z","content":[{"type":"text","text":"Готово"}]}]}])
    .to_string();
    let z = zip_of(&[("data/conversations.json", json.as_bytes())]);
    let (src, title, c) = chats::conversation(z.path(), "u-1").ok().unwrap();
    assert_eq!((src, title.as_str()), (chats::Source::ClaudeAi, "Таблиця"));
    assert!(
        c.turns[0].text.contains("t.csv")
            && c.turns[0].text.contains("1,2")
            && c.turns[0].text.contains("photo.jpg")
    );
    assert_eq!(c.turns[1].text, "Готово");
}

#[test]
fn an_archive_that_is_not_an_export_is_reported_as_such() {
    let z = zip_of(&[("readme.txt", b"x")]);
    assert!(matches!(
        chats::list(z.path()),
        Err(chats::Error::NotAnExport)
    ));
    let bad = zip_of(&[("conversations.json", b"{\"not\":\"a list\"}")]);
    assert!(matches!(
        chats::list(bad.path()),
        Err(chats::Error::Unreadable)
    ));
    let plain = tempfile::NamedTempFile::new().unwrap();
    assert!(matches!(
        chats::list(plain.path()),
        Err(chats::Error::NotAnExport)
    ));
}

/// Manual check against stores the real CLIs wrote (made with a fake model, no real conversations):
/// `WF_REAL_STORES=<folder> cargo test real_stores -- --ignored --nocapture`.
#[test]
#[ignore]
fn real_stores_are_read() {
    let root = PathBuf::from(std::env::var("WF_REAL_STORES").unwrap());
    let s =
        |k: &str, v: PathBuf| HashMap::from([(k.to_string(), v.to_string_lossy().into_owned())]);
    let cases = [
        (
            "claude",
            s("CLAUDE_CONFIG_DIR", root.join("claude3/dotclaude")),
            "/home/proj/e",
        ),
        (
            "codex",
            s("CODEX_HOME", root.join("codex/dotcodex")),
            "/home/proj/e",
        ),
        (
            "gemini",
            s(
                "GEMINI_CLI_HOME",
                PathBuf::from(std::env::var("WF_GEMINI_HOME").unwrap()),
            ),
            "/home/proj/e",
        ),
        (
            "opencode",
            s(
                "XDG_DATA_HOME",
                root.join("opencode/data").parent().unwrap().to_path_buf(),
            ),
            "/home/proj/b",
        ),
    ];
    for (agent, env, cwd) in cases {
        let env = if agent == "opencode" {
            // The captured database lies in `opencode/data/`, not `<data>/opencode/`.
            HashMap::from([
                (
                    "XDG_DATA_HOME".to_string(),
                    root.join("opencode").to_string_lossy().into_owned(),
                ),
                (
                    "OPENCODE_DB".to_string(),
                    root.join("opencode/data/opencode.db")
                        .to_string_lossy()
                        .into_owned(),
                ),
            ])
        } else {
            env
        };
        let st = store(agent).unwrap();
        let list = st.list(Path::new(cwd), &env);
        println!("{agent}: {} sessions", list.len());
        assert!(!list.is_empty(), "{agent}");
        for x in &list {
            let e = st.export(Path::new(cwd), &env, &x.id);
            println!(
                "  {} | {} | turns {:?} | ctx {:?}",
                x.id,
                x.title,
                e.as_ref().map(|(c, _)| c.turns.len()),
                st.context_tokens(Path::new(cwd), &env, &x.id)
            );
            assert!(e.is_some(), "{agent} {}", x.id);
        }
    }
}
