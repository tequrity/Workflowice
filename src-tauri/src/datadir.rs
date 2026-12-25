//! The app's data folder: where it lives and how to change it, protection against opening it on two computers at once
//! (a folder on a removable disk), exporting all profiles into one file and importing from a file or folder.
//!
//! Profile contents (database, attachments, keys) are already encrypted, so the archive just packs the files as they
//! are.

use crate::tr;
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::fsutil;
use crate::profiles::{self, BACKUPS_DIR, DB_FILE, INDEX_FILE, ProfileMeta, ProfileStore};

/// Pointer to the data folder chosen by the user; lives in the system config folder, not in the data folder itself.
pub const POINTER_FILE: &str = "data-location.json";
/// The "folder is open" marker, so a second computer doesn't write to the same data at the same time.
pub const LOCK_FILE: &str = ".workflowice.lock";
/// The "folder is open" marker set by TimeTracker, the app's former name (if it is still running on another PC with the
/// same folder).
pub const LEGACY_LOCK_FILE: &str = ".timetracker.lock";
pub const BACKUP_EXT: &str = "wfbackup";
const MANIFEST: &str = "wfbackup.json";
const APP_SETTINGS_FILE: &str = "app-settings.json";
/// The running app refreshes the marker every minute; an older marker means the app on the other PC is no longer
/// running.
pub const LOCK_STALE_MS: i64 = 3 * 60_000;
pub const HEARTBEAT_SECS: u64 = 60;

fn zip_err(e: zip::result::ZipError) -> AppError {
    AppError::Other(tr!(ArchiveBroken, e = e))
}

// ── Pointer ──────────────────────────────────────────────────────────────

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Pointer {
    data_dir: String,
}

pub fn read_pointer(config_dir: &Path) -> Option<PathBuf> {
    let bytes = fs::read(config_dir.join(POINTER_FILE)).ok()?;
    let p: Pointer = serde_json::from_slice(&bytes).ok()?;
    (!p.data_dir.trim().is_empty()).then(|| PathBuf::from(p.data_dir))
}

/// `None` returns to the OS default folder.
pub fn write_pointer(config_dir: &Path, dir: Option<&Path>) -> AppResult<()> {
    let file = config_dir.join(POINTER_FILE);
    match dir {
        Some(d) => fsutil::write_atomic(
            &file,
            &serde_json::to_vec_pretty(&Pointer {
                data_dir: d.display().to_string(),
            })?,
        ),
        None => match fs::remove_file(&file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        },
    }
}

/// Why the data folder can't be used right now.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Problem {
    /// The folder is missing, most often because the removable disk isn't connected. An empty one is not created in its
    /// place: the data would seem to have disappeared.
    Missing { path: String },
    /// The folder is open in the app on another computer.
    Busy {
        path: String,
        host: String,
        since: i64,
    },
    /// This data was already used by a newer app version, and this one might not understand it.
    Older {
        path: String,
        ours: String,
        newest: String,
        host: String,
    },
}

/// The folder from the pointer is available only if it exists (the disk is connected).
pub fn check_available(dir: &Path) -> Option<Problem> {
    (!dir.is_dir()).then(|| Problem::Missing {
        path: dir.display().to_string(),
    })
}

// ── Open marker ──────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LockInfo {
    pub host: String,
    pub since: i64,
    pub heartbeat: i64,
}

pub fn hostname() -> String {
    let from_env = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok();
    let from_file = || {
        fs::read_to_string("/proc/sys/kernel/hostname")
            .or_else(|_| fs::read_to_string("/etc/hostname"))
            .ok()
    };
    from_env
        .or_else(from_file)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "?".into())
}

fn read_lock(dir: &Path) -> Option<LockInfo> {
    serde_json::from_slice(&fs::read(dir.join(LOCK_FILE)).ok()?).ok()
}

/// Someone else's fresh marker: the folder is open on another computer. Our own marker or a stale one doesn't block
/// anything.
pub fn busy_by_other(dir: &Path, host: &str, now: i64) -> Option<LockInfo> {
    // TimeTracker (the app's former name) on another PC could also have this folder open, so its marker counts too.
    let legacy =
        || serde_json::from_slice::<LockInfo>(&fs::read(dir.join(LEGACY_LOCK_FILE)).ok()?).ok();
    [read_lock(dir), legacy()]
        .into_iter()
        .flatten()
        .find(|l| l.host != host && now - l.heartbeat < LOCK_STALE_MS)
}

