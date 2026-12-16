//! Profile data key vault (`vault.json`): two encrypted copies of the data key, one for the password and one for the
//! recovery key. The data key itself is never stored in the clear.

use crate::tr;
use std::path::Path;

use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::crypto::{self, KEY_LEN, KdfParams, SecretKey};
use crate::error::{AppError, AppResult};

// Former product name, needed to open existing vaults: these labels are part of the data format, and with different ones
// no existing password would work. Do not rename.
const AAD_PASSWORD: &[u8] = b"timetracker/vault/password/v1";
const AAD_RECOVERY: &[u8] = b"timetracker/vault/recovery/v1";
/// For new passwords only (a new profile, a password change or reset): unlocking doesn't check the length, because
/// earlier versions accepted six characters. The UI has the same number in `src/lib/password.ts`.
pub const MIN_PASSWORD_LEN: usize = 10;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Vault {
    pub version: u32,
    pub kdf: KdfParams,
    pw_salt: String,
    pw_wrapped: String,
    rec_salt: String,
    rec_wrapped: String,
}

pub struct NewVault {
    pub vault: Vault,
    pub data_key: SecretKey,
    pub recovery_key: Zeroizing<String>,
}

fn b64(b: &[u8]) -> String {
    data_encoding::BASE64.encode(b)
}
fn unb64(s: &str) -> AppResult<Vec<u8>> {
    data_encoding::BASE64
        .decode(s.as_bytes())
        .map_err(|_| AppError::Crypto(tr!(VaultDamaged)))
}

fn to_key(bytes: Vec<u8>) -> AppResult<SecretKey> {
    let bytes = Zeroizing::new(bytes);
    let arr: [u8; KEY_LEN] = bytes
        .as_slice()
        .try_into()
        .map_err(|_| AppError::Crypto(tr!(CryptoDataKeyLength)))?;
    Ok(Zeroizing::new(arr))
}

pub fn check_password_strength(password: &str) -> AppResult<()> {
    if password.chars().count() < MIN_PASSWORD_LEN {
        return Err(AppError::Invalid(tr!(
            PasswordTooShort,
            min = MIN_PASSWORD_LEN
        )));
    }
    Ok(())
}

impl Vault {
    /// New profile: a random data key wrapped by the password and a freshly generated recovery key.
    pub fn create(password: &str, kdf: KdfParams) -> AppResult<NewVault> {
        check_password_strength(password)?;
        let data_key = crypto::random_key();
        let recovery_key = crypto::generate_recovery_key();
        let mut vault = Vault {
            version: 1,
            kdf,
            pw_salt: String::new(),
            pw_wrapped: String::new(),
            rec_salt: String::new(),
            rec_wrapped: String::new(),
        };
        vault.wrap_with_password(&data_key, password)?;
        let rec_salt = crypto::random_bytes::<16>();
        let rec_kek = crypto::derive_key(
            crypto::normalize_recovery_key(&recovery_key).as_bytes(),
            &rec_salt,
            kdf,
        )?;
        vault.rec_salt = b64(&rec_salt);
        vault.rec_wrapped = b64(&crypto::seal(&rec_kek, data_key.as_ref(), AAD_RECOVERY)?);
        Ok(NewVault {
            vault,
            data_key,
            recovery_key,
        })
    }

    fn wrap_with_password(&mut self, data_key: &SecretKey, password: &str) -> AppResult<()> {
        let salt = crypto::random_bytes::<16>();
        let kek = crypto::derive_key(password.as_bytes(), &salt, self.kdf)?;
        self.pw_salt = b64(&salt);
        self.pw_wrapped = b64(&crypto::seal(&kek, data_key.as_ref(), AAD_PASSWORD)?);
        Ok(())
    }

    pub fn unlock_with_password(&self, password: &str) -> AppResult<SecretKey> {
        let kek = crypto::derive_key(password.as_bytes(), &unb64(&self.pw_salt)?, self.kdf)?;
        to_key(crypto::open(&kek, &unb64(&self.pw_wrapped)?, AAD_PASSWORD)?)
    }

    pub fn unlock_with_recovery(&self, recovery_key: &str) -> AppResult<SecretKey> {
        let norm = crypto::normalize_recovery_key(recovery_key);
        let kek = crypto::derive_key(norm.as_bytes(), &unb64(&self.rec_salt)?, self.kdf)?;
        to_key(crypto::open(
            &kek,
            &unb64(&self.rec_wrapped)?,
            AAD_RECOVERY,
        )?)
    }

