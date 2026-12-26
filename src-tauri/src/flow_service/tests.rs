//! The service as a remote client would use it: with a real tmux at a private socket, and without tmux.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::channels::{known_agent, tmux_flag};
use super::sessions::import;
use super::*;
use crate::crypto::KdfParams;
use crate::error::AppError;
use crate::flow::caller::Caller;
use crate::flow::events::{Change, EventSink, FlowEvent, StatusKind};
use crate::flow::feed::{Item, page};
use crate::flow::pty::Frame;
use crate::flow::screen::Key;
use crate::flow::sessions::pack;
use crate::flow::{agents, tmux};
use crate::state::AppState;
use crate::store::channels::Channel;
use crate::store::settings;

struct TestHost {
    state: AppState,
    socket: PathBuf,
}

impl Host for TestHost {
    fn state(&self) -> &AppState {
        &self.state
    }
    fn tmux_socket(&self) -> Option<PathBuf> {
        Some(self.socket.clone())
    }
}

#[derive(Default)]
pub(crate) struct Kept(Mutex<Vec<FlowEvent>>);

impl EventSink for Kept {
    fn emit(&self, e: &FlowEvent) {
        self.0.lock().unwrap().push(e.clone());
    }
}

impl Kept {
    fn changes(&self) -> Vec<(Change, Option<i64>)> {
        let of = |e: &FlowEvent| match e {
            FlowEvent::Channels(c) => Some((c.change, c.id)),
            _ => None,
        };
        self.0.lock().unwrap().iter().filter_map(of).collect()
    }

    fn statuses(&self) -> Vec<StatusKind> {
        let of = |e: &FlowEvent| match e {
            FlowEvent::Status(s) => Some(s.kind),
            _ => None,
        };
        self.0.lock().unwrap().iter().filter_map(of).collect()
    }
}

pub(crate) struct Bench {
    pub flow: Flow,
    events: Arc<Kept>,
    pub dir: tempfile::TempDir,
}

/// The service with an open profile, in a folder of its own.
pub(crate) fn bench(in_tmux: bool) -> Bench {
    let dir = tempfile::tempdir().unwrap();
    let mut state = AppState::new(
        dir.path().join("data"),
        false,
        dir.path().join("cache/open"),
    )
    .unwrap();
    state.kdf = KdfParams::fast_for_tests();
    state.install_id = Some("0123456789abcdef0123456789abcdef".into());
    let (meta, nv) = state
        .profiles
        .create("alice", "Аліса", "secret-pass-1", state.kdf)
        .unwrap();
    state.unlock(meta, nv.data_key).unwrap();
    state
        .with(|s| settings::set(&s.conn, "flowTmux", &in_tmux.into()))
        .unwrap();
    std::fs::create_dir(dir.path().join("projects")).unwrap();
    let flow = Flow::new(TestHost {
        state,
        socket: dir.path().join("tmux.sock"),
    });
    let events = Arc::new(Kept::default());
    flow.events().subscribe(events.clone());
    Bench { flow, events, dir }
}

impl Bench {
    pub fn projects(&self) -> PathBuf {
        self.dir.path().join("projects")
    }

    /// A channel with a command of its own.
    pub fn channel(&self, command: &str) -> Channel {
        let dir = self.projects();
        self.flow
            .create_channel("Канал", &dir.to_string_lossy(), agents::CUSTOM, command)
            .unwrap()
    }

    pub fn start(&self, command: &str) -> i64 {
        let id = self.channel(command).id;
        self.flow.start(id, (100, 30), StartFrom::Continue).unwrap();
        id
    }

    pub fn view(&self, id: i64) -> ChannelView {
        let list = self.flow.channels().unwrap();
        list.into_iter().find(|c| c.channel.id == id).unwrap()
    }

    pub fn shows(&self, id: i64, text: &str) -> bool {
        let s = self.flow.screen_snapshot(id).unwrap();
        s.lines.iter().any(|l| l.contains(text))
    }

    fn tmux(&self, args: &[&str]) -> bool {
        let env = agents::shell_env();
        let Some(bin) = tmux::find(&env) else {
            return false;
        };
        std::process::Command::new(bin)
            .arg("-S")
            .arg(self.dir.path().join("tmux.sock"))
            .args(args)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        // Threads of ended channels may outlive the test and hold the last handle to the profile. The database is closed
        // here, not by them: they could be at it while the process is already exiting and its libraries are torn down.
        self.flow.state().lock();
        self.tmux(&["kill-server"]);
    }
}

