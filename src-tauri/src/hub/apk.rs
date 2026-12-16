//! Which APK the user chose to serve to phones: app id, version and build number, read from the binary
//! `AndroidManifest.xml` inside the APK (AXML format, as written by aapt2) without the Android SDK on the PC.
//!
//! The signature is not checked here: Android won't install an update signed with another key. Only what would
//! otherwise break serving is checked: a foreign app, an emulator-only build, a file without a version, or one that is
//! too large.

use crate::tr;
use std::io::Read;
use std::path::Path;

use crate::error::{AppError, AppResult};

/// The app id on Android (`identifier` in `tauri.conf.json`).
pub const APP_ID: &str = "org.workflowice.Workflowice";
/// Largest APK we accept (a regular one is ~22 MB; a debug build for the emulator is over 300 MB).
pub const MAX_APK: u64 = 200 * 1024 * 1024;
/// Largest unpacked manifest (a regular one is a few KB): protection against a "zip bomb".
const MAX_MANIFEST: u64 = 4 * 1024 * 1024;

const ATTR_VERSION_CODE: u32 = 0x0101_021b;
const ATTR_VERSION_NAME: u32 = 0x0101_021c;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApkInfo {
    pub package: String,
    pub version: String,
    pub code: u64,
}

fn bad(why: crate::i18n::Text) -> AppError {
    AppError::Invalid(tr!(NotWorkflowiceApk, why = why))
}

