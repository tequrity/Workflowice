//! The direct path from this device to its sync node over iroh (see the `workflowice-direct` crate). Off unless the
//! user turns it on. When on, the device keeps a local port that leads to the node and puts it first in the node's
//! address list: the same HTTPS with the same pinned root goes through it, so nothing else in sync changes. The usual
//! addresses stay behind it in case the pipe is down.
//!
//! The device key lives in the encrypted profile database; the node learns it over the usual authenticated path, so
//! the first time a device has to reach its node the usual way (at home, for example). After that it works from
//! anywhere.
use crate::error::AppResult;
use crate::sync::capture::{meta, set_meta};
use crate::sync::engine::{Conf, Db};
use crate::sync::net::{self, Front, Net, NetError};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use workflowice_direct::{Allow, Forwarder, Path, Relay};

/// Settings keys in `sync_meta`. Everything but the switch starts with `direct_`: forgotten with the link
/// (`outbox::forget_conn`).
const ON: &str = "direct";
const SECRET: &str = "direct_secret";
const NODE: &str = "direct_node";
const RELAY: &str = "direct_relay";
const SENT: &str = "direct_sent";
const ADDRS: &str = "direct_addrs";
/// How often to ask the node again whether it has a direct path (it may get one later, or change its relay).
const RECHECK: Duration = Duration::from_secs(6 * 3600);

static CHECKED: Mutex<Option<(String, Instant)>> = Mutex::new(None);

/// The local port of the pipe for this vault, if it is up.
pub fn address(vault: &str) -> Option<SocketAddr> {
    net::front(vault)
}

/// What the settings page shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum State {
    /// Turned off on this device.
    Off,
    /// On, but the node has no direct path (an older server or one without `WFS_DIRECT`).
    Unsupported,
    /// On; the node hasn't been reached through the pipe yet.
    Waiting,
    Direct,
    Relay,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub state: State,
    /// `public`, `none` or the URL of the node's own relay; `None` until the node told it.
    pub relay: Option<String>,
    /// Where the node can be reached directly, as it told this device.
    pub addresses: Vec<String>,
}

pub fn is_on(c: &rusqlite::Connection) -> AppResult<bool> {
    Ok(meta(c, ON)?.as_deref() == Some("on"))
}

pub fn set_on(c: &rusqlite::Connection, on: bool) -> AppResult<()> {
    set_meta(c, ON, if on { "on" } else { "off" })?;
    if !on && let Some(v) = meta(c, "vault")? {
        net::close_front(&v);
    }
    Ok(())
}

pub async fn view<D: Db>(db: &D) -> AppResult<View> {
    let (on, node, relay, addrs) =
        db.with(|c, _, _| Ok((is_on(c)?, meta(c, NODE)?, meta(c, RELAY)?, meta(c, ADDRS)?)))?;
    let fwd = net::front_door();
    let state = match (on, node.as_deref(), fwd) {
        (false, _, _) => State::Off,
        (true, Some(""), _) => State::Unsupported,
        (true, _, Some(f)) => match f.path().await {
            Path::Direct => State::Direct,
            Path::Relay => State::Relay,
            Path::None => State::Waiting,
        },
        (true, _, None) => State::Waiting,
    };
    Ok(View {
        state,
        relay: relay.filter(|r| !r.is_empty()),
        addresses: addrs
            .unwrap_or_default()
            .split(',')
            .filter(|a| !a.is_empty())
            .map(str::to_string)
            .collect(),
    })
}

/// Keep the pipe the way the settings want it; called before every sync round. Failures are only logged: the usual
/// path keeps working without the pipe.
pub async fn ensure<D: Db>(db: &D, conf: &Conf, net: &Net) {
    if let Err(e) = keep(db, conf, net).await {
        log::info!("sync: direct path not ready: {}", e.log_line());
    }
}

async fn keep<D: Db>(db: &D, conf: &Conf, net: &Net) -> AppResult<()> {
    if !db.with(|c, _, _| is_on(c))? {
        net::close_front(&conf.vault);
        return Ok(());
    }
    // What the node offers: asked once in a while, kept in the profile so the pipe starts without asking.
    let due = CHECKED
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .is_none_or(|(v, t)| v != conf.vault || t.elapsed() > RECHECK);
    if due {
        match net.direct_info().await {
            Ok(Some((node, relay, addrs))) => db.with(|c, _, _| {
                set_meta(c, NODE, &node)?;
                set_meta(c, RELAY, &relay)?;
                set_meta(c, ADDRS, &addrs.join(","))
            })?,
            Ok(None) => db.with(|c, _, _| set_meta(c, NODE, ""))?,
            Err(NetError::Offline(_)) => {}
            Err(e) => return Err(e.into()),
        }
        if let Ok(mut g) = CHECKED.lock() {
            *g = Some((conf.vault.clone(), Instant::now()));
        }
    }
    let (node, relay, addrs) =
        db.with(|c, _, _| Ok((meta(c, NODE)?, meta(c, RELAY)?, meta(c, ADDRS)?)))?;
    let Some(node) = node.filter(|n| !n.is_empty()) else {
        net::close_front(&conf.vault);
        return Ok(());
    };
    let addrs: Vec<SocketAddr> = addrs
        .unwrap_or_default()
        .split(',')
        .filter_map(|a| a.parse().ok())
        .collect();
    let relay_text = relay.unwrap_or_default();
    let secret = secret(db)?;
    let me = workflowice_direct::public_id(&secret);
    // Registered again at every check too: if the server lost the key (a restored backup), the pipe comes back by
    // itself.
    if due || db.with(|c, _, _| meta(c, SENT))?.as_deref() != Some(me.as_str()) {
        let proof = workflowice_direct::prove(&secret, &conf.me);
        net.direct_register(&me, &proof).await?;
        db.with(|c, _, _| set_meta(c, SENT, &me))?;
    }
    let tag = format!("{}/{node}/{relay_text}/{addrs:?}", conf.vault);
    if net::front_is(&tag) {
        return Ok(());
    }
    let relay = Relay::parse(&relay_text).map_err(other)?;
    let node_id = workflowice_direct::key_id(&node).map_err(other)?;
    let ep = workflowice_direct::bind(
        &secret,
        &relay,
        Allow::new([node_id]),
        0,
        workflowice_direct::Side::Device,
    )
    .await
    .map_err(other)?;
    let addr = workflowice_direct::node_addr(&node, &relay, &addrs).map_err(other)?;
    let fwd = Forwarder::start(ep, addr).await.map_err(other)?;
    log::info!("sync: direct path up (relay: {relay_text})");
    net::set_front(Front {
        tag,
        vault: conf.vault.clone(),
        fwd: Arc::new(fwd),
    });
    Ok(())
}

fn other(e: String) -> crate::error::AppError {
    crate::error::AppError::Other(e.into())
}

/// This device's key for the direct path: made once per profile, kept in its encrypted database.
fn secret<D: Db>(db: &D) -> AppResult<[u8; 32]> {
    db.with(|c, _, _| {
        if let Some(h) = meta(c, SECRET)?
            && let Ok(b) = data_encoding::HEXLOWER.decode(h.as_bytes())
            && let Ok(k) = <[u8; 32]>::try_from(b.as_slice())
        {
            return Ok(k);
        }
        let k = workflowice_direct::new_secret();
        set_meta(c, SECRET, &data_encoding::HEXLOWER.encode(&k))?;
        Ok(k)
    })
}
