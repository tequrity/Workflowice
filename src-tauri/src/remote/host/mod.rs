//! This computer lets other devices of the person work with its Flow. Off until the person turns it on, and it runs only
//! while a profile is open.
//!
//! [`gate`] decides who may do what, [`serve`] asks it at every door, [`dispatch`] does the work through the Flow
//! service, [`pairing`] lets a new device in. Here is when all that runs, and what the person changes from the settings.

mod core;
mod dispatch;
mod fault;
mod gate;
pub mod own_agent;
mod pairing;
mod revoked;
mod serve;
#[cfg(all(test, unix))]
mod tests;
mod view;

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use serde::Serialize;
use tokio::runtime::Handle;
use workflowice_direct::EndpointId;
use workflowice_direct::remote::host::{Host, HostConfig};
use workflowice_direct::remote::{AddrPolicy, key};

pub use self::core::OwnAgent;
use self::core::{Core, lock};
use self::gate::{Gate, Times};
use self::pairing::{Pairing, PairingView};
pub use self::revoked::{OnlyHere, SharedList, Spread};
use crate::error::{AppError, AppResult};
use crate::flow_service::Flow;
use crate::store::remote::{self as trust, Device, Kind, Level, LogRow};
use crate::tr;

/// How the host behaves; the defaults are for the app, tests take others.
pub struct Config {
    pub policy: AddrPolicy,
    /// The addresses of this computer other devices can reach, the best first.
    pub ips: fn() -> Vec<Ipv4Addr>,
    /// Where to listen; who may come in is up to `policy`.
    pub bind: Ipv4Addr,
    pub times: Times,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            policy: Arc::new(super::private),
            ips: crate::hub::addrs::local,
            bind: Ipv4Addr::UNSPECIFIED,
            times: Times::default(),
        }
    }
}

/// The host while it runs.
struct Running {
    host: Host,
    core: Arc<Core>,
    pairing: Pairing,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.pairing.close();
        self.host.set([]);
        self.core.close();
    }
}

#[derive(Default)]
struct Run {
    /// Raised by every start and stop: a start that is no longer the latest gives up.
    n: u64,
    now: Option<Arc<Running>>,
    /// Why it isn't running although it is on.
    error: Option<String>,
    /// The profile is being locked: its database may still be open for a moment, but nothing starts any more.
    closing: bool,
}

struct Inner {
    flow: Flow,
    own: Arc<dyn OwnAgent>,
    config: Config,
    rt: Handle,
    tell: Arc<dyn Fn() + Send + Sync>,
    run: Mutex<Run>,
    list: Arc<dyn SharedList>,
    /// Held while access changes, in the database and in the running host: of two changes at once the later one must
    /// win in both.
    access: Arc<Mutex<()>>,
}

/// A cheap handle to the one host of the app.
#[derive(Clone)]
pub struct RemoteHost(Arc<Inner>);

/// The host as the settings show it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostState {
    pub on: bool,
    pub running: bool,
    pub error: Option<String>,
    pub port: Option<u16>,
    /// The port devices and the firewall know; `None` until access is turned on for the first time. While another program
    /// holds it, `port` is a different one.
    pub usual_port: Option<u16>,
    /// A device has got in on this port before, so the firewall lets at least one network through.
    pub reached: bool,
    pub addresses: Vec<String>,
    pub pairing: Option<PairingView>,
    pub devices: Vec<DeviceView>,
    /// Somebody floods the list of revoked devices (`revocations::is_full`).
    pub list_full: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceView {
    pub id: i64,
    pub name: String,
    pub kind: Kind,
    pub level: Level,
    pub added: i64,
    pub last_seen: Option<i64>,
    pub revoked: Option<i64>,
    /// Its connections open now.
    pub connections: usize,
}

