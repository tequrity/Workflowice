//! The host and its devices over real connections on loopback, with a real tmux at a private socket.

use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ring::signature::{EcdsaKeyPair, KeyPair};
use serde_json::Value;
use workflowice_direct::remote::client::{Client, Session};
use workflowice_direct::remote::frame::{FrameRx, FrameTx};
use workflowice_direct::remote::key;

use super::gate::tests::{phone_key, sign};
use super::*;
use crate::flow_service::tests::{Bench, bench, wait_until};
use crate::local::agent::Decision;
use crate::local_commands::{Busy, Conversations};
use crate::remote::client::{News, Owner, PAGE_BEHIND, RemoteClient};
use crate::remote::confirm;
use crate::remote::wire::tests::{every_op, name};
use crate::remote::wire::{self, Answer, Attach, Code, Event, Need, Op, Reply, Upload, term};
use crate::state::AppState;

/// Remembers what it was told.
#[derive(Default)]
struct FakeAgent(Mutex<Vec<String>>);

impl FakeAgent {
    fn note(&self, s: String) {
        self.0.lock().unwrap().push(s);
    }
}

impl OwnAgent for FakeAgent {
    fn conversations(&self, _: i64) -> AppResult<Conversations> {
        Ok(Conversations::default())
    }
    fn history(&self, _: i64, _: &str) -> AppResult<Vec<Value>> {
        Ok(vec![
            serde_json::json!({"role": "user", "content": "привіт"}),
            serde_json::json!({"role": "tool", "content": "x".repeat(3 << 20)}),
        ])
    }
    fn busy(&self) -> Busy {
        Busy::default()
    }
    fn send(&self, _: i64, _: Option<String>, text: &str) -> AppResult<String> {
        self.note(format!("send {text}"));
        Ok("conv".into())
    }
    fn answer(&self, _: i64, ask: u64, decision: Decision) -> AppResult<()> {
        self.note(format!("answer {ask} {decision:?}"));
        Ok(())
    }
    fn stop(&self, _: i64) -> AppResult<()> {
        self.note("stop".into());
        Ok(())
    }
}

/// The list the person's computers share.
#[derive(Default)]
struct FakeList {
    keys: Mutex<Vec<String>>,
    broken: AtomicBool,
}

impl SharedList for FakeList {
    fn publish(&self, _: &rusqlite::Connection, key: &str, _: &str) -> AppResult<()> {
        self.keys(&rusqlite::Connection::open_in_memory()?)?;
        self.keys.lock().unwrap().push(key.into());
        Ok(())
    }
    fn keys(&self, _: &rusqlite::Connection) -> AppResult<Vec<String>> {
        match self.broken.load(Ordering::SeqCst) {
            true => Err(AppError::Other("broken".into())),
            false => Ok(self.keys.lock().unwrap().clone()),
        }
    }
}

struct Pc {
    host: RemoteHost,
    own: Arc<FakeAgent>,
    changes: Arc<AtomicUsize>,
    list: Arc<FakeList>,
    b: Bench,
}

impl Pc {
    fn new(times: Times) -> Self {
        Self::with(Config {
            ips: || vec![Ipv4Addr::LOCALHOST],
            bind: Ipv4Addr::LOCALHOST,
            times,
            ..Config::default()
        })
    }

    fn with(config: Config) -> Self {
        // With tmux where this computer has it.
        let tmux = crate::flow::tmux::find(&crate::flow::agents::shell_env()).is_some();
        let b = bench(tmux);
        let root = b.projects();
        b.flow
            .state()
            .with(|s| {
                let v = root.to_string_lossy().into_owned().into();
                crate::store::settings::set(&s.conn, "flowRoot", &v)
            })
            .unwrap();
        let own = Arc::new(FakeAgent::default());
        let changes = Arc::new(AtomicUsize::new(0));
        let n = changes.clone();
        let list = Arc::new(FakeList::default());
        let host = RemoteHost::new(
            b.flow.clone(),
            own.clone(),
            config,
            Handle::current(),
            Arc::new(move || {
                n.fetch_add(1, Ordering::SeqCst);
            }),
            list.clone(),
        );
        Self {
            host,
            own,
            changes,
            list,
            b,
        }
    }

    async fn on() -> Self {
        let pc = Self::new(Times::default());
        pc.host.switch(true).await.unwrap();
        pc
    }

    fn db<T>(&self, f: impl FnOnce(&rusqlite::Connection) -> AppResult<T>) -> T {
        self.b.flow.state().with(|s| f(&s.conn)).unwrap()
    }

    /// A device let in without the pairing, on the running host too.
    fn admit(&self, n: u8, level: Level, confirm: Option<&EcdsaKeyPair>) -> Device {
        let key = key(&workflowice_direct::public_id(&[n; 32])).unwrap();
        let kind = if confirm.is_some() {
            Kind::Phone
        } else {
            Kind::Computer
        };
        let point = confirm.map(|k| k.public_key().as_ref().to_vec());
        let d = self.db(|c| {
            trust::admit(
                c,
                &key.to_string(),
                "Пристрій",
                kind,
                level,
                point.as_deref(),
                1,
            )
        });
        self.host.apply(&d);
        d
    }

    fn words(&self) -> Vec<String> {
        self.host
            .log()
            .unwrap()
            .into_iter()
            .map(|r| r.what)
            .collect()
    }
}

/// A device that speaks the wire itself, without the app's client.
struct Raw {
    _client: Client,
    s: Session,
    me: EndpointId,
    host: EndpointId,
}

impl Raw {
    async fn new(pc: &Pc, n: u8) -> Self {
        let run = pc.host.running().unwrap();
        let client = Client::bind_at(
            &[n; 32],
            Ipv4Addr::LOCALHOST,
            Arc::new(crate::remote::private),
        )
        .await
        .unwrap();
        let link = client.link(run.host.id(), &(run.core.addrs)());
        Self {
            s: link.session().await.unwrap(),
            me: client.id(),
            host: run.host.id(),
            _client: client,
        }
    }

    async fn ask(&self, op: &Op) -> Result<Answer, Code> {
        self.bytes(&wire::encode(op)).await
    }

    async fn bytes(&self, b: &[u8]) -> Result<Answer, Code> {
        let r = self.s.request(b, Duration::from_secs(20)).await.unwrap();
        match wire::parse_reply(&r).unwrap() {
            Reply::Ok(a) => Ok(a),
            Reply::Fault(f) => Err(f.code),
        }
    }

    async fn nonce(&self) -> [u8; 32] {
        let Answer::Challenge { nonce } = self.ask(&Op::Challenge {}).await.unwrap() else {
            panic!()
        };
        data_encoding::BASE64
            .decode(nonce.as_bytes())
            .unwrap()
            .try_into()
            .unwrap()
    }

    fn signature(&self, key: &EcdsaKeyPair, nonce: &[u8; 32], binding: &[u8; 32]) -> Op {
        let m = confirm::message(nonce, binding, &self.host, &self.me);
        Op::Confirm {
            signature: data_encoding::BASE64.encode(&sign(key, &m)),
        }
    }

    async fn confirm(&self, key: &EcdsaKeyPair) {
        let n = self.nonce().await;
        let op = self.signature(key, &n, self.s.binding());
        self.ask(&op).await.unwrap();
    }

