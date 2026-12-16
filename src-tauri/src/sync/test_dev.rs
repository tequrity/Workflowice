//! A device for sync tests: in-memory profile database, attachments folder and data key.

use std::sync::{Arc, Mutex};

use rusqlite::Connection;

use super::engine::{Conf, Db, Round, load, round};
use crate::crypto::{SecretKey, random_key};
use crate::db::open_memory_for_tests;
use crate::error::AppResult;
use crate::files::FileStore;

pub struct Inner {
    pub c: Connection,
    pub files: FileStore,
    pub key: SecretKey,
}

#[derive(Clone)]
/// The second field holds the temporary folder (attachments, profile folder) while the device lives.
pub struct Dev(pub Arc<Mutex<Inner>>, pub Arc<tempfile::TempDir>);

impl Db for Dev {
    fn with<T>(
        &self,
        f: impl FnOnce(&Connection, &FileStore, &SecretKey) -> AppResult<T>,
    ) -> AppResult<T> {
        let g = self.0.lock().unwrap();
        f(&g.c, &g.files, &g.key)
    }
}

impl Default for Dev {
    fn default() -> Self {
        Self::new()
    }
}

impl Dev {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let files = FileStore::new(dir.path().join("files"));
        std::fs::create_dir_all(files.dir()).unwrap();
        Dev(
            Arc::new(Mutex::new(Inner {
                c: open_memory_for_tests(),
                files,
                key: random_key(),
            })),
            Arc::new(dir),
        )
    }

    /// This device's profile folder.
    pub fn dir(&self) -> &std::path::Path {
        self.1.path()
    }

    pub fn c<T>(&self, f: impl FnOnce(&Connection) -> T) -> T {
        f(&self.0.lock().unwrap().c)
    }

    pub fn conf(&self) -> Conf {
        self.with(|c, _, _| load(c)).unwrap().expect("linked")
    }

    pub async fn sync(&self) -> Round {
        let conf = self.conf();
        round(self, &conf, true, true).await.unwrap()
    }
}
