use super::*;
use crate::db::open_memory_for_tests;
use crate::sync::hlc::Hlc;
use crate::sync::{Change, apply, engine::resend_revocations, outbox};
use serde_json::json;

fn key(n: u8) -> String {
    format!("{n:02x}").repeat(32)
}

fn device() -> Connection {
    let c = open_memory_for_tests();
    outbox::enable(&c, 1).unwrap();
    c
}

fn change(id: &str, d: Value, at: i64) -> Change {
    let d = (!d.is_null()).then(|| d.as_object().unwrap().clone());
    Change {
        t: TABLE.into(),
        u: id.into(),
        h: Hlc::new(at, 0, "elsewhere"),
        b: None,
        d,
    }
}

/// Send everything one device has queued to another.
fn sync(from: &Connection, to: &Connection) -> usize {
    let b = outbox::collect(from, 1000).unwrap();
    apply(to, &b.changes, 10).unwrap();
    outbox::ack(from, &b).unwrap();
    b.changes.len()
}

#[test]
fn a_revoked_key_reaches_another_device_through_sync_and_goes_on_directly() {
    let (a, b, c) = (device(), device(), device());
    assert!(publish(&a, Kind::Remote, &key(1), " Desk\u{202e} ").unwrap());
    assert!(!publish(&a, Kind::Remote, &key(1), "again").unwrap());
    let mut woken = watch();
    woken.mark_unchanged();
    sync(&a, &b);
    assert!(woken.has_changed().unwrap());
    assert!(is_revoked(&b, Kind::Remote, &key(1)).unwrap());
    assert!(
        !is_revoked(&b, Kind::Peer, &key(1)).unwrap(),
        "kinds differ"
    );
    let got = revoked(&b, Kind::Remote).unwrap();
    assert_eq!(
        (got[0].key.as_str(), got[0].by.as_str()),
        (&*key(1), "Desk")
    );
    // B is not in C's vault: it tells C directly, and C's own vault hears of it.
    assert_eq!(merge(&c, &all(&b).unwrap()).unwrap(), 1);
    assert_eq!(merge(&c, &all(&b).unwrap()).unwrap(), 0);
    assert_eq!(outbox::pending_count(&c).unwrap(), 1);
}

#[test]
fn nothing_from_another_device_takes_an_entry_back() {
    let c = device();
    publish(&c, Kind::Peer, &key(1), "desk").unwrap();
    let id = format!("peer:{}", key(1));
    let later = i64::from(u32::MAX) * 1000;
    let forged = [
        change(&id, Value::Null, later),
        change(&id, json!({"at": 1, "by_name": "someone else"}), later + 1),
    ];
    apply(&c, &forged, later).unwrap();
    assert_eq!(revoked(&c, Kind::Peer).unwrap()[0].by, "desk");
    // The database itself refuses too, whatever code tries.
    assert!(c.execute("DELETE FROM revocations", []).is_err());
    assert!(c.execute("UPDATE revocations SET id = 'x'", []).is_err());
}

#[test]
fn a_malformed_entry_is_skipped_and_the_rest_of_the_batch_is_applied() {
    let c = device();
    let good = json!({"at": 5, "by_name": "desk"});
    let bad = [
        change("peer:short", good.clone(), 1),
        change(&format!("other:{}", key(1)), good.clone(), 2),
        change(
            &format!("peer:{}", key(1).to_uppercase().replace("01", "AB")),
            good.clone(),
            3,
        ),
        change(
            &format!("peer:{}", key(2)),
            json!({"at": "soon", "by_name": "x"}),
            4,
        ),
        change(
            &format!("peer:{}", key(3)),
            json!({"at": 5, "by_name": 7}),
            5,
        ),
        change(
            &format!("peer:{}", key(4)),
            json!({"at": 5, "by_name": "x".repeat(5000)}),
            6,
        ),
        change(&format!("peer:{}", key(5)), Value::Null, 7),
        // A newer version may add a field.
        change(
            &format!("peer:{}", key(6)),
            json!({"at": 5, "by_name": "desk", "why": "lost"}),
            8,
        ),
    ];
    apply(&c, &bad, 10).unwrap();
    let keys: Vec<String> = revoked(&c, Kind::Peer)
        .unwrap()
        .into_iter()
        .map(|r| r.key)
        .collect();
    assert_eq!(keys, [key(6)]);
    assert!(publish(&c, Kind::Peer, "nonsense", "x").is_err());
}

