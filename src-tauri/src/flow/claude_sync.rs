//! Claude Code conversations across systems. The Claude folder (`CLAUDE_CONFIG_DIR`) may live on a removable drive that
//! moves between Linux and Windows. Claude stores a project's conversations in `projects/<full path with dashes>/`, and
//! the full path differs per system (`/home/…/Bakery` vs `E:\…\Bakery`), so conversations from the other system aren't
//! visible.
//!
//! A project is identified by its path relative to the Flow projects folder (`Bakery`, `Bakery/Website`), which is the
//! same everywhere. The `workflowice-projects.json` registry in the Claude folder remembers which keys the project used
//! on different systems; before a channel starts, conversations from other keys are **copied** into this system's key.
//! Nothing is deleted: a replaced file first goes to `workflowice-backups/`.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use super::agents::claude_project_key;

pub const REGISTRY: &str = "workflowice-projects.json";
pub const BACKUPS: &str = "workflowice-backups";

#[derive(Debug, Default, Serialize, Deserialize)]
struct Registry {
    /// Project's relative path (with `/`) → keys of `projects/` folders it has lived under.
    projects: BTreeMap<String, Vec<String>>,
}

/// What was done during the merge.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Report {
    /// Files copied for the first time.
    pub copied: usize,
    /// Files updated (the conversation was continued on another system).
    pub updated: usize,
    /// Files that diverged (continued on both systems): the newer one stays, the other goes to the backups.
    pub diverged: usize,
}

/// Project's relative path, the same on all systems: components joined by `/`. Outside the projects folder: `None`.
pub fn project_id(root: &Path, dir: &Path) -> Option<String> {
    let rel = dir.strip_prefix(root).ok()?;
    let parts: Vec<String> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    (!parts.is_empty()).then(|| parts.join("/"))
}

fn load(cfg: &Path) -> Registry {
    let p = cfg.join(REGISTRY);
    match fs::read(&p) {
        Ok(b) => serde_json::from_slice(&b).unwrap_or_else(|_| {
            // A corrupted registry isn't silently overwritten: it's set aside next to it.
            let _ = fs::rename(&p, cfg.join(format!("{REGISTRY}.bad")));
            Registry::default()
        }),
        Err(_) => Registry::default(),
    }
}

fn save(cfg: &Path, r: &Registry) -> io::Result<()> {
    let tmp = cfg.join(format!("{REGISTRY}.tmp"));
    fs::write(
        &tmp,
        serde_json::to_vec_pretty(r).map_err(io::Error::other)?,
    )?;
    fs::rename(tmp, cfg.join(REGISTRY))
}

/// Remember this system's keys for the projects (without copying). Returns whether the registry changed.
pub fn register(cfg: &Path, root: &Path, dirs: &[PathBuf]) -> io::Result<bool> {
    let mut r = load(cfg);
    let mut changed = false;
    for dir in dirs {
        let Some(id) = project_id(root, dir) else {
            continue;
        };
        let key = claude_project_key(dir);
        let keys = r.projects.entry(id).or_default();
        if !keys.contains(&key) {
            keys.push(key);
            changed = true;
        }
    }
    if changed {
        save(cfg, &r)?;
    }
    Ok(changed)
}

/// Before launching a Claude channel in `dir`: remember the key and merge conversations from other systems' keys here.
pub fn sync(cfg: &Path, root: &Path, dir: &Path, now: SystemTime) -> io::Result<Report> {
    let Some(id) = project_id(root, dir) else {
        return Ok(Report::default());
    };
    register(cfg, root, &[dir.to_path_buf()])?;
    let here = claude_project_key(dir);
    let keys = load(cfg).projects.remove(&id).unwrap_or_default();
    let projects = cfg.join("projects");
    let mut report = Report::default();
    let stamp = now
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    for key in keys.iter().filter(|k| **k != here) {
        let src = projects.join(key);
        if src.is_dir() {
            merge_dir(
                &src,
                &projects.join(&here),
                &cfg.join(BACKUPS).join(&here).join(stamp.to_string()),
                &mut report,
            )?;
        }
    }
    Ok(report)
}

