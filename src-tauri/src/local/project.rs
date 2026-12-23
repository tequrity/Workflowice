//! Which project a channel's folder is, so that the own agent's conversations find the same project's channel on the
//! person's other computer: the git `origin` address without user names, passwords or `.git`, or, with no git
//! remote, the folder's name. Set by hand in the channel when the two differ (`store::local_messages`).

use std::{path::Path, time::Duration};

/// The project of a remote address: host and path, lower-case host, no scheme, user, password, port or `.git`.
/// `git@github.com:me/app.git`, `https://user:pw@github.com/me/app` and `ssh://git@github.com:22/me/app.git` are all
/// `github.com/me/app`.
pub fn from_remote(url: &str) -> Option<String> {
    let u = url.trim();
    if u.is_empty() {
        return None;
    }
    let (host, path) = if let Some((_, rest)) = u.split_once("://") {
        let (auth_host, path) = rest.split_once('/').unwrap_or((rest, ""));
        let host = auth_host.rsplit_once('@').map_or(auth_host, |(_, h)| h);
        (
            host.split(':').next().unwrap_or(host).to_string(),
            path.to_string(),
        )
    } else if let Some((left, path)) = u.split_once(':') {
        // scp style: user@host:path. A local path (no host part) is not a shared project.
        if left.contains('/') || left.len() < 2 {
            return None;
        }
        (
            left.rsplit_once('@').map_or(left, |(_, h)| h).to_string(),
            path.to_string(),
        )
    } else {
        return None;
    };
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path).trim_matches('/');
    if host.is_empty() || path.is_empty() {
        return None;
    }
    Some(format!("{}/{}", host.to_lowercase(), path))
}

/// The project of a folder with no git remote: its name.
pub fn from_folder(dir: &Path) -> String {
    let name = dir
        .file_name()
        .map(|n| n.to_string_lossy().trim().to_lowercase())
        .unwrap_or_default();
    format!("dir:{name}")
}

/// The project of a channel folder, found by itself.
pub fn auto(dir: &Path) -> String {
    crate::flow::git::git(
        dir,
        &["config", "--get", "remote.origin.url"],
        Duration::from_secs(5),
    )
    .ok()
    .and_then(|u| from_remote(&u))
    .unwrap_or_else(|| from_folder(dir))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_way_of_writing_one_remote_is_the_same_project() {
        for u in [
            "git@github.com:me/app.git",
            "https://github.com/me/app",
            "https://user:secret@GitHub.com/me/app.git/",
            "ssh://git@github.com:22/me/app.git",
        ] {
            assert_eq!(from_remote(u).as_deref(), Some("github.com/me/app"), "{u}");
        }
    }

    #[test]
    fn a_local_path_or_nothing_is_no_remote_project() {
        assert_eq!(from_remote(""), None);
        assert_eq!(from_remote("/srv/git/app.git"), None);
        assert_eq!(from_remote("C:/repos/app"), None);
    }

    #[test]
    fn a_folder_without_a_remote_is_known_by_its_name() {
        assert_eq!(
            from_folder(Path::new("/home/x/Projects/My App")),
            "dir:my app"
        );
    }
}