pub(crate) fn wait_until(what: &str, f: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(15);
    while !f() {
        assert!(Instant::now() < deadline, "never: {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// With tmux, if this computer has it, and without.
fn both(f: impl Fn(Bench)) {
    if tmux::find(&agents::shell_env()).is_some() {
        f(bench(true));
    }
    f(bench(false));
}

fn is_conflict<T: std::fmt::Debug>(r: Result<T, AppError>) {
    assert!(matches!(r, Err(AppError::Conflict(_))), "{r:?}");
}

#[test]
fn every_change_of_the_list_is_announced_and_a_refused_one_is_not() {
    let b = bench(false);
    let f = &b.flow;
    let a = b.channel("");
    let t = f.create_terminal("Термінал").unwrap();
    f.rename_channel(a.id, "Інша").unwrap();
    // The settings were open since before the rename.
    is_conflict(f.edit_channel(a.id, a.revision, "x", "/p", "codex", ""));
    let now = f.channel(a.id).unwrap();
    f.edit_channel(a.id, now.revision, "Інша", "/p", "codex", "")
        .unwrap();
    f.reorder_channels(&[t.id, a.id]).unwrap();
    f.delete_channel(a.id).unwrap();
    f.delete_channel(a.id).unwrap(); // already gone: nothing to announce
    assert!(matches!(
        f.create_channel("x", "/p", "chatgpt-web", ""),
        Err(AppError::Invalid(_))
    ));
    assert!(matches!(
        f.rename_channel(a.id, "y"),
        Err(AppError::NotFound(_))
    ));
    assert_eq!(
        b.events.changes(),
        [
            (Change::Created, Some(a.id)),
            (Change::Created, Some(t.id)),
            (Change::Renamed, Some(a.id)),
            (Change::Edited, Some(a.id)),
            (Change::Reordered, None),
            (Change::Deleted, Some(a.id)),
        ]
    );
    assert!(matches!(
        f.channel_by_uid(&a.uid),
        Err(AppError::NotFound(_))
    ));
    assert_eq!(f.channel_by_uid(&t.uid).unwrap().id, t.id);
}

#[test]
fn a_locked_profile_refuses_everything() {
    let b = bench(false);
    let id = b.channel("").id;
    b.flow.state().lock();
    let f = &b.flow;
    let locked = |r: Result<(), AppError>| assert!(matches!(r, Err(AppError::Locked)), "{r:?}");
    locked(f.channels().map(|_| ()));
    locked(f.start(id, (80, 24), StartFrom::New));
    locked(f.rename_channel(id, "x").map(|_| ()));
    locked(f.delete_channel(id));
    locked(f.feed(id, &FeedAsk::default()).map(|_| ()));
    locked(f.list_files(Caller::Remote, None).map(|_| ()));
    locked(f.git_in_root("", false).map(|_| ()));
}

#[test]
fn a_message_reaches_the_agent_whole_and_two_devices_see_the_answer() {
    both(|b| {
        let f = &b.flow;
        // Like an agent: asks for paste marks, reads raw bytes and shows them.
        let id = b.start("printf '\\033[?2004hREADY\\r\\n'; stty raw -echo; dd bs=1 count=27 2>/dev/null | od -An -w40 -c | tr -s ' '; sleep 30");
        let view = |remote: bool| {
            let (tx, rx) = mpsc::channel::<Vec<u8>>();
            if remote {
                f.attach_remote(id, None, move |fr| match fr {
                    Frame::Screen(b) | Frame::Output(b) => tx.send(b.to_vec()).is_ok(),
                    _ => true,
                })
            } else {
                f.attach(id, None, move |b| {
                    let _ = tx.send(b.to_vec());
                })
            }
            .unwrap();
            rx
        };
        let (pc, phone) = (view(false), view(true));
        wait_until("ready", || b.shows(id, "READY"));
        std::thread::sleep(Duration::from_millis(300)); // `stty` comes after the greeting
        f.send_message(id, Caller::Remote, "один\r\nдва\x1b[201~\x03\n")
            .unwrap();
        wait_until("the bytes", || b.shows(id, "2 0 1 ~"));
        let screen = f.screen_snapshot(id).unwrap().lines.join(" ");
        let shown: Vec<&str> = screen.split_whitespace().collect();
        let shown = shown.join(" ");
        assert!(shown.contains("033 [ 2 0 0 ~"), "{shown}");
        assert_eq!(shown.matches("2 0 1 ~").count(), 1, "one end: {shown}");
        for rx in [pc, phone] {
            let mut all = vec![];
            while !String::from_utf8_lossy(&all).contains("033") {
                all.extend(rx.recv_timeout(Duration::from_secs(10)).expect("output"));
            }
        }
        assert!(matches!(
            f.send_message(id, Caller::Remote, " \x1b[A\n"),
            Err(AppError::Invalid(_))
        ));
    });
}

#[test]
fn a_late_key_does_not_answer_another_question() {
    both(|b| {
        let f = &b.flow;
        let id = b.start("stty raw -echo; printf 'delete a?'; dd bs=1 count=1 2>/dev/null >/dev/null; printf '\\033[2J\\033[Hdelete b?'; dd bs=1 count=1 2>/dev/null | od -An -c; sleep 30");
        wait_until("the first question", || b.shows(id, "delete a?"));
        std::thread::sleep(Duration::from_millis(200));
        let first = f.screen_snapshot(id).unwrap().hash;
        f.press_key(id, Caller::Remote, Key::Y, Some(&first))
            .unwrap();
        wait_until("the second question", || b.shows(id, "delete b?"));
        is_conflict(f.press_key(id, Caller::Remote, Key::Y, Some(&first)));
        is_conflict(f.press_key(id, Caller::Remote, Key::Enter, None));
        std::thread::sleep(Duration::from_millis(300));
        assert!(!b.shows(id, "y"), "nothing was pressed");
        let second = f.screen_snapshot(id).unwrap().hash;
        f.press_key(id, Caller::Remote, Key::N, Some(&second))
            .unwrap();
        wait_until("the answer", || b.shows(id, "n"));
    });
}

/// With the tmux history scrolled, the screen shows the past: a key for it is refused, and the channel goes back to the
/// live screen.
#[test]
fn a_key_for_scrolled_history_is_refused() {
    if tmux::find(&agents::shell_env()).is_none() {
        return;
    }
    let b = bench(true);
    let id = b.start("seq 1 200; printf 'delete?'; read x; echo \"got <$x>\"; sleep 30");
    wait_until("the question", || b.shows(id, "delete?"));
    let mode = |on: bool| {
        wait_until("the mode", || {
            let (tm, name) = b.flow.tmux_for(id).unwrap();
            tm.in_history(&name) == on
        });
    };
    b.flow.input(id, Caller::Local, b"\x1b[5~").unwrap();
    mode(true);
    let past = b.flow.screen_snapshot(id).unwrap().hash;
    is_conflict(b.flow.press_key(id, Caller::Remote, Key::Y, Some(&past)));
    mode(false);
    // A message always goes to the program.
    b.flow.input(id, Caller::Local, b"\x1b[5~").unwrap();
    mode(true);
    b.flow.send_message(id, Caller::Remote, "так").unwrap();
    wait_until("the message", || b.shows(id, "got <так>"));
}

#[test]
fn stopping_reports_the_end_and_starting_again_works() {
    both(|b| {
        let f = &b.flow;
        let id = b.start("echo HELLO; sleep 30");
        wait_until("output", || b.shows(id, "HELLO"));
        assert!(b.view(id).running);
        is_conflict(f.start(id, (80, 24), StartFrom::New));
        f.stop(id, true).unwrap();
        wait_until("the end", || {
            b.events.statuses().contains(&StatusKind::Exit)
        });
        let v = b.view(id);
        assert_eq!((v.running, v.exit.is_some()), (false, true));
        f.start(id, (80, 24), StartFrom::New).unwrap();
        wait_until("output again", || b.shows(id, "HELLO"));
        f.delete_channel(id).unwrap();
        assert!(f.channels().unwrap().is_empty());
        assert!(matches!(f.screen_snapshot(id), Err(AppError::NotFound(_))));
        assert!(!b.tmux(&["has-session"]), "no session is left");
    });
}

/// The app was reopened while the agent kept running in tmux: the screen as text is complete, though the app has seen
/// almost none of the output.
#[test]
fn a_session_left_in_tmux_is_attached_with_its_size_and_whole_screen() {
    if tmux::find(&agents::shell_env()).is_none() {
        return;
    }
    let b = bench(true);
    let id = b.start("echo FIRST; sleep 60");
    wait_until("output", || b.shows(id, "FIRST"));
    b.flow.state().terminals.close(id);
    wait_until("no client", || {
        b.flow.state().terminals.statuses().is_empty()
    });
    // Two clients ask for the list at the same time.
    std::thread::scope(|s| {
        for _ in 0..2 {
            s.spawn(|| assert!(b.view(id).tmux));
        }
    });
    assert!(b.view(id).running);
    let s = b.flow.screen_snapshot(id).unwrap();
    assert_eq!((s.cols, s.rows), (100, 30));
    assert!(s.lines[0].contains("FIRST"), "{:?}", s.lines);
}

#[test]
fn changes_from_several_clients_at_once_leave_nothing_running_behind() {
    both(|b| {
        let ch = b.channel("sleep 60");
        let f = &b.flow;
        std::thread::scope(|s| {
            for i in 0..4 {
                s.spawn(move || {
                    for n in 0..4 {
                        let ok = |r: Result<(), AppError>| match r {
                            Ok(()) | Err(AppError::Conflict(_) | AppError::NotFound(_)) => {}
                            Err(e) => panic!("{e}"),
                        };
                        match i {
                            0 => ok(f.start(ch.id, (80, 24), StartFrom::New)),
                            1 => ok(f.stop(ch.id, false)),
                            2 => ok(f.rename_channel(ch.id, &format!("n{n}")).map(|_| ())),
                            _ => ok(f.channels().map(|_| ())),
                        }
                    }
                });
            }
        });
        assert_eq!(f.channel(ch.id).unwrap().name, "n3");
        // Deleted while others keep starting it.
        std::thread::scope(|s| {
            s.spawn(|| {
                for _ in 0..10 {
                    let _ = f.start(ch.id, (80, 24), StartFrom::New);
                }
            });
            s.spawn(|| f.delete_channel(ch.id).unwrap());
        });
        assert!(matches!(
            f.start(ch.id, (80, 24), StartFrom::New),
            Err(AppError::NotFound(_))
        ));
        assert!(f.state().terminals.statuses().is_empty());
        assert!(!b.tmux(&["has-session"]), "no session is left");
    });
}

/// The tmux session appears a moment after the launch: a stop or a deletion in that moment must not miss it.
#[test]
fn an_agent_stopped_or_deleted_right_after_the_start_does_not_go_on_running() {
    if tmux::find(&agents::shell_env()).is_none() {
        return;
    }
    for delete in [true, false] {
        let b = bench(true);
        let id = b.start("sleep 60");
        if delete {
            b.flow.delete_channel(id).unwrap();
        } else {
            b.flow.stop(id, true).unwrap();
        }
        std::thread::sleep(Duration::from_millis(500));
        assert!(!b.tmux(&["has-session"]), "deleted: {delete}");
    }
}

#[test]
fn a_chat_comes_in_parts_and_its_pictures_separately() {
    let b = bench(false);
    let home = b.dir.path().join("codex");
    let day = home.join("sessions/2026/12/24");
    std::fs::create_dir_all(&day).unwrap();
    let cwd = b.projects();
    let id = "01a2a8e9-0000-7000-8000-000000000001";
    let text = include_str!("../../tests/fixtures/feed/codex.jsonl");
    let mut first: serde_json::Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
    first["payload"]["cwd"] = cwd.to_string_lossy().into();
    first["payload"]["id"] = id.into();
    let rest: Vec<&str> = text.lines().skip(1).collect();
    std::fs::write(
        day.join(format!("rollout-2026-12-24T16-00-00-{id}.jsonl")),
        format!("{first}\n{}\n", rest.join("\n")),
    )
    .unwrap();
    // No other test reads this variable from the app's environment.
    agents::set_override("CODEX_HOME", Some(&home.to_string_lossy()));
    let ch = b
        .flow
        .create_channel("Чат", &cwd.to_string_lossy(), "codex", "")
        .unwrap();
    let ask = |page| FeedAsk {
        session: Some(id.into()),
        stamp: None,
        page,
    };
    let whole = b.flow.feed(ch.id, &ask(page::Ask::default())).unwrap();
    let items = whole.items.unwrap();
    assert!(whole.supported && whole.total == items.len() && items.len() > 3);
    // The window's own way: unchanged, so nothing is sent.
    let again = FeedAsk {
        stamp: whole.stamp.clone(),
        ..ask(page::Ask {
            have: whole.total,
            ..Default::default()
        })
    };
    assert!(b.flow.feed(ch.id, &again).unwrap().items.is_none());

    let limited = |before| {
        ask(page::Ask {
            before,
            max_bytes: Some(3000),
            image_refs: true,
            ..Default::default()
        })
    };
    let mut start = whole.total;
    let mut before = None;
    let mut refs = vec![];
    while start > 0 {
        let v = b.flow.feed(ch.id, &limited(before)).unwrap();
        let got = v.items.unwrap();
        assert!(serde_json::to_string(&got).unwrap().len() <= 3001);
        assert_eq!(v.start + got.len(), start, "no gap");
        for it in got {
            if let Item::Person { images, .. } = it {
                refs.extend(images);
            }
        }
        start = v.start;
        before = Some(start);
    }
    let pictures: Vec<String> = items
        .iter()
        .filter_map(|i| match i {
            Item::Person { images, .. } => Some(images.clone()),
            _ => None,
        })
        .flatten()
        .collect();
    assert!(!pictures.is_empty());
    let fetched: Vec<String> = refs
        .iter()
        .map(|r| b.flow.feed_image(ch.id, id, r).unwrap().unwrap())
        .collect();
    assert_eq!(fetched, pictures);
    assert_eq!(b.flow.feed_image(ch.id, id, "image:0:0:ff").unwrap(), None);
    assert_eq!(b.flow.feed_image(ch.id, "../x", &refs[0]).unwrap(), None);
    agents::set_override("CODEX_HOME", None);
}

#[test]
fn files_and_git_of_another_device_stay_in_the_projects_folder() {
    let b = bench(false);
    let f = &b.flow;
    assert!(
        matches!(
            f.list_files(Caller::Remote, None),
            Err(AppError::Invalid(_))
        ),
        "no projects folder chosen"
    );
    let root = b.projects();
    f.state()
        .with(|s| {
            settings::set(
                &s.conn,
                "flowRoot",
                &root.to_string_lossy().into_owned().into(),
            )
        })
        .unwrap();
    let git = |dir: &Path| {
        std::process::Command::new("git")
            .args(["init", "-q", "-b", "main"])
            .arg(dir)
            .status()
            .is_ok_and(|s| s.success())
    };
    let outside = b.dir.path().join("private");
    if !git(&root.join("site")) || !git(&outside) {
        return; // no git here
    }
    let names = |v: Listing| v.entries.into_iter().map(|e| e.name).collect::<Vec<_>>();
    assert_eq!(names(f.list_files(Caller::Remote, None).unwrap()), ["site"]);
    let site = root.join("site").to_string_lossy().into_owned();
    for dir in ["site", &site] {
        let g = f.git_in_root(dir, false).unwrap();
        assert_eq!(g.dir, dir);
        assert_eq!(g.local.unwrap().branch.as_deref(), Some("main"));
    }
    for dir in ["site/.git", "../private", &outside.to_string_lossy()] {
        assert!(
            matches!(f.git_in_root(dir, false), Err(AppError::Invalid(_))),
            "{dir}"
        );
        assert!(f.list_files(Caller::Remote, Some(dir)).is_err(), "{dir}");
    }
    let p = f.projects(Caller::Remote).unwrap();
    assert!(p.read_text(Path::new("site/.git/config")).is_err());
    let p = f.projects(Caller::Local).unwrap();
    assert!(p.read_text(Path::new("site/.git/config")).is_ok());
}

/// Events come from threads of the channel's process: they must not keep the service, and with it the process, alive.
#[test]
fn a_running_channel_does_not_keep_the_service_alive() {
    let b = bench(false);
    let id = b.start("sleep 60");
    let weak = b.flow.weak();
    wait_until("running", || b.view(id).running);
    drop(b);
    wait_until("gone", || weak.upgrade().is_none());
}

#[test]
fn claude_skips_permission_prompts_only_after_an_explicit_choice() {
    let c = crate::db::open_memory_for_tests();
    let skips = || super::launch::skip_permissions(&c).unwrap();
    assert!(!skips(), "never set");
    for (v, want) in [
        (serde_json::json!(true), true),
        (serde_json::json!(false), false),
        (serde_json::json!("true"), false),
        (serde_json::Value::Null, false),
    ] {
        settings::set(&c, agents::SKIP_PERMISSIONS_SETTING, &v).unwrap();
        assert_eq!(skips(), want, "{v}");
    }
}

/// The session is still being created right after "Stop" → "Start again"; the channel must already count as a tmux
/// one, or the split-screen button disappears.
#[test]
fn channel_just_launched_in_tmux_counts_as_tmux_before_its_session_appears() {
    assert!(
        tmux_flag(false, true, true),
        "started in tmux, session still being created"
    );
    assert!(
        tmux_flag(true, false, false),
        "live session without a client"
    );
    assert!(!tmux_flag(false, true, false), "started without tmux");
    assert!(!tmux_flag(false, false, true), "ended: no longer in tmux");
}

#[test]
fn channel_with_an_unknown_agent_is_refused() {
    assert!(known_agent("claude").is_ok() && known_agent("custom").is_ok());
    assert!(matches!(
        known_agent("chatgpt-web"),
        Err(AppError::Invalid(_))
    ));
}

#[test]
fn a_markdown_file_or_pack_becomes_a_prompt_and_other_files_are_refused() {
    let d = tempfile::tempdir().unwrap();
    let md = d.path().join("chat.md");
    std::fs::write(&md, "# x").unwrap();
    let env = std::collections::HashMap::new();
    let got = import("codex", d.path(), &md, &env).unwrap();
    assert!(
        matches!(got, Imported::Prompt { ref text } if text.contains("chat.md")),
        "{got:?}"
    );
    // The same agent's pack, picked by its text file: the original session goes back as a session, and a second
    // time it is resumed rather than copied again.
    let cfg = tempfile::tempdir().unwrap();
    let env = std::collections::HashMap::from([(
        "CLAUDE_CONFIG_DIR".to_string(),
        cfg.path().to_string_lossy().into_owned(),
    )]);
    let pack = d.path().join("pack");
    std::fs::create_dir_all(pack.join("original")).unwrap();
    std::fs::write(pack.join(pack::TEXT), "# x").unwrap();
    let line = serde_json::json!({"type":"user","sessionId":"s-9","timestamp":"2026-12-20T10:00:00Z",
        "message":{"role":"user","content":"hi"}});
    std::fs::write(pack.join("original/s-9.jsonl"), line.to_string()).unwrap();
    let back = Imported::Session { id: "s-9".into() };
    assert_eq!(
        import("claude", d.path(), &pack.join(pack::TEXT), &env).unwrap(),
        back
    );
    assert_eq!(import("claude", d.path(), &pack, &env).unwrap(), back);
    // Another agent gets the text instead.
    assert!(matches!(
        import("codex", d.path(), &pack, &env).unwrap(),
        Imported::Prompt { .. }
    ));
    let txt = d.path().join("a.txt");
    std::fs::write(&txt, "x").unwrap();
    assert!(import("codex", d.path(), &txt, &env).is_err());
    assert!(import("codex", d.path(), &d.path().join("missing"), &env).is_err());
}

/// Sets the flag when it goes away, also in a panic.
struct Done<'a>(&'a std::sync::atomic::AtomicBool);

impl Drop for Done<'_> {
    fn drop(&mut self) {
        self.0.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Asking for the list only attaches to what runs. In the moment between an agent's end and the closing of its session it
/// must not start the agent again, least of all one the person has just stopped.
#[test]
fn asking_for_the_list_never_starts_an_agent_again() {
    if tmux::find(&agents::shell_env()).is_none() {
        return;
    }
    let b = bench(true);
    let runs = b.dir.path().join("runs");
    let ch = b.channel(&format!("echo x >> '{}'; sleep 0.4", runs.display()));
    let count = || std::fs::read_to_string(&runs).map_or(0, |s| s.lines().count());
    let done = std::sync::atomic::AtomicBool::new(false);
    let f = &b.flow;
    const STARTS: usize = 8;
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                while !done.load(std::sync::atomic::Ordering::Relaxed) {
                    let _ = f.channels();
                    std::thread::sleep(Duration::from_millis(20));
                }
            });
        }
        // Also when a check below fails: otherwise the threads would go on forever and the tests would hang.
        let _done = Done(&done);
        for i in 0..STARTS {
            let started = Instant::now();
            while f.start(ch.id, (80, 24), StartFrom::New).is_err()
                && started.elapsed() < Duration::from_secs(5)
            {
                std::thread::sleep(Duration::from_millis(20));
            }
            // Not a fixed time: on a slow computer an agent stopped too early wouldn't have been counted.
            wait_until("the agent runs", || count() > i);
            if i % 2 == 0 {
                let _ = f.stop(ch.id, true);
            }
            std::thread::sleep(Duration::from_millis(900));
        }
    });
    wait_until("the last one ended", || !b.view(ch.id).running);
    assert_eq!(count(), STARTS, "started by the person only");
}