    /// New password for the same data key (after signing in with the password or the recovery key).
    pub fn set_password(&mut self, data_key: &SecretKey, new_password: &str) -> AppResult<()> {
        check_password_strength(new_password)?;
        self.wrap_with_password(data_key, new_password)
    }

    pub fn load(path: &Path) -> AppResult<Vault> {
        Ok(serde_json::from_slice(&std::fs::read(path)?)?)
    }

    /// Atomic write (a temporary file, then a rename), so a crash can't leave the profile without a key.
    pub fn save(&self, path: &Path) -> AppResult<()> {
        crate::fsutil::write_atomic(path, &serde_json::to_vec_pretty(self)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fast() -> KdfParams {
        KdfParams::fast_for_tests()
    }

    #[test]
    fn password_unlocks_the_same_data_key() {
        let nv = Vault::create("correct horse", fast()).unwrap();
        assert_eq!(
            *nv.vault.unlock_with_password("correct horse").unwrap(),
            *nv.data_key
        );
    }

    #[test]
    fn wrong_password_is_rejected() {
        let nv = Vault::create("correct horse", fast()).unwrap();
        assert!(matches!(
            nv.vault.unlock_with_password("wrong horse"),
            Err(AppError::WrongSecret)
        ));
    }

    #[test]
    fn recovery_key_unlocks_even_when_typed_messily() {
        let nv = Vault::create("correct horse", fast()).unwrap();
        let typed = nv.recovery_key.to_lowercase().replace('-', " ");
        assert_eq!(
            *nv.vault.unlock_with_recovery(&typed).unwrap(),
            *nv.data_key
        );
    }

    #[test]
    fn reset_password_with_recovery_key_keeps_data_key() {
        let mut nv = Vault::create("forgotten1", fast()).unwrap();
        let dk = nv.vault.unlock_with_recovery(&nv.recovery_key).unwrap();
        nv.vault.set_password(&dk, "brand-new-pass").unwrap();
        assert_eq!(
            *nv.vault.unlock_with_password("brand-new-pass").unwrap(),
            *nv.data_key
        );
        assert!(nv.vault.unlock_with_password("forgotten1").is_err());
    }

    #[test]
    fn short_password_is_rejected() {
        assert!(matches!(
            Vault::create("nine char", fast()),
            Err(AppError::Invalid(_))
        ));
        let mut nv = Vault::create("ten chars!", fast()).unwrap();
        assert!(matches!(
            nv.vault.set_password(&nv.data_key, "nine char"),
            Err(AppError::Invalid(_))
        ));
        assert!(nv.vault.unlock_with_password("ten chars!").is_ok());
    }

    #[test]
    fn a_short_password_set_under_the_old_minimum_still_unlocks() {
        let mut nv = Vault::create("long enough", fast()).unwrap();
        nv.vault.wrap_with_password(&nv.data_key, "old123").unwrap();
        assert_eq!(
            *nv.vault.unlock_with_password("old123").unwrap(),
            *nv.data_key
        );
    }

    #[test]
    fn vault_survives_save_and_load() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("vault.json");
        let nv = Vault::create("secret-pass", fast()).unwrap();
        nv.vault.save(&p).unwrap();
        let loaded = Vault::load(&p).unwrap();
        assert_eq!(
            *loaded.unlock_with_password("secret-pass").unwrap(),
            *nv.data_key
        );
    }

    /// Data created by TimeTracker, the app's former name (before 0.13.0), opens with the same password and recovery key.
    /// The sample was produced by TimeTracker 0.12.0 code (made-up password, fast KDF parameters).
    #[test]
    fn timetracker_vault_unlocks_with_its_password_and_recovery_key() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/timetracker-0.12");
        let v = Vault::load(&dir.join("vault.json")).unwrap();
        let by_pw = v
            .unlock_with_password("fixture-pass-123")
            .expect("TimeTracker password works");
        let rec = std::fs::read_to_string(dir.join("recovery-key.txt")).unwrap();
        let by_rec = v
            .unlock_with_recovery(rec.trim())
            .expect("TimeTracker recovery key works");
        assert_eq!(*by_pw, *by_rec);
        let files = crate::files::FileStore::new(&dir);
        let id = std::fs::read_to_string(dir.join("file-id.txt")).unwrap();
        let got = files
            .get(&by_pw, id.trim())
            .expect("TimeTracker attachment is readable");
        assert_eq!(String::from_utf8(got).unwrap(), "вкладення з TimeTracker");
    }
}