fn merge_dir(src: &Path, dst: &Path, backup: &Path, report: &mut Report) -> io::Result<()> {
    for e in fs::read_dir(src)? {
        let e = e?;
        let (from, to) = (e.path(), dst.join(e.file_name()));
        if e.file_type()?.is_dir() {
            merge_dir(&from, &to, &backup.join(e.file_name()), report)?;
            continue;
        }
        if !to.exists() {
            fs::create_dir_all(dst)?;
            copy_keep_time(&from, &to)?;
            report.copied += 1;
            continue;
        }
        if same(&from, &to)? {
            continue;
        }
        // A conversation (.jsonl) is append-only: if ours is a prefix of the other one, it was simply continued on
        // another system.
        let jsonl = from.extension().is_some_and(|x| x == "jsonl");
        if jsonl && is_prefix(&to, &from)? {
            copy_keep_time(&from, &to)?;
            report.updated += 1;
        } else if jsonl && is_prefix(&from, &to)? {
            // Ours is already longer: nothing to do.
        } else if modified(&from)? > modified(&to)? {
            fs::create_dir_all(backup)?;
            fs::copy(&to, backup.join(e.file_name()))?;
            copy_keep_time(&from, &to)?;
            if jsonl {
                report.diverged += 1
            } else {
                report.updated += 1
            }
        } else if jsonl {
            report.diverged += 1;
        }
    }
    Ok(())
}

fn modified(p: &Path) -> io::Result<SystemTime> {
    fs::metadata(p)?.modified()
}

fn copy_keep_time(from: &Path, to: &Path) -> io::Result<()> {
    fs::copy(from, to)?;
    fs::File::options()
        .write(true)
        .open(to)?
        .set_modified(modified(from)?)
}

/// Same file: the app copies with the modification time preserved, so equal size and time means no reading (hundreds
/// of megabytes of conversations on every channel launch); otherwise contents are compared.
fn same(a: &Path, b: &Path) -> io::Result<bool> {
    let (ma, mb) = (fs::metadata(a)?, fs::metadata(b)?);
    if ma.len() != mb.len() {
        return Ok(false);
    }
    Ok(ma.modified()? == mb.modified()? || is_prefix(a, b)?)
}