/// Sets or refreshes our marker (the open time is kept across refreshes).
pub fn touch_lock(dir: &Path, host: &str, now: i64) -> AppResult<()> {
    let since = read_lock(dir)
        .filter(|l| l.host == host)
        .map_or(now, |l| l.since);
    // The folder is not created: if the disk was detached while the app was running, an empty folder in its place would
    // look like "no data" on the next launch.
    fsutil::write_atomic_in_place(
        &dir.join(LOCK_FILE),
        &serde_json::to_vec(&LockInfo {
            host: host.into(),
            since,
            heartbeat: now,
        })?,
    )
}

/// Removes the marker, but only if it is ours.
pub fn release_lock(dir: &Path, host: &str) {
    if read_lock(dir).is_some_and(|l| l.host == host) {
        let _ = fs::remove_file(dir.join(LOCK_FILE));
    }
}

// ── Last app version to use the data ──────────────────────────────────────

/// The newest app version that opened this folder. It only grows: an older version doesn't lower it.
pub const VERSION_FILE: &str = ".workflowice-version.json";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VersionStamp {
    pub newest: String,
    pub host: String,
    pub at: i64,
}

/// `1.2.3` (also `1.2.3-rc1`, `v1.2.3`) → numbers for comparison; `None` if it is not a version.
pub fn version_key(v: &str) -> Option<(u64, u64, u64)> {
    let core = v.trim().trim_start_matches('v').split(['-', '+']).next()?;
    let mut it = core.split('.').map(|p| p.parse::<u64>().ok());
    let key = (
        it.next()??,
        it.next().unwrap_or(Some(0))?,
        it.next().unwrap_or(Some(0))?,
    );
    it.next().is_none().then_some(key)
}

pub fn read_version(dir: &Path) -> Option<VersionStamp> {
    serde_json::from_slice(&fs::read(dir.join(VERSION_FILE)).ok()?).ok()
}

/// The marker of a version newer than `ours`, if one has already opened the folder. An unreadable marker is ignored.
pub fn newer_than(dir: &Path, ours: &str) -> Option<VersionStamp> {
    let stamp = read_version(dir)?;
    (version_key(&stamp.newest)? > version_key(ours)?).then_some(stamp)
}

/// Records our version if it is newer than the recorded one (or nothing is recorded yet).
pub fn stamp_version(dir: &Path, ours: &str, host: &str, now: i64) -> AppResult<()> {
    let Some(key) = version_key(ours) else {
        return Ok(());
    };
    if read_version(dir)
        .and_then(|s| version_key(&s.newest))
        .is_some_and(|k| k >= key)
    {
        return Ok(());
    }
    fsutil::write_atomic(
        &dir.join(VERSION_FILE),
        &serde_json::to_vec(&VersionStamp {
            newest: ours.into(),
            host: host.into(),
            at: now,
        })?,
    )
}

// ── Changing the folder ──────────────────────────────────────────────────

/// What the chosen folder contains: whether there is Workflowice data to connect to.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DirInfo {
    /// The folder that becomes the data folder: the chosen one if it already holds Workflowice data, otherwise
    /// `<chosen>/Workflowice`.
    pub target: String,
    pub has_data: bool,
    pub profiles: Vec<String>,
}

pub fn has_data(dir: &Path) -> bool {
    dir.join(INDEX_FILE).is_file()
}

pub fn inspect_dir(picked: &Path) -> AppResult<DirInfo> {
    if !picked.is_dir() {
        return Err(AppError::NotFound(tr!(WhatFolder, path = picked.display())));
    }
    let target = if has_data(picked) {
        picked.to_path_buf()
    } else {
        picked.join("Workflowice")
    };
    let profiles = if has_data(&target) {
        ProfileStore::new(&target)
            .load()?
            .profiles
            .into_iter()
            .map(|p| p.name)
            .collect()
    } else {
        vec![]
    };
    Ok(DirInfo {
        target: target.display().to_string(),
        has_data: has_data(&target),
        profiles,
    })
}

/// Copies the data folder to `target` and verifies the copy. The old folder is left alone; the user removes it.
pub fn copy_to(old: &Path, target: &Path) -> AppResult<()> {
    if target.starts_with(old) || old.starts_with(target) {
        return Err(AppError::Invalid(tr!(DirNested)));
    }
    if target.exists() && fs::read_dir(target)?.next().is_some() {
        return Err(AppError::Conflict(tr!(
            DirNotEmpty,
            path = target.display()
        )));
    }
    let created = !target.exists();
    let result = (|| {
        let copied = fsutil::copy_dir(old, target)?;
        if copied != fsutil::count_files(old)? {
            return Err(AppError::Other(tr!(DirCopyIncomplete)));
        }
        let _ = fs::remove_file(target.join(LOCK_FILE));
        Ok(())
    })();
    if result.is_err() && created {
        let _ = fs::remove_dir_all(target);
    }
    result
}

