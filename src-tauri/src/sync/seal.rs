//! End-to-end sync encryption. The device compresses a batch of changes (deflate) and encrypts it with the vault key
//! (XChaCha20-Poly1305); the server sees only bytes. Additional authenticated data binds the ciphertext to the vault
//! and the purpose (batch / snapshot / file chunk), so one can't be substituted for another.

use crate::tr;
use std::io::{Read, Write};

use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;

use super::Change;
use crate::crypto::{self, KEY_LEN};
use crate::error::{AppError, AppResult};

const FORMAT: u8 = 1;
/// Largest decompressed size of a single batch or snapshot.
const MAX_PLAIN: u64 = 2 * 1024 * 1024 * 1024;

fn aad(vault: &str, kind: &str) -> Vec<u8> {
    format!("workflowice/sync/{FORMAT}/{vault}/{kind}").into_bytes()
}

fn seal_bytes(
    key: &[u8; KEY_LEN],
    vault: &str,
    kind: &str,
    plain: &[u8],
    compress: bool,
) -> AppResult<Vec<u8>> {
    let body = if compress {
        let mut e = DeflateEncoder::new(Vec::new(), Compression::fast());
        e.write_all(plain)?;
        e.finish()?
    } else {
        plain.to_vec()
    };
    let mut out = vec![FORMAT];
    out.extend(crypto::seal(key, &body, &aad(vault, kind))?);
    Ok(out)
}

fn open_bytes(
    key: &[u8; KEY_LEN],
    vault: &str,
    kind: &str,
    sealed: &[u8],
    compressed: bool,
) -> AppResult<Vec<u8>> {
    match sealed.first() {
        Some(&FORMAT) => {}
        Some(v) => {
            return Err(AppError::Conflict(tr!(SyncNewerFormat, v = v)));
        }
        None => return Err(AppError::Crypto(tr!(EmptyBatch))),
    }
    let body = crypto::open(key, &sealed[1..], &aad(vault, kind))
        .map_err(|_| AppError::Crypto(tr!(BatchDecryptFailed)))?;
    if !compressed {
        return Ok(body);
    }
    let mut out = Vec::new();
    DeflateDecoder::new(&body[..])
        .take(MAX_PLAIN)
        .read_to_end(&mut out)?;
    Ok(out)
}

pub fn seal_changes(
    key: &[u8; KEY_LEN],
    vault: &str,
    kind: &str,
    changes: &[Change],
) -> AppResult<Vec<u8>> {
    seal_bytes(key, vault, kind, &serde_json::to_vec(changes)?, true)
}

pub fn open_changes(
    key: &[u8; KEY_LEN],
    vault: &str,
    kind: &str,
    sealed: &[u8],
) -> AppResult<Vec<Change>> {
    Ok(serde_json::from_slice(&open_bytes(
        key, vault, kind, sealed, true,
    )?)?)
}

pub fn seal_chunk(
    key: &[u8; KEY_LEN],
    vault: &str,
    fid: &str,
    idx: u32,
    plain: &[u8],
) -> AppResult<Vec<u8>> {
    seal_bytes(key, vault, &format!("file/{fid}/{idx}"), plain, false)
}

pub fn open_chunk(
    key: &[u8; KEY_LEN],
    vault: &str,
    fid: &str,
    idx: u32,
    sealed: &[u8],
) -> AppResult<Vec<u8>> {
    open_bytes(key, vault, &format!("file/{fid}/{idx}"), sealed, false)
}

/// The sync recovery key: the vault key written in groups that are easy to read and type.
pub fn recovery_string(key: &[u8; KEY_LEN]) -> String {
    let s = data_encoding::BASE32_NOPAD.encode(key);
    s.as_bytes()
        .chunks(4)
        .map(|c| String::from_utf8_lossy(c).into_owned())
        .collect::<Vec<_>>()
        .join("-")
}

pub fn parse_recovery(s: &str) -> AppResult<[u8; KEY_LEN]> {
    let clean: String = s
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_uppercase();
    let v = data_encoding::BASE32_NOPAD
        .decode(clean.as_bytes())
        .map_err(|_| AppError::Invalid(tr!(BadRecoveryKey)))?;
    v.try_into()
        .map_err(|_| AppError::Invalid(tr!(BadRecoveryKey)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync::hlc::Hlc;

    fn ch() -> Vec<Change> {
        let mut d = serde_json::Map::new();
        d.insert(
            "body".into(),
            serde_json::Value::from("секретний звіт ".repeat(200)),
        );
        vec![Change {
            t: "messages".into(),
            u: "u1".into(),
            h: Hlc::new(1, 0, "pc"),
            b: None,
            d: Some(d),
        }]
    }

    #[test]
    fn batch_round_trips_compressed_and_hides_the_text() {
        let k = [3u8; 32];
        let sealed = seal_changes(&k, "v1", "batch", &ch()).unwrap();
        assert!(sealed.len() < 1000, "repetitive text compresses");
        assert!(!sealed.windows(6).any(|w| w == "секр".as_bytes()));
        assert_eq!(open_changes(&k, "v1", "batch", &sealed).unwrap(), ch());
    }

    #[test]
    fn wrong_key_vault_or_purpose_is_refused() {
        let k = [3u8; 32];
        let sealed = seal_changes(&k, "v1", "batch", &ch()).unwrap();
        assert!(open_changes(&[4u8; 32], "v1", "batch", &sealed).is_err());
        assert!(
            open_changes(&k, "v2", "batch", &sealed).is_err(),
            "can't be substituted from another vault"
        );
        assert!(
            open_changes(&k, "v1", "snapshot", &sealed).is_err(),
            "a batch can't pass for a snapshot"
        );
    }

    #[test]
    fn newer_format_asks_to_update_the_app() {
        let k = [3u8; 32];
        let mut sealed = seal_changes(&k, "v1", "batch", &ch()).unwrap();
        sealed[0] = 9;
        assert!(
            open_changes(&k, "v1", "batch", &sealed)
                .unwrap_err()
                .to_string()
                .contains("оновіть програму")
        );
    }

    #[test]
    fn file_chunks_are_bound_to_their_place() {
        let k = [3u8; 32];
        let c = seal_chunk(&k, "v1", "f", 0, b"data").unwrap();
        assert_eq!(open_chunk(&k, "v1", "f", 0, &c).unwrap(), b"data");
        assert!(
            open_chunk(&k, "v1", "f", 1, &c).is_err(),
            "chunks can't be reordered"
        );
    }

    #[test]
    fn recovery_key_round_trips_ignoring_case_and_dashes() {
        let k = [0xABu8; 32];
        let s = recovery_string(&k);
        assert_eq!(
            parse_recovery(&s.to_lowercase().replace('-', " ")).unwrap(),
            k
        );
        assert!(parse_recovery("ABCD").is_err());
    }
}