    async fn upload(&self, up: &Upload, bytes: &[u8]) -> Result<Answer, Code> {
        let r = self
            .s
            .upload(
                &wire::encode(up),
                bytes.len() as u64,
                bytes,
                Duration::from_secs(20),
            )
            .await
            .unwrap();
        match wire::parse_reply(&r).unwrap() {
            Reply::Ok(a) => Ok(a),
            Reply::Fault(f) => Err(f.code),
        }
    }

    async fn terminal(&self, uid: &str) -> (FrameTx, FrameRx) {
        let open = Attach {
            channel: uid.into(),
            seen: None,
        };
        self.s.terminal(&wire::encode(&open)).await.unwrap()
    }
}

/// Frames until one satisfies `f`; panics if the stream ends or nothing comes.
async fn until(rx: &mut FrameRx, f: impl Fn(&[u8]) -> bool) {
    let all = async {
        loop {
            let b = rx.next().await.unwrap().expect("the stream ended");
            if f(&b) {
                return;
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(15), all)
        .await
        .expect("never came");
}

/// Whether the stream ends soon, whatever still comes before.
async fn ends(rx: &mut FrameRx) -> bool {
    let all = async { while let Ok(Some(_)) = rx.next().await {} };
    tokio::time::timeout(Duration::from_secs(5), all)
        .await
        .is_ok()
}

fn has(b: &[u8], text: &str) -> bool {
    text.is_empty() || b.windows(text.len()).any(|w| w == text.as_bytes())
}

/// A program that repeats what it reads.
const ECHO: &str = "sh -c 'echo ready; while read l; do echo \"got:$l\"; done'";

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    tokio::task::spawn_blocking(f).await.unwrap()
}

macro_rules! test {
    ($name:ident, $body:block) => {
        #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
        async fn $name() $body
    };
}

mod lan;
mod live;
mod presence;

test!(a_view_device_gets_only_the_looking_operations, {
    let pc = Pc::on().await;
    let uid = pc.b.channel(ECHO).uid;
    pc.admit(1, Level::View, None);
    let d = Raw::new(&pc, 1).await;
    for op in every_op(&uid) {
        // Allowed, but it would read the conversations of whoever runs the tests.
        if matches!(op, Op::Search { .. }) {
            continue;
        }
        let r = d.ask(&op).await;
        match op.needs() {
            Need::Control => assert_eq!(r, Err(Code::NotAllowed), "{}", name(&op)),
            _ => assert!(
                !matches!(r, Err(Code::NotAllowed | Code::NoAccess | Code::Confirm)),
                "{r:?}"
            ),
        }
    }
    let up = Upload::Channel {
        channel: uid.clone(),
        name: "a.txt".into(),
    };
    assert_eq!(d.upload(&up, b"x").await, Err(Code::NotAllowed));
    let up = Upload::Text {
        path: "a.md".into(),
        hash: String::new(),
    };
    assert_eq!(d.upload(&up, b"x").await, Err(Code::NotAllowed));
    // Nothing happened.
    let list = pc.b.flow.channels().unwrap();
    assert_eq!((list.len(), list[0].channel.name.as_str()), (1, "Канал"));
    assert!(!list[0].running && pc.own.0.lock().unwrap().is_empty());
    assert!(pc.words().contains(&"refused".to_string()));
});

test!(an_unconfirmed_phone_gets_nothing_at_all, {
    let pc = Pc::on().await;
    let uid = pc.b.channel(ECHO).uid;
    let k = phone_key();
    pc.admit(1, Level::Control, Some(&k));
    let d = Raw::new(&pc, 1).await;
    for op in every_op(&uid) {
        if op.needs() != Need::Session {
            assert_eq!(d.ask(&op).await, Err(Code::Confirm), "{}", name(&op));
        }
    }
    let r = d.ask(&Op::Status {}).await;
    let Ok(Answer::Status {
        level,
        confirm,
        addrs,
    }) = r
    else {
        panic!("{r:?}")
    };
    assert!(level == Level::Control && confirm && addrs.is_empty());
    let up = Upload::Channel {
        channel: uid.clone(),
        name: "a.txt".into(),
    };
    assert_eq!(d.upload(&up, b"x").await, Err(Code::Confirm));
    // The streams end without a single frame.
    let (_tx, mut rx) = d.terminal(&uid).await;
    assert!(!matches!(rx.next().await, Ok(Some(_))));
    let mut rx = d.s.events(&wire::encode(&wire::Watch {})).await.unwrap();
    assert!(!matches!(rx.next().await, Ok(Some(_))));

    d.confirm(&k).await;
    assert!(d.ask(&Op::Channels {}).await.is_ok());
    let r = d.ask(&Op::Status {}).await;
    let Ok(Answer::Status { confirm, addrs, .. }) = r else {
        panic!("{r:?}")
    };
    assert!(!confirm && addrs.len() == 1);
});

test!(replayed_and_foreign_signatures_do_not_confirm, {
    let pc = Pc::on().await;
    let k = phone_key();
    pc.admit(1, Level::Control, Some(&k));
    let (a, b) = (Raw::new(&pc, 1).await, Raw::new(&pc, 1).await);
    assert_ne!(a.s.binding(), b.s.binding());
    let n = a.nonce().await;
    let good = a.signature(&k, &n, a.s.binding());
    // On the other connection neither its own number nor this one's helps.
    b.nonce().await;
    assert_eq!(b.ask(&good).await, Err(Code::BadConfirmation));
    let n = b.nonce().await;
    let foreign = b.signature(&k, &n, a.s.binding());
    assert_eq!(b.ask(&foreign).await, Err(Code::BadConfirmation));
    assert!(a.ask(&good).await.is_ok());
    assert_eq!(a.ask(&good).await, Err(Code::BadConfirmation), "replayed");
    assert!(a.ask(&Op::Channels {}).await.is_ok());
    assert_eq!(b.ask(&Op::Channels {}).await, Err(Code::Confirm));
});

test!(a_confirmation_that_lapses_silences_open_streams, {
    let pc = Pc::new(Times {
        idle: Duration::from_millis(1500),
        longest: Duration::from_secs(60),
        nonce: Duration::from_millis(300),
    });
    pc.host.switch(true).await.unwrap();
    let k = phone_key();
    pc.admit(1, Level::Control, Some(&k));
    let ch = pc.b.channel(ECHO);
    pc.b.flow
        .start(ch.id, (100, 30), crate::flow_service::StartFrom::Continue)
        .unwrap();
    let d = Raw::new(&pc, 1).await;
    let n = d.nonce().await;
    let late = d.signature(&k, &n, d.s.binding());
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(d.ask(&late).await, Err(Code::BadConfirmation), "expired");
    d.confirm(&k).await;
    let (_tx, mut rx) = d.terminal(&ch.uid).await;
    until(&mut rx, |b| b[0] == term::SCREEN).await;
    assert!(ends(&mut rx).await);
    assert_eq!(d.ask(&Op::Channels {}).await, Err(Code::Confirm));
});

test!(a_level_lowered_while_a_terminal_is_open_stops_the_typing, {
    let pc = Pc::on().await;
    let ch = pc.b.channel(ECHO);
    pc.b.flow
        .start(ch.id, (100, 30), crate::flow_service::StartFrom::Continue)
        .unwrap();
    let dev = pc.admit(1, Level::Control, None);
    let d = Raw::new(&pc, 1).await;
    let mut events = d.s.events(&wire::encode(&wire::Watch {})).await.unwrap();
    let (mut tx, mut rx) = d.terminal(&ch.uid).await;
    tx.send(&[&[term::INPUT], b"one\r".as_slice()].concat())
        .await
        .unwrap();
    until(&mut rx, |b| has(b, "got:one")).await;

    pc.host.set_level(dev.id, Level::View).unwrap();
    until(&mut events, |b| {
        matches!(
            wire::parse_event(b),
            Ok(Event::Level { level: Level::View })
        )
    })
    .await;
    tx.send(&[&[term::INPUT], b"two\r".as_slice()].concat())
        .await
        .unwrap();
    until(&mut rx, |b| b[0] == term::REFUSED).await;
    // It still sees what the computer does.
    pc.b.flow
        .input(ch.id, crate::flow::caller::Caller::Local, b"three\r")
        .unwrap();
    until(&mut rx, |b| has(b, "got:three")).await;
    assert!(!pc.b.shows(ch.id, "two"));
    // And the other way round, on the same stream.
    pc.host.set_level(dev.id, Level::Control).unwrap();
    tx.send(&[&[term::INPUT], b"four\r".as_slice()].concat())
        .await
        .unwrap();
    until(&mut rx, |b| has(b, "got:four")).await;
});

test!(a_revoked_device_is_cut_off_and_stays_out, {
    let pc = Pc::on().await;
    let ch = pc.b.channel(ECHO);
    pc.b.flow
        .start(ch.id, (100, 30), crate::flow_service::StartFrom::Continue)
        .unwrap();
    let dev = pc.admit(1, Level::Control, None);
    let d = Raw::new(&pc, 1).await;
    let (mut tx, mut rx) = d.terminal(&ch.uid).await;
    until(&mut rx, |b| b[0] == term::SCREEN).await;
    pc.host.revoke(dev.id).unwrap();
    assert!(ends(&mut rx).await);
    let _ = tx
        .send(&[&[term::INPUT], b"late\r".as_slice()].concat())
        .await;
    assert!(
        d.s.request(&wire::encode(&Op::Status {}), Duration::from_secs(5))
            .await
            .is_err()
    );
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!pc.b.shows(ch.id, "late"));
    assert_eq!(*pc.list.keys.lock().unwrap(), [dev.key]);
    // Neither a new connection nor the page brings it back.
    let run = pc.host.running().unwrap();
    let again = d._client.link(run.host.id(), &(run.core.addrs)());
    assert!(again.session().await.is_err());
    assert!(pc.host.set_level(dev.id, Level::Control).is_err());
    pc.host.switch(false).await.unwrap();
    pc.host.switch(true).await.unwrap();
    assert!(!pc.host.running().unwrap().host.is_pinned(&d.me));
});