impl RemoteHost {
    /// `tell` is called whenever [`Self::state`] may have changed. `list`: revoked keys the person's computers share.
    pub fn new(
        flow: Flow,
        own: Arc<dyn OwnAgent>,
        config: Config,
        rt: Handle,
        tell: Arc<dyn Fn() + Send + Sync>,
        list: Arc<dyn SharedList>,
    ) -> Self {
        Self(Arc::new(Inner {
            flow,
            own,
            config,
            rt,
            tell,
            run: Mutex::default(),
            list,
            access: Arc::default(),
        }))
    }

    /// The profile was opened (`true`) or is about to be locked. Closing is done when this returns.
    pub fn session(&self, open: bool) {
        lock(&self.0.run).closing = !open;
        if !open {
            self.stop();
            return;
        }
        let me = self.clone();
        self.0.rt.spawn(async move { me.start().await });
    }

    fn db<T>(&self, f: impl FnOnce(&rusqlite::Connection) -> AppResult<T>) -> AppResult<T> {
        self.0.flow.state().with(|s| f(&s.conn))
    }

    fn running(&self) -> Option<Arc<Running>> {
        lock(&self.0.run).now.clone()
    }

    fn stop(&self) {
        let was = {
            let mut r = lock(&self.0.run);
            r.n += 1;
            r.error = None;
            r.now.take()
        };
        if let Some(was) = was {
            // Somebody may hold it for a moment longer: close now, not when they let go.
            was.pairing.close();
            was.host.set([]);
            was.core.close();
            let _rt = self.0.rt.enter();
            drop(was);
            (self.0.tell)();
        }
    }

    /// Start if the person has turned it on and a profile is open. Does nothing if it runs already.
    async fn start(&self) {
        let n = {
            let mut r = lock(&self.0.run);
            if r.now.is_some() || r.closing {
                return;
            }
            r.n += 1;
            r.n
        };
        let started = self.listen().await;
        let mut r = lock(&self.0.run);
        if r.n != n {
            // Locked or turned off meanwhile; what was started is dropped here.
            return;
        }
        match started {
            Ok(Some(running)) => {
                r.error = None;
                r.now = Some(Arc::new(running));
            }
            Ok(None) => r.error = None,
            Err(e) => {
                log::warn!("remote access did not start: {}", e.log_line());
                r.error = Some(e.to_string());
            }
        }
        drop(r);
        if self.running().is_some() {
            // Access may have been taken away between reading the devices and now.
            let _ = self.list_changed();
        }
        (self.0.tell)();
    }

    async fn listen(&self) -> AppResult<Option<Running>> {
        let state = self.0.flow.state();
        // Without this installation's number a copy of the profile can't be told from the original, and a copy must not
        // answer with the original's key.
        if state.install_id.is_none() {
            return Ok(None);
        }
        let on = state.with(|s| {
            Ok(match trust::is_on(&s.conn)? {
                true => Some((
                    // Before anybody can connect. If the list can't be read, nobody can.
                    revoked::take(&*self.0.list, &s.conn, &state.host)?,
                    s.meta.id.clone(),
                    trust::secret(&s.conn)?,
                    trust::port(&s.conn)?,
                    trust::devices(&s.conn)?,
                )),
                false => None,
            })
        });
        let (_, profile, secret, wanted, devices) = match on {
            Ok(Some(on)) => on,
            Ok(None) | Err(AppError::Locked) => return Ok(None),
            Err(e) => return Err(e),
        };
        let gate = Gate::new(self.0.config.times);
        let mut pins = vec![];
        for d in devices {
            if d.level > Level::None
                && let Ok(k) = key(&d.key)
            {
                pins.push(k);
                gate.set(k, d);
            }
        }
        let me = key(&workflowice_direct::public_id(&secret)).map_err(other)?;
        let port = Arc::new(OnceLock::new());
        let (ips, of) = (self.0.config.ips, port.clone());
        let core = Arc::new(Core {
            flow: self.0.flow.clone(),
            own: self.0.own.clone(),
            gate,
            me,
            profile,
            addrs: Box::new(move || {
                let port = of.get().copied().unwrap_or_default();
                ips()
                    .into_iter()
                    .map(|ip| SocketAddr::new(IpAddr::V4(ip), port))
                    .take(workflowice_direct::remote::pairing::MAX_ADDRS)
                    .collect()
            }),
            given: Default::default(),
            found: Default::default(),
            tell: self.0.tell.clone(),
            list: self.0.list.clone(),
            access: self.0.access.clone(),
            work: Default::default(),
        });
        let host = self.bind(&secret, wanted, pins, &core).await?;
        let _ = port.set(host.port());
        if wanted == 0 {
            // Devices remember it, and so does the person's firewall.
            core.with(|s| trust::set_port(&s.conn, host.port()))?;
        }
        Ok(Some(Running {
            host,
            core,
            pairing: Pairing::default(),
        }))
    }