// ── Export ───────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ManifestProfile {
    pub id: String,
    pub login: String,
    pub name: String,
    pub color: String,
    /// When the profile data last changed (ms); used to suggest the newer version during import.
    pub last_change: i64,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    format: u32,
    app_version: String,
    created_at: i64,
    host: String,
    profiles: Vec<ManifestProfile>,
}

fn mtime_ms(p: &Path) -> Option<i64> {
    let t = fs::metadata(p).ok()?.modified().ok()?;
    Some(t.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis() as i64)
}

/// Last change of the profile data: the database (with the WAL journal) or, if it doesn't exist yet, the creation date.
pub fn last_change(dir: &Path, meta: &ProfileMeta) -> i64 {
    [DB_FILE.to_string(), format!("{DB_FILE}-wal")]
        .iter()
        .filter_map(|f| mtime_ms(&dir.join(f)))
        .max()
        .unwrap_or(meta.created_at)
}

/// Profile folder files for the archive, without pre-migration backups and SQLite's `-shm`.
fn profile_files(dir: &Path) -> AppResult<Vec<(PathBuf, String)>> {
    fn walk(base: &Path, cur: &Path, out: &mut Vec<(PathBuf, String)>) -> AppResult<()> {
        for e in fs::read_dir(cur)? {
            let e = e?;
            let p = e.path();
            let rel: Vec<String> = p
                .strip_prefix(base)
                .unwrap_or(&p)
                .iter()
                .map(|s| s.to_string_lossy().into_owned())
                .collect();
            if e.file_type()?.is_dir() {
                if rel.len() == 1 && rel[0] == BACKUPS_DIR {
                    continue;
                }
                walk(base, &p, out)?;
            } else if !rel.last().is_some_and(|n| n.ends_with("-shm")) {
                out.push((p, rel.join("/")));
            }
        }
        Ok(())
    }
    let mut out = vec![];
    if dir.is_dir() {
        walk(dir, dir, &mut out)?;
    }
    Ok(out)
}

/// Packs all profiles (including those whose store was moved to another folder) into one `.wfbackup` file. The open
/// database must be merged into a single file first (`PRAGMA wal_checkpoint`).
pub fn export(
    data_dir: &Path,
    store: &ProfileStore,
    dest: &Path,
    app_version: &str,
    now: i64,
) -> AppResult<usize> {
    let mut index = store.load()?;
    let mut manifest = Manifest {
        format: 1,
        app_version: app_version.into(),
        created_at: now,
        host: hostname(),
        profiles: vec![],
    };
    let tmp = dest.with_extension(format!("{BACKUP_EXT}.part"));
    let file = fs::File::create(&tmp)?;
    let mut zip = zip::ZipWriter::new(file);
    // Encrypted data doesn't compress, so the archive is stored uncompressed.
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Stored)
        .large_file(true);
    let result = (|| -> AppResult<()> {
        for meta in &mut index.profiles {
            let dir = store.dir_of(meta);
            // The store is on a removable disk that isn't connected. Without this check the backup would contain a
            // profile with no files, and importing it would replace the real one.
            if !dir.join(profiles::VAULT_FILE).is_file() {
                return Err(AppError::Invalid(tr!(
                    ProfileDataUnavailable,
                    name = meta.name,
                    reason = dir.display()
                )));
            }
            manifest.profiles.push(ManifestProfile {
                id: meta.id.clone(),
                login: meta.login.clone(),
                name: meta.name.clone(),
                color: meta.color.clone(),
                last_change: last_change(&dir, meta),
            });
            for (path, rel) in profile_files(&dir)? {
                zip.start_file(format!("profiles/{}/{rel}", meta.id), opts)
                    .map_err(zip_err)?;
                std::io::copy(&mut fs::File::open(&path)?, &mut zip)?;
            }
            // In the archive all profiles are in the default location.
            meta.storage_dir = None;
        }
        zip.start_file(INDEX_FILE, opts).map_err(zip_err)?;
        zip.write_all(&serde_json::to_vec_pretty(&index)?)?;
        if let Ok(bytes) = fs::read(data_dir.join(APP_SETTINGS_FILE)) {
            zip.start_file(APP_SETTINGS_FILE, opts).map_err(zip_err)?;
            zip.write_all(&bytes)?;
        }
        zip.start_file(MANIFEST, opts).map_err(zip_err)?;
        zip.write_all(&serde_json::to_vec_pretty(&manifest)?)?;
        zip.finish().map_err(zip_err)?.sync_all()?;
        Ok(())
    })();
    match result {
        Ok(()) => {
            fs::rename(&tmp, dest)?;
            Ok(manifest.profiles.len())
        }
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            Err(e)
        }
    }
}