test!(the_shared_list_only_takes_access_away, {
    let pc = Pc::on().await;
    let a = pc.admit(1, Level::Control, None);
    pc.admit(2, Level::View, None);
    let (d, other) = (Raw::new(&pc, 1).await, Raw::new(&pc, 2).await);
    let add = |k: &str| pc.list.keys.lock().unwrap().push(k.into());
    add(&a.key);
    add("not a key");
    let unknown = key(&workflowice_direct::public_id(&[9; 32]))
        .unwrap()
        .to_string();
    add(&unknown);
    pc.host.list_changed().unwrap();
    tokio::time::timeout(Duration::from_secs(5), d.s.closed())
        .await
        .unwrap();
    assert!(other.ask(&Op::Channels {}).await.is_ok());
    let devices = pc.host.state().unwrap().devices;
    assert_eq!(devices.len(), 2, "nobody new appears");
    assert!(pc.words().contains(&"revokedElsewhere".to_string()));
    let point = |c: &rusqlite::Connection| {
        trust::admit(c, &unknown, "ПК", Kind::Computer, Level::View, None, 1)
    };
    assert!(pc.b.flow.state().with(|s| point(&s.conn)).is_err());
});

test!(
    what_the_list_said_while_the_host_was_off_holds_from_the_first_connection,
    {
        let pc = Pc::on().await;
        let a = pc.admit(1, Level::Control, None);
        let d = Raw::new(&pc, 1).await;
        pc.host.switch(false).await.unwrap();
        pc.list.keys.lock().unwrap().push(a.key);
        pc.host.switch(true).await.unwrap();
        let run = pc.host.running().unwrap();
        assert!(!run.host.is_pinned(&d.me));
        // A list that can't be read: nobody comes in.
        pc.host.switch(false).await.unwrap();
        pc.list.broken.store(true, Ordering::SeqCst);
        assert!(pc.host.switch(true).await.is_err());
        assert!(pc.host.running().is_none());
    }
);

test!(nothing_starts_between_the_announced_and_the_real_lock, {
    let pc = Pc::on().await;
    // The profile is about to be locked; its database is still open for a moment.
    pc.host.session(false);
    let _ = pc.host.switch(true).await;
    pc.host.start().await;
    assert!(pc.host.running().is_none());
    pc.host.session(true);
    eventually("the host", || pc.host.running().is_some()).await;
});

