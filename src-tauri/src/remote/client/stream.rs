//! Long-lived streams from a computer: how they are kept through a break, and the stream of events.

use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use super::super::wire;
use super::net::{Ended, Net, ended};
use super::{Contact, News, RemoteClient, lock};
use crate::error::AppResult;

/// Between attempts: quickly at first, then so that a computer that is off costs nothing.
const WAITS: [u64; 6] = [300, 1000, 2000, 5000, 10_000, 30_000];

/// Waits before the next attempt, or until something changes: the app is back on screen, the person has confirmed.
pub struct Patience(usize);

impl Patience {
    pub fn new() -> Self {
        Self(0)
    }

    pub fn reset(&mut self) {
        self.0 = 0;
    }

    /// `false`: the client is gone.
    pub async fn wait(&mut self, net: &Weak<Net>) -> bool {
        let Some(net) = net.upgrade() else {
            return false;
        };
        let ms = WAITS[self.0.min(WAITS.len() - 1)];
        self.0 += 1;
        tokio::select! {
            () = net.again.notified() => self.0 = 0,
            () = tokio::time::sleep(Duration::from_millis(ms)) => {}
        }
        true
    }
}

/// The page gets events at this pace at most: a computer that floods it must not fill this device's memory.
const EVENTS: usize = 300;
const EVENT_BYTES: usize = 2 << 20;
const PACE: Duration = Duration::from_secs(1);

/// How often to ask a computer for its addresses while connected.
const ADDRESSES: Duration = Duration::from_millis(if cfg!(test) { 400 } else { 60_000 });

struct Pace {
    since: Instant,
    events: usize,
    bytes: usize,
}

impl Pace {
    fn new(now: Instant) -> Self {
        Self {
            since: now,
            events: 0,
            bytes: 0,
        }
    }

    /// How long to wait before the next event is read.
    fn after(&mut self, bytes: usize, now: Instant) -> Option<Duration> {
        if now.saturating_duration_since(self.since) >= PACE {
            *self = Self::new(now);
        }
        self.events += 1;
        self.bytes += bytes;
        (self.events >= EVENTS || self.bytes >= EVENT_BYTES)
            .then(|| PACE.saturating_sub(now.saturating_duration_since(self.since)))
    }
}

impl RemoteClient {
    /// Tell the page what happens on a computer, until [`Self::unwatch`]. Watching twice is watching once.
    pub async fn watch(&self, computer: &str) -> AppResult<()> {
        let net = self.net().await?;
        net.link(computer)?;
        let mut watched = lock(&net.watched);
        if watched.get(computer).is_some_and(|t| !t.is_finished()) {
            return Ok(());
        }
        let task = self
            .0
            .rt
            .spawn(listen(Arc::downgrade(&net), computer.to_string()));
        watched.insert(computer.into(), task.abort_handle());
        Ok(())
    }

    pub fn unwatch(&self, computer: &str) {
        if let Some(net) = lock(&self.0.net).clone()
            && let Some(t) = lock(&net.watched).remove(computer)
        {
            t.abort();
        }
    }
}

async fn listen(net: Weak<Net>, computer: String) {
    let mut patience = Patience::new();
    let mut said = None;
    loop {
        let end = {
            let Some(n) = net.upgrade() else { return };
            events(&n, &computer, &mut said, &mut patience).await
        };
        let state = match end {
            Ended::Cut => Contact::Waiting,
            Ended::Confirm => Contact::Confirm,
            Ended::Closed => Contact::Closed,
        };
        let Some(n) = net.upgrade() else { return };
        tell(&n, &computer, state, &mut said);
        drop(n);
        if matches!(end, Ended::Closed) || !patience.wait(&net).await {
            return;
        }
    }
}

fn tell(net: &Net, computer: &str, state: Contact, said: &mut Option<Contact>) {
    if *said != Some(state) {
        *said = Some(state);
        net.owner.emit(News::State {
            computer: computer.into(),
            state,
        });
    }
}

async fn events(
    net: &Net,
    computer: &str,
    said: &mut Option<Contact>,
    patience: &mut Patience,
) -> Ended {
    let session = match net.ready(computer).await {
        Ok(s) => s,
        Err(e) => return e,
    };
    let mut rx = match session.events(&wire::encode(&wire::Watch {})).await {
        Ok(rx) => rx,
        Err(e) => return ended(&e),
    };
    patience.reset();
    tell(net, computer, Contact::Online, said);
    let emit = |event| {
        net.owner.emit(News::Event {
            computer: computer.into(),
            event,
        });
    };
    let read = async {
        let mut pace = Pace::new(Instant::now());
        while let Ok(Some(b)) = rx.next().await {
            let wait = pace.after(b.len(), Instant::now());
            match wire::parse_event(&b) {
                Ok(e) => emit(e),
                Err(_) => return Some(Ended::Closed),
            }
            if let Some(d) = wait {
                tokio::time::sleep(d).await;
            }
        }
        None
    };
    // The computer may get a new address meanwhile, a VPN's for one. This device has to know it before it needs it.
    let learn = async {
        loop {
            tokio::time::sleep(ADDRESSES).await;
            let _ = net.status(computer, &session).await;
        }
    };
    let end: Option<Ended> = tokio::select! {
        r = read => r,
        () = learn => None,
    };
    match end {
        Some(e) => e,
        None => net.why_ended(computer, &session).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flood_of_events_is_slowed_down_and_usual_news_is_not() {
        let t0 = Instant::now();
        let mut p = Pace::new(t0);
        for _ in 1..EVENTS {
            assert_eq!(p.after(100, t0), None);
        }
        assert_eq!(p.after(100, t0), Some(PACE));
        assert_eq!(p.after(100, t0 + PACE), None, "a new second");
        assert!(p.after(EVENT_BYTES, t0 + PACE).is_some(), "large ones");
    }
}
