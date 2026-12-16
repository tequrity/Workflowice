//! Migration from TimeTracker, the app's former name. The new app identifier means new system data and config folders,
//! so on first launch TimeTracker's data is **copied** (the original stays as a backup), and the pointer to a data
//! folder chosen by the user is carried over.

use std::fs;
use std::path::{Path, PathBuf};

use crate::datadir;
use crate::error::AppResult;

/// TimeTracker's identifier, which its system folders are named after.
pub const LEGACY_ID: &str = "org.timetracker.TimeTracker";
/// TimeTracker's name for the app's folder inside the `.md` notes folder.
pub const LEGACY_NOTES_META: &str = ".timetracker";

/// TimeTracker folder next to the new system folder:
/// `…/org.workflowice.Workflowice` → `…/org.timetracker.TimeTracker`.
pub fn sibling(dir: &Path) -> Option<PathBuf> {
    dir.parent().map(|p| p.join(LEGACY_ID))
}

/// What the migration did.
#[derive(Debug, PartialEq)]
pub enum Moved {
    /// Nothing: Workflowice already has data, or there was no TimeTracker.
    Nothing,
    /// Carried over the pointer to the folder chosen by the user (the data stays where it was).
    Pointer(PathBuf),
    /// Copied data from TimeTracker's system folder.
    Copied,
}

/// Takes over TimeTracker's data if Workflowice has none yet.
pub fn take_over(
    data: &Path,
    config: &Path,
    old_data: &Path,
    old_config: &Path,
) -> AppResult<Moved> {
    if datadir::read_pointer(config).is_some() || datadir::has_data(data) {
        return Ok(Moved::Nothing);
    }
    if let Some(dir) = datadir::read_pointer(old_config) {
        fs::create_dir_all(config)?;
        datadir::write_pointer(config, Some(&dir))?;
        return Ok(Moved::Pointer(dir));
    }
    if datadir::has_data(old_data) {
        if data.exists() && fs::read_dir(data)?.next().is_some() {
            // No non-empty profiles, but the folder isn't empty (e.g. window settings): copy alongside and swap.
            let tmp = data.with_extension("from-timetracker");
            let _ = fs::remove_dir_all(&tmp);
            datadir::copy_to(old_data, &tmp)?;
            for e in fs::read_dir(&tmp)?.flatten() {
                let to = data.join(e.file_name());
                if !to.exists() {
                    fs::rename(e.path(), to)?;
                }
            }
            let _ = fs::remove_dir_all(&tmp);
        } else {
            datadir::copy_to(old_data, data)?;
        }
        let _ = fs::remove_file(data.join(crate::datadir::LEGACY_LOCK_FILE));
        return Ok(Moved::Copied);
    }
    Ok(Moved::Nothing)
}

/// The autostart entry of TimeTracker, the app's former name, points at an app that no longer exists after the update, so
/// it is removed. Returns `true` if it was enabled, so that Workflowice autostart gets enabled instead.
#[cfg(desktop)]
pub fn take_over_autostart() -> bool {
    let exe = std::env::current_exe()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let Ok(old) = auto_launch::AutoLaunchBuilder::new()
        .set_app_name("TimeTracker")
        .set_app_path(&exe)
        .build()
    else {
        return false;
    };
    if old.is_enabled().unwrap_or(false) {
        return old.disable().is_ok();
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::INDEX_FILE;

    fn old_install(root: &Path) -> (PathBuf, PathBuf) {
        let data = root.join("share").join(LEGACY_ID);
        let cfg = root.join("config").join(LEGACY_ID);
        fs::create_dir_all(data.join("profiles/p1")).unwrap();
        fs::write(data.join(INDEX_FILE), b"{\"profiles\":[]}").unwrap();
        fs::write(data.join("profiles/p1/data.db"), b"encrypted").unwrap();
        fs::write(data.join(crate::datadir::LEGACY_LOCK_FILE), b"{}").unwrap();
        (data, cfg)
    }

    #[test]
    fn first_start_copies_timetracker_data_and_keeps_the_original() {
        let d = tempfile::tempdir().unwrap();
        let (old_data, old_cfg) = old_install(d.path());
        let data = d.path().join("share/org.workflowice.Workflowice");
        let cfg = d.path().join("config/org.workflowice.Workflowice");
        assert_eq!(sibling(&data).unwrap(), old_data);
        assert_eq!(
            take_over(&data, &cfg, &old_data, &old_cfg).unwrap(),
            Moved::Copied
        );
        assert_eq!(
            fs::read(data.join("profiles/p1/data.db")).unwrap(),
            b"encrypted"
        );
        assert!(!data.join(crate::datadir::LEGACY_LOCK_FILE).exists());
        assert!(
            old_data.join("profiles/p1/data.db").exists(),
            "original — a backup"
        );
        assert_eq!(
            take_over(&data, &cfg, &old_data, &old_cfg).unwrap(),
            Moved::Nothing,
            "second time — nothing"
        );
    }

    #[test]
    fn chosen_data_folder_is_kept_where_it_is() {
        let d = tempfile::tempdir().unwrap();
        let (old_data, old_cfg) = old_install(d.path());
        let usb = d.path().join("usb/TimeTracker");
        datadir::write_pointer(
            &{
                fs::create_dir_all(&old_cfg).unwrap();
                old_cfg.clone()
            },
            Some(&usb),
        )
        .unwrap();
        let data = d.path().join("share/new");
        let cfg = d.path().join("config/new");
        assert_eq!(
            take_over(&data, &cfg, &old_data, &old_cfg).unwrap(),
            Moved::Pointer(usb.clone())
        );
        assert_eq!(datadir::read_pointer(&cfg), Some(usb));
        assert!(
            !data.exists(),
            "system folder data is not copied, because the user works with another folder"
        );
    }

    #[test]
    fn existing_workflowice_data_is_never_touched() {
        let d = tempfile::tempdir().unwrap();
        let (old_data, old_cfg) = old_install(d.path());
        let data = d.path().join("share/new");
        fs::create_dir_all(&data).unwrap();
        fs::write(data.join(INDEX_FILE), b"mine").unwrap();
        assert_eq!(
            take_over(&data, &d.path().join("c"), &old_data, &old_cfg).unwrap(),
            Moved::Nothing
        );
        assert_eq!(fs::read(data.join(INDEX_FILE)).unwrap(), b"mine");
    }

    #[test]
    fn no_timetracker_means_nothing_to_do() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path();
        assert_eq!(
            take_over(&p.join("a"), &p.join("b"), &p.join("c"), &p.join("d")).unwrap(),
            Moved::Nothing
        );
    }
}