/// The agent ended, but its session is still there (the app was closed, or its end is being handled right now): starting
/// the channel starts the agent, it doesn't open what is left of the last one.
#[test]
fn a_start_is_not_lost_in_a_session_whose_agent_has_ended() {
    if tmux::find(&agents::shell_env()).is_none() {
        return;
    }
    let b = bench(true);
    let runs = b.dir.path().join("runs");
    let id = b.start(&format!("echo x >> '{}'; sleep 1", runs.display()));
    let count = || std::fs::read_to_string(&runs).map_or(0, |s| s.lines().count());
    wait_until("the agent runs", || count() == 1);
    b.flow.state().terminals.close_all();
    let (tm, name) = b.flow.tmux_for(id).unwrap();
    wait_until("the agent ended", || tm.dead(&name));
    b.flow.start(id, (80, 24), StartFrom::New).unwrap();
    wait_until("the agent runs again", || count() == 2);
}

/// The agent ended while nothing was attached to its session (the app was closed), so nobody was told. Attaching to it
/// then is not a running agent: the channel shows the last screen and that the agent has ended.
#[test]
fn a_session_whose_agent_ended_unseen_is_not_shown_as_running() {
    if tmux::find(&agents::shell_env()).is_none() {
        return;
    }
    let b = bench(true);
    let id = b.start("seq 1 20; echo the last words; sleep 1");
    wait_until("the agent writes", || b.shows(id, "the last words"));
    b.flow.state().terminals.close_all();
    let (tm, name) = b.flow.tmux_for(id).unwrap();
    wait_until("the agent ended", || tm.dead(&name));
    b.flow.channels().unwrap();
    wait_until("the end is noticed", || !b.view(id).running);
    wait_until("the session is closed", || !tm.alive(&name));
    assert!(b.shows(id, "the last words"));
}

