//! Several "devices" (in-memory databases) and a "server" (a change log) — no network.

use std::collections::BTreeMap;

use rusqlite::Connection;
use serde_json::Value;

use super::outbox::{ack, collect, enable};
use super::rows::{Data, read};
use super::schema::SPECS;
use super::*;
use crate::db::open_memory_for_tests;
use crate::notes::db::DbStore;
use crate::notes::{NOTE, NotesStore};
use crate::store::{events, messages, processes, reports, series, tasks};

const DAY: &str = "2026-12-05";
const T0: i64 = 1_796_000_000_000;
const MIN: i64 = 60_000;

/// The change log on the "server" and the devices' cursors.
#[derive(Default)]
struct Server {
    log: Vec<Change>,
}

struct Device {
    c: Connection,
    cursor: usize,
}

impl Device {
    fn new() -> Self {
        let c = open_memory_for_tests();
        enable(&c, T0).unwrap();
        Self { c, cursor: 0 }
    }

    /// Set "now" for the triggers and return the database — for an action at moment `now`.
    fn at(&self, now: i64) -> &Connection {
        super::outbox::set_meta(&self.c, "now", &now.to_string()).unwrap();
        &self.c
    }

    fn push(&mut self, s: &mut Server) {
        while super::outbox::pending_count(&self.c).unwrap() > 0 {
            let b = collect(&self.c, 50).unwrap();
            s.log.extend(b.changes.iter().cloned());
            ack(&self.c, &b).unwrap();
        }
    }

    fn pull(&mut self, s: &Server, now: i64) -> Outcome {
        let o = apply(&self.c, &s.log[self.cursor..], now).unwrap();
        self.cursor = s.log.len();
        o
    }

    fn sync(&mut self, s: &mut Server, now: i64) {
        self.pull(s, now);
        self.push(s);
    }
}

/// All synced records of a device in "global" form — identical on all devices after merging.
fn snapshot(c: &Connection) -> BTreeMap<(String, String), Data> {
    let mut out = BTreeMap::new();
    for s in SPECS {
        let uids: Vec<String> = c
            .prepare(&format!("SELECT {} FROM {}", s.uid_col(), s.table))
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        for u in uids {
            if let Some(d) = read(c, s, &u).unwrap() {
                out.insert((s.table.to_string(), u), d);
            }
        }
    }
    out
}

/// Sync everyone until nothing is left in the queues.
fn settle(devs: &mut [&mut Device], s: &mut Server, now: i64) {
    for _ in 0..6 {
        for d in devs.iter_mut() {
            d.sync(s, now);
        }
    }
    let first = snapshot(&devs[0].c);
    for (i, d) in devs.iter().enumerate().skip(1) {
        let other = snapshot(&d.c);
        if other != first {
            let keys: std::collections::BTreeSet<_> = first.keys().chain(other.keys()).collect();
            let diff: Vec<String> = keys
                .into_iter()
                .filter(|k| first.get(*k) != other.get(*k))
                .take(4)
                .map(|k| format!("{k:?}\n  0: {:?}\n  {i}: {:?}", first.get(k), other.get(k)))
                .collect();
            panic!("devices did not converge:\n{}", diff.join("\n"));
        }
    }
}

fn msg(c: &Connection, body: &str, at: i64) -> i64 {
    messages::add_text(c, DAY, body, &[], at).unwrap().id
}

fn task_by_uid(c: &Connection, uid: &str) -> tasks::Task {
    let id: i64 = c
        .query_row("SELECT id FROM tasks WHERE uid = ?1", [uid], |r| r.get(0))
        .unwrap();
    tasks::get(c, id).unwrap()
}

fn uid_of(c: &Connection, t: &str, id: i64) -> String {
    c.query_row(&format!("SELECT uid FROM {t} WHERE id = ?1"), [id], |r| {
        r.get(0)
    })
    .unwrap()
}

