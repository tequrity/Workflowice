//! App state: the profile list and the open (unlocked) profile session.

use crate::tr;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::crypto::{KdfParams, SecretKey};
use crate::datadir::{self, Problem};
use crate::error::{AppError, AppResult};
use crate::files::FileStore;
use crate::profiles::{self, ProfileMeta, ProfileStore};
use crate::{db, fsutil, store};

pub struct Session {
    pub meta: ProfileMeta,
    pub conn: Connection,
    pub key: SecretKey,
    pub files: FileStore,
    pub dir: PathBuf,
}

/// App-level (not profile) settings: not secret, needed before sign-in.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub ui_lang: String,
    pub close_to_tray: bool,
    pub theme: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            // Empty means no language chosen yet: on first launch the UI takes the system language.
            ui_lang: String::new(),
            close_to_tray: true,
            theme: "system".into(),
        }
    }
}

pub struct AppState {
    pub data_dir: PathBuf,
    pub portable: bool,
    pub profiles: ProfileStore,
    pub session: Mutex<Option<Session>>,
    pub kdf: KdfParams,
    pub reminder_payloads: Mutex<std::collections::HashMap<String, serde_json::Value>>,
    pub temp_dir: PathBuf,
    /// System config folder holding the pointer to the data folder; `None` if the folder can't be changed (portable
    /// version or a dev run with `WORKFLOWICE_DATA_DIR`).
    pub config_dir: Option<PathBuf>,
    /// Why the data folder can't be used right now (disk not connected, folder open on another PC).
    pub problem: Mutex<Option<Problem>>,
    pub host: String,
    /// Unpacked import source between "preview" and "import".
    pub import_src: Mutex<Option<PathBuf>>,
    /// Flow channel terminals of the open profile (closed together with the profile).
    #[cfg(desktop)]
    pub terminals: crate::flow::pty::Terminals,
    /// `install-id` of this installation; `None` disables the copy check (tests, read failure).
    pub install_id: Option<String>,
    /// Called with `true` after a profile was opened and with `false` before it is locked, for what may run only
    /// meanwhile (remote access). Set once at startup.
    pub on_session: OnceLock<SessionHook>,
}

pub type SessionHook = Box<dyn Fn(bool) + Send + Sync>;

const APP_SETTINGS_FILE: &str = "app-settings.json";
use crate::APP_VERSION;

/// The folder has already been opened by a newer version.
fn older_problem(dir: &std::path::Path) -> Option<Problem> {
    datadir::newer_than(dir, APP_VERSION).map(|s| Problem::Older {
        path: dir.display().to_string(),
        ours: APP_VERSION.into(),
        newest: s.newest,
        host: s.host,
    })
}

