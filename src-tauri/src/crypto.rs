//! Encryption: passwords are stretched with Argon2id, data is sealed with XChaCha20-Poly1305.
//!
//! Profile data is encrypted with a random **data key** (32 bytes). Copies of that key are stored encrypted with the
//! password key and with the recovery key, so changing the password doesn't re-encrypt all data.

use crate::tr;
use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::error::{AppError, AppResult};

pub const KEY_LEN: usize = 32;
const NONCE_LEN: usize = 24;

/// Secret key that is zeroed in memory after use.
pub type SecretKey = Zeroizing<[u8; KEY_LEN]>;

/// Argon2id parameters. Stored next to the salt so old profiles still open after the defaults change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KdfParams {
    pub memory_kib: u32,
    pub iterations: u32,
    pub parallelism: u32,
}

impl KdfParams {
    /// OWASP-recommended parameters: 64 MiB, 3 passes (~0.3–0.8 s on a typical PC).
    pub const fn standard() -> Self {
        Self {
            memory_kib: 64 * 1024,
            iterations: 3,
            parallelism: 1,
        }
    }

    /// Minimal parameters — for tests only, so they run fast.
    #[cfg(test)]
    pub const fn fast_for_tests() -> Self {
        Self {
            memory_kib: 64,
            iterations: 1,
            parallelism: 1,
        }
    }
}

pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut buf = [0u8; N];
    getrandom::fill(&mut buf).expect("the OS did not provide random bytes");
    buf
}

pub fn random_key() -> SecretKey {
    Zeroizing::new(random_bytes::<KEY_LEN>())
}

/// Key from a password (or recovery key) and a salt.
pub fn derive_key(secret: &[u8], salt: &[u8], params: KdfParams) -> AppResult<SecretKey> {
    let p = Params::new(
        params.memory_kib,
        params.iterations,
        params.parallelism,
        Some(KEY_LEN),
    )
    .map_err(|e| AppError::Crypto(tr!(CryptoArgonParams, e = e)))?;
    let mut out = Zeroizing::new([0u8; KEY_LEN]);
    Argon2::new(Algorithm::Argon2id, Version::V0x13, p)
        .hash_password_into(secret, salt, out.as_mut())
        .map_err(|e| AppError::Crypto(format!("Argon2: {e}").into()))?;
    Ok(out)
}

/// Encrypts: result = nonce (24 bytes) ‖ ciphertext with tag. `aad` binds the ciphertext to its context.
pub fn seal(key: &[u8; KEY_LEN], plaintext: &[u8], aad: &[u8]) -> AppResult<Vec<u8>> {
    let cipher = XChaCha20Poly1305::new_from_slice(key)
        .map_err(|_| AppError::Crypto(tr!(CryptoKeyLength)))?;
    let nonce_bytes = random_bytes::<NONCE_LEN>();
    let nonce =
        XNonce::try_from(&nonce_bytes[..]).map_err(|_| AppError::Crypto(tr!(CryptoNonceLength)))?;
    let ct = cipher
        .encrypt(
            &nonce,
            Payload {
                msg: plaintext,
                aad,
            },
        )
        .map_err(|_| AppError::Crypto(tr!(CryptoEncryptFailed)))?;
    let mut out = Vec::with_capacity(NONCE_LEN + ct.len());
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&ct);
    Ok(out)
}

/// Decrypts what [`seal`] produced. Wrong key or corrupted data → [`AppError::WrongSecret`].
pub fn open(key: &[u8; KEY_LEN], sealed: &[u8], aad: &[u8]) -> AppResult<Vec<u8>> {
    if sealed.len() < NONCE_LEN + 16 {
        return Err(AppError::WrongSecret);
    }
    let cipher = XChaCha20Poly1305::new_from_slice(key)
        .map_err(|_| AppError::Crypto(tr!(CryptoKeyLength)))?;
    let nonce = XNonce::try_from(&sealed[..NONCE_LEN]).map_err(|_| AppError::WrongSecret)?;
    cipher
        .decrypt(
            &nonce,
            Payload {
                msg: &sealed[NONCE_LEN..],
                aad,
            },
        )
        .map_err(|_| AppError::WrongSecret)
}

/// Recovery key: 160 bits of randomness as `XXXX-XXXX-…` (Base32 without look-alike characters, 8 groups).
pub fn generate_recovery_key() -> Zeroizing<String> {
    let raw = random_bytes::<20>();
    let encoded = data_encoding::BASE32_NOPAD.encode(&raw);
    let groups: Vec<&str> = encoded
        .as_bytes()
        .chunks(4)
        .map(|c| std::str::from_utf8(c).unwrap())
        .collect();
    Zeroizing::new(groups.join("-"))
}

/// Normalizes a recovery key typed by the user: case, spaces and hyphens don't matter.
pub fn normalize_recovery_key(input: &str) -> Zeroizing<String> {
    Zeroizing::new(
        input
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .map(|c| c.to_ascii_uppercase())
            .collect(),
    )
}

pub fn to_hex(bytes: &[u8]) -> String {
    data_encoding::HEXLOWER.encode(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seal_then_open_returns_plaintext() {
        let key = random_key();
        let sealed = seal(&key, b"zvit za den", b"ctx").unwrap();
        assert_eq!(open(&key, &sealed, b"ctx").unwrap(), b"zvit za den");
    }

    #[test]
    fn open_with_wrong_key_fails() {
        let sealed = seal(&random_key(), b"secret", b"").unwrap();
        assert!(matches!(
            open(&random_key(), &sealed, b""),
            Err(AppError::WrongSecret)
        ));
    }

    #[test]
    fn open_with_other_context_fails() {
        let key = random_key();
        let sealed = seal(&key, b"secret", b"file-a").unwrap();
        assert!(matches!(
            open(&key, &sealed, b"file-b"),
            Err(AppError::WrongSecret)
        ));
    }

    #[test]
    fn tampered_ciphertext_fails() {
        let key = random_key();
        let mut sealed = seal(&key, b"secret", b"").unwrap();
        let last = sealed.len() - 1;
        sealed[last] ^= 1;
        assert!(open(&key, &sealed, b"").is_err());
    }

    #[test]
    fn same_password_and_salt_give_same_key() {
        let p = KdfParams::fast_for_tests();
        let a = derive_key(b"pass", b"saltsaltsaltsalt", p).unwrap();
        let b = derive_key(b"pass", b"saltsaltsaltsalt", p).unwrap();
        let c = derive_key(b"Pass", b"saltsaltsaltsalt", p).unwrap();
        assert_eq!(*a, *b);
        assert_ne!(*a, *c);
    }

    #[test]
    fn recovery_key_has_eight_groups_and_normalizes() {
        let k = generate_recovery_key();
        assert_eq!(k.split('-').count(), 8);
        let messy = format!(" {} ", k.to_lowercase().replace('-', " "));
        assert_eq!(*normalize_recovery_key(&messy), k.replace('-', ""));
    }
}