test!(
    answers_of_the_terminal_itself_do_not_prolong_the_confirmation,
    {
        let pc = Pc::new(Times {
            idle: Duration::from_millis(1500),
            longest: Duration::from_secs(60),
            nonce: Duration::from_secs(5),
        });
        pc.host.switch(true).await.unwrap();
        let k = phone_key();
        pc.admit(1, Level::Control, Some(&k));
        let ch = pc.b.channel(ECHO);
        pc.b.flow
            .start(ch.id, (100, 30), crate::flow_service::StartFrom::Continue)
            .unwrap();
        let d = Raw::new(&pc, 1).await;
        d.confirm(&k).await;
        // The person types for longer than the limit, then only the terminal answers.
        let (mut tx, mut rx) = d.terminal(&ch.uid).await;
        for _ in 0..5 {
            tokio::time::sleep(Duration::from_millis(500)).await;
            tx.send(&[term::INPUT, b'x']).await.unwrap();
        }
        assert!(d.ask(&Op::Channels {}).await.is_ok());
        let replies = tokio::spawn(async move {
            while tx.send(&[term::REPLY, b'y']).await.is_ok() {
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
        });
        assert!(ends(&mut rx).await);
        assert_eq!(d.ask(&Op::Channels {}).await, Err(Code::Confirm));
        replies.abort();
    }
);

#[test]
fn work_begun_for_one_profile_does_not_see_the_next_one() {
    let (state, _dir) = profile(None);
    let id = state.unlocked_id().unwrap();
    assert!(AppState::only_for(&id, || state.with(|_| Ok(()))).is_ok());
    let other = AppState::only_for("another", || state.with(|_| Ok(())));
    assert!(matches!(other, Err(AppError::Locked)));
    assert!(state.with(|_| Ok(())).is_ok(), "only while it lasts");
}

test!(turning_it_off_wins_over_a_start_at_the_same_time, {
    let pc = Pc::on().await;
    for _ in 0..40 {
        let (a, b) = (pc.host.clone(), pc.host.clone());
        let start = tokio::spawn(async move { a.start().await });
        let off = tokio::spawn(async move { b.switch(false).await });
        off.await.unwrap().unwrap();
        start.await.unwrap();
        assert!(pc.host.running().is_none(), "off, and yet it runs");
        pc.host.switch(true).await.unwrap();
    }
});

#[test]
fn a_restored_backup_does_not_bring_back_who_had_access() {
    let (state, dir) = profile(Some("0123456789abcdef0123456789abcdef"));
    let devices = |s: &AppState| s.with(|s| trust::devices(&s.conn)).unwrap();
    let d = state
        .with(|s| {
            trust::set_on(&s.conn, true)?;
            s.conn
                .execute("INSERT INTO local_peers(id) VALUES ('friend')", [])?;
            s.conn.execute(
                "INSERT INTO local_peers(id, blocked) VALUES ('removed', 1)",
                [],
            )?;
            let k = workflowice_direct::public_id(&[1; 32]);
            trust::admit(&s.conn, &k, "PC", Kind::Computer, Level::Control, None, 1)
        })
        .unwrap();
    let id = state.unlocked_id().unwrap();
    let open = |state: &AppState| {
        let meta = state.profiles.get(&id).unwrap();
        let vault = state.profiles.vault_of(&meta).unwrap();
        let key = vault.unlock_with_password("secret-pass-1").unwrap();
        state.unlock(meta, key).unwrap();
    };
    state.lock();
    let backup = dir.path().join("backup");
    crate::fsutil::copy_dir(state.profiles.root(), &backup).unwrap();
    open(&state);
    state.with(|s| trust::revoke(&s.conn, d.id, 2)).unwrap();
    state.lock();
    crate::datadir::import(&backup, &state.profiles, std::slice::from_ref(&id), "t").unwrap();
    open(&state);
    assert!(devices(&state).iter().all(|d| d.level == Level::None));
    assert!(!state.with(|s| trust::is_on(&s.conn)).unwrap());
    let peers: Vec<String> = state
        .with(|s| {
            let mut q = s.conn.prepare("SELECT id FROM local_peers")?;
            Ok(q.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?)
        })
        .unwrap();
    assert_eq!(peers, ["removed"], "computers have to ask again");
    // Only once: what is allowed after that stays.
    state.with(|s| trust::set_on(&s.conn, true)).unwrap();
    state.lock();
    open(&state);
    assert!(state.with(|s| trust::is_on(&s.conn)).unwrap());
}

test!(a_revocation_that_did_not_reach_the_list_is_sent_later, {
    let pc = Pc::on().await;
    let a = pc.admit(1, Level::Control, None);
    let d = Raw::new(&pc, 1).await;
    pc.list.broken.store(true, Ordering::SeqCst);
    assert!(pc.host.revoke(a.id).is_err());
    tokio::time::timeout(Duration::from_secs(5), d.s.closed())
        .await
        .unwrap();
    assert_eq!(pc.host.state().unwrap().devices[0].level, Level::None);
    pc.list.broken.store(false, Ordering::SeqCst);
    pc.host.list_changed().unwrap();
    assert_eq!(*pc.list.keys.lock().unwrap(), [a.key]);
});

test!(a_revoked_phone_comes_back_only_with_new_keys, {
    let pc = Pc::on().await;
    let phone = caller(Kind::Phone);
    let c = &phone.client;
    let (old, new) = (phone_key(), phone_key());
    let first = c.db_key();
    let let_in = async |k: &EcdsaKeyPair| {
        pc.host.pair(true).await.unwrap();
        let qr = pairing(&pc).text.unwrap();
        let offer = c
            .pair_qr(&qr, "Телефон", Some(k.public_key().as_ref()))
            .await
            .unwrap();
        tokio::join!(c.pair_confirm(), approve(&pc, offer.words, Level::View))
            .0
            .unwrap()
    };
    let turned_away = async |k: &EcdsaKeyPair| {
        pc.host.pair(true).await.unwrap();
        let qr = pairing(&pc).text.unwrap();
        c.pair_qr(&qr, "Телефон", Some(k.public_key().as_ref()))
            .await
            .unwrap();
        assert_eq!(
            c.pair_confirm().await.unwrap_err().code(),
            "remote_pair_again"
        );
        eventually("the end", || pairing(&pc).ended == Some("revokedKey")).await;
        assert!(
            pairing(&pc).request.is_none(),
            "the person isn't even asked"
        );
    };
    let_in(&old).await;
    pc.host
        .revoke(pc.host.state().unwrap().devices[0].id)
        .unwrap();
    turned_away(&old).await;
    assert_ne!(c.db_key(), first, "a new key of its own");
    turned_away(&old).await;
    let_in(&new).await;
    let devices = pc.host.state().unwrap().devices;
    let levels: Vec<_> = devices
        .iter()
        .map(|d| (d.level, d.revoked.is_some()))
        .collect();
    assert_eq!(levels, [(Level::View, false), (Level::None, true)]);
});

test!(locking_the_profile_ends_everything_at_once, {
    let pc = Pc::on().await;
    let h = pc.host.clone();
    let _ =
        pc.b.flow
            .state()
            .on_session
            .set(Box::new(move |open| h.session(open)));
    let ch = pc.b.channel(ECHO);
    pc.b.flow
        .start(ch.id, (100, 30), crate::flow_service::StartFrom::Continue)
        .unwrap();
    pc.admit(1, Level::Control, None);
    let d = Raw::new(&pc, 1).await;
    let (_tx, mut rx) = d.terminal(&ch.uid).await;
    until(&mut rx, |b| b[0] == term::SCREEN).await;
    let flow = pc.b.flow.clone();
    blocking(move || flow.state().lock()).await;
    assert!(pc.host.running().is_none());
    assert!(ends(&mut rx).await);
    assert!(
        d.s.request(&wire::encode(&Op::Status {}), Duration::from_secs(5))
            .await
            .is_err()
    );
    // While it is locked nothing starts it.
    pc.host.session(true);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(pc.host.running().is_none());
    assert!(pc.host.pair(true).await.is_err());
});

test!(
    it_is_off_until_turned_on_and_disconnecting_all_keeps_the_devices,
    {
        let pc = Pc::new(Times::default());
        pc.host.start().await;
        let s = pc.host.state().unwrap();
        assert!(!s.on && !s.running && s.port.is_none());
        assert!(pc.host.pair(true).await.is_err());
        pc.host.switch(true).await.unwrap();
        let port = pc.host.state().unwrap().port;
        pc.admit(1, Level::View, None);
        let d = Raw::new(&pc, 1).await;
        d.ask(&Op::Status {}).await.unwrap();
        assert_eq!(pc.host.state().unwrap().devices[0].connections, 1);
        assert_eq!(pc.host.disconnect_all(), 1);
        tokio::time::timeout(Duration::from_secs(5), d.s.closed())
            .await
            .unwrap();
        assert!(
            Raw::new(&pc, 1).await.ask(&Op::Status {}).await.is_ok(),
            "it may come back"
        );
        pc.host.switch(false).await.unwrap();
        pc.host.switch(true).await.unwrap();
        assert_eq!(
            pc.host.state().unwrap().port,
            port,
            "the devices remember the port"
        );
        assert!(pc.changes.load(Ordering::SeqCst) > 0);
    }
);

test!(without_an_installation_number_it_does_not_run, {
    let (state, _dir) = profile(None);
    let flow = Flow::new(NoTmux(state));
    let host = RemoteHost::new(
        flow,
        Arc::new(FakeAgent::default()),
        Config::default(),
        Handle::current(),
        Arc::new(|| {}),
        Arc::new(OnlyHere),
    );
    // A copy of such a profile couldn't be told from the original, and both would answer with one key.
    host.switch(true).await.unwrap();
    assert!(host.running().is_none());
});

test!(work_with_channels_reaches_only_what_it_may, {
    let pc = Pc::on().await;
    pc.admit(1, Level::Control, None);
    let d = Raw::new(&pc, 1).await;
    let root = pc.b.projects();
    std::fs::create_dir(root.join("site")).unwrap();
    std::fs::create_dir(pc.b.dir.path().join("outside")).unwrap();
    std::os::unix::fs::symlink(pc.b.dir.path().join("outside"), root.join("link")).unwrap();
    let create = |agent: Option<&str>, folder: &str| Op::CreateChannel {
        name: "Новий".into(),
        agent: agent.map(Into::into),
        folder: folder.into(),
    };
    assert_eq!(
        d.ask(&create(Some("custom"), "site")).await,
        Err(Code::Never)
    );
    assert_eq!(
        d.ask(&create(Some("nobody"), "site")).await,
        Err(Code::Invalid)
    );
    for bad in ["..", "/tmp", "site/../..", "link", "none"] {
        let r = d.ask(&create(None, bad)).await;
        assert!(
            matches!(r, Err(Code::Invalid | Code::NotFound | Code::Conflict)),
            "{bad} {r:?}"
        );
    }
    let r = d.ask(&create(Some("claude"), "site")).await;
    let Ok(Answer::Channel { channel }) = r else {
        panic!("{r:?}")
    };
    assert_eq!(
        (channel.agent.as_deref(), channel.folder.as_deref()),
        (Some("claude"), Some("site"))
    );
    assert!(!channel.own_command);

    // A command of the person's own may be watched and stopped, but not started from afar.
    let own = pc.b.channel(ECHO);
    let start = |uid: &str, restart| Op::Start {
        channel: uid.into(),
        cols: 90,
        rows: 25,
        from: wire::From::Continue {},
        restart,
    };
    assert_eq!(d.ask(&start(&own.uid, false)).await, Err(Code::Never));
    pc.b.flow
        .start(own.id, (100, 30), crate::flow_service::StartFrom::Continue)
        .unwrap();
    assert_eq!(d.ask(&start(&own.uid, true)).await, Err(Code::Never));
    assert!(pc.b.view(own.id).running);
    assert_eq!(
        d.ask(&Op::Stop {
            channel: own.uid.clone()
        })
        .await,
        Ok(Answer::Done {})
    );

    // The answers have no full paths.
    let list = serde_json::to_string(&d.ask(&Op::Channels {}).await.unwrap()).unwrap();
    assert!(!list.contains(pc.b.dir.path().to_str().unwrap()), "{list}");

    // A deleted channel's uid leads nowhere, though its number may be given out again.
    d.ask(&Op::DeleteChannel {
        channel: own.uid.clone(),
    })
    .await
    .unwrap();
    for op in every_op(&own.uid) {
        if matches!(
            op,
            Op::Screen { .. } | Op::Stop { .. } | Op::SendMessage { .. } | Op::Start { .. }
        ) {
            assert_eq!(d.ask(&op).await, Err(Code::NotFound), "{}", name(&op));
        }
    }
    let (_tx, mut rx) = d.terminal(&own.uid).await;
    until(&mut rx, |b| b == [term::END]).await;
});

test!(a_terminal_open_on_a_deleted_channel_takes_no_input, {
    let pc = Pc::on().await;
    pc.admit(1, Level::Control, None);
    let ch = pc.b.channel(ECHO);
    pc.b.flow
        .start(ch.id, (100, 30), crate::flow_service::StartFrom::Continue)
        .unwrap();
    let d = Raw::new(&pc, 1).await;
    let (mut tx, mut rx) = d.terminal(&ch.uid).await;
    until(&mut rx, |b| b[0] == term::SCREEN).await;
    pc.b.flow.delete_channel(ch.id).unwrap();
    let next = pc.b.channel(ECHO);
    pc.b.flow
        .start(next.id, (100, 30), crate::flow_service::StartFrom::Continue)
        .unwrap();
    let _ = tx
        .send(&[&[term::INPUT], b"stray\r".as_slice()].concat())
        .await;
    assert!(ends(&mut rx).await);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!pc.b.shows(next.id, "stray"));
});

