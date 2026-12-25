//! Keys that never come back. A revoked key is written down here for good (`store::remote`), and the person's other
//! computers hear of it through a shared list. The list can only take access away: what is on it is turned away here
//! too, and nothing that is missing from it lets anybody in.

use rusqlite::Connection;

use crate::error::AppResult;
use crate::{revocations, store::remote as trust};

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

/// The list that spreads through sync and directly between the person's computers.
pub struct Spread;

impl SharedList for Spread {
    fn publish(&self, c: &Connection, key: &str, by: &str) -> AppResult<()> {
        revocations::publish(c, revocations::Kind::Remote, key, by).map(|_| ())
    }
    fn keys(&self, c: &Connection) -> AppResult<Vec<String>> {
        let list = revocations::revoked(c, revocations::Kind::Remote)?;
        Ok(list.into_iter().map(|r| r.key).collect())
    }
}

/// Bring this computer and the list in line. Keys revoked here that didn't get onto the list (an error at the time) are
/// added again. The running host is brought in line by
/// `RemoteHost::list_changed`.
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_memory_for_tests;
    use crate::store::remote::{Kind, Level};

    #[test]
    fn a_device_revoked_on_one_computer_loses_access_on_the_other() {
        let (here, there) = (open_memory_for_tests(), open_memory_for_tests());
        // A real key as the transport writes it: the two modules must agree on the form.
        let key = workflowice_direct::public_id(&[7; 32]);
        for c in [&here, &there] {
            trust::admit(c, &key, "PC", Kind::Computer, Level::Control, None, 1).unwrap();
        }
        trust::turn_away(&here, &key, 2).unwrap();
        take(&Spread, &here, "desk").unwrap();

        let sent = revocations::all(&here).unwrap();
        assert_eq!(revocations::merge(&there, &sent).unwrap(), 1);
        take(&Spread, &there, "laptop").unwrap();

        let d = trust::by_key(&there, &key).unwrap().unwrap();
        assert!(d.revoked.is_some());
        assert_eq!(d.level, Level::None);
        assert!(trust::admit(&there, &key, "PC", Kind::Computer, Level::View, None, 3).is_err());
    }
}
