//! Computers that hold the group key but were never let in here: they wait for the person's "Allow". Kept in memory
//! only, because a computer that is really there announces itself again every few seconds.
//!
//! Everything shown is a stranger's claim. Anyone with the group key can make up requests, so there are few places, few
//! of them for one address, and new ones appear slowly. When the list is full, newcomers wait: they never push out a
//! request the person may be reading.

use std::collections::VecDeque;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

const MAX: usize = 8;
const MAX_PER_ADDRESS: usize = 2;
/// New requests per minute at most.
const RATE: usize = 10;
const MINUTE: Duration = Duration::from_secs(60);
/// A request is dropped when its computer has been silent this long.
const KEEP: Duration = Duration::from_secs(120);

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub id: String,
    pub name: String,
    /// Where it listens.
    pub addr: SocketAddr,
    /// From a version before 0.65.
    pub old: bool,
    heard: Instant,
}

#[derive(Debug, Default)]
pub struct Requests {
    list: Vec<Request>,
    recent: VecDeque<Instant>,
}

impl Requests {
    /// A computer that was not let in announced itself. Returns whether a new request appeared.
    pub fn note(
        &mut self,
        id: &str,
        name: String,
        addr: SocketAddr,
        old: bool,
        now: Instant,
    ) -> bool {
        self.expire(now);
        // Name and address stay as first shown: the person decides about what they have read.
        if let Some(r) = self.list.iter_mut().find(|r| r.id == id) {
            r.heard = now;
            return false;
        }
        let here = self.list.iter().filter(|r| r.addr.ip() == addr.ip());
        if self.list.len() >= MAX || here.count() >= MAX_PER_ADDRESS || self.recent.len() >= RATE {
            return false;
        }
        self.recent.push_back(now);
        self.list.push(Request {
            id: id.to_string(),
            name,
            addr,
            old,
            heard: now,
        });
        true
    }

    fn expire(&mut self, now: Instant) {
        self.list.retain(|r| now.duration_since(r.heard) < KEEP);
        while self
            .recent
            .front()
            .is_some_and(|t| now.duration_since(*t) >= MINUTE)
        {
            self.recent.pop_front();
        }
    }

    pub fn list(&mut self, now: Instant) -> &[Request] {
        self.expire(now);
        &self.list
    }

    /// The person answered.
    pub fn take(&mut self, id: &str) -> Option<Request> {
        let i = self.list.iter().position(|r| r.id == id)?;
        Some(self.list.remove(i))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(ip: u8) -> SocketAddr {
        SocketAddr::from(([10, 0, 0, ip], 5))
    }

    fn note(r: &mut Requests, id: &str, ip: u8, now: Instant) -> bool {
        r.note(id, "n".into(), at(ip), false, now)
    }

    #[test]
    fn one_address_cannot_fill_the_list_and_a_full_list_keeps_what_it_shows() {
        let (mut r, now) = (Requests::default(), Instant::now());
        assert!(note(&mut r, "a", 1, now) && note(&mut r, "b", 1, now));
        assert!(!note(&mut r, "c", 1, now));
        for i in 2..=7 {
            assert!(note(&mut r, &format!("k{i}"), i, now));
        }
        assert!(!note(&mut r, "late", 9, now));
        assert_eq!(r.list(now).len(), MAX);
        assert!(r.take("a").is_some() && r.take("a").is_none());
    }

    #[test]
    fn new_requests_appear_slowly_however_many_keys_are_tried() {
        let (mut r, now) = (Requests::default(), Instant::now());
        let shown = (0..100)
            .filter(|i| {
                let id = i.to_string();
                let new = note(&mut r, &id, 1, now);
                r.take(&id);
                new
            })
            .count();
        assert_eq!(shown, RATE);
        assert!(note(&mut r, "later", 1, now + MINUTE));
    }

    #[test]
    fn a_silent_request_goes_away_and_one_being_shown_keeps_its_name() {
        let (mut r, now) = (Requests::default(), Instant::now());
        note(&mut r, "a", 1, now);
        let soon = now + KEEP / 2;
        assert!(!r.note("a", "other".into(), at(2), false, soon));
        let shown = &r.list(soon)[0];
        assert_eq!((shown.name.as_str(), shown.addr), ("n", at(1)));
        assert_eq!(r.list(soon + KEEP).len(), 0);
    }
}
