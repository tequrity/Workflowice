//! The projects folder on the right side of Flow. Only the expanded folder's contents are read; the tree isn't watched.
//! All actions stay inside the root the user chose in the settings.

use crate::tr;
use std::path::{Component, Path, PathBuf};

use serde::Serialize;

use crate::error::{AppError, AppResult};

/// What not to show: service and generated folders where the user has nothing to do.
/// Setting: the Flow projects folder.
pub const ROOT_SETTING: &str = "flowRoot";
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

/// A path inside the root (no `..` and no escaping the root through symlinks).
pub fn inside(root: &Path, path: &Path) -> AppResult<PathBuf> {
    let outside = || AppError::Invalid(tr!(PathOutsideProjects));
    if path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(outside());
    }
    let root = root
        .canonicalize()
        .map_err(|_| AppError::NotFound(tr!(WhatProjectsDir, path = root.display())))?;
    let full = if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.join(path)
    };
    // The file itself may not exist yet (new folder): check the nearest existing ancestor.
    let mut probe = full.as_path();
    let real = loop {
        match probe.canonicalize() {
            Ok(p) => break p,
            Err(_) => probe = probe.parent().ok_or_else(outside)?,
        }
    };
    if !real.starts_with(&root) {
        return Err(outside());
    }
    Ok(full)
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

pub fn list(root: &Path, dir: &Path) -> AppResult<Vec<Entry>> {
    let dir = inside(root, dir)?;
    let mut out: Vec<Entry> = std::fs::read_dir(&dir)?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if HIDDEN.contains(&name.as_str()) {
                return None;
            }
            // A symlink to a folder is shown as a folder (metadata follows the link).
            let is_dir = std::fs::metadata(e.path())
                .map(|m| m.is_dir())
                .unwrap_or(false);
            Some(Entry {
                path: e.path().to_string_lossy().into_owned(),
                name,
                dir: is_dir,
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

pub fn mkdir(root: &Path, parent: &Path, name: &str) -> AppResult<Entry> {
    let p = inside(root, parent)?.join(check_name(name)?);
    if p.exists() {
        return Err(AppError::Conflict(tr!(AlreadyExists, name = p.display())));
    }
    std::fs::create_dir(&p)?;
    Ok(Entry {
        name: check_name(name)?.into(),
        path: p.to_string_lossy().into_owned(),
        dir: true,
    })
}

/// New `.md` with a heading (the extension is added if it wasn't typed).
pub fn new_md(root: &Path, parent: &Path, name: &str) -> AppResult<Entry> {
    let n = check_name(name)?;
    let file = if n.to_lowercase().ends_with(".md") {
        n.to_string()
    } else {
        format!("{n}.md")
    };
    let p = inside(root, parent)?.join(&file);
    // Only a new file (O_EXCL): a link with that name, even a dangling one, won't pass; otherwise the write would go
    // wherever it points, outside the projects folder.
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&p)
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::AlreadyExists => {
                AppError::Conflict(tr!(AlreadyExists, name = file))
            }
            _ => e.into(),
        })?;
    let title = file.strip_suffix(".md").unwrap_or(&file);
    std::io::Write::write_all(&mut f, format!("# {title}\n").as_bytes())?;
    Ok(Entry {
        name: file,
        path: p.to_string_lossy().into_owned(),
        dir: false,
    })
}

pub fn rename(root: &Path, path: &Path, name: &str) -> AppResult<Entry> {
    let from = inside(root, path)?;
    // Both sides canonical: on Windows the canonical form has a `\\?\` prefix and never equals the path as given.
    if from.canonicalize()? == root.canonicalize()? {
        return Err(AppError::Invalid(tr!(ProjectsRootRename)));
    }
    let n = check_name(name)?;
    let to = from
        .parent()
        .ok_or_else(|| AppError::Invalid(tr!(NoParentDir)))?
        .join(n);
    if to.exists() && to != from {
        return Err(AppError::Conflict(tr!(AlreadyExists, name = n)));
    }
    std::fs::rename(&from, &to)?;
    Ok(Entry {
        name: n.into(),
        path: to.to_string_lossy().into_owned(),
        dir: to.is_dir(),
    })
}

/// To the system trash (not permanently).
pub fn trash(root: &Path, path: &Path) -> AppResult<()> {
    let p = inside(root, path)?;
    if p.canonicalize()? == root.canonicalize()? {
        return Err(AppError::Invalid(tr!(ProjectsRootDelete)));
    }
    #[cfg(desktop)]
    return trash::delete(&p).map_err(|e| AppError::Other(tr!(TrashFailed, e = e)));
    // Flow and the projects folder exist only on desktop.
    #[cfg(mobile)]
    return Err(AppError::Invalid(tr!(NoTrashOnPhone, path = p.display())));
}

pub fn read_text(root: &Path, path: &Path) -> AppResult<String> {
    let p = inside(root, path)?;
    if std::fs::metadata(&p)?.len() > MAX_TEXT_BYTES {
        return Err(AppError::Invalid(tr!(FileTooBigForEditor)));
    }
    let bytes = std::fs::read(&p)?;
    String::from_utf8(bytes).map_err(|_| AppError::Invalid(tr!(FileNotText)))
}

/// Write via a temporary file next to it: on failure the old contents stay intact.
pub fn write_text(root: &Path, path: &Path, content: &str) -> AppResult<()> {
    let p = inside(root, path)?;
    if !p.is_file() {
        return Err(AppError::NotFound(tr!(WhatFilePath, path = p.display())));
    }
    crate::fsutil::write_atomic(&p, content.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
