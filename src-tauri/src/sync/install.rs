//! Each installation of the app has its own sync identity.
//!
//! A data folder or profile can be copied to another PC, or a backup restored on a second device. Both copies would
//! then have the same device (HLC), the same server token and the same node role: the server would see two as one, and
//! revoking one would revoke both. So each installation has its own random `install-id` (in the system config folder,
//! next to `data-location.json`; it's in neither the profile nor the backup), and the profile remembers which
//! installation opened it (`sync_meta.install`). If another one opens it, it's a copy: it gets unlinked from sync and
//! is linked again via QR from the main PC. It can't be "forked" automatically with the old token, because a stolen
//! token would then survive revocation.

use std::path::Path;

use rusqlite::Connection;

use super::outbox;
use crate::error::AppResult;
use crate::fsutil;
use crate::store::agent_keys;

/// File with the `install-id` in the app's system config folder.
pub const FILE: &str = "install-id";
/// Lies in the folder of a profile that came from a backup, until it is opened. The backup may be older than the
/// removal of a device, so whoever had access in it has to be let in again.
pub const RESTORED_FILE: &str = "restored";
/// `sync_meta` key: which installation last opened the profile.
pub const KEY: &str = "install";
/// `sync_meta` key: the profile turned out to be a copy and was unlinked from sync, so an explanation is due.
pub const COPIED: &str = "copied";

fn valid(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

/// `install-id` of this installation; a new one is created if the file is missing (first run) or corrupt.
pub fn id(config_dir: &Path) -> AppResult<String> {
    let path = config_dir.join(FILE);
    if let Ok(s) = std::fs::read_to_string(&path) {
        let s = s.trim();
        if valid(s) {
            return Ok(s.to_string());
        }
    }
    let id = uuid::Uuid::new_v4().simple().to_string();
    fsutil::write_atomic(&path, format!("{id}\n").as_bytes())?;
    Ok(id)
}

/// What the check on profile open found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Check {
    /// The profile had no installation recorded yet (first open, or last opened by a version before 0.51.0): recorded
    /// silently.
    Marked,
    /// The same installation: nothing changed.
    Same,
    /// A copy from another installation: unlinked from sync.
    Copied,
}

/// A profile that came from a backup is opened for the first time: see [`RESTORED_FILE`]. Removed computers stay so.
pub fn after_restore(conn: &Connection, profile_dir: &Path) -> AppResult<()> {
    let restored = profile_dir.join(RESTORED_FILE);
    if restored.try_exists()? {
        crate::store::remote::forget_copy(conn)?;
        conn.execute("DELETE FROM local_peers WHERE blocked = 0", [])?;
        // Last: after a failure the next open does it again.
        std::fs::remove_file(&restored)?;
    }
    Ok(())
}

/// Checks the profile on open (once per open, before it becomes a session). `profile_dir` is the profile
/// folder: in a copy the embedded node state (`hub/hub.db`) is removed; the APK folder for phones stays.
pub fn check(conn: &Connection, profile_dir: &Path, install: &str) -> AppResult<Check> {
    match outbox::meta(conn, KEY)?.as_deref() {
        None => {
            outbox::set_meta(conn, KEY, install)?;
            Ok(Check::Marked)
        }
        Some(v) if v == install => Ok(Check::Same),
        Some(_) => {
            // Order matters: the `install` mark goes last, so after a failure midway the next open repeats the check.
            outbox::forget_conn(conn, false)?;
            crate::store::remote::forget_copy(conn)?;
            conn.execute("DELETE FROM sync_meta WHERE k = 'device'", [])?;
            // Two computers with one key could not be told apart, and removing one would remove both.
            agent_keys::set(conn, agent_keys::PEER_SECRET, None)?;
            outbox::set_meta(conn, COPIED, "1")?;
            remove_hub_db(profile_dir);
            outbox::set_meta(conn, KEY, install)?;
            Ok(Check::Copied)
        }
    }
}