#[test]
fn every_new_record_gets_a_unique_global_name_even_when_sync_is_off() {
    let c = open_memory_for_tests();
    let a = msg(&c, "перший", T0);
    let b = msg(&c, "другий", T0);
    let (ua, ub) = (uid_of(&c, "messages", a), uid_of(&c, "messages", b));
    assert_eq!(ua.len(), 32);
    assert_ne!(ua, ub);
    assert_eq!(
        super::outbox::pending_count(&c).unwrap(),
        0,
        "disabled sync records nothing"
    );
}

#[test]
fn migration_gives_existing_records_global_names_and_keeps_data() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("data.db");
    let key = crate::crypto::random_key();
    let mut c = crate::db::open(&p, &key).unwrap();
    // A schema 0.32 database (14 migrations) with data.
    c.execute_batch("PRAGMA user_version = 0;").unwrap();
    for (i, sql) in crate::db::migrations_for_tests()
        .iter()
        .take(14)
        .enumerate()
    {
        c.execute_batch(sql).unwrap();
        c.pragma_update(None, "user_version", (i + 1) as u32)
            .unwrap();
    }
    c.execute_batch(
        "INSERT INTO messages(id, day, created_at, body) VALUES (1, '2026-12-04', 1, 'Baking');
         INSERT INTO tasks(id, message_id, title, day, state, created_at) VALUES (1, 1, 'Baking', '2026-12-04', 'paused', 1);
         INSERT INTO task_intervals(task_id, start_at, end_at) VALUES (1, 1, 61);",
    )
    .unwrap();
    let backup = crate::db::migrate(&mut c, &p, &d.path().join("backups")).unwrap();
    assert!(backup.is_some(), "a backup before the migration");
    let t = tasks::get(&c, 1).unwrap();
    assert_eq!((t.title.as_str(), t.total_ms(0)), ("Baking", 60));
    let n: i64 = c.query_row("SELECT count(DISTINCT uid) FROM (SELECT uid FROM messages UNION ALL SELECT uid FROM tasks UNION ALL SELECT uid FROM task_intervals)", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 3);
    assert!(
        !super::outbox::is_on(&c).unwrap(),
        "after the upgrade the app works purely locally"
    );
}

#[test]
fn enabling_sends_everything_with_references_as_global_names() {
    let c = open_memory_for_tests();
    let m = msg(&c, "Baking rolls", T0);
    let t = tasks::start_for_message(&c, m, T0).unwrap();
    enable(&c, T0).unwrap();
    let b = collect(&c, 100).unwrap();
    let task = b.changes.iter().find(|x| x.t == "tasks").unwrap();
    assert_eq!(
        task.d.as_ref().unwrap()["message_id"],
        Value::String(uid_of(&c, "messages", m))
    );
    assert!(
        task.d.as_ref().unwrap().get("id").is_none(),
        "the local id isn't sent"
    );
    assert_eq!(task.u, uid_of(&c, "tasks", t.id));
    assert!(b.changes.iter().any(|x| x.t == "task_intervals"));
}

#[test]
fn chat_task_and_steps_appear_on_the_other_device() {
    let mut s = Server::default();
    let (mut a, mut b) = (Device::new(), Device::new());
    let m = msg(a.at(T0), "Decorate the window", T0);
    let t = tasks::start_for_message(a.at(T0), m, T0).unwrap();
    processes::add(a.at(T0), "task", t.id, None, "bring the garland", "", T0).unwrap();
    settle(&mut [&mut a, &mut b], &mut s, T0);
    let bt = task_by_uid(&b.c, &uid_of(&a.c, "tasks", t.id));
    assert_eq!(
        (bt.title.as_str(), bt.state.as_str()),
        ("Decorate the window", "running")
    );
    assert_eq!(
        processes::list(&b.c, "task", bt.id).unwrap()[0].title,
        "bring the garland"
    );
}

