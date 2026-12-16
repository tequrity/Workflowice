//! File helpers: atomic writes and folder copying.

use std::fs;
use std::io::Write;
use std::path::Path;

use crate::error::AppResult;

/// Writes a file via a temporary file next to it and a rename, so it holds either the old content or the new, never a
/// part.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> AppResult<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    write_atomic_in_place(path, bytes)
}

/// The same, but the folder must already exist (it isn't created, e.g. in place of a detached disk).
pub fn write_atomic_in_place(path: &Path, bytes: &[u8]) -> AppResult<()> {
    write_via_temp(path, bytes, &mut fs::File::options())
}

/// Creates a folder that only its owner can enter (0700 on Unix); an existing one gets the same permissions.
pub fn private_dir(dir: &Path) -> AppResult<()> {
    let mut b = fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
    b.create(dir)?;
    #[cfg(unix)]
    fs::set_permissions(dir, std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
    Ok(())
}

/// An atomic write that only the owner can read (0600 on Unix) from the moment the file appears.
pub fn write_private(path: &Path, bytes: &[u8]) -> AppResult<()> {
    let mut opt = fs::File::options();
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut opt, 0o600);
    write_via_temp(path, bytes, &mut opt)
}

fn write_via_temp(path: &Path, bytes: &[u8], opt: &mut fs::OpenOptions) -> AppResult<()> {
    // The temporary name is unique per write: a `<name>.tmp` next to it could be someone else's file (notes folder,
    // "Save as…"), and two threads writing the same file must not share a temporary.
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = path.with_file_name(format!(".{name}.{}-{n}.wf-tmp", std::process::id()));
    let result = (|| -> AppResult<()> {
        let mut f = opt.write(true).create(true).truncate(true).open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        fs::rename(&tmp, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// Recursive copy; returns the number of files copied.
pub fn copy_dir(from: &Path, to: &Path) -> AppResult<usize> {
    fs::create_dir_all(to)?;
    let mut n = 0;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            n += copy_dir(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), &target)?;
            n += 1;
        }
    }
    Ok(n)
}

pub fn count_files(dir: &Path) -> AppResult<usize> {
    let mut n = 0;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            n += count_files(&entry.path())?;
        } else {
            n += 1;
        }
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_atomic_replaces_content_and_leaves_no_tmp() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("a.json");
        write_atomic(&p, b"one").unwrap();
        write_atomic(&p, b"two").unwrap();
        assert_eq!(fs::read(&p).unwrap(), b"two");
        assert!(!d.path().join("a.tmp").exists());
    }

    #[test]
    fn copy_dir_copies_nested_files() {
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("src");
        fs::create_dir_all(src.join("files")).unwrap();
        fs::write(src.join("db"), b"x").unwrap();
        fs::write(src.join("files/1.bin"), b"y").unwrap();
        assert_eq!(copy_dir(&src, &d.path().join("dst")).unwrap(), 2);
        assert_eq!(count_files(&d.path().join("dst")).unwrap(), 2);
    }
}

#[cfg(test)]
mod atomic_tests {
    use super::*;

    #[test]
    fn atomic_write_leaves_a_neighbouring_tmp_file_alone_and_no_leftovers() {
        let d = tempfile::tempdir().unwrap();
        let note = d.path().join("план.md");
        fs::write(d.path().join("план.tmp"), "чужий файл").unwrap();
        write_atomic(&note, b"new").unwrap();
        write_atomic(&note, b"newer").unwrap();
        assert_eq!(fs::read_to_string(&note).unwrap(), "newer");
        assert_eq!(
            fs::read_to_string(d.path().join("план.tmp")).unwrap(),
            "чужий файл"
        );
        let names: Vec<_> = fs::read_dir(d.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names.len(), 2, "no temporary files left behind: {names:?}");
    }

    #[test]
    fn concurrent_atomic_writes_of_one_file_never_leave_a_torn_result() {
        let d = tempfile::tempdir().unwrap();
        let f = std::sync::Arc::new(d.path().join("lock.json"));
        let hs: Vec<_> = (0..8)
            .map(|i| {
                let f = f.clone();
                std::thread::spawn(move || {
                    for _ in 0..50 {
                        write_atomic(&f, format!("{i}").repeat(1000).as_bytes()).unwrap();
                    }
                })
            })
            .collect();
        for h in hs {
            h.join().unwrap();
        }
        let s = fs::read_to_string(&*f).unwrap();
        assert_eq!(s.len(), 1000);
        assert!(
            s.chars().all(|c| c == s.chars().next().unwrap()),
            "content from a single write"
        );
    }

    #[test]
    fn in_place_write_does_not_create_a_missing_folder() {
        let d = tempfile::tempdir().unwrap();
        let gone = d.path().join("диск").join(".workflowice.lock");
        assert!(write_atomic_in_place(&gone, b"x").is_err());
        assert!(!d.path().join("диск").exists());
    }
}