/// Folder and state file of the embedded node, as in `hub::db`. That module doesn't exist on the phone, but a PC backup
/// can be restored there too, and a copy never needs the node state.
pub(crate) const HUB_DIR: &str = "hub";
pub(crate) const HUB_FILE: &str = "hub.db";

fn remove_hub_db(profile_dir: &Path) {
    let dir = profile_dir.join(HUB_DIR);
    for suffix in ["", "-wal", "-shm", "-journal"] {
        let p = dir.join(format!("{HUB_FILE}{suffix}"));
        match std::fs::remove_file(&p) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => log::warn!(
                "profile copy: node state not removed ({}): {e}",
                p.display()
            ),
        }
    }
}

/// Whether to show the "this copy was unlinked" explanation.
pub fn is_copied(conn: &Connection) -> AppResult<bool> {
    Ok(outbox::meta(conn, COPIED)?.as_deref() == Some("1"))
}

/// The user has read the explanation (or the copy was linked again).
pub fn dismiss(conn: &Connection) -> AppResult<()> {
    conn.execute("DELETE FROM sync_meta WHERE k = ?1", [COPIED])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::engine;
    use super::*;
    use crate::db::open_memory_for_tests;

    const HERE: &str = "0123456789abcdef0123456789abcdef";
    const OTHER: &str = "fedcba9876543210fedcba9876543210";

    /// A profile linked to a server, with sync on, a device and node state on disk.
    fn connected(install: Option<&str>) -> (tempfile::TempDir, Connection) {
        let d = tempfile::tempdir().unwrap();
        let c = open_memory_for_tests();
        outbox::enable(&c, 1).unwrap();
        for (k, v) in [
            ("server", "{}"),
            ("token", "t0k"),
            ("sdev", "s1"),
            ("vault", "v1"),
            ("vkey", "k"),
            ("cursor", "42"),
            ("source", "hub"),
        ] {
            outbox::set_meta(&c, k, v).unwrap();
        }
        if let Some(i) = install {
            outbox::set_meta(&c, KEY, i).unwrap();
        }
        let hub = d.path().join(HUB_DIR);
        std::fs::create_dir_all(hub.join("app")).unwrap();
        std::fs::write(hub.join(HUB_FILE), b"x").unwrap();
        std::fs::write(hub.join("app").join("android.apk"), b"apk").unwrap();
        (d, c)
    }

    fn meta(c: &Connection, k: &str) -> Option<String> {
        outbox::meta(c, k).unwrap()
    }

    #[test]
    fn install_id_is_created_once_and_then_reused() {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        let a = id(&cfg).unwrap();
        assert!(valid(&a));
        assert_eq!(id(&cfg).unwrap(), a);
        assert_ne!(
            id(d.path()).unwrap(),
            a,
            "another installed app — another id"
        );
    }

    #[test]
    fn a_damaged_install_id_file_is_replaced() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join(FILE), "not an id").unwrap();
        assert!(valid(&id(d.path()).unwrap()));
    }

    #[test]
    fn a_profile_without_install_mark_is_marked_silently() {
        let (d, c) = connected(None);
        let dev = meta(&c, "device");
        assert_eq!(check(&c, d.path(), HERE).unwrap(), Check::Marked);
        assert_eq!(meta(&c, KEY).as_deref(), Some(HERE));
        assert_eq!(meta(&c, "token").as_deref(), Some("t0k"));
        assert_eq!(meta(&c, "device"), dev);
        assert!(outbox::is_on(&c).unwrap());
        assert!(!is_copied(&c).unwrap());
        assert!(d.path().join(HUB_DIR).join(HUB_FILE).exists());
    }

    #[test]
    fn the_same_install_changes_nothing() {
        let (d, c) = connected(Some(HERE));
        let dev = meta(&c, "device");
        assert_eq!(check(&c, d.path(), HERE).unwrap(), Check::Same);
        assert_eq!(meta(&c, "token").as_deref(), Some("t0k"));
        assert_eq!(meta(&c, "device"), dev);
        assert!(outbox::is_on(&c).unwrap());
        assert!(!is_copied(&c).unwrap());
        assert!(d.path().join(HUB_DIR).join(HUB_FILE).exists());
    }

    #[test]
    fn a_copy_is_disconnected_and_gets_a_new_device_on_reconnect() {
        let (d, c) = connected(Some(OTHER));
        let old_dev = meta(&c, "device").unwrap();
        assert_eq!(check(&c, d.path(), HERE).unwrap(), Check::Copied);
        for k in ["server", "token", "sdev", "source", "device"] {
            assert_eq!(meta(&c, k), None, "{k} should have been removed");
        }
        // What's known about the vault stays: linking via QR to the same vault will reconcile the records.
        assert_eq!(meta(&c, "vault").as_deref(), Some("v1"));
        assert!(!outbox::is_on(&c).unwrap());
        assert!(is_copied(&c).unwrap());
        assert_eq!(meta(&c, KEY).as_deref(), Some(HERE));
        assert!(!d.path().join(HUB_DIR).join(HUB_FILE).exists());
        assert!(
            d.path()
                .join(HUB_DIR)
                .join("app")
                .join("android.apk")
                .exists()
        );
        // The next enable is a new device (its own HLC), not the original's device.
        let new_dev = outbox::enable(&c, 2).unwrap();
        assert_ne!(new_dev, old_dev);
        // Reopening with the same installation no longer unlinks anything.
        assert_eq!(check(&c, d.path(), HERE).unwrap(), Check::Same);
    }

    #[test]
    fn a_copy_gets_a_new_remote_key_and_loses_remote_access() {
        use crate::store::remote::{self, Kind, Level};
        for (install, kept) in [(HERE, true), (OTHER, false)] {
            let (d, c) = connected(Some(install));
            let key = remote::secret(&c).unwrap();
            remote::set_on(&c, true).unwrap();
            remote::admit(&c, "k", "PC", Kind::Computer, Level::Control, None, 1).unwrap();
            check(&c, d.path(), HERE).unwrap();
            assert_eq!(remote::is_on(&c).unwrap(), kept);
            assert_eq!(remote::devices(&c).unwrap().len(), usize::from(kept));
            assert_eq!(*remote::secret(&c).unwrap() == *key, kept);
        }
    }

    #[test]
    fn a_copy_gets_its_own_key_for_talking_to_other_computers() {
        for (install, kept) in [(HERE, true), (OTHER, false)] {
            let (d, c) = connected(Some(install));
            agent_keys::set(&c, agent_keys::PEER_SECRET, Some("aa")).unwrap();
            agent_keys::set(&c, "claude", Some("sk-test-AAAA")).unwrap();
            check(&c, d.path(), HERE).unwrap();
            assert_eq!(agent_keys::has(&c, agent_keys::PEER_SECRET).unwrap(), kept);
            assert!(agent_keys::has(&c, "claude").unwrap());
        }
    }

    #[test]
    fn dismiss_clears_the_copy_notice() {
        let (d, c) = connected(Some(OTHER));
        check(&c, d.path(), HERE).unwrap();
        dismiss(&c).unwrap();
        assert!(!is_copied(&c).unwrap());
    }

    #[test]
    fn reconnecting_the_copy_clears_the_notice() {
        let dev = crate::sync::test_dev::Dev::new();
        dev.c(|c| {
            outbox::set_meta(c, KEY, OTHER).unwrap();
            check(c, dev.dir(), HERE).unwrap();
            assert!(is_copied(c).unwrap());
        });
        let server = crate::sync::link::Server {
            h: "sync.example.test".into(),
            a: vec!["10.0.0.1:443".into()],
            ca: String::new(),
        };
        let joined = crate::sync::net::Joined {
            vault: "v2".into(),
            device: "s2".into(),
            token: "new".into(),
            fresh: false,
        };
        engine::attach(&dev, &server, &joined, None, "ПК", None, 3).unwrap();
        dev.c(|c| assert!(!is_copied(c).unwrap()));
    }
}