#[test]
fn timer_started_on_pc_is_stopped_on_phone() {
    let mut s = Server::default();
    let (mut pc, mut phone) = (Device::new(), Device::new());
    let m = msg(pc.at(T0), "Fair", T0);
    let t = tasks::start_for_message(pc.at(T0), m, T0).unwrap();
    let uid = uid_of(&pc.c, "tasks", t.id);
    settle(&mut [&mut pc, &mut phone], &mut s, T0);
    let pt = task_by_uid(&phone.c, &uid);
    tasks::pause(phone.at(T0 + 30 * MIN), pt.id, T0 + 30 * MIN).unwrap();
    settle(&mut [&mut pc, &mut phone], &mut s, T0 + 31 * MIN);
    let back = tasks::get(&pc.c, t.id).unwrap();
    assert_eq!(back.state, "paused");
    assert_eq!(
        back.total_ms(T0 + 99 * MIN),
        30 * MIN,
        "time — up to the stop on the phone"
    );
}

#[test]
fn two_offline_stops_of_one_timer_keep_the_earlier_one() {
    let mut s = Server::default();
    let (mut pc, mut phone) = (Device::new(), Device::new());
    let m = msg(pc.at(T0), "Fair", T0);
    let t = tasks::start_for_message(pc.at(T0), m, T0).unwrap();
    let uid = uid_of(&pc.c, "tasks", t.id);
    settle(&mut [&mut pc, &mut phone], &mut s, T0);
    // Both offline: the phone stopped at +20, the PC at +45.
    let pt = task_by_uid(&phone.c, &uid);
    tasks::pause(phone.at(T0 + 20 * MIN), pt.id, T0 + 20 * MIN).unwrap();
    tasks::pause(pc.at(T0 + 45 * MIN), t.id, T0 + 45 * MIN).unwrap();
    settle(&mut [&mut pc, &mut phone], &mut s, T0 + 50 * MIN);
    for d in [&pc, &phone] {
        let x = task_by_uid(&d.c, &uid);
        assert_eq!(
            (x.state.as_str(), x.total_ms(T0 + 99 * MIN)),
            ("paused", 20 * MIN)
        );
    }
}

#[test]
fn pause_on_one_device_closes_the_interval_the_other_one_opened_offline() {
    let mut s = Server::default();
    let (mut pc, mut phone) = (Device::new(), Device::new());
    let m = msg(pc.at(T0), "Fair", T0);
    let t = tasks::start_for_message(pc.at(T0), m, T0).unwrap();
    tasks::pause(pc.at(T0 + 10 * MIN), t.id, T0 + 10 * MIN).unwrap();
    let uid = uid_of(&pc.c, "tasks", t.id);
    settle(&mut [&mut pc, &mut phone], &mut s, T0 + 10 * MIN);
    // The phone resumed at +20 (offline), the PC completed at +30 without knowing it.
    let pt = task_by_uid(&phone.c, &uid);
    tasks::resume(phone.at(T0 + 20 * MIN), pt.id, T0 + 20 * MIN).unwrap();
    tasks::finish(pc.at(T0 + 30 * MIN), t.id, T0 + 30 * MIN).unwrap();
    settle(&mut [&mut pc, &mut phone], &mut s, T0 + 40 * MIN);
    for d in [&pc, &phone] {
        let x = task_by_uid(&d.c, &uid);
        assert_eq!(x.state, "done");
        assert!(
            x.intervals.iter().all(|i| i.end.is_some()),
            "no open segments in a completed task"
        );
        assert_eq!(
            x.total_ms(T0 + 99 * MIN),
            20 * MIN,
            "10 min before the pause + 10 min from the phone until completion"
        );
    }
}

