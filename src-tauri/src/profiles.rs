//! Profile list (`profiles.json`) and profile folders.
//!
//! The list keeps in the clear only what the profile picker needs before sign-in: login, name and avatar color.
//! Everything else is in the profile's encrypted store.

use crate::tr;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::crypto::KdfParams;
use crate::error::{AppError, AppResult};
use crate::fsutil;
use crate::vault::{NewVault, Vault};

pub const INDEX_FILE: &str = "profiles.json";
pub const VAULT_FILE: &str = "vault.json";
pub const DB_FILE: &str = "data.db";
pub const FILES_DIR: &str = "files";

/// Profile identifier, also the name of its folder: only letters, digits, `-` and `_` (UUIDs and older ids).
/// Values from untrusted files (backup, data folder) are checked with this, otherwise `../..` or an absolute path in
/// `profiles.json` would point the import at a folder elsewhere on disk.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}
pub const BACKUPS_DIR: &str = "backups";

const COLORS: [&str; 8] = [
    "#5b5ff0", "#0e9384", "#d9622b", "#c8336b", "#7c4dcc", "#2f80c2", "#b7791f", "#3d8b40",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProfileMeta {
    pub id: String,
    pub login: String,
    pub name: String,
    pub color: String,
    /// Store folder, if the user moved it (the "Reports folder" setting); otherwise the default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub storage_dir: Option<String>,
    pub created_at: i64,
    /// Where the store was moved from as a whole (by another program or by hand): on the next sign-in, paths in the
    /// profile settings that pointed inside the old folder are rewritten.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moved_from: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileIndex {
    #[serde(default = "one")]
    pub version: u32,
    pub last_profile: Option<String>,
    pub profiles: Vec<ProfileMeta>,
}
fn one() -> u32 {
    1
}

pub struct ProfileStore {
    root: PathBuf,
}

pub fn validate_login(login: &str) -> AppResult<()> {
    let ok_len = (2..=32).contains(&login.chars().count());
    let ok_chars = login
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "._-".contains(c));
    if !ok_len || !ok_chars {
        return Err(AppError::Invalid(tr!(LoginRules)));
    }
    Ok(())
}

pub fn validate_name(name: &str) -> AppResult<String> {
    let n = name.trim();
    if n.is_empty() || n.chars().count() > 60 {
        return Err(AppError::Invalid(tr!(ProfileNameRules)));
    }
    Ok(n.to_string())
}

