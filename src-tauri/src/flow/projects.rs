//! The projects folder on the right side of Flow. Only the expanded folder's contents are read; the tree isn't watched.
//! All actions stay inside the root the user chose in the settings.
//!
//! A path is resolved once, and the folder it leads to is then opened from the root's own handle, one component at a
//! time and without following links. So a folder swapped for a link in between (an agent works in the same tree) can't
//! lead an action outside the root.

use crate::tr;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use cap_fs_ext::{DirExt, FollowSymlinks, OpenOptionsFollowExt};
use cap_std::fs::{Dir, OpenOptions};
use serde::Serialize;

use super::caller::Caller;
use crate::error::{AppError, AppResult};

/// Setting: the Flow projects folder.
pub const ROOT_SETTING: &str = "flowRoot";
/// What not to show: service and generated folders where the user has nothing to do.
pub const HIDDEN: &[&str] = &[".git", "node_modules", "target", "dist", "builds"];

/// Largest `.md` that opens in the editor.
pub const MAX_TEXT_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub name: String,
    pub path: String,
    pub dir: bool,
}

/// Name of a new folder or file: no path separators, not `.`/`..`, no characters forbidden on Windows.
pub fn check_name(name: &str) -> AppResult<&str> {
    let n = name.trim();
    let bad = n.is_empty()
        || n == "."
        || n == ".."
        || n.len() > 200
        || n.chars().any(|c| {
            matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control()
        });
    if bad {
        return Err(AppError::Invalid(tr!(BadName, name = name)));
    }
    Ok(n)
}

/// `.git` under any of the names a file system may know it by: another case, the dots and spaces Windows drops, its
/// short name, an NTFS stream of it.
fn is_git(name: &std::ffi::OsStr) -> bool {
    let n = name.to_string_lossy().to_lowercase();
    let n = n
        .split(':')
        .next()
        .unwrap_or("")
        .trim_end_matches(['.', ' ']);
    n == ".git" || n == "git~1"
}

fn outside() -> AppError {
    AppError::Invalid(tr!(PathOutsideProjects))
}

/// A place inside the root.
struct Place {
    /// The path as the client gave it, made absolute.
    full: PathBuf,
    /// The same relative to the root, with links resolved.
    rel: PathBuf,
}

impl Place {
    fn split(rel: &Path) -> Option<(&Path, &std::ffi::OsStr)> {
        Some((rel.parent()?, rel.file_name()?))
    }
}

/// The projects folder, opened for one client. A remote one can't reach anything under a `.git` folder: whoever writes
/// there makes git run programs.
pub struct Projects {
    /// The root as set by the user, and without links.
    given: PathBuf,
    root: PathBuf,
    dir: Dir,
    caller: Caller,
}

impl Projects {
    pub fn open(root: &Path, caller: Caller) -> AppResult<Self> {
        let missing = |_| AppError::NotFound(tr!(WhatProjectsDir, path = root.display()));
        let real = root.canonicalize().map_err(missing)?;
        Ok(Self {
            dir: Dir::open_ambient_dir(&real, cap_std::ambient_authority()).map_err(missing)?,
            given: root.to_path_buf(),
            root: real,
            caller,
        })
    }

    /// The real path of something inside the root, existing or not. For reading by another program (git), which takes
    /// only paths.
    pub fn confine(&self, path: &Path) -> AppResult<PathBuf> {
        Ok(self.root.join(self.place(path)?.rel))
    }

    /// No `..` and no escaping the root through links.
    fn place(&self, path: &Path) -> AppResult<Place> {
        if path.components().any(|c| matches!(c, Component::ParentDir)) {
            return Err(outside());
        }
        let full = if path.is_absolute() {
            path.to_path_buf()
        } else {
            self.root.join(path)
        };
        // The file itself may not exist yet (new folder): resolve the nearest existing ancestor.
        let mut probe = full.as_path();
        let real = loop {
            match probe.canonicalize() {
                Ok(p) => break p,
                Err(_) => probe = probe.parent().ok_or_else(outside)?,
            }
        };
        let mut rel = real
            .strip_prefix(&self.root)
            .map_err(|_| outside())?
            .to_path_buf();
        rel.extend(full.strip_prefix(probe).unwrap_or(Path::new("")));
        if self.caller == Caller::Remote {
            let asked = [&self.given, &self.root]
                .into_iter()
                .find_map(|r| full.strip_prefix(r).ok())
                .unwrap_or(&full);
            self.not_git(asked)?;
            self.not_git(&rel)?;
        }
        Ok(Place { full, rel })
    }

