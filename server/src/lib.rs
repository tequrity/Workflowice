//! Workflowice sync server as a library.
//!
//! The standalone server (`src/main.rs`, feature `bin`) and the node embedded in the desktop app use the same store and
//! the same routes. [`Store`] is the change database (encrypted batches only, no keys), [`App`] is the handler state
//! (store behind a mutex, new-change notification channel, code attempt limiting), [`router`] is the `/v1/…` routes for
//! axum. The listener (HTTP or HTTPS), logging and bundled SQLite are chosen by the embedder: the library itself opens
//! nothing and writes nowhere.

pub mod api;
pub mod apps;
pub mod qr;
pub mod store;

pub use api::{App, TrustProxy, VERSION, private_peer, router};
pub use apps::AndroidRelease;
pub use store::Store;

use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How often to purge expired invite and pairing codes.
pub const CLEANUP_EVERY: Duration = Duration::from_secs(3600);

/// Background purge of expired codes (every `every`, the first one `every` after start). Both the server
/// and the embedded node start it the same way; the task lives until it's stopped (`abort`) or the tokio
/// runtime ends.
pub fn spawn_cleanup(store: Arc<Mutex<Store>>, every: Duration) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(every).await;
            cleanup_now(&store);
        }
    })
}

/// A single purge (a database error is only logged — the next round tries again).
pub fn cleanup_now(store: &Mutex<Store>) {
    if let Ok(s) = store.lock()
        && let Err(e) = s.cleanup()
    {
        log::warn!("code purge: {e:?}");
    }
}

#[cfg(test)]
mod tests;
