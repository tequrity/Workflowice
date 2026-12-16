//! Seamless restart after an update: the new version opens the same profile without a password. The old version passes
//! the profile key only through the child process's stdin pipe, never via disk, the password store, arguments or
//! environment variables (other programs can see those). The new version waits until the old one exits (end of the
//! pipe), so the single-instance check doesn't hand control back to the old one.

use std::io::{Read, Write};
use std::sync::Mutex;
use std::time::Duration;

use zeroize::Zeroizing;

use crate::crypto::{KEY_LEN, SecretKey};

/// The new version's argument: "the profile key is waiting on stdin".
pub const ARG: &str = "--resume-stdin";
const MAGIC: &[u8; 4] = b"WFR1";
const MAX_ID: usize = 128;

pub struct Handoff {
    pub profile: String,
    pub key: SecretKey,
}

/// What the old version writes: a marker, the length of the profile id, the id and the key.
pub fn encode(profile: &str, key: &[u8; KEY_LEN]) -> Option<Zeroizing<Vec<u8>>> {
    let id = profile.as_bytes();
    if id.is_empty() || id.len() > MAX_ID {
        return None;
    }
    let mut b = Zeroizing::new(Vec::with_capacity(5 + id.len() + KEY_LEN));
    b.extend_from_slice(MAGIC);
    b.push(id.len() as u8);
    b.extend_from_slice(id);
    b.extend_from_slice(key);
    Some(b)
}

/// Reads what was passed through the pipe: exactly one record, then end of pipe (the old version quit). Anything else
/// gives `None` (regular password sign-in).
pub fn decode(r: &mut impl Read) -> Option<Handoff> {
    let mut head = [0u8; 5];
    r.read_exact(&mut head).ok()?;
    if &head[..4] != MAGIC || head[4] == 0 || head[4] as usize > MAX_ID {
        return None;
    }
    let mut id = vec![0u8; head[4] as usize];
    r.read_exact(&mut id).ok()?;
    let mut key = Zeroizing::new([0u8; KEY_LEN]);
    r.read_exact(key.as_mut()).ok()?;
    // Nothing more but the end of the pipe, which comes when the old version exits.
    let mut rest = [0u8; 1];
    match r.read(&mut rest) {
        Ok(0) => {}
        _ => return None,
    }
    Some(Handoff {
        profile: String::from_utf8(id).ok()?,
        key,
    })
}

static PENDING: Mutex<Option<Handoff>> = Mutex::new(None);
/// Our end of the pipe stays open until we exit: closing it tells the new version that the old one quit.
static PIPE: Mutex<Option<std::process::ChildStdin>> = Mutex::new(None);

/// At startup, before the single-instance check: if an old version launched us, take the key and wait for it to exit
/// (no longer than `timeout`). Without the argument nothing is read.
pub fn take_from_stdin(timeout: Duration) {
    if !std::env::args().any(|a| a == ARG) {
        return;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(decode(&mut std::io::stdin().lock()));
    });
    match rx.recv_timeout(timeout) {
        Ok(Some(h)) => {
            if let Ok(mut g) = PENDING.lock() {
                *g = Some(h);
            }
        }
        Ok(None) => log::warn!("relaunch: profile key not passed — password sign-in"),
        Err(_) => log::warn!("relaunch: old version did not exit in time — password sign-in"),
    }
}

/// The passed key (can be taken once).
pub fn pending() -> Option<Handoff> {
    PENDING.lock().ok()?.take()
}

/// Launches the new version and passes it the key of the open profile. The caller then exits the old one.
pub fn spawn(bin: &std::path::Path, profile: &str, key: &[u8; KEY_LEN]) -> std::io::Result<()> {
    let payload =
        encode(profile, key).ok_or_else(|| std::io::Error::other("invalid profile id"))?;
    let args: Vec<String> = std::env::args()
        .skip(1)
        .filter(|a| a != ARG && a != crate::MINIMIZED_ARG)
        .chain([ARG.to_string()])
        .collect();
    let mut child = std::process::Command::new(bin)
        .args(args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| std::io::Error::other("no pipe to the new version"))?;
    stdin.write_all(&payload)?;
    stdin.flush()?;
    if let Ok(mut g) = PIPE.lock() {
        *g = Some(stdin);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_passes_through_the_pipe_and_is_taken_only_after_the_old_version_closes_it() {
        let key = [7u8; KEY_LEN];
        let b = encode("p-123", &key).unwrap();
        let h = decode(&mut b.as_slice()).unwrap();
        assert_eq!(h.profile, "p-123");
        assert_eq!(*h.key, key);
    }

    #[test]
    fn anything_else_on_stdin_means_the_usual_password_screen() {
        let key = [1u8; KEY_LEN];
        let good = encode("p", &key).unwrap();
        let mut extra = good.to_vec();
        extra.push(0);
        assert!(decode(&mut extra.as_slice()).is_none(), "extra bytes");
        assert!(
            decode(&mut &good[..good.len() - 1]).is_none(),
            "truncated key"
        );
        assert!(
            decode(&mut &b"WFR2\x01pkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkk"[..]).is_none(),
            "foreign marker"
        );
        assert!(decode(&mut &b""[..]).is_none(), "empty");
        assert!(encode("", &key).is_none() && encode(&"x".repeat(200), &key).is_none());
    }

    /// A real pipe between processes: the child (`cat` as the "new version") gets exactly those bytes, and the pipe
    /// ends only when the parent has closed its end.
    #[cfg(unix)]
    #[test]
    fn the_new_version_reads_the_key_from_a_real_pipe() {
        let key = [9u8; KEY_LEN];
        let payload = encode("prof", &key).unwrap();
        let mut child = std::process::Command::new("cat")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(&payload).unwrap();
        drop(stdin);
        let out = child.wait_with_output().unwrap().stdout;
        let h = decode(&mut out.as_slice()).unwrap();
        assert_eq!((h.profile.as_str(), *h.key), ("prof", key));
    }
}