    fn not_git(&self, path: &Path) -> AppResult<()> {
        if self.caller == Caller::Remote && path.iter().any(is_git) {
            return Err(AppError::Invalid(tr!(PathInsideGit)));
        }
        Ok(())
    }

    /// The name for something new.
    fn new_name<'a>(&self, name: &'a str) -> AppResult<&'a str> {
        let n = check_name(name)?;
        self.not_git(Path::new(n))?;
        Ok(n)
    }

    /// Open a folder from the root's handle. `rel` has no links, so one met on the way was put there just now.
    fn walk(&self, rel: &Path) -> AppResult<Dir> {
        let mut dir = self.dir.try_clone()?;
        for c in rel.iter() {
            dir = dir.open_dir_nofollow(c).map_err(|e| {
                match dir.symlink_metadata(c).is_ok_and(|m| m.is_symlink()) {
                    true => outside(),
                    false => e.into(),
                }
            })?;
        }
        Ok(dir)
    }

    /// An entry itself (a link stays a link): the folder it is in and its name there. `None`: the root.
    fn entry(&self, path: &Path) -> AppResult<Option<(PathBuf, Dir, std::ffi::OsString)>> {
        let place = self.place(path)?;
        if place.rel.as_os_str().is_empty() {
            return Ok(None);
        }
        let (Some(parent), Some(name)) = (place.full.parent(), place.full.file_name()) else {
            return Err(outside());
        };
        let dir = self.walk(&self.place(parent)?.rel)?;
        Ok(Some((place.full.clone(), dir, name.to_os_string())))
    }

    pub fn list(&self, dir: &Path) -> AppResult<Vec<Entry>> {
        let place = self.place(dir)?;
        let mut out: Vec<Entry> = self
            .walk(&place.rel)?
            .entries()?
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                if HIDDEN.contains(&name.as_str()) {
                    return None;
                }
                let path = place.full.join(e.file_name());
                // A symlink to a folder is shown as a folder (metadata follows the link).
                let dir = match e.file_type() {
                    Ok(t) if !t.is_symlink() => t.is_dir(),
                    _ => std::fs::metadata(&path).is_ok_and(|m| m.is_dir()),
                };
                Some(Entry {
                    path: path.to_string_lossy().into_owned(),
                    name,
                    dir,
                })
            })
            .collect();
        out.sort_by(|a, b| {
            b.dir
                .cmp(&a.dir)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        Ok(out)
    }

    pub fn mkdir(&self, parent: &Path, name: &str) -> AppResult<Entry> {
        let place = self.place(parent)?;
        let name = self.new_name(name)?;
        let path = place.full.join(name);
        self.walk(&place.rel)?
            .create_dir(name)
            .map_err(|e| exists(e, path.display()))?;
        Ok(Entry {
            name: name.into(),
            path: path.to_string_lossy().into_owned(),
            dir: true,
        })
    }

    /// New `.md` with a heading (the extension is added if it wasn't typed).
    pub fn new_md(&self, parent: &Path, name: &str) -> AppResult<Entry> {
        let n = self.new_name(name)?;
        let file = if n.to_lowercase().ends_with(".md") {
            n.to_string()
        } else {
            format!("{n}.md")
        };
        let place = self.place(parent)?;
        // Only a new file (O_EXCL): a link with that name, even a dangling one, won't pass; otherwise the write would go
        // wherever it points, outside the projects folder.
        let mut f = self
            .walk(&place.rel)?
            .open_with(&file, OpenOptions::new().write(true).create_new(true))
            .map_err(|e| exists(e, &file))?;
        let title = file.strip_suffix(".md").unwrap_or(&file);
        f.write_all(format!("# {title}\n").as_bytes())?;
        Ok(Entry {
            path: place.full.join(&file).to_string_lossy().into_owned(),
            name: file,
            dir: false,
        })
    }

    pub fn rename(&self, path: &Path, name: &str) -> AppResult<Entry> {
        let Some((from, dir, old)) = self.entry(path)? else {
            return Err(AppError::Invalid(tr!(ProjectsRootRename)));
        };
        dir.symlink_metadata(&old)?;
        let n = self.new_name(name)?;
        if old != n && dir.symlink_metadata(n).is_ok() {
            return Err(AppError::Conflict(tr!(AlreadyExists, name = n)));
        }
        dir.rename(&old, &dir, n)?;
        let to = from.with_file_name(n);
        Ok(Entry {
            name: n.into(),
            dir: to.is_dir(),
            path: to.to_string_lossy().into_owned(),
        })
    }

    /// To the system trash (not permanently).
    pub fn trash(&self, path: &Path) -> AppResult<()> {
        let Some((full, dir, name)) = self.entry(path)? else {
            return Err(AppError::Invalid(tr!(ProjectsRootDelete)));
        };
        dir.symlink_metadata(&name)?;
        // The system's trash takes only a path: make sure it still leads to the folder just opened.
        #[cfg(unix)]
        {
            use cap_std::fs::MetadataExt as _;
            use std::os::unix::fs::MetadataExt as _;
            let (opened, now) = (
                dir.dir_metadata()?,
                std::fs::metadata(full.parent().unwrap_or(&full))?,
            );
            if (opened.dev(), opened.ino()) != (now.dev(), now.ino()) {
                return Err(outside());
            }
        }
        trash::delete(&full).map_err(|e| AppError::Other(tr!(TrashFailed, e = e)))
    }

    pub fn read_text(&self, path: &Path) -> AppResult<String> {
        let place = self.place(path)?;
        let (parent, name) = Place::split(&place.rel).ok_or_else(not_text)?;
        let dir = self.walk(parent)?;
        // Not a pipe or a device: opening one could wait forever.
        if !dir.symlink_metadata(name)?.is_file() {
            return Err(not_text());
        }
        let f = dir.open_with(
            name,
            OpenOptions::new().read(true).follow(FollowSymlinks::No),
        )?;
        let mut bytes = Vec::new();
        f.take(MAX_TEXT_BYTES + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_TEXT_BYTES {
            return Err(AppError::Invalid(tr!(FileTooBigForEditor)));
        }
        String::from_utf8(bytes).map_err(|_| not_text())
    }

    /// Write via a temporary file next to it: on failure the old contents stay intact.
    pub fn write_text(&self, path: &Path, content: &str) -> AppResult<()> {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let place = self.place(path)?;
        let missing = || AppError::NotFound(tr!(WhatFilePath, path = place.full.display()));
        let (parent, name) = Place::split(&place.rel).ok_or_else(missing)?;
        let dir = self.walk(parent).map_err(|e| match e {
            AppError::Io(_) => missing(),
            e => e,
        })?;
        if !dir.symlink_metadata(name).is_ok_and(|m| m.is_file()) {
            return Err(missing());
        }
        let tmp = format!(
            ".{}.{}-{}.wf-tmp",
            name.to_string_lossy(),
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        );
        let written = (|| {
            let mut f = dir.open_with(&tmp, OpenOptions::new().write(true).create_new(true))?;
            f.write_all(content.as_bytes())?;
            f.sync_all()?;
            drop(f);
            dir.rename(&tmp, &dir, name)
        })();
        if written.is_err() {
            let _ = dir.remove_file(&tmp);
        }
        Ok(written?)
    }
}

fn not_text() -> AppError {
    AppError::Invalid(tr!(FileNotText))
}

fn exists(e: std::io::Error, name: impl std::fmt::Display) -> AppError {
    match e.kind() {
        std::io::ErrorKind::AlreadyExists => AppError::Conflict(tr!(AlreadyExists, name = name)),
        _ => e.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The app's own window: the actions as they were before remote clients.
    fn open(root: &Path) -> Projects {
        Projects::open(root, Caller::Local).unwrap()
    }
    fn list(root: &Path, dir: &Path) -> AppResult<Vec<Entry>> {
        open(root).list(dir)
    }
    fn mkdir(root: &Path, parent: &Path, name: &str) -> AppResult<Entry> {
        open(root).mkdir(parent, name)
    }
    fn new_md(root: &Path, parent: &Path, name: &str) -> AppResult<Entry> {
        open(root).new_md(parent, name)
    }
    fn rename(root: &Path, path: &Path, name: &str) -> AppResult<Entry> {
        open(root).rename(path, name)
    }
    fn trash(root: &Path, path: &Path) -> AppResult<()> {
        open(root).trash(path)
    }
    fn read_text(root: &Path, path: &Path) -> AppResult<String> {
        open(root).read_text(path)
    }
    fn write_text(root: &Path, path: &Path, content: &str) -> AppResult<()> {
        open(root).write_text(path, content)
    }

    #[cfg(unix)]
    #[test]
    fn a_new_note_never_writes_through_a_dangling_link_outside_the_folder() {
        let d = root();
        let outside = tempfile::tempdir().unwrap();
        let target = outside.path().join("чуже.md");
        std::os::unix::fs::symlink(&target, d.path().join("x.md")).unwrap();
        assert!(matches!(
            new_md(d.path(), d.path(), "x"),
            Err(AppError::Conflict(_))
        ));
        assert!(!target.exists(), "nothing created outside the folder");
        // A regular new file works as before.
        assert!(new_md(d.path(), d.path(), "план").is_ok());
        assert!(matches!(
            new_md(d.path(), d.path(), "план"),
            Err(AppError::Conflict(_))
        ));
    }

    fn root() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        for p in [
            "Workflowice/src",
            "Workflowice/node_modules/x",
            "Workflowice/.git",
            "Workflowice/target",
            "alpha",
            "Beta",
        ] {
            std::fs::create_dir_all(d.path().join(p)).unwrap();
        }
        std::fs::write(d.path().join("Workflowice/README.md"), "# R").unwrap();
        std::fs::write(d.path().join("Workflowice/.env"), "X=1").unwrap();
        d
    }

    #[test]
    fn listing_hides_generated_folders_and_puts_folders_first() {
        let d = root();
        let names: Vec<String> = list(d.path(), &d.path().join("Workflowice"))
            .unwrap()
            .into_iter()
            .map(|e| e.name)
            .collect();
        assert_eq!(names, vec!["src", ".env", "README.md"]);
        let top: Vec<String> = list(d.path(), d.path())
            .unwrap()
            .into_iter()
            .map(|e| e.name)
            .collect();
        assert_eq!(
            top,
            vec!["alpha", "Beta", "Workflowice"],
            "case-insensitive"
        );
    }

    #[test]
    fn nothing_outside_the_root_is_reachable() {
        let d = root();
        let other = tempfile::tempdir().unwrap();
        assert!(matches!(
            list(d.path(), &d.path().join("../")),
            Err(AppError::Invalid(_))
        ));
        assert!(matches!(
            list(d.path(), other.path()),
            Err(AppError::Invalid(_))
        ));
        assert!(matches!(
            read_text(d.path(), &d.path().join("alpha/../../etc/passwd")),
            Err(AppError::Invalid(_))
        ));
        assert!(matches!(
            mkdir(d.path(), d.path(), "a/b"),
            Err(AppError::Invalid(_))
        ));
        assert!(matches!(
            mkdir(d.path(), d.path(), ".."),
            Err(AppError::Invalid(_))
        ));
        assert!(matches!(
            trash(d.path(), d.path()),
            Err(AppError::Invalid(_))
        ));
        assert!(matches!(
            rename(d.path(), d.path(), "x"),
            Err(AppError::Invalid(_))
        ));
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(other.path(), d.path().join("link")).unwrap();
            assert!(
                matches!(
                    list(d.path(), &d.path().join("link")),
                    Err(AppError::Invalid(_))
                ),
                "link outside the root"
            );
        }
    }

    #[test]
    fn create_rename_edit_markdown() {
        let d = root();
        let f = mkdir(d.path(), &d.path().join("alpha"), " Нотатки ").unwrap();
        assert!(f.dir && f.name == "Нотатки");
        assert!(matches!(
            mkdir(d.path(), &d.path().join("alpha"), "Нотатки"),
            Err(AppError::Conflict(_))
        ));
        let md = new_md(d.path(), Path::new(&f.path), "План").unwrap();
        assert_eq!(md.name, "План.md");
        assert_eq!(
            read_text(d.path(), Path::new(&md.path)).unwrap(),
            "# План\n"
        );
        assert_eq!(
            new_md(d.path(), Path::new(&f.path), "Ідеї.md")
                .unwrap()
                .name,
            "Ідеї.md"
        );
        write_text(d.path(), Path::new(&md.path), "# План\n\n- [ ] крок").unwrap();
        let r = rename(d.path(), Path::new(&md.path), "План на грудень.md").unwrap();
        assert_eq!(
            read_text(d.path(), Path::new(&r.path)).unwrap(),
            "# План\n\n- [ ] крок"
        );
        assert!(!Path::new(&md.path).exists());
        assert!(
            matches!(
                write_text(d.path(), Path::new(&md.path), "x"),
                Err(AppError::NotFound(_))
            ),
            "writing doesn't create files"
        );
    }

    #[test]
    fn binary_and_huge_files_are_not_opened_as_text() {
        let d = root();
        let p = d.path().join("alpha/img.md");
        std::fs::write(&p, [0xff, 0xfe, 0x00]).unwrap();
        assert!(matches!(read_text(d.path(), &p), Err(AppError::Invalid(_))));
    }

    #[test]
    fn a_file_over_the_limit_is_refused() {
        let d = root();
        let p = d.path().join("alpha/big.md");
        std::fs::write(&p, vec![b'x'; MAX_TEXT_BYTES as usize + 1]).unwrap();
        assert!(matches!(read_text(d.path(), &p), Err(AppError::Invalid(_))));
        std::fs::write(&p, vec![b'x'; MAX_TEXT_BYTES as usize]).unwrap();
        assert!(read_text(d.path(), &p).is_ok());
    }

    #[test]
    fn a_missing_root_is_reported() {
        let d = tempfile::tempdir().unwrap();
        assert!(matches!(
            Projects::open(&d.path().join("none"), Caller::Local),
            Err(AppError::NotFound(_))
        ));
    }

    #[test]
    fn paths_relative_to_the_root_work_too() {
        let d = root();
        let p = open(d.path());
        assert_eq!(
            p.read_text(Path::new("Workflowice/README.md")).unwrap(),
            "# R"
        );
        assert_eq!(p.list(Path::new("")).unwrap().len(), 3);
    }

    /// Links inside the root work as before, absolute ones too; the ones leading out are refused for every action.
    #[cfg(unix)]
    #[test]
    fn links_inside_the_root_are_followed_and_links_out_of_it_are_refused() {
        use std::os::unix::fs::symlink;
        let d = root();
        let at = |p: &str| d.path().join(p);
        symlink(at("Workflowice"), at("abs")).unwrap();
        symlink("../Workflowice/README.md", at("alpha/rel.md")).unwrap();
        assert_eq!(list(d.path(), &at("abs")).unwrap().len(), 3);
        assert_eq!(read_text(d.path(), &at("abs/README.md")).unwrap(), "# R");
        write_text(d.path(), &at("alpha/rel.md"), "# нове").unwrap();
        assert_eq!(
            std::fs::read_to_string(at("Workflowice/README.md")).unwrap(),
            "# нове"
        );
        // Renaming a link renames the link.
        rename(d.path(), &at("abs"), "link").unwrap();
        assert!(at("link").is_symlink() && at("Workflowice").is_dir());

        let out = tempfile::tempdir().unwrap();
        std::fs::write(out.path().join("secret.md"), "s").unwrap();
        symlink(out.path(), at("out")).unwrap();
        symlink(out.path().join("secret.md"), at("alpha/s.md")).unwrap();
        let refused = |r: AppResult<()>| assert!(matches!(r, Err(AppError::Invalid(_))), "{r:?}");
        let p = open(d.path());
        refused(p.list(&at("out")).map(|_| ()));
        refused(p.mkdir(&at("out"), "x").map(|_| ()));
        refused(p.new_md(&at("out"), "x").map(|_| ()));
        for f in ["out/secret.md", "alpha/s.md"] {
            refused(p.read_text(&at(f)).map(|_| ()));
            refused(p.write_text(&at(f), "x"));
            refused(p.rename(&at(f), "y").map(|_| ()));
            refused(p.trash(&at(f)));
        }
        assert_eq!(
            std::fs::read_to_string(out.path().join("secret.md")).unwrap(),
            "s"
        );
        assert_eq!(std::fs::read_dir(out.path()).unwrap().count(), 1);
    }

    /// The race itself: the path was resolved while it was a plain folder, and by the time it is opened a link to
    /// somewhere else stands there.
    #[cfg(unix)]
    #[test]
    fn a_folder_swapped_for_a_link_after_the_check_is_not_followed() {
        use std::os::unix::fs::symlink;
        let d = root();
        let out = tempfile::tempdir().unwrap();
        std::fs::create_dir(out.path().join("src")).unwrap();
        let p = open(d.path());
        let place = p.place(&d.path().join("Workflowice/src")).unwrap();
        std::fs::rename(d.path().join("Workflowice"), d.path().join("moved")).unwrap();
        symlink(out.path(), d.path().join("Workflowice")).unwrap();
        assert!(matches!(p.walk(&place.rel), Err(AppError::Invalid(_))));
        // Even a link that stays inside the root: it could lead a remote client into `.git`.
        std::fs::remove_file(d.path().join("Workflowice")).unwrap();
        symlink("moved", d.path().join("Workflowice")).unwrap();
        assert!(matches!(p.walk(&place.rel), Err(AppError::Invalid(_))));
    }

    /// The same under load: a folder keeps turning into a link and back while files are written and read through it.
    #[cfg(target_os = "linux")]
    #[test]
    fn nothing_leaks_while_a_folder_keeps_turning_into_a_link() {
        use std::os::unix::fs::symlink;
        use std::sync::atomic::AtomicBool;
        let d = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        std::fs::create_dir(d.path().join("p")).unwrap();
        std::fs::write(d.path().join("p/a.md"), "inside").unwrap();
        std::fs::write(out.path().join("a.md"), "outside").unwrap();
        let stop = AtomicBool::new(false);
        std::thread::scope(|s| {
            s.spawn(|| {
                let (dir, link, tmp) = (d.path().join("p"), d.path().join("l"), d.path().join("t"));
                while !stop.load(Ordering::Relaxed) {
                    symlink(out.path(), &link).unwrap();
                    std::fs::rename(&dir, &tmp).unwrap();
                    std::fs::rename(&link, &dir).unwrap();
                    std::fs::remove_file(&dir).unwrap();
                    std::fs::rename(&tmp, &dir).unwrap();
                }
            });
            let p = open(d.path());
            let f = d.path().join("p/a.md");
            for i in 0..3000 {
                if let Ok(t) = p.read_text(&f) {
                    assert_ne!(t, "outside");
                }
                let _ = p.write_text(&f, "inside");
                let _ = p.new_md(&d.path().join("p"), &format!("n{i}"));
            }
            stop.store(true, Ordering::Relaxed);
        });
        assert_eq!(
            std::fs::read_to_string(out.path().join("a.md")).unwrap(),
            "outside"
        );
        assert_eq!(std::fs::read_dir(out.path()).unwrap().count(), 1);
    }

    #[test]
    fn a_remote_client_cannot_reach_git_folders() {
        let d = root();
        let at = |p: &str| d.path().join(p);
        std::fs::create_dir_all(at("Workflowice/.git/hooks")).unwrap();
        std::fs::write(at("Workflowice/.git/config"), "[core]").unwrap();
        let p = Projects::open(d.path(), Caller::Remote).unwrap();
        let refused = |r: AppResult<()>| assert!(matches!(r, Err(AppError::Invalid(_))), "{r:?}");
        for path in [
            at("Workflowice/.git"),
            at("Workflowice/.git/hooks"),
            at("Workflowice/.GIT/hooks"),
            PathBuf::from("Workflowice/.git/hooks"),
        ] {
            refused(p.list(&path).map(|_| ()));
            refused(p.mkdir(&path, "x").map(|_| ()));
            refused(p.new_md(&path, "x").map(|_| ()));
            refused(p.confine(&path).map(|_| ()));
        }
        for f in ["Workflowice/.git/config", "Workflowice/.git"] {
            refused(p.read_text(&at(f)).map(|_| ()));
            refused(p.write_text(&at(f), "x"));
            refused(p.rename(&at(f), "x").map(|_| ()));
            refused(p.trash(&at(f)));
        }
        // Nor make one.
        for name in [".git", ".GIT", ".git.", "git~1"] {
            refused(p.mkdir(&at("alpha"), name).map(|_| ()));
            refused(p.rename(&at("Beta"), name).map(|_| ()));
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(at("Workflowice/.git"), at("alpha/g")).unwrap();
            refused(p.list(&at("alpha/g")).map(|_| ()));
            refused(p.read_text(&at("alpha/g/config")).map(|_| ()));
        }
        // Everything else is open, and names that only look similar too.
        assert_eq!(p.read_text(&at("Workflowice/README.md")).unwrap(), "# R");
        assert!(p.mkdir(&at("alpha"), ".github").is_ok());
        // The person at the computer isn't limited.
        assert!(read_text(d.path(), &at("Workflowice/.git/config")).is_ok());
    }
}
