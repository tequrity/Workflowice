use super::*;
use serde_json::json;

fn db() -> Connection {
    crate::db::open_memory_for_tests()
}

fn say(c: &Connection, conv: &str, role: &str, text: &str) {
    add(c, conv, &json!({"role": role, "content": text})).unwrap();
}

fn texts(c: &Connection, conv: &str) -> Vec<String> {
    list(c, conv)
        .unwrap()
        .iter()
        .map(|m| m["content"].as_str().unwrap().to_string())
        .collect()
}

/// Everything A has goes to B and back, as one sync round between two computers does.
fn exchange(a: &Connection, b: &Connection) {
    let none = HashSet::new();
    for _ in 0..2 {
        for (from, to) in [(a, b), (b, a)] {
            for inv in inventory(from).unwrap() {
                merge(to, &full(from, &inv.id).unwrap().unwrap(), &none).unwrap();
            }
        }
    }
}

fn same(a: &Connection, b: &Connection) {
    assert_eq!(inventory(a).unwrap(), inventory(b).unwrap());
}

#[test]
fn a_conversation_keeps_its_messages_in_order_and_is_titled_by_the_first_request() {
    let c = db();
    let one = create(&c, "github.com/me/app").unwrap();
    let other = create(&c, "github.com/me/other").unwrap();
    say(&c, &one, "user", "Find the bug\nin the parser");
    say(&c, &other, "user", "elsewhere");
    say(&c, &one, "assistant", "found");
    assert_eq!(texts(&c, &one), ["Find the bug\nin the parser", "found"]);
    let l = conversations(&c, "github.com/me/app").unwrap();
    assert_eq!(l.len(), 1);
    assert_eq!(l[0].title, "Find the bug");
    assert_eq!(l[0].count, 2);
}

#[test]
fn messages_from_0_61_become_a_conversation_of_the_channel_project() {
    let c = db();
    for (i, t) in ["a", "b"].iter().enumerate() {
        c.execute(
            "INSERT INTO local_messages(channel_id, body, created_at) VALUES (7, ?1, ?2)",
            params![json!({"role": "user", "content": t}).to_string(), i as i64],
        )
        .unwrap();
    }
    adopt(&c, 7, "dir:app").unwrap();
    adopt(&c, 7, "dir:app").unwrap();
    let l = conversations(&c, "dir:app").unwrap();
    assert_eq!(l.len(), 1);
    assert_eq!(texts(&c, &l[0].id), ["a", "b"]);
}

#[test]
fn a_deleted_conversation_leaves_the_list_and_its_deletion_reaches_the_other_computer() {
    let (a, b) = (db(), db());
    let conv = create(&a, "p").unwrap();
    say(&a, &conv, "user", "hi");
    exchange(&a, &b);
    assert_eq!(conversations(&b, "p").unwrap().len(), 1);
    delete(&a, &conv).unwrap();
    assert!(conversations(&a, "p").unwrap().is_empty());
    exchange(&a, &b);
    assert!(conversations(&b, "p").unwrap().is_empty());
    assert!(list(&b, &conv).unwrap().is_empty());
    same(&a, &b);
}

#[test]
fn a_copy_that_has_more_gives_the_rest_and_one_that_has_less_changes_nothing() {
    let (a, b) = (db(), db());
    let conv = create(&a, "p").unwrap();
    say(&a, &conv, "user", "one");
    exchange(&a, &b);
    say(&b, &conv, "assistant", "two");
    say(&b, &conv, "user", "three");
    let none = HashSet::new();
    assert!(!merge(&b, &full(&a, &conv).unwrap().unwrap(), &none).unwrap());
    assert!(merge(&a, &full(&b, &conv).unwrap().unwrap(), &none).unwrap());
    assert_eq!(texts(&a, &conv), ["one", "two", "three"]);
    same(&a, &b);
}

#[test]
fn a_conversation_continued_on_both_computers_becomes_two_on_both_and_nothing_is_lost() {
    let (a, b) = (db(), db());
    let conv = create(&a, "p").unwrap();
    say(&a, &conv, "user", "start");
    exchange(&a, &b);
    say(&a, &conv, "user", "from A");
    say(&a, &conv, "assistant", "A answered");
    say(&b, &conv, "user", "from B");
    exchange(&a, &b);
    same(&a, &b);
    let l = conversations(&a, "p").unwrap();
    assert_eq!(l.len(), 2);
    let branch = l.iter().find(|c| c.branch_of.is_some()).unwrap();
    assert_eq!(branch.branch_of.as_deref(), Some(conv.as_str()));
    let mut all = vec![texts(&a, &conv), texts(&a, &branch.id)];
    all.sort();
    assert_eq!(
        all,
        [
            vec!["start", "from A", "A answered"],
            vec!["start", "from B"]
        ]
    );
    // Another round changes nothing.
    let before = inventory(&a).unwrap();
    exchange(&a, &b);
    assert_eq!(inventory(&a).unwrap(), before);
}

#[test]
fn a_conversation_with_a_turn_running_here_is_left_for_the_next_round() {
    let (a, b) = (db(), db());
    let conv = create(&a, "p").unwrap();
    say(&a, &conv, "user", "start");
    exchange(&a, &b);
    say(&b, &conv, "assistant", "more");
    let busy = HashSet::from([conv.clone()]);
    assert!(!merge(&a, &full(&b, &conv).unwrap().unwrap(), &busy).unwrap());
    assert_eq!(texts(&a, &conv), ["start"]);
}

#[test]
fn a_hand_set_project_is_kept_per_channel_and_cleared_with_an_empty_text() {
    let c = db();
    set_channel_project(&c, 3, " github.com/me/app ").unwrap();
    assert_eq!(
        channel_project(&c, 3).unwrap().as_deref(),
        Some("github.com/me/app")
    );
    forget_channel(&c, 3).unwrap();
    assert_eq!(channel_project(&c, 3).unwrap(), None);
}