test!(files_stay_inside_the_projects_folder, {
    let pc = Pc::on().await;
    pc.admit(1, Level::Control, None);
    let d = Raw::new(&pc, 1).await;
    let root = pc.b.projects();
    let outside = pc.b.dir.path().join("outside");
    std::fs::create_dir_all(root.join("site/.git")).unwrap();
    std::fs::create_dir(&outside).unwrap();
    std::fs::write(outside.join("secret.md"), "secret").unwrap();
    std::fs::write(root.join("site/.git/config"), "[core]").unwrap();
    std::fs::write(root.join("site/a.md"), "перший").unwrap();
    std::os::unix::fs::symlink(&outside, root.join("link")).unwrap();
    let bad = [
        "..",
        "../outside/secret.md",
        "/etc/passwd",
        "site/../../outside/secret.md",
        "link/secret.md",
        "site/.git/config",
        "site//a.md",
        "./site/a.md",
    ];
    for path in bad.map(str::to_string) {
        for op in [
            Op::ReadFile {
                path: path.clone(),
                offset: 0,
            },
            Op::TrashFile { path: path.clone() },
            Op::RenameFile {
                path: path.clone(),
                name: "b.md".into(),
            },
        ] {
            assert!(d.ask(&op).await.is_err(), "{} {path}", name(&op));
        }
        let up = Upload::Text {
            path: path.clone(),
            hash: super::view::hash("secret"),
        };
        assert!(d.upload(&up, b"changed").await.is_err(), "{path}");
    }
    for name in ["../b", "a/b", ".git", ".."] {
        for op in [
            Op::MakeFolder {
                path: "site".into(),
                name: name.into(),
            },
            Op::NewNote {
                path: "site".into(),
                name: name.into(),
            },
            Op::RenameFile {
                path: "site/a.md".into(),
                name: name.into(),
            },
        ] {
            assert!(d.ask(&op).await.is_err(), "{op:?}");
        }
    }
    assert!(
        d.ask(&Op::Files {
            path: "link".into()
        })
        .await
        .is_err()
    );
    assert_eq!(std::fs::read(outside.join("secret.md")).unwrap(), b"secret");
    assert!(root.join("site/.git/config").exists());

    // Editing: only the text the person has seen is replaced.
    let read = Op::ReadFile {
        path: "site/a.md".into(),
        offset: 0,
    };
    let r = d.ask(&read).await;
    let Ok(Answer::Text { part }) = r else {
        panic!("{r:?}")
    };
    let up = Upload::Text {
        path: "site/a.md".into(),
        hash: part.hash,
    };
    assert!(matches!(
        d.upload(&up, "другий".as_bytes()).await,
        Ok(Answer::Saved { .. })
    ));
    assert_eq!(
        d.upload(&up, "третій".as_bytes()).await,
        Err(Code::Conflict)
    );
    assert_eq!(
        std::fs::read_to_string(root.join("site/a.md")).unwrap(),
        "другий"
    );
});

