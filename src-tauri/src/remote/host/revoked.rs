//! Keys that never come back. A revoked key is written down here for good (`store::remote`), and the person's other
//! computers hear of it through a shared list. The list can only take access away: what is on it is turned away here
//! too, and nothing that is missing from it lets anybody in.

use rusqlite::Connection;

use crate::error::AppResult;
use crate::store::remote as trust;

/// The list the person's computers share. `key` is an `EndpointId` as text.
pub trait SharedList: Send + Sync + 'static {
    /// Add a key; adding one twice is fine. `by`: the name of this computer.
    fn publish(&self, c: &Connection, key: &str, by: &str) -> AppResult<()>;
    fn keys(&self, c: &Connection) -> AppResult<Vec<String>>;
}

/// No shared list: a key revoked here stays out here.
pub struct OnlyHere;

impl SharedList for OnlyHere {
    fn publish(&self, _: &Connection, _: &str, _: &str) -> AppResult<()> {
        Ok(())
    }
    fn keys(&self, _: &Connection) -> AppResult<Vec<String>> {
        Ok(vec![])
    }
}

/// Bring this computer and the list in line. Keys revoked here that didn't get onto the list (an error at the time) are
/// added again. The running host is
/// brought in line by `RemoteHost::list_changed`.
pub fn take(list: &dyn SharedList, c: &Connection, me: &str) -> AppResult<()> {
    let now = crate::store::now_ms();
    let shared = list.keys(c)?;
    for key in &shared {
        if trust::turn_away(c, key, now)?
            && let Some(d) = trust::by_key(c, key)?
        {
            trust::log(c, Some(d.id), &d.name, "revokedElsewhere", now)?;
        }
    }
    for d in trust::devices(c)? {
        if d.revoked.is_some() && !shared.contains(&d.key) {
            list.publish(c, &d.key, me)?;
        }
    }
    Ok(())
}