impl ProfileStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn load(&self) -> AppResult<ProfileIndex> {
        let p = self.root.join(INDEX_FILE);
        if !p.exists() {
            return Ok(ProfileIndex {
                version: 1,
                ..Default::default()
            });
        }
        let index: ProfileIndex = serde_json::from_slice(&std::fs::read(p)?)?;
        // The file may come from elsewhere (data folder on another disk, a backup), and the id becomes a folder name.
        if index.profiles.iter().any(|m| !valid_id(&m.id)) {
            return Err(AppError::Invalid(tr!(ProfilesListTampered)));
        }
        Ok(index)
    }

    pub fn save(&self, index: &ProfileIndex) -> AppResult<()> {
        fsutil::write_atomic(
            &self.root.join(INDEX_FILE),
            &serde_json::to_vec_pretty(index)?,
        )
    }

    pub fn get(&self, id: &str) -> AppResult<ProfileMeta> {
        self.load()?
            .profiles
            .into_iter()
            .find(|p| p.id == id)
            .ok_or_else(|| AppError::NotFound(tr!(WhatProfile)))
    }

    pub fn dir_of(&self, meta: &ProfileMeta) -> PathBuf {
        match &meta.storage_dir {
            Some(d) => PathBuf::from(d),
            None => self.root.join("profiles").join(&meta.id),
        }
    }

    pub fn create(
        &self,
        login: &str,
        name: &str,
        password: &str,
        kdf: KdfParams,
    ) -> AppResult<(ProfileMeta, NewVault)> {
        validate_login(login)?;
        let name = validate_name(name)?;
        let mut index = self.load()?;
        if index.profiles.iter().any(|p| p.login == login) {
            return Err(AppError::Conflict(tr!(ProfileExists, login = login)));
        }
        let nv = Vault::create(password, kdf)?;
        let meta = ProfileMeta {
            id: uuid::Uuid::new_v4().to_string(),
            login: login.to_string(),
            name,
            color: COLORS[index.profiles.len() % COLORS.len()].to_string(),
            storage_dir: None,
            moved_from: None,
            created_at: chrono::Utc::now().timestamp_millis(),
        };
        let dir = self.dir_of(&meta);
        std::fs::create_dir_all(dir.join(FILES_DIR))?;
        nv.vault.save(&dir.join(VAULT_FILE))?;
        index.profiles.push(meta.clone());
        index.last_profile = Some(meta.id.clone());
        self.save(&index)?;
        Ok((meta, nv))
    }

    pub fn vault_of(&self, meta: &ProfileMeta) -> AppResult<Vault> {
        Vault::load(&self.dir_of(meta).join(VAULT_FILE))
    }

    pub fn rename(&self, id: &str, name: &str) -> AppResult<ProfileMeta> {
        let name = validate_name(name)?;
        let mut index = self.load()?;
        let p = index
            .profiles
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or_else(|| AppError::NotFound(tr!(WhatProfile)))?;
        p.name = name;
        let out = p.clone();
        self.save(&index)?;
        Ok(out)
    }

    pub fn set_last(&self, id: &str) -> AppResult<()> {
        let mut index = self.load()?;
        index.last_profile = Some(id.to_string());
        self.save(&index)
    }

    pub fn set_moved_from(&self, id: &str, from: Option<String>) -> AppResult<()> {
        let mut index = self.load()?;
        let p = index
            .profiles
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or_else(|| AppError::NotFound(tr!(WhatProfile)))?;
        p.moved_from = from;
        self.save(&index)
    }

    pub fn set_storage_dir(&self, id: &str, dir: Option<String>) -> AppResult<()> {
        let mut index = self.load()?;
        let p = index
            .profiles
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or_else(|| AppError::NotFound(tr!(WhatProfile)))?;
        p.storage_dir = dir;
        self.save(&index)
    }

    /// Deletes the profile with all its history; requires this profile's password.
    pub fn delete(&self, id: &str, password: &str) -> AppResult<()> {
        let meta = self.get(id)?;
        self.vault_of(&meta)?.unlock_with_password(password)?;
        let dir = self.dir_of(&meta);
        if dir.exists() {
            std::fs::remove_dir_all(&dir)?;
        }
        let mut index = self.load()?;
        index.profiles.retain(|p| p.id != id);
        if index.last_profile.as_deref() == Some(id) {
            index.last_profile = index.profiles.first().map(|p| p.id.clone());
        }
        self.save(&index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> (tempfile::TempDir, ProfileStore) {
        let d = tempfile::tempdir().unwrap();
        let s = ProfileStore::new(d.path());
        (d, s)
    }
    const K: KdfParams = KdfParams::fast_for_tests();

    #[test]
    fn create_makes_vault_and_becomes_last() {
        let (_d, s) = store();
        let (m, _) = s.create("alice", "Аліса", "secret-pass-1", K).unwrap();
        assert!(s.dir_of(&m).join(VAULT_FILE).exists());
        assert_eq!(
            s.load().unwrap().last_profile.as_deref(),
            Some(m.id.as_str())
        );
    }

    #[test]
    fn duplicate_login_is_rejected() {
        let (_d, s) = store();
        s.create("alice", "Аліса", "secret-pass-1", K).unwrap();
        assert!(matches!(
            s.create("alice", "Інша", "secret-pass-2", K),
            Err(AppError::Conflict(_))
        ));
    }

    #[test]
    fn invalid_login_is_rejected() {
        assert!(validate_login("Аліса").is_err());
        assert!(validate_login("a").is_err());
        assert!(validate_login("alice.k-2").is_ok());
    }

    #[test]
    fn rename_changes_only_name() {
        let (_d, s) = store();
        let (m, _) = s.create("alice", "Аліса", "secret-pass-1", K).unwrap();
        let r = s.rename(&m.id, "  Аліса К. ").unwrap();
        assert_eq!(r.name, "Аліса К.");
        assert_eq!(r.login, "alice");
    }

    #[test]
    fn delete_requires_correct_password_and_removes_history() {
        let (_d, s) = store();
        let (m, _) = s.create("alice", "Аліса", "secret-pass-1", K).unwrap();
        let dir = s.dir_of(&m);
        assert!(matches!(
            s.delete(&m.id, "wrong-pass"),
            Err(AppError::WrongSecret)
        ));
        assert!(dir.exists());
        s.delete(&m.id, "secret-pass-1").unwrap();
        assert!(!dir.exists());
        assert!(s.load().unwrap().profiles.is_empty());
    }
}