thread_local! {
    /// See [`AppState::only_for`].
    static ONLY_PROFILE: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

impl AppState {
    pub fn new(data_dir: PathBuf, portable: bool, temp_dir: PathBuf) -> AppResult<Self> {
        Self::with_location(data_dir, portable, temp_dir, None, None, store::now_ms())
    }

    /// `problem` is an already known problem with the folder (it's missing), and then the folder isn't created.
    /// Otherwise checks whether the folder is open on another computer and sets our own marker.
    pub fn with_location(
        data_dir: PathBuf,
        portable: bool,
        temp_dir: PathBuf,
        config_dir: Option<PathBuf>,
        problem: Option<Problem>,
        now: i64,
    ) -> AppResult<Self> {
        let host = datadir::hostname();
        let problem = match problem {
            Some(p) => Some(p),
            None => {
                std::fs::create_dir_all(&data_dir)?;
                datadir::busy_by_other(&data_dir, &host, now)
                    .map(|l| Problem::Busy {
                        path: data_dir.display().to_string(),
                        host: l.host,
                        since: l.since,
                    })
                    .or_else(|| older_problem(&data_dir))
            }
        };
        if problem.is_none() {
            datadir::touch_lock(&data_dir, &host, now)?;
            datadir::stamp_version(&data_dir, APP_VERSION, &host, now)?;
        }
        Ok(Self {
            profiles: ProfileStore::new(&data_dir),
            data_dir,
            portable,
            session: Mutex::new(None),
            kdf: KdfParams::standard(),
            reminder_payloads: Mutex::new(Default::default()),
            temp_dir,
            config_dir,
            problem: Mutex::new(problem),
            host,
            import_src: Mutex::new(None),
            #[cfg(desktop)]
            terminals: Default::default(),
            install_id: None,
            on_session: OnceLock::new(),
        })
    }

    pub fn problem(&self) -> Option<Problem> {
        self.problem.lock().ok().and_then(|g| g.clone())
    }

    /// Data operations are allowed only when the folder is available and not open on another PC.
    pub fn ready(&self) -> AppResult<()> {
        match self.problem() {
            None => Ok(()),
            Some(_) => Err(AppError::Conflict(tr!(DataDirUnavailable))),
        }
    }

    /// Per-minute refresh of the "folder is open" marker.
    pub fn heartbeat(&self) {
        if self.problem().is_none() {
            let _ = datadir::touch_lock(&self.data_dir, &self.host, store::now_ms());
        }
        // The notes folder (if an open folder is chosen) is also marked as open on this PC while the profile is open.
        if let Ok(g) = self.session.lock()
            && let Some(dir) = g.as_ref().and_then(|s| self.notes_folder(s))
            && dir.is_dir()
        {
            let _ = datadir::touch_lock(&dir, &self.host, store::now_ms());
        }
    }

    fn notes_folder(&self, s: &Session) -> Option<PathBuf> {
        match crate::notes::storage(&s.conn) {
            crate::notes::Storage::Folder { path } => Some(PathBuf::from(path)),
            crate::notes::Storage::Db => None,
        }
    }

    /// The user confirmed that the app on the other PC is closed (or the marker was left after a crash).
    pub fn take_over(&self) -> AppResult<()> {
        let mut g = self
            .problem
            .lock()
            .map_err(|_| AppError::Other(tr!(StateUnavailable)))?;
        if matches!(*g, Some(Problem::Busy { .. })) {
            *g = older_problem(&self.data_dir);
            if g.is_none() {
                datadir::touch_lock(&self.data_dir, &self.host, store::now_ms())?;
                datadir::stamp_version(&self.data_dir, APP_VERSION, &self.host, store::now_ms())?;
            }
        }
        Ok(())
    }

    /// The user deliberately opens the data with an older version (e.g. to copy something and go back to the newer
    /// one). The newer-version marker stays, so the next launch of the old one warns again.
    pub fn accept_older(&self) -> AppResult<()> {
        let mut g = self
            .problem
            .lock()
            .map_err(|_| AppError::Other(tr!(StateUnavailable)))?;
        if matches!(*g, Some(Problem::Older { .. })) {
            datadir::touch_lock(&self.data_dir, &self.host, store::now_ms())?;
            *g = None;
        }
        Ok(())
    }

    pub fn release_data_dir(&self) {
        if self.problem().is_none() {
            datadir::release_lock(&self.data_dir, &self.host);
        }
    }

    /// Merges the open database into a single file (before copying the folder).
    pub fn checkpoint(&self) {
        if let Ok(g) = self.session.lock()
            && let Some(s) = g.as_ref()
        {
            let _ = s.conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
        }
    }

    /// Folder for unpacking an import archive, next to the temporary one so that locking the profile doesn't erase it.
    pub fn import_scratch(&self) -> PathBuf {
        self.temp_dir.with_file_name("import")
    }

    pub fn app_settings(&self) -> AppSettings {
        std::fs::read(self.data_dir.join(APP_SETTINGS_FILE))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save_app_settings(&self, s: &AppSettings) -> AppResult<()> {
        fsutil::write_atomic(
            &self.data_dir.join(APP_SETTINGS_FILE),
            &serde_json::to_vec_pretty(s)?,
        )
    }

    /// Runs an action with the open session; without one returns [`AppError::Locked`].
    pub fn with<T>(&self, f: impl FnOnce(&mut Session) -> AppResult<T>) -> AppResult<T> {
        let mut guard = self
            .session
            .lock()
            .map_err(|_| AppError::Other(tr!(SessionUnavailable)))?;
        let s = guard.as_mut().ok_or(AppError::Locked)?;
        if ONLY_PROFILE.with_borrow(|only| only.as_ref().is_some_and(|id| *id != s.meta.id)) {
            return Err(AppError::Locked);
        }
        f(s)
    }

    /// Runs `f` so that everything it does on this thread sees only this profile: if another one is opened meanwhile,
    /// the session counts as locked. For work on behalf of another device, which may outlast a lock.
    #[cfg(desktop)]
    pub fn only_for<T>(profile: &str, f: impl FnOnce() -> T) -> T {
        struct Back(Option<String>);
        impl Drop for Back {
            fn drop(&mut self) {
                ONLY_PROFILE.set(self.0.take());
            }
        }
        let _back = Back(ONLY_PROFILE.replace(Some(profile.to_string())));
        f()
    }

    /// Opens the profile store with the data key: the database (with migrations and a backup) and the files.
    pub fn open_session(&self, meta: ProfileMeta, key: SecretKey) -> AppResult<()> {
        let dir = self.profiles.dir_of(&meta);
        let db_path = dir.join(profiles::DB_FILE);
        let mut conn = db::open(&db_path, &key)?;
        db::migrate(&mut conn, &db_path, &dir.join(profiles::BACKUPS_DIR))?;
        store::events::expire_stale(&conn, store::now_ms())?;
        crate::sync::install::after_restore(&conn, &dir)?;
        // A profile copied from another installation is disconnected from sync.
        if let Some(install) = self.install_id.as_deref()
            && crate::sync::install::check(&conn, &dir, install)?
                == crate::sync::install::Check::Copied
        {
            log::warn!(
                "profile {} is a copy from another installation: sync disconnected",
                meta.id
            );
        }
        std::fs::create_dir_all(dir.join(profiles::FILES_DIR))?;
        let files = FileStore::new(dir.join(profiles::FILES_DIR));
        // Temporary files of attachment writes interrupted by a crash.
        files.sweep_temps();
        // The store was moved as a whole (e.g. on an upgrade from before 0.13.0): settings paths follow it.
        if let Some(old) = meta.moved_from.as_deref() {
            store::settings::rebase_paths(&conn, old, &dir.to_string_lossy())?;
            self.profiles.set_moved_from(&meta.id, None)?;
        }
        self.profiles.set_last(&meta.id)?;
        #[cfg(desktop)]
        if let Err(e) = crate::flow_claude::apply(&conn) {
            log::warn!(
                "Flow: Claude folder from settings not applied: {}",
                e.log_line()
            );
        }
        let mut guard = self
            .session
            .lock()
            .map_err(|_| AppError::Other(tr!(SessionUnavailable)))?;
        *guard = Some(Session {
            meta,
            conn,
            key,
            files,
            dir,
        });
        drop(guard);
        self.tell_session(true);
        Ok(())
    }

    fn tell_session(&self, open: bool) {
        if let Some(f) = self.on_session.get() {
            f(open);
        }
    }

    /// Signs in to a profile. If it is already open (window reloaded, F5), the session and agents stay as they were; if
    /// another one is open, it is locked first. Returns `true` if the session was opened anew.
    pub fn unlock(&self, meta: ProfileMeta, key: SecretKey) -> AppResult<bool> {
        if self.unlocked_id().as_deref() == Some(meta.id.as_str()) {
            return Ok(false);
        }
        self.lock();
        self.open_session(meta, key)?;
        Ok(true)
    }

    /// Relaunch after an update: opens the same profile with the passed key, but only if the data folder is free, as
    /// for a regular sign-in. Another PC might have opened it during the restart; then the password is required.
    pub fn resume(&self, profile: &str, key: SecretKey) -> AppResult<()> {
        self.ready()?;
        let meta = self.profiles.get(profile)?;
        self.unlock(meta, key).map(|_| ())
    }

    /// Deletes a profile. The password is checked first: a mistake in it must not close the open profile (and stop its
    /// agents).
    pub fn delete_profile(&self, id: &str, password: &str) -> AppResult<()> {
        let meta = self.profiles.get(id)?;
        self.profiles
            .vault_of(&meta)?
            .unlock_with_password(password)?;
        if self.unlocked_id().as_deref() == Some(id) {
            self.lock();
        }
        self.profiles.delete(id, password)
    }

    pub fn lock(&self) {
        // First whoever works from another device: nothing of theirs may outlive the session.
        self.tell_session(false);
        // Agents run on behalf of the profile and stop along with it.
        #[cfg(desktop)]
        {
            self.terminals.close_all();
            crate::flow_claude::clear();
        }
        if let Ok(mut g) = self.session.lock() {
            if let Some(dir) = g.as_ref().and_then(|s| self.notes_folder(s)) {
                datadir::release_lock(&dir, &self.host);
            }
            *g = None;
        }
        self.clear_temp();
    }

    /// Temporary decrypted copies (for "Open file") are removed on lock and quit.
    pub fn clear_temp(&self) {
        let _ = std::fs::remove_dir_all(&self.temp_dir);
    }

    pub fn unlocked_id(&self) -> Option<String> {
        self.session
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|s| s.meta.id.clone()))
    }

    /// Moves the profile store to another folder (the "Reports folder" setting): copy → verify → switch → delete the
    /// old one. A failure before the switch leaves everything as it was.
    pub fn move_storage(&self, new_parent: &Path) -> AppResult<ProfileMeta> {
        // The profile is closed for the time of the copy.
        self.tell_session(false);
        let mut guard = self
            .session
            .lock()
            .map_err(|_| AppError::Other(tr!(SessionUnavailable)))?;
        let session = guard.take().ok_or(AppError::Locked)?;
        let Session {
            meta,
            conn,
            key,
            dir: old_dir,
            ..
        } = session;
        let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
        drop(conn);
        let target = new_parent.join(format!("Workflowice-{}", meta.login));
        // On failure, only a folder we created may be removed, never an existing one.
        let created_by_us = !target.exists();
        let result = (|| -> AppResult<()> {
            if target.starts_with(&old_dir) {
                return Err(AppError::Invalid(tr!(StoreNested)));
            }
            if target.exists() && std::fs::read_dir(&target)?.next().is_some() {
                return Err(AppError::Conflict(tr!(
                    DirNotEmpty,
                    path = target.display()
                )));
            }
            let copied = fsutil::copy_dir(&old_dir, &target)?;
            if copied != fsutil::count_files(&old_dir)? {
                return Err(AppError::Other(tr!(MoveCopyIncomplete)));
            }
            Ok(())
        })();
        if let Err(e) = result {
            if created_by_us && target.exists() && !target.starts_with(&old_dir) {
                let _ = std::fs::remove_dir_all(&target);
            }
            drop(guard);
            self.open_session(meta, key)?;
            return Err(e);
        }
        let default_dir = self.data_dir.join("profiles").join(&meta.id);
        let new_dir = if target == default_dir {
            None
        } else {
            Some(target.to_string_lossy().to_string())
        };
        self.profiles.set_storage_dir(&meta.id, new_dir)?;
        // A report or notes export folder inside the old store moves along with it.
        self.profiles
            .set_moved_from(&meta.id, Some(old_dir.to_string_lossy().into_owned()))?;
        let _ = std::fs::remove_dir_all(&old_dir);
        let meta = self.profiles.get(&meta.id)?;
        drop(guard);
        self.open_session(meta.clone(), key)?;
        Ok(meta)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> (tempfile::TempDir, AppState) {
        let d = tempfile::tempdir().unwrap();
        let mut s = AppState::new(d.path().join("data"), false, d.path().join("tmp")).unwrap();
        s.kdf = KdfParams::fast_for_tests();
        (d, s)
    }

    #[test]
    fn whoever_depends_on_an_open_profile_is_told_when_it_opens_and_before_it_locks() {
        let (_d, s) = state();
        let (tx, rx) = std::sync::mpsc::channel();
        let _ = s
            .on_session
            .set(Box::new(move |open| tx.send(open).unwrap()));
        let (meta, nv) = s
            .profiles
            .create("alice", "Alice", "secret-pass-1", s.kdf)
            .unwrap();
        s.unlock(meta, nv.data_key).unwrap();
        assert_eq!(rx.try_iter().last(), Some(true));
        s.lock();
        assert_eq!(rx.try_iter().last(), Some(false));
    }

    #[test]
    fn locking_removes_the_decrypted_copies_of_opened_attachments() {
        let (_d, s) = state();
        let copy = s.temp_dir.join("id").join("scan.pdf");
        fsutil::write_atomic(&copy, b"decrypted").unwrap();
        s.lock();
        assert!(!s.temp_dir.exists());
    }

    #[test]
    fn signing_in_again_to_the_open_profile_keeps_agents_running() {
        let (_d, s) = state();
        let (meta, nv) = s
            .profiles
            .create("alice", "Аліса", "secret-pass-1", s.kdf)
            .unwrap();
        let (other, onv) = s
            .profiles
            .create("petro", "Петро", "secret-pass-2", s.kdf)
            .unwrap();
        assert!(s.unlock(meta.clone(), nv.data_key.clone()).unwrap());
        let spec = crate::flow::spec::Spec {
            program: "/bin/sh".into(),
            args: vec!["-c".into(), "sleep 30".into()],
            cwd: std::env::temp_dir(),
            env: vec![],
            own_screen: false,
        };
        s.terminals
            .start(7, &spec, (80, 24), |_| {}, |_| {})
            .unwrap();
        // The window was reloaded and the user signs in to the same profile again.
        assert!(!s.unlock(meta, nv.data_key).unwrap());
        assert!(
            s.terminals
                .statuses()
                .iter()
                .any(|t| t.id == 7 && t.running),
            "the agent should not have stopped"
        );
        assert!(s.with(|_| Ok(())).is_ok());
        // Another profile: the current one is locked along with its agents.
        assert!(s.unlock(other, onv.data_key).unwrap());
        assert!(
            !s.terminals
                .statuses()
                .iter()
                .any(|t| t.id == 7 && t.running)
        );
    }

    /// A profile connected to sync by installation `install`; returns the state and sign-in data.
    fn synced_profile(
        install: &str,
    ) -> (
        tempfile::TempDir,
        AppState,
        ProfileMeta,
        crate::crypto::SecretKey,
    ) {
        let (d, mut s) = state();
        s.install_id = Some(install.into());
        let (meta, nv) = s
            .profiles
            .create("alice", "Аліса", "secret-pass-1", s.kdf)
            .unwrap();
        s.unlock(meta.clone(), nv.data_key.clone()).unwrap();
        s.with(|x| {
            crate::sync::outbox::enable(&x.conn, 1)?;
            crate::sync::outbox::set_meta(&x.conn, "token", "t0k")
        })
        .unwrap();
        s.lock();
        (d, s, meta, nv.data_key)
    }

    fn token(s: &AppState) -> Option<String> {
        s.with(|x| crate::sync::outbox::meta(&x.conn, "token"))
            .unwrap()
    }

    #[test]
    fn reopening_or_restoring_on_the_same_install_keeps_sync_connected() {
        let (_d, s, meta, key) = synced_profile("0123456789abcdef0123456789abcdef");
        s.unlock(meta, key).unwrap();
        assert_eq!(token(&s).as_deref(), Some("t0k"));
        assert!(
            !s.with(|x| crate::sync::install::is_copied(&x.conn))
                .unwrap()
        );
    }

    #[test]
    fn a_profile_opened_by_another_install_is_disconnected_once() {
        let (_d, mut s, meta, key) = synced_profile("0123456789abcdef0123456789abcdef");
        // The same data folder is opened by another installation (a copied folder, a backup on a second PC).
        s.install_id = Some("fedcba9876543210fedcba9876543210".into());
        s.unlock(meta.clone(), key.clone()).unwrap();
        assert_eq!(token(&s), None);
        assert!(
            s.with(|x| crate::sync::install::is_copied(&x.conn))
                .unwrap()
        );
        // F5 (same profile) and a repeated sign-in from the same installation don't disconnect anything.
        s.with(|x| crate::sync::outbox::set_meta(&x.conn, "token", "new"))
            .unwrap();
        s.lock();
        s.unlock(meta, key).unwrap();
        assert_eq!(token(&s).as_deref(), Some("new"));
    }

    #[test]
    fn locked_state_refuses_data_access() {
        let (_d, s) = state();
        assert!(matches!(s.with(|_| Ok(())), Err(AppError::Locked)));
    }

    #[test]
    fn move_storage_keeps_data_and_switches_location() {
        let (d, s) = state();
        let (meta, nv) = s
            .profiles
            .create("alice", "Аліса", "secret-pass-1", s.kdf)
            .unwrap();
        s.open_session(meta, nv.data_key).unwrap();
        s.with(|x| {
            store::messages::add_text(&x.conn, "2026-11-30", "до перенесення", &[], 1).map(|_| ())
        })
        .unwrap();
        let reports = s.with(|x| Ok(x.dir.join("Reports"))).unwrap();
        s.with(|x| {
            store::settings::set(
                &x.conn,
                "exportDir",
                &serde_json::json!(reports.to_string_lossy()),
            )
        })
        .unwrap();
        let moved = s.move_storage(&d.path().join("Документи")).unwrap();
        let export = s
            .with(|x| store::settings::get(&x.conn, "exportDir"))
            .unwrap()
            .unwrap();
        assert_eq!(
            export.as_str().unwrap(),
            d.path()
                .join("Документи/Workflowice-alice/Reports")
                .to_string_lossy(),
            "the reports folder inside the store moved with it"
        );
        assert_eq!(s.profiles.get(&moved.id).unwrap().moved_from, None);
        assert!(
            moved
                .storage_dir
                .as_deref()
                .unwrap()
                .ends_with("Workflowice-alice")
        );
        let body = s
            .with(|x| {
                Ok(store::messages::list_day(&x.conn, "2026-11-30")?[0]
                    .body
                    .clone())
            })
            .unwrap();
        assert_eq!(body, "до перенесення");
        assert!(
            !d.path().join("data/profiles").join(&moved.id).exists(),
            "the old folder is removed"
        );
    }

    #[test]
    fn move_storage_into_non_empty_folder_is_refused_and_session_survives() {
        let (d, s) = state();
        let (meta, nv) = s
            .profiles
            .create("alice", "Аліса", "secret-pass-1", s.kdf)
            .unwrap();
        s.open_session(meta, nv.data_key).unwrap();
        let busy = d.path().join("Документи/Workflowice-alice");
        std::fs::create_dir_all(&busy).unwrap();
        std::fs::write(busy.join("чуже.txt"), b"x").unwrap();
        let r = s.move_storage(&d.path().join("Документи"));
        assert!(matches!(r, Err(AppError::Conflict(_))), "{:?}", r.err());
        assert!(s.with(|_| Ok(())).is_ok(), "session reopened");
        assert!(
            busy.join("чуже.txt").exists(),
            "other people's files are left alone"
        );
    }

    #[test]
    fn notes_folder_is_marked_open_while_profile_is_open_and_freed_on_lock() {
        let (d, s) = state();
        let (meta, nv) = s
            .profiles
            .create("alice", "Аліса", "secret-pass-1", s.kdf)
            .unwrap();
        s.open_session(meta, nv.data_key).unwrap();
        let notes_dir = d.path().join("Нотатки");
        std::fs::create_dir_all(&notes_dir).unwrap();
        s.with(|x| {
            crate::notes::set_storage(
                &x.conn,
                &crate::notes::Storage::Folder {
                    path: notes_dir.display().to_string(),
                },
            )
        })
        .unwrap();
        s.heartbeat();
        assert!(
            datadir::busy_by_other(&notes_dir, "інший-пк", store::now_ms()).is_some(),
            "another PC sees the folder is open"
        );
        s.lock();
        assert!(
            datadir::busy_by_other(&notes_dir, "інший-пк", store::now_ms()).is_none(),
            "free after quitting"
        );
    }

    #[test]
    fn app_settings_have_defaults_and_persist() {
        let (_d, s) = state();
        // Empty means no language chosen yet: the UI takes the system language.
        assert_eq!(s.app_settings().ui_lang, "");
        assert!(s.app_settings().close_to_tray);
        let mut a = s.app_settings();
        a.ui_lang = "en".into();
        s.save_app_settings(&a).unwrap();
        assert_eq!(s.app_settings().ui_lang, "en");
    }

    #[test]
    fn missing_chosen_dir_is_not_created_and_blocks_profiles() {
        let d = tempfile::tempdir().unwrap();
        let gone = d.path().join("usb").join("Workflowice");
        let problem = datadir::check_available(&gone);
        let s = AppState::with_location(
            gone.clone(),
            false,
            d.path().join("tmp"),
            Some(d.path().into()),
            problem,
            1,
        )
        .unwrap();
        assert!(
            !gone.exists(),
            "we don't create an empty folder in place of the disk"
        );
        assert!(matches!(s.problem(), Some(Problem::Missing { .. })));
        assert!(matches!(s.ready(), Err(AppError::Conflict(_))));
        s.heartbeat();
        assert!(!gone.exists());
    }

    #[test]
    fn dir_open_on_other_pc_is_busy_until_taken_over() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("data");
        std::fs::create_dir_all(&dir).unwrap();
        let now = store::now_ms();
        datadir::touch_lock(&dir, "інший-пк", now).unwrap();
        let s = AppState::with_location(
            dir.clone(),
            false,
            d.path().join("tmp"),
            None,
            None,
            now + 1_000,
        )
        .unwrap();
        assert!(matches!(s.problem(), Some(Problem::Busy { ref host, .. }) if host == "інший-пк"));
        assert!(s.ready().is_err());
        s.take_over().unwrap();
        assert!(s.ready().is_ok());
        assert!(
            datadir::busy_by_other(&dir, "інший-пк", now + 2_000).is_some(),
            "now the marker is ours"
        );
        s.release_data_dir();
        assert!(!dir.join(datadir::LOCK_FILE).exists());
    }

    #[test]
    fn a_wrong_password_on_delete_keeps_the_open_profile_open() {
        let (_d, s) = state();
        let (meta, nv) = s
            .profiles
            .create("alice", "Аліса", "secret-pass-1", s.kdf)
            .unwrap();
        s.unlock(meta.clone(), nv.data_key).unwrap();
        assert!(s.delete_profile(&meta.id, "не той").is_err());
        assert_eq!(
            s.unlocked_id().as_deref(),
            Some(meta.id.as_str()),
            "the profile stayed open"
        );
        s.delete_profile(&meta.id, "secret-pass-1").unwrap();
        assert_eq!(s.unlocked_id(), None);
        assert!(s.profiles.get(&meta.id).is_err());
    }

    #[test]
    fn resuming_after_an_update_refuses_a_data_dir_taken_by_another_pc() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("data");
        let mut s = AppState::new(dir.clone(), false, d.path().join("tmp")).unwrap();
        s.kdf = KdfParams::fast_for_tests();
        let (meta, nv) = s
            .profiles
            .create("alice", "Аліса", "secret-pass-1", s.kdf)
            .unwrap();
        // While the new version was starting, another PC opened the folder.
        datadir::touch_lock(&dir, "інший-пк", store::now_ms() + 1_000).unwrap();
        let after = AppState::with_location(
            dir.clone(),
            false,
            d.path().join("tmp3"),
            None,
            None,
            store::now_ms() + 2_000,
        )
        .unwrap();
        assert!(after.resume(&meta.id, nv.data_key.clone()).is_err());
        assert_eq!(
            after.unlocked_id(),
            None,
            "profile not opened — password sign-in"
        );
        // The folder is free, so the profile opens.
        std::fs::remove_file(dir.join(datadir::LOCK_FILE)).unwrap();
        let free = AppState::with_location(
            dir,
            false,
            d.path().join("tmp4"),
            None,
            None,
            store::now_ms(),
        )
        .unwrap();
        free.resume(&meta.id, nv.data_key).unwrap();
        assert_eq!(free.unlocked_id().as_deref(), Some(meta.id.as_str()));
    }

    #[test]
    fn opening_dir_sets_own_lock() {
        let d = tempfile::tempdir().unwrap();
        let s = AppState::with_location(
            d.path().join("data"),
            false,
            d.path().join("tmp"),
            None,
            None,
            5,
        )
        .unwrap();
        assert!(s.problem().is_none());
        assert!(datadir::busy_by_other(&s.data_dir, "інший-пк", 6).is_some());
    }

    #[test]
    fn opening_dir_records_this_version() {
        let d = tempfile::tempdir().unwrap();
        let s = AppState::with_location(
            d.path().join("data"),
            false,
            d.path().join("tmp"),
            None,
            None,
            5,
        )
        .unwrap();
        assert_eq!(
            datadir::read_version(&s.data_dir).unwrap().newest,
            APP_VERSION
        );
    }

    #[test]
    fn data_used_by_newer_version_is_held_until_person_agrees() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("data");
        std::fs::create_dir_all(&dir).unwrap();
        datadir::stamp_version(&dir, "999.0.0", "ноутбук", 1).unwrap();
        let s = AppState::with_location(dir.clone(), false, d.path().join("tmp"), None, None, 5)
            .unwrap();
        assert!(
            matches!(s.problem(), Some(Problem::Older { ref newest, ref ours, ref host, .. })
            if newest == "999.0.0" && ours == APP_VERSION && host == "ноутбук")
        );
        assert!(s.ready().is_err());
        assert!(
            !dir.join(datadir::LOCK_FILE).exists(),
            "until the user agreed, the folder isn't ours"
        );
        s.accept_older().unwrap();
        assert!(s.ready().is_ok());
        assert!(dir.join(datadir::LOCK_FILE).exists());
        assert_eq!(
            datadir::read_version(&dir).unwrap().newest,
            "999.0.0",
            "an old version doesn't downgrade the marker"
        );
    }

    #[test]
    fn taking_over_from_other_pc_still_warns_about_newer_version() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("data");
        std::fs::create_dir_all(&dir).unwrap();
        let now = store::now_ms();
        datadir::touch_lock(&dir, "інший-пк", now).unwrap();
        datadir::stamp_version(&dir, "999.0.0", "інший-пк", now).unwrap();
        let s = AppState::with_location(
            dir.clone(),
            false,
            d.path().join("tmp"),
            None,
            None,
            now + 1_000,
        )
        .unwrap();
        assert!(matches!(s.problem(), Some(Problem::Busy { .. })));
        s.take_over().unwrap();
        assert!(matches!(s.problem(), Some(Problem::Older { .. })));
        s.accept_older().unwrap();
        assert!(s.ready().is_ok());
    }
}