/// Whether the contents of `short` are a prefix of the contents of `long`.
fn is_prefix(short: &Path, long: &Path) -> io::Result<bool> {
    let (ls, ll) = (fs::metadata(short)?.len(), fs::metadata(long)?.len());
    if ls > ll {
        return Ok(false);
    }
    let (mut a, mut b) = (fs::File::open(short)?, fs::File::open(long)?);
    let (mut ba, mut bb) = (vec![0u8; 64 * 1024], vec![0u8; 64 * 1024]);
    let mut left = ls;
    while left > 0 {
        let n = (left as usize).min(ba.len());
        a.read_exact(&mut ba[..n])?;
        b.read_exact(&mut bb[..n])?;
        if ba[..n] != bb[..n] {
            return Ok(false);
        }
        left -= n as u64;
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn write(p: &Path, text: &str, age_s: u64) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
        fs::File::options()
            .write(true)
            .open(p)
            .unwrap()
            .set_modified(SystemTime::now() - Duration::from_secs(age_s))
            .unwrap();
    }

    /// Two "systems": the same drive, different mount points for the projects folder.
    struct Two {
        cfg: tempfile::TempDir,
        linux_root: PathBuf,
        win_root: PathBuf,
    }

    fn two() -> Two {
        let cfg = tempfile::tempdir().unwrap();
        Two {
            linux_root: PathBuf::from("/media/user/DISK/projects"),
            win_root: PathBuf::from("/mnt/E/projects"),
            cfg,
        }
    }

    fn session(t: &Two, root: &Path, proj: &str, file: &str) -> PathBuf {
        t.cfg
            .path()
            .join("projects")
            .join(claude_project_key(&root.join(proj)))
            .join(file)
    }

    #[test]
    fn project_is_recognised_by_its_path_inside_the_projects_folder() {
        let r = Path::new("/media/x/projects");
        assert_eq!(
            project_id(r, &r.join("Bakery").join("Bakery")).as_deref(),
            Some("Bakery/Bakery")
        );
        assert_eq!(
            project_id(r, Path::new("/home/x/other")),
            None,
            "outside the projects folder: not merged"
        );
        assert_eq!(project_id(r, r), None);
    }

    #[test]
    fn conversations_from_the_other_system_appear_here_and_nothing_is_removed() {
        let t = two();
        let (lin, win) = (
            t.linux_root.join("Workflowice"),
            t.win_root.join("Workflowice"),
        );
        write(
            &session(&t, &t.linux_root, "Workflowice", "a.jsonl"),
            "{\"n\":1}\n",
            100,
        );
        write(
            &session(&t, &t.linux_root, "Workflowice", "memory/MEMORY.md"),
            "- пам'ять\n",
            100,
        );
        // Linux already launched the channel: the key is in the registry.
        sync(t.cfg.path(), &t.linux_root, &lin, SystemTime::now()).unwrap();
        // The same drive on "Windows": the conversation and memory appeared under this system's key.
        let r = sync(t.cfg.path(), &t.win_root, &win, SystemTime::now()).unwrap();
        assert_eq!(
            r,
            Report {
                copied: 2,
                updated: 0,
                diverged: 0
            }
        );
        assert_eq!(
            fs::read_to_string(session(&t, &t.win_root, "Workflowice", "a.jsonl")).unwrap(),
            "{\"n\":1}\n"
        );
        assert!(session(&t, &t.win_root, "Workflowice", "memory/MEMORY.md").exists());
        assert!(
            session(&t, &t.linux_root, "Workflowice", "a.jsonl").exists(),
            "original kept"
        );
        assert_eq!(
            sync(t.cfg.path(), &t.win_root, &win, SystemTime::now()).unwrap(),
            Report::default(),
            "second time: nothing"
        );
    }

    #[test]
    fn conversation_continued_on_the_other_system_comes_back_continued() {
        let t = two();
        let (lin, win) = (t.linux_root.join("W"), t.win_root.join("W"));
        write(&session(&t, &t.linux_root, "W", "a.jsonl"), "1\n", 300);
        sync(t.cfg.path(), &t.linux_root, &lin, SystemTime::now()).unwrap();
        sync(t.cfg.path(), &t.win_root, &win, SystemTime::now()).unwrap();
        write(&session(&t, &t.win_root, "W", "a.jsonl"), "1\n2\n", 10); // continued on Windows
        let r = sync(t.cfg.path(), &t.linux_root, &lin, SystemTime::now()).unwrap();
        assert_eq!(r.updated, 1);
        assert_eq!(
            fs::read_to_string(session(&t, &t.linux_root, "W", "a.jsonl")).unwrap(),
            "1\n2\n"
        );
    }

    #[test]
    fn conversation_continued_on_both_systems_keeps_the_newer_and_backs_up_the_other() {
        let t = two();
        let (lin, win) = (t.linux_root.join("W"), t.win_root.join("W"));
        write(&session(&t, &t.linux_root, "W", "a.jsonl"), "1\n", 300);
        sync(t.cfg.path(), &t.linux_root, &lin, SystemTime::now()).unwrap();
        sync(t.cfg.path(), &t.win_root, &win, SystemTime::now()).unwrap();
        write(
            &session(&t, &t.linux_root, "W", "a.jsonl"),
            "1\nLinux\n",
            60,
        );
        write(
            &session(&t, &t.win_root, "W", "a.jsonl"),
            "1\nWindows\n",
            10,
        );
        let r = sync(t.cfg.path(), &t.linux_root, &lin, SystemTime::now()).unwrap();
        assert_eq!(r.diverged, 1);
        assert_eq!(
            fs::read_to_string(session(&t, &t.linux_root, "W", "a.jsonl")).unwrap(),
            "1\nWindows\n",
            "newer one"
        );
        let backups = t.cfg.path().join(BACKUPS);
        let saved: Vec<_> = walk(&backups)
            .into_iter()
            .filter(|p| p.ends_with("a.jsonl"))
            .collect();
        assert_eq!(saved.len(), 1);
        assert_eq!(
            fs::read_to_string(&saved[0]).unwrap(),
            "1\nLinux\n",
            "the other one goes to the backups"
        );
    }

    #[test]
    fn broken_registry_is_set_aside_not_lost() {
        let t = two();
        fs::write(t.cfg.path().join(REGISTRY), "{не json").unwrap();
        register(t.cfg.path(), &t.linux_root, &[t.linux_root.join("W")]).unwrap();
        assert_eq!(
            fs::read_to_string(t.cfg.path().join(format!("{REGISTRY}.bad"))).unwrap(),
            "{не json"
        );
        assert!(
            fs::read_to_string(t.cfg.path().join(REGISTRY))
                .unwrap()
                .contains("\"W\"")
        );
    }

    fn walk(d: &Path) -> Vec<PathBuf> {
        let mut out = vec![];
        for e in fs::read_dir(d).into_iter().flatten().flatten() {
            if e.path().is_dir() {
                out.extend(walk(&e.path()))
            } else {
                out.push(e.path())
            }
        }
        out
    }
}