#[test]
fn others_cannot_flood_the_list_but_the_person_can_always_add() {
    let c = open_memory_for_tests();
    let flood: Vec<Entry> = (0..MAX_FOREIGN + 5)
        .map(|i| Entry {
            id: format!("peer:{i:064x}"),
            at: i,
            by_name: String::new(),
        })
        .collect();
    assert_eq!(merge(&c, &flood).unwrap() as i64, MAX_FOREIGN);
    assert!(publish(&c, Kind::Peer, &key(0xab), "desk").unwrap());
}

/// A full list must not become a shield: whoever fills it could otherwise keep the access of a device that is revoked
/// later on another computer.
#[test]
fn a_full_list_still_takes_in_a_key_that_has_access_here() {
    use crate::store::remote::{self, Kind as Device, Level};
    let c = open_memory_for_tests();
    let flood: Vec<Entry> = (0..MAX_FOREIGN)
        .map(|i| Entry {
            id: format!("remote:{i:064x}"),
            at: i,
            by_name: String::new(),
        })
        .collect();
    merge(&c, &flood).unwrap();
    remote::admit(&c, &key(1), "PC", Device::Computer, Level::Control, None, 1).unwrap();
    c.execute("INSERT INTO local_peers(id) VALUES (?1)", [key(2)])
        .unwrap();
    let direct = Entry {
        id: format!("remote:{}", key(1)),
        at: 5,
        by_name: "desk".into(),
    };
    assert_eq!(merge(&c, &[direct]).unwrap(), 1);
    let synced = change(&format!("peer:{}", key(2)), json!({"at": 5}), 2);
    apply(&c, &[synced], 10).unwrap();
    assert!(is_revoked(&c, Kind::Remote, &key(1)).unwrap());
    assert!(is_revoked(&c, Kind::Peer, &key(2)).unwrap());
    // One nobody knows here is still not taken in.
    let stranger = Entry {
        id: format!("remote:{}", key(3)),
        at: 5,
        by_name: String::new(),
    };
    assert_eq!(merge(&c, &[stranger]).unwrap(), 0);
}

/// Versions 0.62-0.64 have the same sync code without the table. What they do with a change of a table they do not know
/// is this: skip it and go on. (Checked against the real 0.64 code when this was written.)
#[test]
fn a_table_this_version_does_not_know_is_skipped_without_harm() {
    let c = device();
    let mut unknown = change("x", json!({"a": 1}), 1);
    unknown.t = "from_a_later_version".into();
    let known = change(&format!("peer:{}", key(1)), json!({"at": 5}), 2);
    let out = apply(&c, &[unknown, known], 10).unwrap();
    assert!(is_revoked(&c, Kind::Peer, &key(1)).unwrap());
    assert_eq!(out.waiting, 0);
    assert!(!out.tables.contains("from_a_later_version"));
}

#[test]
fn the_list_is_sent_again_once_a_day_for_devices_that_skipped_it() {
    let (a, late) = (device(), device());
    publish(&a, Kind::Peer, &key(1), "desk").unwrap();
    // The first time it went to a device on an older version, which dropped it.
    let b = outbox::collect(&a, 10).unwrap();
    outbox::ack(&a, &b).unwrap();
    const DAY: i64 = 86_400_000;
    resend_revocations(&a, DAY).unwrap();
    assert_eq!(sync(&a, &late), 1);
    assert!(is_revoked(&late, Kind::Peer, &key(1)).unwrap());
    resend_revocations(&a, DAY + 1000).unwrap();
    assert_eq!(outbox::pending_count(&a).unwrap(), 0, "once a day");
    resend_revocations(&a, 2 * DAY).unwrap();
    assert_eq!(sync(&a, &late), 1);
    // Receiving it again changes nothing and is not sent back.
    assert_eq!(outbox::pending_count(&late).unwrap(), 0);
}

#[test]
fn names_from_other_devices_become_one_short_harmless_line() {
    assert_eq!(clean_name("  my\n\tPC\u{0} "), "my PC");
    assert_eq!(clean_name("a\u{202e}b\u{200b}c\u{2066}"), "abc");
    assert_eq!(clean_name("ноут 小明"), "ноут 小明");
    assert_eq!(clean_name(&"x".repeat(500)).len(), 48);
}