// ── Import ───────────────────────────────────────────────────────────────

/// Import source as a folder: an archive is unpacked into `scratch`, a data folder (with `profiles.json`) is taken
/// as is.
pub fn open_source(path: &Path, scratch: &Path) -> AppResult<PathBuf> {
    if path.is_dir() {
        if !has_data(path) {
            return Err(AppError::Invalid(tr!(NoDataInFolder)));
        }
        return Ok(path.to_path_buf());
    }
    let mut archive = zip::ZipArchive::new(fs::File::open(path)?).map_err(zip_err)?;
    let _ = fs::remove_dir_all(scratch);
    fs::create_dir_all(scratch)?;
    for i in 0..archive.len() {
        let mut f = archive.by_index(i).map_err(zip_err)?;
        // Only paths inside the folder — the archive can't write a file elsewhere.
        let Some(rel) = f.enclosed_name() else {
            return Err(AppError::Invalid(tr!(ArchiveBadPath)));
        };
        let out = scratch.join(rel);
        if f.is_dir() {
            fs::create_dir_all(&out)?;
            continue;
        }
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut w = fs::File::create(&out)?;
        let mut buf = vec![0u8; 1 << 16];
        loop {
            let n = f.read(&mut buf)?;
            if n == 0 {
                break;
            }
            w.write_all(&buf[..n])?;
        }
    }
    if !has_data(scratch) {
        return Err(AppError::Invalid(tr!(NotABackup)));
    }
    Ok(scratch.to_path_buf())
}

/// A profile from the import source next to its counterpart on this computer.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    pub id: String,
    pub login: String,
    pub name: String,
    pub color: String,
    pub imported_change: i64,
    /// Last change of the same profile here; `None` if it doesn't exist here yet.
    pub local_change: Option<i64>,
}

/// Profiles of the import source. The file is untrusted and the id becomes a folder name, so [`ProfileStore::load`]
/// checks it.
fn source_profiles(src_store: &ProfileStore) -> AppResult<Vec<ProfileMeta>> {
    Ok(src_store.load()?.profiles)
}

/// The profile folder in the source — only if it really is a profile (has a key store), not an arbitrary folder
/// from `storage_dir`.
fn source_dir(src_store: &ProfileStore, p: &ProfileMeta) -> AppResult<PathBuf> {
    let dir = src_store.dir_of(p);
    if !dir.join(profiles::VAULT_FILE).is_file() {
        return Err(AppError::Invalid(tr!(BackupNoProfile, name = p.name)));
    }
    Ok(dir)
}

pub fn inspect(src: &Path, local: &ProfileStore) -> AppResult<Vec<Candidate>> {
    let src_store = ProfileStore::new(src);
    let mine = local.load()?.profiles;
    Ok(source_profiles(&src_store)?
        .into_iter()
        .map(|p| {
            let local_change = mine
                .iter()
                .find(|m| m.id == p.id)
                .map(|m| last_change(&local.dir_of(m), m));
            Candidate {
                imported_change: last_change(&src_store.dir_of(&p), &p),
                local_change,
                id: p.id,
                login: p.login,
                name: p.name,
                color: p.color,
            }
        })
        .collect())
}

#[derive(Debug, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub added: usize,
    pub replaced: usize,
    /// Where the replaced profiles were saved (copy the folder back to restore them).
    pub backup: Option<String>,
}

/// Imports the chosen profiles (`take` lists the ids to take from the source). An existing profile is first copied to
/// `<data folder>/backups/import-<time>/`. The profile session must be closed first.
pub fn import(
    src: &Path,
    local: &ProfileStore,
    take: &[String],
    stamp: &str,
) -> AppResult<ImportReport> {
    let src_store = ProfileStore::new(src);
    let mut index = local.load()?;
    let mut report = ImportReport::default();
    let backup_root = local
        .root()
        .join(BACKUPS_DIR)
        .join(format!("import-{stamp}"));
    let chosen: Vec<ProfileMeta> = source_profiles(&src_store)?
        .into_iter()
        .filter(|p| take.contains(&p.id))
        .collect();
    // The whole source is checked before the first change on disk.
    let sources = chosen
        .iter()
        .map(|p| source_dir(&src_store, p))
        .collect::<AppResult<Vec<_>>>()?;
    for (p, from) in chosen.into_iter().zip(sources) {
        if let Some(pos) = index.profiles.iter().position(|m| m.id == p.id) {
            let dir = local.dir_of(&index.profiles[pos]);
            if dir.is_dir() {
                fsutil::copy_dir(&dir, &backup_root.join(&p.id))?;
                report.backup = Some(backup_root.display().to_string());
            }
            replace_dir(&from, &dir, stamp)?;
            let m = &mut index.profiles[pos];
            m.name = p.name;
            m.color = p.color;
            report.replaced += 1;
        } else {
            let mut meta = p.clone();
            meta.storage_dir = None;
            meta.login = free_login(&index.profiles, &p.login);
            let dir = local.dir_of(&meta);
            replace_dir(&from, &dir, stamp)?;
            index.profiles.push(meta);
            report.added += 1;
        }
        local.save(&index)?;
    }
    Ok(report)
}

