//! Where the app's data lives: separate from the app itself, so updates don't touch it.

use std::path::PathBuf;

/// Environment variable used by the dev run and tests to redirect data to a separate folder.
pub const DATA_DIR_ENV: &str = "WORKFLOWICE_DATA_DIR";

/// Data folder: an explicit override (dev, tests, portable version) or the OS's standard user folder.
pub fn resolve_data_dir(override_dir: Option<PathBuf>, os_default: PathBuf) -> PathBuf {
    match override_dir {
        Some(dir) if !dir.as_os_str().is_empty() => dir,
        _ => os_default,
    }
}

/// The folder next to which the portable `data/` + `portable.txt` are looked for. An AppImage runs from a read-only
/// mount, so for it the base is the folder of the `.AppImage` file itself (the `APPIMAGE` variable).
pub fn portable_base(appimage: Option<PathBuf>, exe: Option<PathBuf>) -> Option<PathBuf> {
    appimage
        .filter(|p| !p.as_os_str().is_empty())
        .or(exe)
        .and_then(|p| p.parent().map(PathBuf::from))
}

/// Portable data folder, if `data/` and `portable.txt` sit next to the app.
pub fn portable_data_dir(base: &std::path::Path) -> Option<PathBuf> {
    let data = base.join("data");
    (data.is_dir() && base.join("portable.txt").exists()).then_some(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn override_wins_over_os_default() {
        let got = resolve_data_dir(
            Some("/tmp/tt-dev".into()),
            "/home/u/.local/share/Workflowice".into(),
        );
        assert_eq!(got, PathBuf::from("/tmp/tt-dev"));
    }

    #[test]
    fn empty_override_falls_back_to_os_default() {
        let got = resolve_data_dir(
            Some(PathBuf::new()),
            "/home/u/.local/share/Workflowice".into(),
        );
        assert_eq!(got, PathBuf::from("/home/u/.local/share/Workflowice"));
    }

    #[test]
    fn no_override_uses_os_default() {
        let got = resolve_data_dir(None, "/home/u/.local/share/Workflowice".into());
        assert_eq!(got, PathBuf::from("/home/u/.local/share/Workflowice"));
    }

    #[test]
    fn appimage_base_is_folder_of_the_appimage_file() {
        let b = portable_base(
            Some(PathBuf::from("/home/u/apps/TT.AppImage")),
            Some(PathBuf::from("/tmp/.mount_x/usr/bin/tt")),
        );
        assert_eq!(b, Some(PathBuf::from("/home/u/apps")));
    }

    #[test]
    fn without_appimage_base_is_exe_folder() {
        let b = portable_base(
            Some(PathBuf::new()),
            Some(PathBuf::from("/opt/tt/Workflowice.exe")),
        );
        assert_eq!(b, Some(PathBuf::from("/opt/tt")));
    }

    #[test]
    fn portable_needs_both_data_folder_and_marker() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(portable_data_dir(d.path()), None);
        std::fs::create_dir(d.path().join("data")).unwrap();
        assert_eq!(portable_data_dir(d.path()), None);
        std::fs::write(d.path().join("portable.txt"), "").unwrap();
        assert_eq!(portable_data_dir(d.path()), Some(d.path().join("data")));
    }
}