test!(a_stale_key_and_a_message_into_a_question_are_refused, {
    let pc = Pc::on().await;
    pc.admit(1, Level::Control, None);
    let d = Raw::new(&pc, 1).await;
    let asks = "sh -c 'trap \"echo stopped; exit\" INT; echo Proceed?; echo \"❯ 1. Yes\"; echo \"  2. No\"; read l; echo \"got:$l\"; cat'";
    let ch = pc.b.channel(asks);
    pc.b.flow
        .start(ch.id, (100, 30), crate::flow_service::StartFrom::Continue)
        .unwrap();
    let (b, id) = (&pc.b, ch.id);
    wait_until("the question", || b.shows(id, "2. No"));
    let screen = Op::Screen {
        channel: ch.uid.clone(),
    };
    let r = d.ask(&screen).await;
    let Ok(Answer::Screen { hash, asks, .. }) = r else {
        panic!("{r:?}")
    };
    assert!(asks);
    let message = Op::SendMessage {
        channel: ch.uid.clone(),
        text: "продовжуй".into(),
        files: vec![],
    };
    assert_eq!(d.ask(&message).await, Err(Code::AgentAsks));
    let press = |key: &str, screen: &str| Op::PressKey {
        channel: ch.uid.clone(),
        key: key.into(),
        screen: screen.into(),
    };
    assert_eq!(d.ask(&press("1", "0")).await, Err(Code::ScreenChanged));
    assert_eq!(d.ask(&press("rm -rf", &hash)).await, Err(Code::Malformed));
    assert!(!pc.b.shows(ch.id, "got:"));
    d.ask(&press("1", &hash)).await.unwrap();
    wait_until("the key", || b.shows(id, "1"));
    d.ask(&press("enter", &hash))
        .await
        .expect_err("the screen is another one by now");
    // Stopping the agent works whatever the screen shows.
    d.ask(&Op::Interrupt {
        channel: ch.uid.clone(),
        hard: true,
    })
    .await
    .unwrap();
    wait_until("the end", || b.shows(id, "stopped"));
});

test!(the_own_agent_answers_in_its_channel_only, {
    let pc = Pc::on().await;
    pc.admit(1, Level::Control, None);
    let d = Raw::new(&pc, 1).await;
    let plain = pc.b.channel("").uid;
    let send = |uid: &str| Op::OwnSend {
        channel: uid.into(),
        conversation: None,
        text: "привіт".into(),
    };
    assert_eq!(d.ask(&send(&plain)).await, Err(Code::Invalid));
    let dir = pc.b.projects().to_string_lossy().into_owned();
    let own =
        pc.b.flow
            .create_channel("Свій", &dir, crate::flow::agents::LOCAL, "")
            .unwrap()
            .uid;
    assert!(matches!(
        d.ask(&send(&own)).await,
        Ok(Answer::OwnSent { .. })
    ));
    let answer = Op::OwnAnswer {
        channel: own.clone(),
        ask: 3,
        verdict: wire::Verdict::Deny,
    };
    d.ask(&answer).await.unwrap();
    d.ask(&Op::OwnStop {
        channel: own.clone(),
    })
    .await
    .unwrap();
    assert_eq!(
        *pc.own.0.lock().unwrap(),
        ["send привіт", "answer 3 Deny", "stop"]
    );
    // A tool's huge output is cut, not refused.
    let h = Op::OwnHistory {
        channel: own,
        conversation: "c".into(),
        from: 0,
    };
    let r = d.ask(&h).await;
    let Ok(Answer::OwnHistory { total, messages }) = r else {
        panic!("{r:?}")
    };
    assert_eq!((total, messages.len()), (2, 2));
});

test!(
    a_flood_of_requests_is_turned_away_and_garbage_harms_nothing,
    {
        let pc = Pc::on().await;
        pc.admit(1, Level::View, None);
        let d = Raw::new(&pc, 1).await;
        for bad in [&b""[..], b"\x01", b"\x01{\"settings\":{}}", &[0xff; 300]] {
            let r = d.s.request(bad, Duration::from_secs(5)).await;
            if let Ok(r) = r {
                assert!(matches!(wire::parse_reply(&r), Ok(Reply::Fault(_))));
            }
        }
        let mut busy = false;
        for _ in 0..400 {
            busy |= d.ask(&Op::Status {}).await == Err(Code::Busy);
        }
        assert!(busy);
    }
);

// ── The app's own client ────────────────────────────────────────────────────

struct TestOwner {
    state: AppState,
    kind: Kind,
    bind: Ipv4Addr,
    news: Arc<Mutex<Vec<News>>>,
}

impl Owner for TestOwner {
    fn state(&self) -> &AppState {
        &self.state
    }
    fn emit(&self, news: News) {
        self.news.lock().unwrap().push(news);
    }
    fn kind(&self) -> Kind {
        self.kind
    }
    fn bind(&self) -> Ipv4Addr {
        self.bind
    }
}

struct Caller {
    client: RemoteClient,
    news: Arc<Mutex<Vec<News>>>,
    _dir: tempfile::TempDir,
}

fn profile(install: Option<&str>) -> (AppState, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache/open");
    let mut state = AppState::new(dir.path().join("data"), false, cache).unwrap();
    state.kdf = crate::crypto::KdfParams::fast_for_tests();
    state.install_id = install.map(Into::into);
    let (meta, nv) = state
        .profiles
        .create("alice", "Аліса", "secret-pass-1", state.kdf)
        .unwrap();
    state.unlock(meta, nv.data_key).unwrap();
    (state, dir)
}

struct NoTmux(AppState);

impl crate::flow_service::Host for NoTmux {
    fn state(&self) -> &AppState {
        &self.0
    }
    fn tmux_socket(&self) -> Option<std::path::PathBuf> {
        None
    }
}

fn caller(kind: Kind) -> Caller {
    caller_at(kind, Ipv4Addr::LOCALHOST)
}

fn caller_at(kind: Kind, bind: Ipv4Addr) -> Caller {
    let (state, dir) = profile(Some("fedcba9876543210fedcba9876543210"));
    let news = Arc::new(Mutex::new(vec![]));
    let owner = TestOwner {
        state,
        kind,
        bind,
        news: news.clone(),
    };
    Caller {
        client: RemoteClient::new(owner, Handle::current()),
        news,
        _dir: dir,
    }
}