/// Puts a copy of `from` in place of `dir`: first a full copy alongside (same file system), then two renames. If
/// copying fails (space, permissions, an unreadable file), `dir` stays as it was.
fn replace_dir(from: &Path, dir: &Path, stamp: &str) -> AppResult<()> {
    let name = dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let side = |what: &str| dir.with_file_name(format!(".{name}.{what}-{stamp}"));
    let (fresh, old) = (side("import"), side("old"));
    let _ = fs::remove_dir_all(&fresh);
    if let Err(e) = copy_profile(from, &fresh) {
        let _ = fs::remove_dir_all(&fresh);
        return Err(e);
    }
    // Part of the new folder from the start, so that it can't be opened without the mark.
    fs::write(fresh.join(crate::sync::install::RESTORED_FILE), b"")?;
    let had = dir.exists();
    if had {
        let _ = fs::remove_dir_all(&old);
        fs::rename(dir, &old)?;
    }
    if let Err(e) = fs::rename(&fresh, dir) {
        if had {
            let _ = fs::rename(&old, dir);
        }
        let _ = fs::remove_dir_all(&fresh);
        return Err(e.into());
    }
    if had {
        let _ = fs::remove_dir_all(&old);
    }
    Ok(())
}

fn copy_profile(from: &Path, to: &Path) -> AppResult<()> {
    let copied = fsutil::copy_dir(from, to)?;
    if copied != fsutil::count_files(from)? {
        return Err(AppError::Other(tr!(BackupProfileIncomplete)));
    }
    Ok(())
}

/// A login not yet taken by another profile: `alice` → `alice-2`, `alice-3`…
fn free_login(existing: &[ProfileMeta], login: &str) -> String {
    let taken = |l: &str| existing.iter().any(|m| m.login == l);
    if !taken(login) {
        return login.to_string();
    }
    (2..)
        .map(|n| format!("{login}-{n}"))
        .find(|l| !taken(l) && profiles::validate_login(l).is_ok())
        .unwrap_or_else(|| login.into())
}