#[test]
fn starting_the_same_entry_timer_on_two_devices_offline_gives_one_task_without_double_time() {
    let mut s = Server::default();
    let (mut pc, mut phone) = (Device::new(), Device::new());
    let m = msg(pc.at(T0), "Fair", T0);
    let muid = uid_of(&pc.c, "messages", m);
    settle(&mut [&mut pc, &mut phone], &mut s, T0);
    let pm: i64 = phone
        .c
        .query_row("SELECT id FROM messages WHERE uid = ?1", [&muid], |r| {
            r.get(0)
        })
        .unwrap();
    let a = tasks::start_for_message(pc.at(T0 + MIN), m, T0 + MIN).unwrap();
    let b = tasks::start_for_message(phone.at(T0 + 2 * MIN), pm, T0 + 2 * MIN).unwrap();
    tasks::pause(pc.at(T0 + 11 * MIN), a.id, T0 + 11 * MIN).unwrap();
    tasks::pause(phone.at(T0 + 12 * MIN), b.id, T0 + 12 * MIN).unwrap();
    settle(&mut [&mut pc, &mut phone], &mut s, T0 + 20 * MIN);
    for d in [&pc, &phone] {
        let n: i64 =
            d.c.query_row("SELECT count(*) FROM tasks", [], |r| r.get(0))
                .unwrap();
        assert_eq!(n, 1, "one timer per entry");
        let id =
            d.c.query_row("SELECT id FROM tasks", [], |r| r.get(0))
                .unwrap();
        assert_eq!(
            tasks::get(&d.c, id).unwrap().total_ms(T0 + 99 * MIN),
            11 * MIN,
            "from +1 to +12, no double-counted time"
        );
    }
}

#[test]
fn concurrent_note_edits_keep_the_losing_text_in_history_on_both_devices() {
    let mut s = Server::default();
    let (mut pc, mut phone) = (Device::new(), Device::new());
    let n = DbStore::new(pc.at(T0))
        .create(None, NOTE, "План", "старий текст", T0)
        .unwrap();
    settle(&mut [&mut pc, &mut phone], &mut s, T0);
    DbStore::new(pc.at(T0 + MIN))
        .save(&n.id, "План", "текст з ПК", T0 + MIN)
        .unwrap();
    DbStore::new(phone.at(T0 + 2 * MIN))
        .save(&n.id, "План", "текст з телефона", T0 + 2 * MIN)
        .unwrap();
    settle(&mut [&mut pc, &mut phone], &mut s, T0 + 3 * MIN);
    for d in [&pc, &phone] {
        let st = DbStore::new(&d.c);
        assert_eq!(
            st.get(&n.id).unwrap().body,
            "текст з телефона",
            "the newer edit wins"
        );
        assert!(
            st.versions(&n.id)
                .unwrap()
                .iter()
                .any(|v| v.body == "текст з ПК"),
            "the loser goes to history"
        );
        assert_eq!(
            st.search("телефона", 5).unwrap().len(),
            1,
            "search sees the new text"
        );
    }
}

#[test]
fn concurrent_report_edits_keep_the_losing_text_in_history() {
    let mut s = Server::default();
    let (mut pc, mut phone) = (Device::new(), Device::new());
    reports::save(pc.at(T0), DAY, "- ранок", T0).unwrap();
    settle(&mut [&mut pc, &mut phone], &mut s, T0);
    reports::save(pc.at(T0 + 60 * MIN), DAY, "- ранок\n- ПК", T0 + 60 * MIN).unwrap();
    reports::save(
        phone.at(T0 + 61 * MIN),
        DAY,
        "- ранок\n- телефон",
        T0 + 61 * MIN,
    )
    .unwrap();
    settle(&mut [&mut pc, &mut phone], &mut s, T0 + 62 * MIN);
    for d in [&pc, &phone] {
        assert_eq!(
            reports::get(&d.c, DAY).unwrap().content,
            "- ранок\n- телефон"
        );
        assert!(
            reports::versions(&d.c, DAY)
                .unwrap()
                .iter()
                .any(|v| v.content == "- ранок\n- ПК")
        );
    }
}

