//! Files pasted or dropped into a Flow channel: the agent gets a path, so the file is kept in the channel's own folder
//! under the app's cache (`<cache>/flow-files/<profile>/<channel>/`, readable by the account only) and removed a week
//! later. Any kind of file; only the size is limited.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Larger files are refused (a pasted file is read into memory on its way here).
pub const MAX_BYTES: usize = 512 * 1024 * 1024;
/// How long a pasted file is kept.
pub const KEEP: Duration = Duration::from_secs(7 * 86_400);

/// The channel's folder (created, owner-only).
pub fn dir(cache: &Path, profile: &str, channel: i64) -> std::io::Result<PathBuf> {
    let d = cache
        .join("flow-files")
        .join(crate::flow::transcripts::safe(profile))
        .join(channel.to_string());
    std::fs::create_dir_all(&d)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for p in [cache.join("flow-files"), d.clone()] {
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o700))?;
        }
    }
    Ok(d)
}

/// A file name that is safe on every system and doesn't hide where it came from: the given name without folders and
/// forbidden characters; `pasted` if nothing is left.
fn clean_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("");
    let s = crate::flow::transcripts::safe(base);
    let s = s.trim_start_matches(['.', '_']).trim().to_string();
    if s.is_empty() {
        "pasted".into()
    } else {
        s.chars().take(120).collect()
    }
}

/// Saves a file into the folder under a name no other file there has (`shot.png`, `shot (2).png`…). Returns its path.
pub fn save(dir: &Path, name: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
    let name = clean_name(name);
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
        _ => (name.clone(), String::new()),
    };
    let mut p = dir.join(&name);
    let mut n = 2;
    while p.exists() {
        p = dir.join(format!("{stem} ({n}){ext}"));
        n += 1;
    }
    std::fs::write(&p, bytes)?;
    Ok(p)
}

/// Removes files older than [`KEEP`] from every channel folder, and folders left empty. Errors are skipped: a file in
/// use stays until the next time.
pub fn prune(cache: &Path, now: SystemTime) {
    let root = cache.join("flow-files");
    let Ok(profiles) = std::fs::read_dir(&root) else {
        return;
    };
    for p in profiles.flatten() {
        let Ok(channels) = std::fs::read_dir(p.path()) else {
            continue;
        };
        for c in channels.flatten() {
            let d = c.path();
            prune_dir(&d, now);
            let _ = std::fs::remove_dir(&d); // only if empty
        }
        let _ = std::fs::remove_dir(p.path());
    }
}

fn prune_dir(d: &Path, now: SystemTime) {
    let Ok(rd) = std::fs::read_dir(d) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| now.duration_since(t).ok())
            .is_some_and(|age| age > KEEP);
        if p.is_dir() {
            prune_dir(&p, now);
            let _ = std::fs::remove_dir(&p);
        } else if old {
            let _ = std::fs::remove_file(&p);
        }
    }
}

/// A path as the agent's prompt takes it: in quotes if it has spaces or quotes (a dropped file ends up as one word).
pub fn quoted(p: &Path) -> String {
    let s = p.to_string_lossy();
    if s.contains([' ', '\'', '"', '(', ')', '&', ';']) {
        format!("\"{}\"", s.replace('"', "\\\""))
    } else {
        s.into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pasted_file_keeps_its_name_without_folders_and_never_overwrites() {
        let d = tempfile::tempdir().unwrap();
        let a = save(d.path(), "../../etc/shot.png", b"1").unwrap();
        let b = save(d.path(), "shot.png", b"2").unwrap();
        assert_eq!(a, d.path().join("shot.png"));
        assert_eq!(b, d.path().join("shot (2).png"));
        assert_eq!(std::fs::read(&a).unwrap(), b"1");
        assert_eq!(
            save(d.path(), ".hidden", b"x").unwrap(),
            d.path().join("hidden")
        );
        assert_eq!(save(d.path(), "", b"x").unwrap(), d.path().join("pasted"));
    }

    #[test]
    fn old_pasted_files_are_removed_and_fresh_ones_kept() {
        let cache = tempfile::tempdir().unwrap();
        let d = dir(cache.path(), "p", 3).unwrap();
        let f = save(&d, "a.html", b"<p>").unwrap();
        prune(cache.path(), SystemTime::now());
        assert!(f.is_file());
        prune(
            cache.path(),
            SystemTime::now() + KEEP + Duration::from_secs(60),
        );
        assert!(!f.exists() && !d.exists());
    }

    #[cfg(unix)]
    #[test]
    fn the_folder_is_the_accounts_only() {
        use std::os::unix::fs::PermissionsExt;
        let cache = tempfile::tempdir().unwrap();
        let d = dir(cache.path(), "p", 1).unwrap();
        assert_eq!(
            std::fs::metadata(d).unwrap().permissions().mode() & 0o777,
            0o700
        );
    }

    #[test]
    fn paths_with_spaces_are_quoted() {
        assert_eq!(quoted(Path::new("/a/b.png")), "/a/b.png");
        assert_eq!(quoted(Path::new("/a/my shot.png")), "\"/a/my shot.png\"");
    }
}