async fn eventually(what: &str, f: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !f() {
        assert!(Instant::now() < deadline, "never: {what}");
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
}

fn pairing(pc: &Pc) -> PairingView {
    pc.host.state().unwrap().pairing.unwrap()
}

/// Lets the waiting device in, after comparing the words.
async fn approve(pc: &Pc, words: [&'static str; 4], level: Level) {
    eventually("a request", || pairing(pc).request.is_some()).await;
    let r = pairing(pc).request.unwrap();
    assert_eq!(r.words, words);
    pc.host.pair_answer(&r.id, Some(level)).unwrap();
    assert!(
        pc.host.pair_answer(&r.id, Some(Level::Control)).is_err(),
        "answered already"
    );
}

test!(the_whole_way_from_the_qr_to_the_agent, {
    let pc = Pc::on().await;
    let phone = caller(Kind::Phone);
    let k = phone_key();
    let point = k.public_key().as_ref();
    let s = pc.host.state().unwrap();
    assert!(!s.reached && s.port.is_some() && s.usual_port == s.port);
    pc.host.pair(true).await.unwrap();
    let qr = pairing(&pc).text.unwrap();
    assert!(pairing(&pc).svg.unwrap().contains("<svg"));
    let offer = phone
        .client
        .pair_qr(&qr, "Телефон", Some(point))
        .await
        .unwrap();
    assert!(
        pc.host
            .pair_answer("made up", Some(Level::Control))
            .is_err()
    );
    let (computer, ()) = tokio::join!(
        phone.client.pair_confirm(),
        approve(&pc, offer.words, Level::Control)
    );
    let computer = computer.unwrap();
    assert_eq!(computer.level, Level::Control);
    let id = computer.id.as_str();
    eventually("the window closes", || {
        pc.host.state().unwrap().pairing.is_none()
    })
    .await;
    // Whoever got in here once shows that the port isn't closed.
    assert!(pc.host.state().unwrap().reached);
    let device = &pc.host.state().unwrap().devices[0];
    assert_eq!(
        (device.name.as_str(), device.kind),
        ("Телефон", Kind::Phone)
    );

    // Presence first.
    let c = &phone.client;
    let e = c.call(id, Op::Channels {}).await.unwrap_err();
    assert_eq!(e.code(), "remote_confirm");
    assert!(c.probe(id).await.unwrap().confirm);
    assert!(c.confirm(id, b"x").await.is_err(), "nothing was asked for");
    let m = c.challenge(id).await.unwrap();
    c.confirm(id, &sign(&k, &m)).await.unwrap();
    assert!(!c.probe(id).await.unwrap().confirm);

    c.watch(id).await.unwrap();
    let heard = |f: &dyn Fn(&News) -> bool| phone.news.lock().unwrap().iter().any(f);
    eventually("the events", || {
        heard(&|n| {
            matches!(
                n,
                News::Event {
                    event: Event::Reload {},
                    ..
                }
            )
        })
    })
    .await;

    // A plain terminal, started from the phone.
    let create = Op::CreateChannel {
        name: "З телефону".into(),
        agent: None,
        folder: String::new(),
    };
    let r = c.call(id, create).await;
    let Ok(Answer::Channel { channel }) = r else {
        panic!("{r:?}")
    };
    let uid = channel.uid.clone();
    eventually("the news of the channel", || {
        heard(&|n| {
            matches!(
                n,
                News::Event {
                    event: Event::Channels {},
                    ..
                }
            )
        })
    })
    .await;
    let start = Op::Start {
        channel: uid.clone(),
        cols: 90,
        rows: 25,
        from: wire::From::Continue {},
        restart: false,
    };
    c.call(id, start).await.unwrap();
    let got = Arc::new(Mutex::new(Vec::<Vec<u8>>::new()));
    let g = got.clone();
    let sink = Box::new(move |b| {
        g.lock().unwrap().push(b);
        true
    });
    let t = c.attach(id, &uid, None, sink).await.unwrap();
    let seen = |kind: u8, text: &str| {
        got.lock()
            .unwrap()
            .iter()
            .any(|b| b[0] == kind && has(b, text))
    };
    let shown = |text: &str| {
        let all: Vec<u8> = got
            .lock()
            .unwrap()
            .iter()
            .filter(|b| b[0] <= term::OUTPUT)
            .flat_map(|b| b[1..].to_vec())
            .collect();
        has(&all, text)
    };
    eventually("the screen", || seen(term::SCREEN, "")).await;
    c.input(t, b"echo a$((40+2))b\r", true).await.unwrap();
    eventually("the output", || shown("a42b")).await;

    // A page that draws nothing gets a limited amount, and the rest once it has caught up.
    let given = || got.lock().unwrap().iter().map(Vec::len).sum::<usize>();
    // tmux on a busy computer passes on no more than ten screens a second, whatever is printed. So the screen is large,
    // and the flood goes on until told to stop.
    c.resize(t, 400, 150).unwrap();
    let stop = pc.b.dir.path().join("stop");
    let flood = format!(
        "until [ -e '{}' ]; do head -c 50000 /dev/zero | tr '\\0' x; sleep 0.03; done; echo; echo e$((60+6))f\r",
        stop.display()
    );
    c.input(t, flood.as_bytes(), true).await.unwrap();
    eventually("a full page", || given() > PAGE_BEHIND).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let full = given();
    assert!(full < PAGE_BEHIND + (128 << 10), "{full}");
    assert!(!shown("e66f"));
    std::fs::write(&stop, "").unwrap();
    let mut told = 0;
    for _ in 0..400 {
        let now = given();
        c.drawn(t, now - told).unwrap();
        told = now;
        if shown("e66f") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(shown("e66f"), "the end of the output");

    // The connection is cut; the terminal goes on by itself, without the whole screen again. A phone confirms anew.
    let whole_screens = || {
        got.lock()
            .unwrap()
            .iter()
            .filter(|b| b[0] == term::SCREEN && b[1] == 0)
            .count()
    };
    let before = whole_screens();
    c.cut(id);
    eventually("the cut", || {
        seen(term::CONFIRM, "") || seen(term::WAITING, "")
    })
    .await;
    assert!(
        c.input(t, b"echo lost\r", true).await.is_err(),
        "not kept for later"
    );
    let ch_id = pc.b.flow.channel_by_uid(&uid).unwrap().id;
    pc.b.flow
        .input(
            ch_id,
            crate::flow::caller::Caller::Local,
            b"echo c$((50+5))d\r",
        )
        .unwrap();
    eventually("a connection", || seen(term::CONFIRM, "")).await;
    assert!(!shown("c55d"), "nothing before the confirmation");
    let m = c.challenge(id).await.unwrap();
    c.confirm(id, &sign(&k, &m)).await.unwrap();
    eventually("what was missed", || shown("c55d")).await;
    assert_eq!(whole_screens(), before, "only what was missed");
    assert!(!shown("lost"));

    // A file for the agent.
    let file = c
        .upload(id, &uid, "знімок.txt", "вміст".as_bytes())
        .await
        .unwrap();
    assert!(!file.contains('/'));
    let paste = Op::PasteFiles {
        channel: uid.clone(),
        files: vec![file.clone()],
    };
    c.call(id, paste).await.unwrap();
    let other = pc.b.channel("").uid;
    let wrong = Op::PasteFiles {
        channel: other,
        files: vec![file],
    };
    assert_eq!(
        c.call(id, wrong).await.unwrap_err().code(),
        "remote_not_found"
    );

    let feed = Op::Feed {
        channel: uid.clone(),
        session: None,
        stamp: None,
        have: 0,
        before: None,
    };
    assert!(matches!(
        c.call(id, feed).await,
        Ok(Answer::Feed {
            supported: false,
            ..
        })
    ));
    // "Disconnect all" on the computer: nothing comes back by itself.
    assert!(pc.host.disconnect_all() >= 1);
    eventually("the end", || seen(term::CLOSED, "")).await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert!(pc.host.running().unwrap().host.connected().is_empty());
    c.detach(t);
    c.disconnect(id);
    // Revoked on the computer: the phone is told so.
    let dev = pc.host.state().unwrap().devices[0].id;
    pc.host.revoke(dev).unwrap();
    assert_eq!(
        c.call(id, Op::Channels {}).await.unwrap_err().code(),
        "remote_no_access"
    );
    c.forget(id).unwrap();
    assert!(c.computers().unwrap().is_empty());
    for what in [
        "on",
        "paired",
        "confirmed",
        "terminal",
        "start",
        "upload",
        "revoked",
    ] {
        assert!(pc.words().contains(&what.to_string()), "{what}");
    }
});

test!(a_message_and_the_chat_of_an_agent_from_another_computer, {
    let pc = Pc::on().await;
    let laptop = caller(Kind::Computer);
    pc.host.pair(false).await.unwrap();
    let v = pairing(&pc);
    let (address, code) = (v.address.unwrap(), v.code.unwrap());
    let offer = laptop
        .client
        .pair_code(&address, &code, "Ноутбук", None)
        .await
        .unwrap();
    let (computer, ()) = tokio::join!(
        laptop.client.pair_confirm(),
        approve(&pc, offer.words, Level::Control)
    );
    let id = computer.unwrap().id;
    let c = &laptop.client;
    let ch = pc.b.channel(ECHO);
    pc.b.flow
        .start(ch.id, (100, 30), crate::flow_service::StartFrom::Continue)
        .unwrap();
    let (b, n) = (&pc.b, ch.id);
    eventually("the program", || b.shows(n, "ready")).await;
    let say = |text: &str| Op::SendMessage {
        channel: ch.uid.clone(),
        text: text.into(),
        files: vec![],
    };
    c.call(&id, say("привіт здалеку")).await.unwrap();
    eventually("the message", || b.shows(n, "got:привіт здалеку")).await;
    let read = c
        .call(
            &id,
            Op::Screen {
                channel: ch.uid.clone(),
            },
        )
        .await
        .unwrap();
    assert!(
        matches!(read, Answer::Screen { lines, .. } if lines.iter().any(|l| l.contains("got:")))
    );
    // Locking this computer's profile ends the work; the page can't go on with the old number.
    c.session(false);
    assert!(c.computers().is_ok(), "the list is in the open profile");
});

test!(a_no_from_either_side_lets_nobody_in, {
    let pc = Pc::on().await;
    let (phone, k) = (caller(Kind::Phone), phone_key());
    let point = Some(k.public_key().as_ref());
    pc.host.pair(true).await.unwrap();
    let qr = pairing(&pc).text.unwrap();
    let c = &phone.client;
    c.pair_qr(&qr, "Телефон", point).await.unwrap();
    let refuse = async {
        eventually("a request", || pairing(&pc).request.is_some()).await;
        let r = pairing(&pc).request.unwrap();
        pc.host.pair_answer(&r.id, None).unwrap();
    };
    let (r, ()) = tokio::join!(c.pair_confirm(), refuse);
    assert_eq!(r.unwrap_err().code(), "remote_pair_declined");
    eventually("the end", || pairing(&pc).ended == Some("refused")).await;
    assert!(pc.host.state().unwrap().devices.is_empty() && c.computers().unwrap().is_empty());
    // The same QR again: its window is over.
    assert!(c.pair_qr(&qr, "Телефон", point).await.is_err());
    // A computer can't come in by a QR, nor a phone without a key to confirm with.
    pc.host.pair(true).await.unwrap();
    let qr = pairing(&pc).text.unwrap();
    assert!(c.pair_qr(&qr, "Телефон", None).await.is_err());
    let laptop = caller(Kind::Computer);
    assert!(laptop.client.pair_qr(&qr, "Ноутбук", None).await.is_err());
    pc.host.pair_cancel();
    assert!(pc.host.state().unwrap().pairing.is_none());
});

test!(a_phone_cannot_turn_itself_into_a_computer, {
    let pc = Pc::on().await;
    let client = Client::bind_at(
        &[1; 32],
        Ipv4Addr::LOCALHOST,
        Arc::new(crate::remote::private),
    )
    .await
    .unwrap();
    pc.admit(1, Level::View, Some(&phone_key()));
    pc.host.pair(false).await.unwrap();
    let v = pairing(&pc);
    let invitation = workflowice_direct::remote::pairing::Invitation::Code {
        addr: v.address.unwrap().parse().unwrap(),
        code: workflowice_direct::remote::pairing::Code::parse(&v.code.unwrap()).unwrap(),
    };
    let me = crate::remote::pair::Intro {
        kind: Kind::Computer,
        name: "Я комп'ютер".into(),
        confirm_key: None,
    };
    if let Ok(offer) = client.pair(&invitation, &me.encode()).await {
        assert!(offer.confirm().await.is_err());
    }
    eventually("the refusal", || pairing(&pc).ended == Some("kindChanged")).await;
    let d = &pc.host.state().unwrap().devices[0];
    assert_eq!((d.kind, d.level), (Kind::Phone, Level::View));
});

test!(a_vpn_turned_on_later_is_learned_while_connected, {
    static VPN: AtomicBool = AtomicBool::new(false);
    let vpn = Ipv4Addr::new(127, 0, 0, 2);
    let pc = Pc::with(Config {
        ips: || {
            let on = VPN.load(Ordering::SeqCst);
            let vpn = on.then_some(Ipv4Addr::new(127, 0, 0, 2));
            [Ipv4Addr::LOCALHOST].into_iter().chain(vpn).collect()
        },
        bind: Ipv4Addr::LOCALHOST,
        ..Config::default()
    });
    pc.host.switch(true).await.unwrap();
    let c = caller(Kind::Computer);
    let me = c.client.db_key();
    let d = pc.db(|db| trust::admit(db, &me, "Laptop", Kind::Computer, Level::View, None, 1));
    pc.host.apply(&d);
    let run = pc.host.running().unwrap();
    let id = run.host.id().to_string();
    c.client.save(&trust::KnownHost {
        key: id.clone(),
        name: "PC".into(),
        addrs: (run.core.addrs)(),
        level: Level::View,
        added: 1,
        last_seen: None,
    });
    c.client.watch(&id).await.unwrap();
    VPN.store(true, Ordering::SeqCst);
    eventually("the new address", || {
        let known = c.client.known(&id).unwrap().addrs;
        known.iter().any(|a| a.ip() == vpn) && known.len() == 2
    })
    .await;
});

test!(a_computer_that_is_off_does_not_delay_another, {
    let pc = Pc::on().await;
    let c = caller(Kind::Computer);
    let me = c.client.db_key();
    let d = pc.db(|db| trust::admit(db, &me, "Ноутбук", Kind::Computer, Level::View, None, 1));
    pc.host.apply(&d);
    let run = pc.host.running().unwrap();
    let known = |key: EndpointId, addrs| trust::KnownHost {
        key: key.to_string(),
        name: "ПК".into(),
        addrs,
        level: Level::View,
        added: 1,
        last_seen: None,
    };
    let off = key(&workflowice_direct::public_id(&[77; 32])).unwrap();
    c.client.save(&known(run.host.id(), (run.core.addrs)()));
    c.client
        .save(&known(off, vec!["127.0.0.1:9".parse().unwrap()]));
    let (client, dead) = (c.client.clone(), off.to_string());
    let slow = tokio::spawn(async move { client.probe(&dead).await });
    let t = Instant::now();
    let p = c.client.probe(&run.host.id().to_string()).await.unwrap();
    assert!(t.elapsed() < Duration::from_secs(2) && p.level == Level::View);
    assert_eq!(slow.await.unwrap().unwrap_err().code(), "remote_offline");
});

test!(
    while_another_program_holds_the_port_the_usual_one_is_still_named,
    {
        let pc = Pc::on().await;
        let usual = pc.host.state().unwrap().port.unwrap();
        pc.host.switch(false).await.unwrap();
        let off = pc.host.state().unwrap();
        assert_eq!((off.port, off.usual_port), (None, Some(usual)));
        // The port is free again a moment after the host is gone.
        let deadline = Instant::now() + Duration::from_secs(10);
        let _taken = loop {
            match std::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, usual)) {
                Ok(s) => break s,
                Err(e) => assert!(Instant::now() < deadline, "{e}"),
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        };
        pc.host.switch(true).await.unwrap();
        let on = pc.host.state().unwrap();
        assert!(on.running && !on.reached);
        assert_ne!(on.port, Some(usual));
        assert_eq!(on.usual_port, Some(usual));
    }
);