/// Read and validate an APK for serving.
pub fn inspect(path: &Path) -> AppResult<ApkInfo> {
    let size = std::fs::metadata(path)?.len();
    if size > MAX_APK {
        return Err(AppError::Invalid(tr!(ApkTooBig, mb = size / 1024 / 1024)));
    }
    let mut zip =
        zip::ZipArchive::new(std::fs::File::open(path)?).map_err(|_| bad(tr!(ApkNotArchive)))?;
    let abis: Vec<String> = zip
        .file_names_raw()
        .filter_map(|n| n.strip_prefix(b"lib/")?.split(|c| *c == b'/').next())
        .map(|a| String::from_utf8_lossy(a).into_owned())
        .collect();
    if !abis.is_empty() && !abis.iter().any(|a| a == "arm64-v8a") {
        return Err(AppError::Invalid(tr!(ApkWrongAbi)));
    }
    let manifest = {
        let f = zip
            .by_name_raw(b"AndroidManifest.xml")
            .map_err(|_| bad(tr!(ApkNoManifest)))?;
        let mut out = Vec::new();
        match f.compression() {
            zip::CompressionMethod::Stored => {
                f.take(MAX_MANIFEST).read_to_end(&mut out)?;
            }
            // Via a constant: the `Deflated` variant exists only with the zip crate's compression feature, while flate2
            // does the unpacking here.
            m if m == zip::CompressionMethod::DEFLATE => {
                flate2::read::DeflateDecoder::new(f)
                    .take(MAX_MANIFEST)
                    .read_to_end(&mut out)
                    .map_err(|_| bad(tr!(ApkManifestDamaged)))?;
            }
            _ => return Err(bad(tr!(ApkManifestCompression))),
        }
        out
    };
    let info = parse_manifest(&manifest).ok_or_else(|| bad(tr!(ApkManifestUnreadable)))?;
    if info.package != APP_ID {
        return Err(AppError::Invalid(tr!(ApkOtherApp, id = info.package)));
    }
    if info.code == 0 || info.version.trim().is_empty() {
        return Err(bad(tr!(ApkNoVersion)));
    }
    Ok(info)
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// Strings from the AXML shared pool (UTF-8 or UTF-16).
struct Pool {
    strings: Vec<String>,
}

impl Pool {
    fn parse(b: &[u8], start: usize) -> Option<Pool> {
        let header = u16_at(b, start + 2)? as usize;
        let count = u32_at(b, start + 8)? as usize;
        let flags = u32_at(b, start + 16)?;
        let data = start + u32_at(b, start + 20)? as usize;
        let utf8 = flags & 0x100 != 0;
        let mut strings = Vec::with_capacity(count.min(4096));
        for i in 0..count {
            let at = data + u32_at(b, start + header + i * 4)? as usize;
            strings.push(if utf8 {
                utf8_at(b, at)?
            } else {
                utf16_at(b, at)?
            });
        }
        Some(Pool { strings })
    }

    fn get(&self, i: u32) -> Option<&str> {
        self.strings.get(i as usize).map(String::as_str)
    }
}

fn utf8_len(b: &[u8], at: usize) -> Option<(usize, usize)> {
    let x = *b.get(at)? as usize;
    if x & 0x80 != 0 {
        Some((((x & 0x7f) << 8) | *b.get(at + 1)? as usize, 2))
    } else {
        Some((x, 1))
    }
}

fn utf8_at(b: &[u8], at: usize) -> Option<String> {
    let (_, n1) = utf8_len(b, at)?;
    let (len, n2) = utf8_len(b, at + n1)?;
    let s = at + n1 + n2;
    String::from_utf8(b.get(s..s + len)?.to_vec()).ok()
}

fn utf16_at(b: &[u8], at: usize) -> Option<String> {
    let x = u16_at(b, at)? as usize;
    let (len, s) = if x & 0x8000 != 0 {
        (((x & 0x7fff) << 16) | u16_at(b, at + 2)? as usize, at + 4)
    } else {
        (x, at + 2)
    };
    let units: Vec<u16> = (0..len)
        .map(|i| u16_at(b, s + i * 2))
        .collect::<Option<_>>()?;
    String::from_utf16(&units).ok()
}

/// App id, version and build number from the root `<manifest>` element.
pub fn parse_manifest(b: &[u8]) -> Option<ApkInfo> {
    if u16_at(b, 0)? != 0x0003 {
        return None;
    }
    let mut at = u16_at(b, 2)? as usize;
    let mut pool: Option<Pool> = None;
    let mut ids: Vec<u32> = Vec::new();
    while at + 8 <= b.len() {
        let kind = u16_at(b, at)?;
        let header = u16_at(b, at + 2)? as usize;
        let size = u32_at(b, at + 4)? as usize;
        if size < 8 || at + size > b.len() {
            return None;
        }
        match kind {
            0x0001 => pool = Some(Pool::parse(b, at)?),
            0x0180 => {
                ids = (0..(size - header) / 4)
                    .map(|i| u32_at(b, at + header + i * 4))
                    .collect::<Option<_>>()?
            }
            0x0102 => return manifest_element(b, at + header, pool.as_ref()?, &ids),
            _ => {}
        }
        at += size;
    }
    None
}

fn manifest_element(b: &[u8], ext: usize, pool: &Pool, ids: &[u32]) -> Option<ApkInfo> {
    if pool.get(u32_at(b, ext + 4)?)? != "manifest" {
        return None;
    }
    let first = ext + u16_at(b, ext + 8)? as usize;
    let step = u16_at(b, ext + 10)? as usize;
    let count = u16_at(b, ext + 12)? as usize;
    let (mut package, mut version, mut code) = (None, None, None);
    for i in 0..count {
        let a = first + i * step;
        let name_idx = u32_at(b, a + 4)?;
        let raw = u32_at(b, a + 8)?;
        let kind = *b.get(a + 15)?;
        let data = u32_at(b, a + 16)?;
        let id = ids.get(name_idx as usize).copied();
        let name = pool.get(name_idx).unwrap_or("");
        let text = || {
            let idx = if raw != u32::MAX {
                raw
            } else if kind == 0x03 {
                data
            } else {
                return None;
            };
            pool.get(idx).map(String::from)
        };
        if id == Some(ATTR_VERSION_CODE) || name == "versionCode" {
            code = match kind {
                0x10 | 0x11 => Some(data as u64),
                _ => text().and_then(|s| s.trim().parse().ok()),
            };
        } else if id == Some(ATTR_VERSION_NAME) || name == "versionName" {
            version = text();
        } else if name == "package" {
            package = text();
        }
    }
    Some(ApkInfo {
        package: package?,
        version: version.unwrap_or_default(),
        code: code.unwrap_or(0),
    })
}

/// A fake APK for tests: an archive with a binary manifest (as from aapt2) and, optionally, libraries under `abi`.
#[cfg(test)]
pub fn fake_apk(package: &str, version: &str, code: u32, utf8: bool, abi: Option<&str>) -> Vec<u8> {
    use std::io::Write;
    let manifest = fake_manifest(package, version, code, utf8);
    let mut out = std::io::Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut out);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        z.start_file("AndroidManifest.xml", opts).unwrap();
        z.write_all(&manifest).unwrap();
        if let Some(abi) = abi {
            z.start_file(format!("lib/{abi}/libworkflowice_lib.so"), opts)
                .unwrap();
            z.write_all(b"\x7fELF").unwrap();
        }
        z.start_file("classes.dex", opts).unwrap();
        z.write_all(b"dex\n035\0").unwrap();
        z.finish().unwrap();
    }
    out.into_inner()
}