/// Opening the terminal from afar makes tmux draw the whole screen again: that is not the agent writing.
#[test]
fn a_look_from_afar_leaves_the_marks_of_a_full_screen() {
    if tmux::find(&agents::shell_env()).is_none() {
        return;
    }
    let b = bench(true);
    let id = b.start("seq -f 'line %g of the answer, long enough to matter' 1 60; sleep 1; printf '\\a'; sleep 60");
    wait_until("waiting", || b.view(id).waiting);
    for _ in 0..2 {
        let (tx, rx) = mpsc::channel::<()>();
        let n = b
            .flow
            .attach_remote(id, None, move |_| tx.send(()).is_ok())
            .unwrap();
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        std::thread::sleep(Duration::from_millis(700));
        assert!(b.view(id).waiting, "still waiting for the person");
        b.flow.detach(id, Some(n));
    }
}

/// tmux expands `#(…)` in the folder it is given, and a repository may contain a folder with any name.
#[test]
fn a_folder_name_is_never_run_by_tmux() {
    if tmux::find(&agents::shell_env()).is_none() {
        return;
    }
    let b = bench(true);
    let dir = b.projects().join("#(touch pwned)");
    std::fs::create_dir(&dir).unwrap();
    let ch = b
        .flow
        .create_channel("x", &dir.to_string_lossy(), agents::CUSTOM, "pwd; sleep 30")
        .unwrap();
    b.flow.start(ch.id, (100, 30), StartFrom::New).unwrap();
    wait_until("the folder", || b.shows(ch.id, "#(touch pwned)"));
    b.flow.split(ch.id, true).unwrap();
    std::thread::sleep(Duration::from_millis(500));
    let found = |d: &Path| d.join("pwned").exists();
    let home = PathBuf::from(std::env::var("HOME").unwrap_or_default());
    assert!(
        ![
            &dir,
            &b.projects(),
            &home,
            &std::env::current_dir().unwrap()
        ]
        .iter()
        .any(|d| found(d))
    );
}