#[test]
fn deleting_a_task_does_not_destroy_a_step_added_to_it_offline() {
    let mut s = Server::default();
    let (mut pc, mut phone) = (Device::new(), Device::new());
    let m = msg(pc.at(T0), "Fair", T0);
    let t = tasks::start_for_message(pc.at(T0), m, T0).unwrap();
    let uid = uid_of(&pc.c, "tasks", t.id);
    settle(&mut [&mut pc, &mut phone], &mut s, T0);
    let pt = task_by_uid(&phone.c, &uid);
    processes::add(
        phone.at(T0 + MIN),
        "task",
        pt.id,
        None,
        "важливий крок",
        "",
        T0 + MIN,
    )
    .unwrap();
    tasks::delete(pc.at(T0 + MIN), t.id).unwrap();
    // The phone receives the deletion before it sent its step.
    phone.pull(&s, T0 + 2 * MIN);
    pc.push(&mut s);
    phone.pull(&s, T0 + 2 * MIN);
    settle(&mut [&mut pc, &mut phone], &mut s, T0 + 3 * MIN);
    for d in [&pc, &phone] {
        let x = task_by_uid(&d.c, &uid);
        assert_eq!(
            processes::list(&d.c, "task", x.id).unwrap()[0].title,
            "важливий крок"
        );
    }
}

