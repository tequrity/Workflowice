//! Hybrid logical clock (HLC): a stamp on every change that orders changes from different devices even
//! when their clocks drift slightly.
//!
//! The stamp is the string `PPPPPPPPPPPPPPP.CCCCC.DEV`: physical time in ms (15 digits), counter (5 digits) and device.
//! Strings in the same format compare as text in the same order as the stamps, so they can simply be
//! stored in the database and compared in SQL.

use crate::tr;
use std::cmp::Ordering;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Hlc {
    pub pt: i64,
    pub c: u32,
    pub dev: String,
}

impl Hlc {
    pub fn new(pt: i64, c: u32, dev: &str) -> Self {
        Self {
            pt,
            c,
            dev: dev.to_string(),
        }
    }

    pub fn parse(s: &str) -> AppResult<Self> {
        let bad = || AppError::Invalid(tr!(BadSyncTimestamp, s = s));
        let mut it = s.splitn(3, '.');
        let pt = it
            .next()
            .and_then(|p| p.parse::<i64>().ok())
            .ok_or_else(bad)?;
        let c = it
            .next()
            .and_then(|p| p.parse::<u32>().ok())
            .ok_or_else(bad)?;
        let dev = it.next().filter(|d| valid_device(d)).ok_or_else(bad)?;
        if !(0..=999_999_999_999_999).contains(&pt) || c > MAX_COUNTER {
            return Err(bad());
        }
        Ok(Self::new(pt, c, dev))
    }
}

/// Device identifier: 1–64 characters of Latin letters, digits and `-`.
pub fn valid_device(d: &str) -> bool {
    !d.is_empty() && d.len() <= 64 && d.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

impl fmt::Display for Hlc {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:015}.{:05}.{}", self.pt, self.c, self.dev)
    }
}

impl From<Hlc> for String {
    fn from(h: Hlc) -> String {
        h.to_string()
    }
}

impl TryFrom<String> for Hlc {
    type Error = AppError;
    fn try_from(s: String) -> AppResult<Self> {
        Hlc::parse(&s)
    }
}

impl Ord for Hlc {
    fn cmp(&self, o: &Self) -> Ordering {
        (self.pt, self.c, &self.dev).cmp(&(o.pt, o.c, &o.dev))
    }
}

impl PartialOrd for Hlc {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

/// Device clock state: the last issued or observed stamp.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clock {
    pub dev: String,
    pub pt: i64,
    pub c: u32,
}

/// How far ahead of our clock a remote stamp may be for us to accept it as time. Beyond that the other device's clock
/// is considered broken and doesn't move ours (the counter still grows).
pub const MAX_DRIFT_MS: i64 = 10 * 60_000;

/// Largest counter that fits in the stamp (5 digits).
pub const MAX_COUNTER: u32 = 99_999;

impl Clock {
    pub fn new(dev: &str) -> Self {
        Self {
            dev: dev.to_string(),
            pt: 0,
            c: 0,
        }
    }

    /// New stamp for our own change that happened at `now` (by the device clock).
    pub fn tick(&mut self, now: i64) -> Hlc {
        if now > self.pt {
            self.pt = now;
            self.c = 0;
        } else if self.c >= MAX_COUNTER {
            // The counter is 5 digits. Beyond 100k changes in one ms (enabling sync on a large profile)
            // the stamp moves to the next ms: no device would read a six-digit one, and sync would stall.
            self.pt += 1;
            self.c = 0;
        } else {
            self.c += 1;
        }
        Hlc::new(self.pt, self.c, &self.dev)
    }

    /// Account for a remote stamp: our subsequent stamps will be later than it.
    pub fn observe(&mut self, h: &Hlc, now: i64) {
        let pt = if h.pt > now + MAX_DRIFT_MS {
            now + MAX_DRIFT_MS
        } else {
            h.pt
        };
        match pt.cmp(&self.pt) {
            Ordering::Greater => {
                self.pt = pt;
                self.c = h.c;
            }
            Ordering::Equal => self.c = self.c.max(h.c),
            Ordering::Less => {}
        }
    }

    pub fn encode(&self) -> String {
        format!("{}.{}", self.pt, self.c)
    }

    pub fn decode(dev: &str, s: &str) -> Self {
        let mut it = s.split('.');
        let pt = it.next().and_then(|p| p.parse().ok()).unwrap_or(0);
        let c = it.next().and_then(|p| p.parse().ok()).unwrap_or(0);
        Self {
            dev: dev.to_string(),
            pt,
            c,
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn more_than_a_hundred_thousand_changes_in_one_millisecond_stay_readable_and_ordered() {
        let mut k = Clock::new("pc");
        let mut prev = k.tick(1_000);
        for _ in 0..150_000 {
            let h = k.tick(1_000);
            assert!(h > prev);
            let text = h.to_string();
            assert_eq!(Hlc::parse(&text).unwrap(), h, "{text}");
            assert!(text > prev.to_string(), "text order matches");
            prev = h;
        }
        assert_eq!(prev.pt, 1_001, "moved to the next ms");
    }

    use super::*;

    #[test]
    fn text_order_matches_clock_order() {
        let a = Hlc::new(5, 2, "b");
        let b = Hlc::new(5, 10, "a");
        let c = Hlc::new(40, 0, "a");
        assert!(a < b && b < c);
        assert!(a.to_string() < b.to_string() && b.to_string() < c.to_string());
        assert_eq!(Hlc::parse(&c.to_string()).unwrap(), c);
    }

    #[test]
    fn ticks_are_strictly_increasing_even_if_wall_clock_goes_back() {
        let mut k = Clock::new("pc");
        let a = k.tick(1000);
        let b = k.tick(900);
        let c = k.tick(1000);
        assert!(a < b && b < c);
    }

    #[test]
    fn after_seeing_a_later_change_our_next_change_is_later() {
        let mut k = Clock::new("pc");
        k.tick(1000);
        let remote = Hlc::new(5000, 3, "phone");
        k.observe(&remote, 1000);
        assert!(k.tick(1001) > remote);
    }

    #[test]
    fn far_future_clock_does_not_drag_ours_beyond_the_allowed_drift() {
        let mut k = Clock::new("pc");
        k.observe(&Hlc::new(1_000_000_000, 0, "broken"), 1000);
        assert_eq!(k.pt, 1000 + MAX_DRIFT_MS);
    }

    #[test]
    fn malformed_stamps_are_rejected() {
        for s in [
            "",
            "1.2",
            "x.1.d",
            "1.1.",
            "1.1.a b",
            "1.100000.d",
            "-1.0.d",
        ] {
            assert!(Hlc::parse(s).is_err(), "{s}");
        }
    }
}