/// Binary manifest: `<manifest android:versionCode android:versionName package>` — as in a real APK
/// (the code is an integer, version and id are pool strings, android attribute names go through the resource map).
#[cfg(test)]
pub fn fake_manifest(package: &str, version: &str, code: u32, utf8: bool) -> Vec<u8> {
    let strings = [
        "versionCode",
        "versionName",
        "android",
        "http://schemas.android.com/apk/res/android",
        "",
        "package",
        "manifest",
        version,
        package,
    ];
    let mut data = Vec::new();
    let mut offs = Vec::new();
    for s in strings {
        offs.push(data.len() as u32);
        if utf8 {
            let n = s.chars().count();
            assert!(n < 0x80 && s.len() < 0x80);
            data.push(n as u8);
            data.push(s.len() as u8);
            data.extend_from_slice(s.as_bytes());
            data.push(0);
        } else {
            let u: Vec<u16> = s.encode_utf16().collect();
            data.extend_from_slice(&(u.len() as u16).to_le_bytes());
            for c in u {
                data.extend_from_slice(&c.to_le_bytes());
            }
            data.extend_from_slice(&[0, 0]);
        }
    }
    while data.len() % 4 != 0 {
        data.push(0);
    }
    let mut pool = Vec::new();
    let header = 28u16;
    let start = header as u32 + 4 * strings.len() as u32;
    let size = start + data.len() as u32;
    pool.extend_from_slice(&1u16.to_le_bytes());
    pool.extend_from_slice(&header.to_le_bytes());
    pool.extend_from_slice(&size.to_le_bytes());
    pool.extend_from_slice(&(strings.len() as u32).to_le_bytes());
    pool.extend_from_slice(&0u32.to_le_bytes());
    pool.extend_from_slice(&(if utf8 { 0x100u32 } else { 0 }).to_le_bytes());
    pool.extend_from_slice(&start.to_le_bytes());
    pool.extend_from_slice(&0u32.to_le_bytes());
    for o in offs {
        pool.extend_from_slice(&o.to_le_bytes());
    }
    pool.extend_from_slice(&data);

    let mut map = Vec::new();
    map.extend_from_slice(&0x0180u16.to_le_bytes());
    map.extend_from_slice(&8u16.to_le_bytes());
    map.extend_from_slice(&16u32.to_le_bytes());
    map.extend_from_slice(&ATTR_VERSION_CODE.to_le_bytes());
    map.extend_from_slice(&ATTR_VERSION_NAME.to_le_bytes());

    let attr = |ns: u32, name: u32, raw: u32, kind: u8, data: u32| {
        let mut a = Vec::new();
        for x in [ns, name, raw] {
            a.extend_from_slice(&x.to_le_bytes());
        }
        a.extend_from_slice(&8u16.to_le_bytes());
        a.push(0);
        a.push(kind);
        a.extend_from_slice(&data.to_le_bytes());
        a
    };
    let attrs = [
        attr(3, 0, u32::MAX, 0x10, code),
        attr(3, 1, 7, 0x03, 7),
        attr(u32::MAX, 5, 8, 0x03, 8),
    ];
    let mut el = Vec::new();
    let size = 16 + 20 + 20 * attrs.len() as u32;
    el.extend_from_slice(&0x0102u16.to_le_bytes());
    el.extend_from_slice(&16u16.to_le_bytes());
    el.extend_from_slice(&size.to_le_bytes());
    el.extend_from_slice(&1u32.to_le_bytes());
    el.extend_from_slice(&u32::MAX.to_le_bytes());
    el.extend_from_slice(&u32::MAX.to_le_bytes());
    el.extend_from_slice(&6u32.to_le_bytes());
    el.extend_from_slice(&20u16.to_le_bytes());
    el.extend_from_slice(&20u16.to_le_bytes());
    el.extend_from_slice(&(attrs.len() as u16).to_le_bytes());
    el.extend_from_slice(&[0; 6]);
    for a in attrs {
        el.extend_from_slice(&a);
    }

    let body_len = 8 + pool.len() + map.len() + el.len();
    let mut out = Vec::new();
    out.extend_from_slice(&3u16.to_le_bytes());
    out.extend_from_slice(&8u16.to_le_bytes());
    out.extend_from_slice(&(body_len as u32).to_le_bytes());
    out.extend_from_slice(&pool);
    out.extend_from_slice(&map);
    out.extend_from_slice(&el);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, bytes: &[u8]) -> std::path::PathBuf {
        let p = dir.join("in.apk");
        std::fs::write(&p, bytes).unwrap();
        p
    }

    #[test]
    fn the_version_and_build_number_come_from_the_apk_manifest() {
        let d = tempfile::tempdir().unwrap();
        for utf8 in [false, true] {
            let apk = fake_apk(APP_ID, "0.45.2", 45_002, utf8, Some("arm64-v8a"));
            assert_eq!(
                inspect(&write(d.path(), &apk)).unwrap(),
                ApkInfo {
                    package: APP_ID.into(),
                    version: "0.45.2".into(),
                    code: 45_002
                },
                "utf8={utf8}"
            );
        }
    }

    #[test]
    fn an_apk_of_another_app_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let apk = fake_apk("com.example.other", "1.0.0", 1, false, None);
        let e = inspect(&write(d.path(), &apk)).unwrap_err().to_string();
        assert!(e.contains("com.example.other"), "{e}");
    }

    #[test]
    fn an_emulator_only_build_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let apk = fake_apk(APP_ID, "0.45.0", 45_000, false, Some("x86_64"));
        assert!(matches!(
            inspect(&write(d.path(), &apk)),
            Err(AppError::Invalid(_))
        ));
    }

    #[test]
    fn a_file_that_is_not_an_apk_is_refused() {
        let d = tempfile::tempdir().unwrap();
        assert!(matches!(
            inspect(&write(d.path(), b"not a zip at all")),
            Err(AppError::Invalid(_))
        ));
        assert_eq!(parse_manifest(b"\x03\x00\x08\x00\xff\xff\xff\x7f"), None);
        assert_eq!(parse_manifest(&[]), None);
    }
}