#[test]
fn edited_entry_survives_a_concurrent_delete() {
    let mut s = Server::default();
    let (mut pc, mut phone) = (Device::new(), Device::new());
    let m = msg(pc.at(T0), "чернетка", T0);
    let muid = uid_of(&pc.c, "messages", m);
    settle(&mut [&mut pc, &mut phone], &mut s, T0);
    messages::delete(pc.at(T0 + MIN / 2), m).unwrap();
    let pm: i64 = phone
        .c
        .query_row("SELECT id FROM messages WHERE uid = ?1", [&muid], |r| {
            r.get(0)
        })
        .unwrap();
    messages::edit(phone.at(T0 + MIN), pm, "важливе доповнення", T0 + MIN).unwrap();
    settle(&mut [&mut pc, &mut phone], &mut s, T0 + 2 * MIN);
    for d in [&pc, &phone] {
        let body: String =
            d.c.query_row("SELECT body FROM messages WHERE uid = ?1", [&muid], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(body, "важливе доповнення");
    }
}

#[test]
fn plain_delete_reaches_the_other_device() {
    let mut s = Server::default();
    let (mut pc, mut phone) = (Device::new(), Device::new());
    let m = msg(pc.at(T0), "зайве", T0);
    settle(&mut [&mut pc, &mut phone], &mut s, T0);
    messages::delete(pc.at(T0 + MIN), m).unwrap();
    settle(&mut [&mut pc, &mut phone], &mut s, T0 + MIN);
    let n: i64 = phone
        .c
        .query_row("SELECT count(*) FROM messages", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 0);
}

#[test]
fn repeating_event_filled_on_both_devices_is_not_doubled() {
    let mut s = Server::default();
    let (mut pc, mut phone) = (Device::new(), Device::new());
    series::create(
        pc.at(T0),
        "Стендап",
        T0 + 60 * MIN,
        &[10],
        "daily",
        None,
        T0,
    )
    .unwrap();
    settle(&mut [&mut pc, &mut phone], &mut s, T0);
    let later = T0 + 20 * 24 * 60 * MIN;
    series::fill(pc.at(later), later).unwrap();
    series::fill(phone.at(later), later).unwrap();
    settle(&mut [&mut pc, &mut phone], &mut s, later);
    for d in [&pc, &phone] {
        let dup: i64 =
            d.c.query_row(
                "SELECT count(*) FROM (SELECT day FROM events GROUP BY day HAVING count(*) > 1)",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(dup, 0, "no day with two identical events");
        let rem: i64 = d.c.query_row("SELECT count(*) FROM (SELECT event_id FROM event_reminders GROUP BY event_id HAVING count(*) > 1)", [], |r| r.get(0)).unwrap();
        assert_eq!(rem, 0);
    }
}

#[test]
fn agent_work_in_flow_stays_on_its_device() {
    let mut s = Server::default();
    let (mut pc, mut phone) = (Device::new(), Device::new());
    tasks::create_for_channel(pc.at(T0), 7, "Сайт · Claude", DAY, T0).unwrap();
    msg(pc.at(T0), "звичайний запис", T0);
    settle(&mut [&mut pc, &mut phone], &mut s, T0);
    let n: i64 = phone
        .c
        .query_row("SELECT count(*) FROM tasks", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 0);
    assert!(
        !s.log.iter().any(|c| c.t == "task_intervals"),
        "agent segments too"
    );
}

#[test]
fn a_change_that_arrives_before_its_parent_waits_for_it() {
    let (pc, phone) = (Device::new(), Device::new());
    let m = msg(pc.at(T0), "Fair", T0);
    tasks::start_for_message(pc.at(T0), m, T0).unwrap();
    let b = collect(&pc.c, 100).unwrap();
    let (parents, children): (Vec<Change>, Vec<Change>) =
        b.changes.into_iter().partition(|c| c.t == "messages");
    let o = apply(&phone.c, &children, T0).unwrap();
    assert!(o.waiting > 0);
    let o = apply(&phone.c, &parents, T0).unwrap();
    assert_eq!(o.waiting, 0);
    let n: i64 = phone
        .c
        .query_row("SELECT count(*) FROM task_intervals", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 1);
}

#[test]
fn own_changes_coming_back_from_the_server_are_ignored() {
    let mut s = Server::default();
    let mut pc = Device::new();
    msg(pc.at(T0), "запис", T0);
    pc.push(&mut s);
    let o = pc.pull(&s, T0);
    assert_eq!(o.applied, 0);
    assert_eq!(super::outbox::pending_count(&pc.c).unwrap(), 0);
}

#[test]
fn a_profile_copy_with_the_same_device_id_still_receives_the_others_changes() {
    // The profile was moved via export/import (or an older copy restored), so the copy has the same device id. The
    // "twin's" changes this database hasn't seen yet aren't local changes coming back; they must be applied.
    let mut s = Server::default();
    let mut a = Device::new();
    let mut b = Device::new();
    let id = super::outbox::device(&a.c).unwrap().unwrap();
    super::outbox::set_meta(&b.c, "device", &id).unwrap();
    msg(a.at(T0), "з ПК", T0);
    a.push(&mut s);
    msg(b.at(T0 + MIN), "з ноутбука", T0 + MIN);
    settle(&mut [&mut a, &mut b], &mut s, T0 + 2 * MIN);
    let bodies = |c: &Connection| -> Vec<String> {
        c.prepare("SELECT body FROM messages ORDER BY body")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(|x| x.unwrap())
            .collect()
    };
    assert_eq!(bodies(&a.c), vec!["з ПК", "з ноутбука"]);
    assert_eq!(bodies(&b.c), bodies(&a.c));
}

#[test]
fn a_redelivered_batch_does_not_merge_back_into_a_newer_local_edit() {
    // A batch was delivered twice (a failure between applying and saving the cursor, a push retried after a lost
    // response) while the user edited the same record: the repeat isn't a concurrent edit.
    let mut s = Server::default();
    let (mut pc, mut phone) = (Device::new(), Device::new());
    let n = DbStore::new(pc.at(T0))
        .create(None, NOTE, "План", "з ПК", T0)
        .unwrap();
    pc.push(&mut s);
    phone.pull(&s, T0);
    DbStore::new(phone.at(T0 + MIN))
        .save(&n.id, "План", "з телефона, новіше", T0 + MIN)
        .unwrap();
    let versions_before = DbStore::new(&phone.c).versions(&n.id).unwrap().len();
    let o = apply(&phone.c, &s.log, T0 + 2 * MIN).unwrap();
    let st = DbStore::new(&phone.c);
    assert_eq!(st.get(&n.id).unwrap().body, "з телефона, новіше");
    assert_eq!(
        st.versions(&n.id).unwrap().len(),
        versions_before,
        "no extra version in history"
    );
    assert_eq!(o.conflicts, 0);
    assert!(
        super::outbox::queued_at(&phone.c, "notes", &n.id)
            .unwrap()
            .is_some(),
        "our own edit is waiting to be sent"
    );
}

#[test]
fn hundred_autosaves_between_sends_are_one_change() {
    let c = open_memory_for_tests();
    enable(&c, T0).unwrap();
    let n = DbStore::new(&c)
        .create(None, NOTE, "Чернетка", "", T0)
        .unwrap();
    for i in 0..100 {
        DbStore::new(&c)
            .save(&n.id, "Чернетка", &format!("текст {i}"), T0 + i)
            .unwrap();
    }
    let b = collect(&c, 1000).unwrap();
    assert_eq!(b.changes.iter().filter(|x| x.t == "notes").count(), 1);
}

#[test]
fn applying_the_same_batch_twice_changes_nothing() {
    let mut s = Server::default();
    let (mut pc, phone) = (Device::new(), Device::new());
    let m = msg(pc.at(T0), "Fair", T0);
    tasks::start_for_message(pc.at(T0), m, T0).unwrap();
    pc.push(&mut s);
    apply(&phone.c, &s.log, T0).unwrap();
    let before = snapshot(&phone.c);
    let o = apply(&phone.c, &s.log, T0).unwrap();
    assert_eq!((o.applied, snapshot(&phone.c) == before), (0, true));
}

#[test]
fn event_status_change_on_phone_drives_the_pc_timer() {
    let mut s = Server::default();
    let (mut pc, mut phone) = (Device::new(), Device::new());
    let e = events::create(pc.at(T0), "Дзвінок", T0 + 60 * MIN, &[5], T0).unwrap();
    let euid = uid_of(&pc.c, "events", e.id);
    settle(&mut [&mut pc, &mut phone], &mut s, T0);
    let pe: i64 = phone
        .c
        .query_row("SELECT id FROM events WHERE uid = ?1", [&euid], |r| {
            r.get(0)
        })
        .unwrap();
    events::set_status(phone.at(T0 + 60 * MIN), pe, "in_progress", T0 + 60 * MIN).unwrap();
    events::set_status(phone.at(T0 + 90 * MIN), pe, "done", T0 + 90 * MIN).unwrap();
    settle(&mut [&mut pc, &mut phone], &mut s, T0 + 91 * MIN);
    let ev = events::get(&pc.c, e.id).unwrap();
    assert_eq!(ev.status, "done");
    let t = tasks::for_event(&pc.c, e.id).unwrap().unwrap();
    assert_eq!(
        (t.state.as_str(), t.total_ms(T0 + 200 * MIN)),
        ("done", 30 * MIN)
    );
}

/// An event started on the phone: on the PC it's the same chat entry, linked to it via the task, and a line
/// in the report; starting it again on the PC doesn't create a second entry.
#[test]
fn an_event_started_on_the_phone_brings_its_chat_entry_to_the_pc() {
    let mut s = Server::default();
    let (mut pc, mut phone) = (Device::new(), Device::new());
    let e = events::create(pc.at(T0), "Дзвінок", T0 + 60 * MIN, &[5], T0).unwrap();
    let euid = uid_of(&pc.c, "events", e.id);
    settle(&mut [&mut pc, &mut phone], &mut s, T0);
    let pe: i64 = phone
        .c
        .query_row("SELECT id FROM events WHERE uid = ?1", [&euid], |r| {
            r.get(0)
        })
        .unwrap();
    events::set_status(phone.at(T0 + 60 * MIN), pe, "in_progress", T0 + 60 * MIN).unwrap();
    events::set_status(phone.at(T0 + 70 * MIN), pe, "planned", T0 + 70 * MIN).unwrap();
    settle(&mut [&mut pc, &mut phone], &mut s, T0 + 71 * MIN);
    let day = crate::store::day_of(T0 + 60 * MIN);
    let entries = |c: &rusqlite::Connection| -> Vec<(String, Option<i64>)> {
        c.prepare("SELECT m.body, t.event_id FROM messages m LEFT JOIN tasks t ON t.message_id = m.id WHERE m.kind = 'text'")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };
    assert_eq!(entries(&pc.c), vec![("Дзвінок".to_string(), Some(e.id))]);
    assert_eq!(
        crate::store::reports::get(&pc.c, &day).unwrap().content,
        "- Дзвінок"
    );
    events::set_status(pc.at(T0 + 80 * MIN), e.id, "in_progress", T0 + 80 * MIN).unwrap();
    settle(&mut [&mut pc, &mut phone], &mut s, T0 + 81 * MIN);
    assert_eq!(entries(&pc.c).len(), 1);
    assert_eq!(entries(&phone.c), vec![("Дзвінок".to_string(), Some(pe))]);
}

/// Random actions on three devices with random connection sessions — after a full sync all
/// devices are identical, and tasks have no open segments except running ones.
#[test]
fn random_work_on_three_devices_always_converges() {
    for seed in 1..=25u64 {
        let mut rng = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let mut next = |n: u64| {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            rng % n
        };
        let mut s = Server::default();
        let mut devs = [Device::new(), Device::new(), Device::new()];
        let mut now = T0;
        for _ in 0..60 {
            now += 1 + next(3 * MIN as u64) as i64;
            let d = &mut devs[next(3) as usize];
            let c = d.at(now);
            let msgs: Vec<i64> = c
                .prepare("SELECT id FROM messages WHERE kind = 'text'")
                .unwrap()
                .query_map([], |r| r.get(0))
                .unwrap()
                .map(Result::unwrap)
                .collect();
            let tks: Vec<(i64, String)> = c
                .prepare("SELECT id, state FROM tasks")
                .unwrap()
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                .unwrap()
                .map(Result::unwrap)
                .collect();
            let notes: Vec<String> = c
                .prepare("SELECT id FROM notes WHERE deleted_at IS NULL")
                .unwrap()
                .query_map([], |r| r.get(0))
                .unwrap()
                .map(Result::unwrap)
                .collect();
            match next(10) {
                0 | 1 => {
                    msg(c, &format!("запис {now}"), now);
                }
                2 if !msgs.is_empty() => {
                    let _ =
                        tasks::start_for_message(c, msgs[next(msgs.len() as u64) as usize], now);
                }
                3 if !tks.is_empty() => {
                    let (id, st) = &tks[next(tks.len() as u64) as usize];
                    let _ = match st.as_str() {
                        "running" => tasks::pause(c, *id, now),
                        "paused" => tasks::finish(c, *id, now),
                        _ => tasks::resume(c, *id, now),
                    };
                }
                4 if !tks.is_empty() => {
                    let (id, _) = &tks[next(tks.len() as u64) as usize];
                    let _ = processes::add(c, "task", *id, None, &format!("крок {now}"), "", now);
                }
                5 if !msgs.is_empty() => {
                    let _ = messages::delete(c, msgs[next(msgs.len() as u64) as usize]);
                }
                6 => {
                    DbStore::new(c)
                        .create(None, NOTE, &format!("нотатка {now}"), "", now)
                        .unwrap();
                }
                7 if !notes.is_empty() => {
                    let _ = DbStore::new(c).save(
                        &notes[next(notes.len() as u64) as usize],
                        "назва",
                        &format!("текст {now}"),
                        now,
                    );
                }
                8 => {
                    let _ = reports::save(c, DAY, &format!("- звіт {now}"), now);
                }
                _ => {
                    // connection session
                    let mut srv = std::mem::take(&mut s);
                    d.sync(&mut srv, now);
                    s = srv;
                }
            }
        }
        let [a, b, c] = &mut devs;
        settle(&mut [a, b, c], &mut s, now + MIN);
        for d in devs.iter() {
            let bad: i64 = d
                .c
                .query_row("SELECT count(*) FROM task_intervals i JOIN tasks t ON t.id = i.task_id WHERE i.end_at IS NULL AND t.state <> 'running'", [], |r| r.get(0))
                .unwrap();
            assert_eq!(
                bad, 0,
                "seed {seed}: open segment in a task that isn't running"
            );
            let dup: i64 = d.c.query_row("SELECT count(*) FROM (SELECT message_id FROM tasks WHERE message_id IS NOT NULL GROUP BY message_id HAVING count(*) > 1)", [], |r| r.get(0)).unwrap();
            assert_eq!(dup, 0, "seed {seed}: two timers for one entry");
        }
    }
}