    /// Listen on the remembered port; if somebody else holds it, on another one for this time.
    async fn bind(
        &self,
        secret: &[u8; 32],
        wanted: u16,
        pins: Vec<EndpointId>,
        core: &Arc<Core>,
    ) -> AppResult<Host> {
        let config = |port| {
            let mut c = HostConfig::new(*secret, port, self.0.config.policy.clone());
            c.ip = self.0.config.bind;
            c.pins = pins.clone();
            c
        };
        // The profile may have been locked a moment ago, and the port isn't free yet.
        for _ in 0..if wanted == 0 { 0 } else { 5 } {
            match Host::start(config(wanted), serve::Service(core.clone())).await {
                Ok(h) => return Ok(h),
                Err(_) => tokio::time::sleep(Duration::from_millis(300)).await,
            }
        }
        if wanted != 0 {
            log::warn!("remote: port {wanted} is taken, using another one for now");
        }
        Host::start(config(0), serve::Service(core.clone()))
            .await
            .map_err(other)
    }

    // ── What the person does in the settings ────────────────────────────────

    pub fn state(&self) -> AppResult<HostState> {
        let (on, devices, list_full, kept) = self.db(|c| {
            let full = crate::revocations::is_full(c)?;
            Ok((trust::is_on(c)?, trust::devices(c)?, full, trust::port(c)?))
        })?;
        let running = self.running();
        let live: Vec<String> = running
            .iter()
            .flat_map(|r| r.host.connected())
            .map(|p| p.key.to_string())
            .collect();
        let port = running.as_ref().map(|r| r.host.port());
        Ok(HostState {
            on,
            list_full,
            running: running.is_some(),
            error: lock(&self.0.run).error.clone(),
            port,
            usual_port: (kept != 0).then_some(kept),
            // A device is only stored after it has connected here, and the port kept doesn't change.
            reached: port == Some(kept) && !devices.is_empty(),
            addresses: running
                .as_ref()
                .map(|r| (r.core.addrs)().iter().map(ToString::to_string).collect())
                .unwrap_or_default(),
            pairing: running.as_ref().and_then(|r| r.pairing.view()),
            devices: devices
                .into_iter()
                .map(|d| DeviceView {
                    connections: live.iter().filter(|k| **k == d.key).count(),
                    id: d.id,
                    name: d.name,
                    kind: d.kind,
                    level: d.level,
                    added: d.added,
                    last_seen: d.last_seen,
                    revoked: d.revoked,
                })
                .collect(),
        })
    }

    pub async fn switch(&self, on: bool) -> AppResult<()> {
        if !on {
            // Closed first, whatever happens to the database.
            self.stop();
        }
        self.db(|c| {
            trust::set_on(c, on)?;
            let what = if on { "on" } else { "off" };
            trust::log(c, None, "", what, crate::store::now_ms())
        })?;
        if !on {
            // Again: a start in between has still read "on".
            self.stop();
        }
        if on {
            self.start().await;
            if let Some(e) = lock(&self.0.run).error.clone() {
                return Err(AppError::Other(e.into()));
            }
        }
        (self.0.tell)();
        Ok(())
    }

