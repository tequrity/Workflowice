//! The phone app distributed by the server or the desktop's embedded node: a folder with `android.apk` and
//! an `android.json` descriptor (version, Android build number, size, SHA-256). Same format for both: the standalone
//! server gets the files from `./Workflowice.sh server publish-apk`, the desktop app via [`publish_android`].
//!
//! File first, then descriptor: a phone that read the old descriptor will see a SHA-256 mismatch and retry later
//! rather than install the wrong thing. Removal is the reverse: descriptor first, so a phone won't download a vanished
//! file.

use std::fs;
use std::io::{self, Read, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// The server's CA root (DER), for the short QR: placed by the script on `server invite`, served to everyone.
pub const CA: &str = "ca.der";
pub const APK: &str = "android.apk";
pub const META: &str = "android.json";

/// Descriptor of the published phone app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AndroidRelease {
    pub version: String,
    pub code: u64,
    pub size: u64,
    pub sha256: String,
}

/// What is published in the folder (`None` — nothing, or the descriptor is corrupt).
pub fn read_android(dir: &Path) -> Option<AndroidRelease> {
    let meta = fs::read(dir.join(META)).ok()?;
    serde_json::from_slice(&meta).ok()
}

/// Copy the APK into the folder (created owner-only) and write the descriptor. Version and build number are
/// set by the publisher (the desktop app reads them from the APK manifest); size and SHA-256 are computed here, from
/// the copy.
pub fn publish_android(
    dir: &Path,
    apk: &Path,
    version: &str,
    code: u64,
) -> io::Result<AndroidRelease> {
    make_private_dir(dir)?;
    let part = dir.join(".android.apk.part");
    let (size, sha256) = copy_hashing(apk, &part).inspect_err(|_| {
        let _ = fs::remove_file(&part);
    })?;
    fs::rename(&part, dir.join(APK))?;
    let rel = AndroidRelease {
        version: version.to_string(),
        code,
        size,
        sha256,
    };
    let meta = dir.join(".android.json.part");
    fs::write(&meta, serde_json::to_vec(&rel).map_err(io::Error::other)?)?;
    fs::rename(&meta, dir.join(META))?;
    Ok(rel)
}

/// Remove the published app: phones stop offering the update.
pub fn remove_android(dir: &Path) -> io::Result<()> {
    for f in [META, APK] {
        match fs::remove_file(dir.join(f)) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// Desktop app packages served by the server: `linux-x86_64-appimage|deb|rpm`, `windows-x86_64-msi` — that's how
/// the Tauri updater names them (`{{target}}-{{arch}}-{{bundle_type}}`). The portable zip doesn't self-update.
pub const DESKTOP_KINDS: [&str; 4] = [
    "linux-x86_64-appimage",
    "linux-x86_64-deb",
    "linux-x86_64-rpm",
    "windows-x86_64-msi",
];

/// Desktop package descriptor: version, file name, size, SHA-256 and the update signature (`.sig` contents from
/// `tauri signer`). The desktop app verifies the signature with its built-in public key; the server only passes it on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesktopRelease {
    pub version: String,
    pub file: String,
    pub size: u64,
    pub sha256: String,
    pub signature: String,
}

pub fn desktop_files(kind: &str) -> Option<(String, String)> {
    DESKTOP_KINDS.contains(&kind).then(|| {
        (
            format!("desktop-{kind}.pkg"),
            format!("desktop-{kind}.json"),
        )
    })
}

/// What is published for this package kind (`None` — nothing, unknown kind, or the descriptor is corrupt).
pub fn read_desktop(dir: &Path, kind: &str) -> Option<DesktopRelease> {
    let (_, meta) = desktop_files(kind)?;
    serde_json::from_slice(&fs::read(dir.join(meta)).ok()?).ok()
}

fn make_private_dir(dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

fn copy_hashing(from: &Path, to: &Path) -> io::Result<(u64, String)> {
    let mut src = fs::File::open(from)?;
    let mut dst = fs::File::create(to)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    let mut size = 0u64;
    loop {
        let n = src.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        dst.write_all(&buf[..n])?;
        size += n as u64;
    }
    dst.sync_all()?;
    Ok((size, data_encoding::HEXLOWER.encode(&h.finalize())))
}