/// The user's answer in the import dialog: which profiles to take from the source.
pub fn take_list(choices: &HashMap<String, bool>) -> Vec<String> {
    choices
        .iter()
        .filter(|(_, take)| **take)
        .map(|(id, _)| id.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::KdfParams;

    fn profile(store: &ProfileStore, login: &str) -> ProfileMeta {
        let (m, _) = store
            .create(
                login,
                login,
                "пароль-для-тесту-1",
                KdfParams::fast_for_tests(),
            )
            .unwrap();
        fs::write(store.dir_of(&m).join(DB_FILE), format!("база {login}")).unwrap();
        fs::write(store.dir_of(&m).join("files").join("a.bin"), "файл").unwrap();
        m
    }

    #[test]
    fn version_key_reads_plain_prefixed_and_prerelease_versions() {
        assert_eq!(version_key("0.19.0"), Some((0, 19, 0)));
        assert_eq!(version_key("v1.2.3-rc1"), Some((1, 2, 3)));
        assert_eq!(version_key("2.1"), Some((2, 1, 0)));
        assert!(version_key("0.10.0") > version_key("0.9.9"));
        assert_eq!(version_key("не версія"), None);
        assert_eq!(version_key("1.2.3.4"), None);
    }

    #[test]
    fn newer_version_stamp_is_reported_and_never_lowered() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(newer_than(d.path(), "0.19.0"), None);
        stamp_version(d.path(), "0.20.0", "ноутбук", 5).unwrap();
        let s = newer_than(d.path(), "0.19.0").unwrap();
        assert_eq!((s.newest.as_str(), s.host.as_str()), ("0.20.0", "ноутбук"));
        // An older version doesn't lower the marker; the same and newer versions don't complain.
        stamp_version(d.path(), "0.19.0", "пк", 6).unwrap();
        assert_eq!(read_version(d.path()).unwrap().newest, "0.20.0");
        assert_eq!(newer_than(d.path(), "0.20.0"), None);
        stamp_version(d.path(), "0.21.0", "пк", 7).unwrap();
        assert_eq!(newer_than(d.path(), "0.20.0").unwrap().host, "пк");
    }

    #[test]
    fn broken_version_stamp_does_not_block() {
        let d = tempfile::tempdir().unwrap();
        fs::write(d.path().join(VERSION_FILE), "{зламано").unwrap();
        assert_eq!(newer_than(d.path(), "0.19.0"), None);
        stamp_version(d.path(), "0.19.0", "пк", 1).unwrap();
        assert_eq!(read_version(d.path()).unwrap().newest, "0.19.0");
    }

    #[test]
    fn pointer_roundtrip_and_reset() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(read_pointer(d.path()), None);
        write_pointer(d.path(), Some(Path::new("/media/disk/Workflowice"))).unwrap();
        assert_eq!(
            read_pointer(d.path()),
            Some(PathBuf::from("/media/disk/Workflowice"))
        );
        write_pointer(d.path(), None).unwrap();
        write_pointer(d.path(), None).unwrap();
        assert_eq!(read_pointer(d.path()), None);
    }

    #[test]
    fn missing_pointer_dir_is_reported_and_not_created() {
        let d = tempfile::tempdir().unwrap();
        let gone = d.path().join("disk-not-mounted").join("Workflowice");
        assert!(matches!(
            check_available(&gone),
            Some(Problem::Missing { .. })
        ));
        assert!(!gone.exists());
        assert_eq!(check_available(d.path()), None);
    }

    #[test]
    fn fresh_lock_of_other_host_blocks_stale_or_own_does_not() {
        let d = tempfile::tempdir().unwrap();
        touch_lock(d.path(), "pc-office", 1_000).unwrap();
        assert!(busy_by_other(d.path(), "pc-home", 1_000 + 60_000).is_some());
        assert!(
            busy_by_other(d.path(), "pc-home", 1_000 + LOCK_STALE_MS + 1).is_none(),
            "stale"
        );
        assert!(
            busy_by_other(d.path(), "pc-office", 2_000).is_none(),
            "our own"
        );
        touch_lock(d.path(), "pc-office", 5_000).unwrap();
        assert_eq!(
            read_lock(d.path()).unwrap().since,
            1_000,
            "the open time is kept"
        );
        release_lock(d.path(), "pc-home");
        assert!(
            read_lock(d.path()).is_some(),
            "someone else's marker is not removed"
        );
        release_lock(d.path(), "pc-office");
        assert!(read_lock(d.path()).is_none());
    }

    #[test]
    fn timetracker_still_open_on_another_pc_is_respected() {
        let d = tempfile::tempdir().unwrap();
        let old = LockInfo {
            host: "pc-office".into(),
            since: 1_000,
            heartbeat: 1_000,
        };
        fs::write(
            d.path().join(LEGACY_LOCK_FILE),
            serde_json::to_vec(&old).unwrap(),
        )
        .unwrap();
        assert_eq!(
            busy_by_other(d.path(), "pc-home", 2_000).map(|l| l.host),
            Some("pc-office".into())
        );
        assert!(busy_by_other(d.path(), "pc-home", 1_000 + LOCK_STALE_MS + 1).is_none());
    }

    #[test]
    fn copy_to_moves_everything_and_refuses_bad_targets() {
        let d = tempfile::tempdir().unwrap();
        let old = d.path().join("old");
        let store = ProfileStore::new(&old);
        profile(&store, "alice");
        touch_lock(&old, "pc", 1).unwrap();
        let target = d.path().join("disk").join("Workflowice");
        copy_to(&old, &target).unwrap();
        assert!(
            has_data(&target) && old.join(INDEX_FILE).exists(),
            "the old folder stays"
        );
        assert!(
            !target.join(LOCK_FILE).exists(),
            "the open marker is not copied"
        );
        assert!(
            matches!(copy_to(&old, &target), Err(AppError::Conflict(_))),
            "non-empty folder"
        );
        assert!(
            matches!(copy_to(&old, &old.join("sub")), Err(AppError::Invalid(_))),
            "inside the current one"
        );
    }

    #[test]
    fn inspect_dir_offers_connecting_to_existing_data() {
        let d = tempfile::tempdir().unwrap();
        let shared = d.path().join("shared");
        profile(&ProfileStore::new(&shared), "alice");
        let i = inspect_dir(&shared).unwrap();
        assert!(i.has_data);
        assert_eq!(i.target, shared.display().to_string());
        let empty = inspect_dir(d.path()).unwrap();
        assert!(!empty.has_data);
        assert!(empty.target.ends_with("Workflowice"));
    }

    #[test]
    fn export_then_import_adds_new_and_replaces_chosen_with_backup() {
        let d = tempfile::tempdir().unwrap();
        // Computer A: two profiles, one with a moved store.
        let a = ProfileStore::new(d.path().join("a"));
        let alice = profile(&a, "alice");
        let ivan = profile(&a, "ivan");
        let moved = d.path().join("elsewhere");
        fsutil::copy_dir(&a.dir_of(&ivan), &moved).unwrap();
        a.set_storage_dir(&ivan.id, Some(moved.display().to_string()))
            .unwrap();
        fs::create_dir_all(a.dir_of(&alice).join(BACKUPS_DIR)).unwrap();
        fs::write(a.dir_of(&alice).join(BACKUPS_DIR).join("old.db"), b"x").unwrap();
        let file = d.path().join("copy.wfbackup");
        assert_eq!(export(a.root(), &a, &file, "0.5.0", 1).unwrap(), 2);

        // Computer B: its own older "alice" with the same id, no second profile, and an unrelated profile with login
        // ivan.
        let b = ProfileStore::new(d.path().join("b"));
        let mut idx = b.load().unwrap();
        let mut old_alice = alice.clone();
        old_alice.name = "Аліса (стара)".into();
        idx.profiles.push(old_alice.clone());
        b.save(&idx).unwrap();
        fs::create_dir_all(b.dir_of(&old_alice)).unwrap();
        fs::write(b.dir_of(&old_alice).join(DB_FILE), "стара база").unwrap();
        profile(&b, "ivan");

        let src = open_source(&file, &d.path().join("scratch")).unwrap();
        let c = inspect(&src, &b).unwrap();
        assert_eq!(c.len(), 2);
        assert!(
            c.iter()
                .find(|x| x.id == alice.id)
                .unwrap()
                .local_change
                .is_some()
        );
        assert!(
            c.iter()
                .find(|x| x.id == ivan.id)
                .unwrap()
                .local_change
                .is_none()
        );
        assert!(
            !src.join("profiles")
                .join(&alice.id)
                .join(BACKUPS_DIR)
                .exists(),
            "migration backups are not exported"
        );

        let r = import(&src, &b, &[alice.id.clone(), ivan.id.clone()], "t1").unwrap();
        assert_eq!((r.added, r.replaced), (1, 1));
        let after = b.load().unwrap();
        let got_alice = after.profiles.iter().find(|p| p.id == alice.id).unwrap();
        assert_eq!(
            fs::read_to_string(b.dir_of(got_alice).join(DB_FILE)).unwrap(),
            "база alice"
        );
        assert_eq!(got_alice.name, "alice");
        let backup = PathBuf::from(r.backup.unwrap())
            .join(&alice.id)
            .join(DB_FILE);
        assert_eq!(
            fs::read_to_string(backup).unwrap(),
            "стара база",
            "the replaced profile is saved"
        );
        let got_ivan = after.profiles.iter().find(|p| p.id == ivan.id).unwrap();
        assert_eq!(got_ivan.login, "ivan-2", "the login is not duplicated");
        assert_eq!(got_ivan.storage_dir, None);
        assert_eq!(
            fs::read(b.dir_of(got_ivan).join("files").join("a.bin")).unwrap(),
            "файл".as_bytes()
        );
    }

    #[test]
    fn import_keeps_local_profile_when_not_chosen() {
        let d = tempfile::tempdir().unwrap();
        let a = ProfileStore::new(d.path().join("a"));
        let alice = profile(&a, "alice");
        let b = ProfileStore::new(d.path().join("b"));
        fsutil::copy_dir(a.root(), b.root()).unwrap();
        fs::write(b.dir_of(&alice).join(DB_FILE), "моя новіша").unwrap();
        let r = import(a.root(), &b, &[], "t").unwrap();
        assert_eq!(r, ImportReport::default());
        assert_eq!(
            fs::read_to_string(b.dir_of(&alice).join(DB_FILE)).unwrap(),
            "моя новіша"
        );
    }

    #[test]
    fn source_must_be_workflowice_data() {
        let d = tempfile::tempdir().unwrap();
        assert!(matches!(
            open_source(d.path(), &d.path().join("s")),
            Err(AppError::Invalid(_))
        ));
        let junk = d.path().join("junk.wfbackup");
        fs::write(&junk, b"not a zip").unwrap();
        assert!(open_source(&junk, &d.path().join("s")).is_err());
    }

    #[test]
    fn archive_with_path_outside_is_rejected() {
        let d = tempfile::tempdir().unwrap();
        let bad = d.path().join("bad.wfbackup");
        let mut z = zip::ZipWriter::new(fs::File::create(&bad).unwrap());
        z.start_file("../escape.txt", zip::write::SimpleFileOptions::default())
            .unwrap();
        z.write_all(b"x").unwrap();
        z.finish().unwrap();
        assert!(open_source(&bad, &d.path().join("s").join("in")).is_err());
        assert!(!d.path().join("s").join("escape.txt").exists());
    }

    /// An import source with one profile whose id and folder are set by hand, as in a forged backup.
    fn forged_source(root: &Path, id: &str, storage_dir: Option<String>) -> PathBuf {
        let src = root.join("forged");
        let store = ProfileStore::new(&src);
        let mut m = profile(&store, "eve");
        let mut idx = store.load().unwrap();
        idx.profiles.clear();
        m.id = id.into();
        m.storage_dir = storage_dir;
        idx.profiles.push(m);
        store.save(&idx).unwrap();
        src
    }

    #[test]
    fn import_refuses_a_profile_id_that_is_a_path_and_deletes_nothing() {
        let d = tempfile::tempdir().unwrap();
        let victim = d.path().join("victim");
        fs::create_dir_all(&victim).unwrap();
        fs::write(victim.join("важливе.txt"), "не чіпати").unwrap();
        let local = ProfileStore::new(d.path().join("local"));
        profile(&local, "alice");
        for id in ["../../victim", victim.to_str().unwrap(), "..", "a/b", ""] {
            let src = forged_source(d.path(), id, None);
            assert!(
                matches!(inspect(&src, &local), Err(AppError::Invalid(_))),
                "inspect: {id}"
            );
            assert!(
                matches!(
                    import(&src, &local, &[id.to_string()], "t"),
                    Err(AppError::Invalid(_))
                ),
                "import: {id}"
            );
            assert_eq!(
                fs::read_to_string(victim.join("важливе.txt")).unwrap(),
                "не чіпати",
                "{id}"
            );
            fs::remove_dir_all(&src).unwrap();
        }
        assert_eq!(local.load().unwrap().profiles.len(), 1);
    }

    #[test]
    fn import_does_not_copy_an_arbitrary_folder_named_as_profile_storage() {
        let d = tempfile::tempdir().unwrap();
        let secret = d.path().join("home-docs");
        fs::create_dir_all(&secret).unwrap();
        fs::write(secret.join("passwords.txt"), "x").unwrap();
        let local = ProfileStore::new(d.path().join("local"));
        let id = "0b1f6c2e-8a51-4e7e-9a4c-2f3a1b0c9d8e";
        let src = forged_source(d.path(), id, Some(secret.display().to_string()));
        assert!(import(&src, &local, &[id.into()], "t").is_err());
        assert!(local.load().unwrap().profiles.is_empty());
        assert!(!local.root().join("profiles").join(id).exists());
    }

    #[test]
    fn export_stops_when_a_profiles_storage_is_unavailable() {
        let d = tempfile::tempdir().unwrap();
        let a = ProfileStore::new(d.path().join("a"));
        let m = profile(&a, "alice");
        a.set_storage_dir(
            &m.id,
            Some(d.path().join("знімний-диск").display().to_string()),
        )
        .unwrap();
        let file = d.path().join("copy.wfbackup");
        let e = export(a.root(), &a, &file, "0.48.0", 1).unwrap_err();
        assert!(e.to_string().contains("alice"), "{e}");
        assert!(!file.exists());
        assert!(!d.path().join("copy.wfbackup.part").exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_failed_replacement_leaves_the_local_profile_as_it_was() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let a = ProfileStore::new(d.path().join("a"));
        let alice = profile(&a, "alice");
        let b = ProfileStore::new(d.path().join("b"));
        fsutil::copy_dir(a.root(), b.root()).unwrap();
        fs::write(b.dir_of(&alice).join(DB_FILE), "моя база").unwrap();
        // A source file that can't be read: copying fails midway.
        let bad = a.dir_of(&alice).join("files").join("zz.bin");
        fs::write(&bad, "x").unwrap();
        fs::set_permissions(&bad, fs::Permissions::from_mode(0o000)).unwrap();
        if fs::read(&bad).is_ok() {
            return; // permissions don't apply under root, so the scenario can't be reproduced
        }
        assert!(import(a.root(), &b, std::slice::from_ref(&alice.id), "t").is_err());
        fs::set_permissions(&bad, fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(
            fs::read_to_string(b.dir_of(&alice).join(DB_FILE)).unwrap(),
            "моя база"
        );
        assert!(b.dir_of(&alice).join(crate::profiles::VAULT_FILE).exists());
        let leftovers: Vec<_> = fs::read_dir(b.root().join("profiles"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n != &alice.id)
            .collect();
        assert!(
            leftovers.is_empty(),
            "temporary folders cleaned up: {leftovers:?}"
        );
    }
}