    fn on(&self) -> AppResult<Arc<Running>> {
        self.running()
            .ok_or_else(|| AppError::Invalid(tr!(RemoteOff)))
    }

    /// Open a window for a phone (QR) or for a computer (address and code).
    pub async fn pair(&self, phone: bool) -> AppResult<()> {
        let run = self.on()?;
        pairing::open(&run, phone, &self.0.flow.state().host).await
    }

    pub fn pair_cancel(&self) {
        if let Some(r) = self.running() {
            r.pairing.close();
            (self.0.tell)();
        }
    }

    /// Answer the request the host holds. `None`: no.
    pub fn pair_answer(&self, request: &str, level: Option<Level>) -> AppResult<()> {
        self.on()?.pairing.answer(request, level)
    }

    /// Another level for a device. Acts at once on its open sessions.
    pub fn set_level(&self, id: i64, level: Level) -> AppResult<()> {
        let _access = lock(&self.0.access);
        let was = self.db(|c| trust::get(c, id))?;
        if was.revoked.is_some() {
            return Err(AppError::NotFound(tr!(WhatRemoteDevice)));
        }
        // Less access takes effect before it is written, more only after.
        if level < was.level {
            self.apply(&Device {
                level,
                ..was.clone()
            });
        }
        let now = crate::store::now_ms();
        let device = self.db(|c| {
            let d = trust::set_level(c, id, level)?;
            trust::log(c, Some(id), &d.name, "level", now)?;
            Ok(d)
        })?;
        self.apply(&device);
        (self.0.tell)();
        Ok(())
    }

    /// Bring the running host in line with a device as given.
    fn apply(&self, d: &Device) {
        let (Some(run), Ok(k)) = (self.running(), key(&d.key)) else {
            return;
        };
        if d.level == Level::None {
            run.core.gate.remove(&k);
            run.host.remove(&k);
        } else {
            run.core.gate.set(k, d.clone());
            run.host.add(k);
        }
    }

    /// Take a device's access away for good and tell the person's other computers.
    pub fn revoke(&self, id: i64) -> AppResult<()> {
        let _access = lock(&self.0.access);
        let was = self.db(|c| trust::get(c, id))?;
        self.apply(&Device {
            level: Level::None,
            ..was
        });
        let now = crate::store::now_ms();
        self.db(|c| {
            let d = trust::revoke(c, id, now)?;
            trust::log(c, Some(id), &d.name, "revoked", now)?;
            // Its access is gone here whatever happens next; what isn't on the list yet is added at the next look.
            self.0.list.publish(c, &d.key, &self.0.flow.state().host)
        })?;
        (self.0.tell)();
        Ok(())
    }

    /// The shared list has changed: read it again and cut whoever is on it. Also done before anybody can connect, so
    /// this is only for what arrives later.
    pub fn list_changed(&self) -> AppResult<()> {
        let _access = lock(&self.0.access);
        let devices = self.db(|c| {
            revoked::take(&*self.0.list, c, &self.0.flow.state().host)?;
            trust::devices(c)
        });
        match devices {
            // All of them: the list may have been read by a pairing meanwhile, which cuts nobody.
            Ok(list) => list.iter().for_each(|d| self.apply(d)),
            Err(e) => {
                // Without the list nobody stays.
                self.stop();
                lock(&self.0.run).error = Some(e.to_string());
                (self.0.tell)();
                return Err(e);
            }
        }
        (self.0.tell)();
        Ok(())
    }

    /// End every session now. The devices keep their access and may come back.
    pub fn disconnect_all(&self) -> usize {
        let n = self.running().map_or(0, |r| r.host.close_all());
        (self.0.tell)();
        n
    }

    pub fn log(&self) -> AppResult<Vec<LogRow>> {
        self.db(|c| trust::log_rows(c, trust::LOG_ROWS as u32))
    }
}

fn other(e: impl std::fmt::Display) -> AppError {
    AppError::Other(e.to_string().into())
}
