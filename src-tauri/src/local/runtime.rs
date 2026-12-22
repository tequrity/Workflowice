//! llama.cpp for the model on this computer: an official build from the project's GitHub releases, pinned to one
//! version and checked by SHA-256, downloaded on the first Start into the app's data folder (no administrator rights,
//! nothing installed in the system). The build is chosen by the video card: CUDA for NVIDIA, Vulkan for other cards,
//! CPU when there is none. Someone with their own llama.cpp build gives its path instead.

use std::path::{Path, PathBuf};
use std::time::Duration;

use futures_util::StreamExt;
use sha2::{Digest, Sha256};

pub const BUILD: &str = "b13604";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Asset {
    pub file: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

/// A build for one kind of video card. Some builds need a second archive (the CUDA runtime libraries).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Variant {
    pub id: &'static str,
    pub assets: &'static [Asset],
}

#[cfg(not(windows))]
pub const VARIANTS: &[Variant] = &[
    Variant {
        id: "cuda",
        assets: &[
            Asset {
                file: "llama-b13604-bin-ubuntu-cuda-13.5-x64.tar.gz",
                size: 237_840_952,
                sha256: "21433fad56cbd6cc65d4e396473579cbc5c84b7595130823420ddd531b23638d",
            },
            Asset {
                file: "cudart-llama-b13604-bin-ubuntu-cuda-13.5-x64.tar.gz",
                size: 444_079_986,
                sha256: "ce2ffedcf2e1bb5d0f936e198960e7f165b071ee172af8adea4522472288bed1",
            },
        ],
    },
    Variant {
        id: "vulkan",
        assets: &[Asset {
            file: "llama-b13604-bin-ubuntu-vulkan-x64.tar.gz",
            size: 29_464_858,
            sha256: "ca16e37f13ef9aa99fc2bfc5cddf6ff9fc69f0168c45d0fbb97624de1733b205",
        }],
    },
    Variant {
        id: "cpu",
        assets: &[Asset {
            file: "llama-b13604-bin-ubuntu-x64.tar.gz",
            size: 24_796_188,
            sha256: "67a0d80fd05b0deaaf26825eeae23508dc96aef8083047dd6e8029b0a859fd49",
        }],
    },
];

#[cfg(windows)]
pub const VARIANTS: &[Variant] = &[
    Variant {
        id: "cuda",
        assets: &[
            Asset {
                file: "llama-b13604-bin-win-cuda-13.5-x64.zip",
                size: 239_839_375,
                sha256: "ecafe7f65b38f072e49aa40532f163727fffd5a2a4e89ef3c6dc3935622420c8",
            },
            Asset {
                file: "cudart-llama-bin-win-cuda-13.5-x64.zip",
                size: 426_314_199,
                sha256: "c2bf4cc202bfbaaa7a0b75f5082457c3811326947bb216059b72839d844e9cba",
            },
        ],
    },
    Variant {
        id: "vulkan",
        assets: &[Asset {
            file: "llama-b13604-bin-win-vulkan-x64.zip",
            size: 31_132_407,
            sha256: "9abf9b95fa803fb9f8a716b9460283511e4ac590310b72685f8b80932af94e27",
        }],
    },
    Variant {
        id: "cpu",
        assets: &[Asset {
            file: "llama-b13604-bin-win-cpu-x64.zip",
            size: 27_749_871,
            sha256: "93bcd6979ef190fe4b42358e9bb2fdd2f46a9472ca67c5bf060ec00e883bd51c",
        }],
    },
];

pub fn variant(id: &str) -> Option<&'static Variant> {
    VARIANTS.iter().find(|v| v.id == id)
}

impl Variant {
    pub fn size(&self) -> u64 {
        self.assets.iter().map(|a| a.size).sum()
    }
}

/// Which build suits this computer: an NVIDIA driver means CUDA; a Vulkan loader means another card can be used;
/// otherwise the processor only.
pub fn pick() -> &'static Variant {
    let id = if nvidia() {
        "cuda"
    } else if vulkan() {
        "vulkan"
    } else {
        "cpu"
    };
    variant(id).unwrap_or(&VARIANTS[VARIANTS.len() - 1])
}

fn nvidia() -> bool {
    if cfg!(windows) {
        let root = std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .unwrap_or_else(|| "C:\\Windows".into());
        root.join("System32").join("nvcuda.dll").is_file()
    } else {
        Path::new("/proc/driver/nvidia/version").is_file()
    }
}

fn vulkan() -> bool {
    if cfg!(windows) {
        let root = std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .unwrap_or_else(|| "C:\\Windows".into());
        root.join("System32").join("vulkan-1.dll").is_file()
    } else {
        [
            "/usr/lib/x86_64-linux-gnu",
            "/usr/lib64",
            "/usr/lib",
            "/lib/x86_64-linux-gnu",
        ]
        .iter()
        .any(|d| Path::new(d).join("libvulkan.so.1").exists())
    }
}

/// Where a build is kept: `<data>/llama.cpp/<build>-<variant>`.
pub fn dir(data: &Path, v: &Variant) -> PathBuf {
    data.join("llama.cpp").join(format!("{BUILD}-{}", v.id))
}

pub fn program_name() -> &'static str {
    if cfg!(windows) {
        "llama-server.exe"
    } else {
        "llama-server"
    }
}

/// The server program of an installed build, searched a few folders deep (archives keep it in a subfolder).
pub fn find_server(root: &Path) -> Option<PathBuf> {
    walkdir::WalkDir::new(root)
        .max_depth(3)
        .into_iter()
        .flatten()
        .find(|e| e.file_type().is_file() && e.file_name() == program_name())
        .map(|e| e.into_path())
}

/// The installed build, if its marker says it was unpacked completely.
pub fn installed(data: &Path, v: &Variant) -> Option<PathBuf> {
    let d = dir(data, v);
    d.join(".complete")
        .is_file()
        .then(|| find_server(&d))
        .flatten()
}

const RELEASES: &str = "https://github.com/ggml-org/llama.cpp/releases/download";

/// Downloads, checks and unpacks a build, then removes other versions of the same variant. `progress` gets bytes so
/// far and the total of all archives.
pub async fn install(
    data: &Path,
    v: &Variant,
    mut progress: impl FnMut(u64, u64),
) -> Result<PathBuf, String> {
    let target = dir(data, v);
    let parent = target.parent().ok_or("no data folder")?.to_path_buf();
    std::fs::create_dir_all(&parent).map_err(|e| e.to_string())?;
    let work = tempfile::Builder::new()
        .prefix(".install-")
        .tempdir_in(&parent)
        .map_err(|e| e.to_string())?;
    let http = super::client::http()?;
    let total = v.size();
    let mut before = 0;
    for a in v.assets {
        let file = work.path().join(a.file);
        let url = format!("{RELEASES}/{BUILD}/{}", a.file);
        download(&http, &url, &file, a, |n| progress(before + n, total)).await?;
        before += a.size;
        let into = work.path().join("unpacked");
        let file2 = file.clone();
        tokio::task::spawn_blocking(move || unpack(&file2, &into))
            .await
            .map_err(|e| e.to_string())??;
        let _ = std::fs::remove_file(&file);
    }
    let unpacked = work.path().join("unpacked");
    // CUDA's runtime libraries come in their own archive; llama.cpp finds them next to the program.
    let server = find_server(&unpacked).ok_or("the llama.cpp archive has no llama-server")?;
    gather(&unpacked, &server)?;
    std::fs::write(unpacked.join(".complete"), BUILD).map_err(|e| e.to_string())?;
    if target.exists() {
        std::fs::remove_dir_all(&target).map_err(|e| e.to_string())?;
    }
    std::fs::rename(&unpacked, &target).map_err(|e| e.to_string())?;
    for e in std::fs::read_dir(&parent)
        .map_err(|e| e.to_string())?
        .flatten()
    {
        let n = e.file_name().to_string_lossy().into_owned();
        if n.ends_with(&format!("-{}", v.id)) && e.path() != target {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
    installed(data, v).ok_or_else(|| "llama.cpp was unpacked but llama-server is missing".into())
}

/// Moves the files of the other archives (CUDA's runtime, in a folder of its own or at the top) next to the server
/// program, where it looks for its libraries.
fn gather(unpacked: &Path, server: &Path) -> Result<(), String> {
    let Some(bin) = server.parent() else {
        return Ok(());
    };
    let own_top = server
        .strip_prefix(unpacked)
        .ok()
        .and_then(|r| r.components().next())
        .map(|c| unpacked.join(c.as_os_str()));
    for e in std::fs::read_dir(unpacked)
        .map_err(|e| e.to_string())?
        .flatten()
    {
        let p = e.path();
        if Some(&p) == own_top.as_ref() || p == bin {
            continue;
        }
        let files: Vec<PathBuf> = if p.is_dir() {
            walkdir::WalkDir::new(&p)
                .into_iter()
                .flatten()
                .filter(|f| f.file_type().is_file())
                .map(|f| f.into_path())
                .collect()
        } else {
            vec![p.clone()]
        };
        for f in files {
            if let Some(n) = f.file_name() {
                std::fs::rename(&f, bin.join(n)).map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(())
}

/// A download into a file that continues after a broken connection and is checked against `asset`.
async fn download(
    http: &reqwest::Client,
    url: &str,
    file: &Path,
    asset: &Asset,
    mut progress: impl FnMut(u64),
) -> Result<(), String> {
    use std::io::Write;
    let mut out = std::fs::OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .open(file)
        .map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    let mut got: u64 = 0;
    let mut idle = 0;
    while got < asset.size {
        let mut req = http.get(url);
        if got > 0 {
            req = req.header(reqwest::header::RANGE, format!("bytes={got}-"));
        }
        let before = got;
        let r = match tokio::time::timeout(Duration::from_secs(30), req.send()).await {
            Ok(Ok(r)) if r.status().is_success() => Some(r),
            Ok(Ok(r)) if r.status().is_client_error() => {
                return Err(format!("{url}: {}", r.status()));
            }
            _ => None,
        };
        if let Some(r) = r {
            if got > 0 && r.status() != reqwest::StatusCode::PARTIAL_CONTENT {
                return Err(crate::tr!(LocalDownloadNoResume, file = asset.file).to_string());
            }
            let mut body = r.bytes_stream();
            while let Ok(Some(chunk)) =
                tokio::time::timeout(Duration::from_secs(30), body.next()).await
            {
                let Ok(chunk) = chunk else { break };
                out.write_all(&chunk).map_err(|e| e.to_string())?;
                hash.update(&chunk);
                got += chunk.len() as u64;
                progress(got);
                if got > asset.size {
                    return Err(crate::tr!(LocalDownloadTooBig, file = asset.file).to_string());
                }
            }
        }
        idle = if got > before { 0 } else { idle + 1 };
        if idle >= 6 {
            return Err(crate::tr!(LocalDownloadBreaks, file = asset.file).to_string());
        }
        if got < asset.size {
            tokio::time::sleep(Duration::from_secs(1 << idle.min(4))).await;
        }
    }
    let sum = data_encoding::HEXLOWER.encode(&hash.finalize());
    if sum != asset.sha256 {
        return Err(crate::tr!(LocalDownloadDamaged, file = asset.file).to_string());
    }
    Ok(())
}

/// Unpacks a `.tar.gz` or `.zip`. Entries that would land outside `into` are refused.
fn unpack(archive: &Path, into: &Path) -> Result<(), String> {
    std::fs::create_dir_all(into).map_err(|e| e.to_string())?;
    let f = std::fs::File::open(archive).map_err(|e| e.to_string())?;
    let name = archive.to_string_lossy();
    if name.ends_with(".zip") {
        let mut z = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
        z.extract(into).map_err(|e| e.to_string())
    } else {
        let mut t = tar::Archive::new(flate2::read::GzDecoder::new(f));
        t.set_preserve_permissions(true);
        for entry in t.entries().map_err(|e| e.to_string())? {
            let mut entry = entry.map_err(|e| e.to_string())?;
            // `unpack_in` refuses paths with `..` or absolute ones.
            entry.unpack_in(into).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_variant_is_pinned_to_this_build_with_a_checksum() {
        for v in VARIANTS {
            for a in v.assets {
                assert!(
                    a.file.contains(BUILD) || a.file.starts_with("cudart-"),
                    "{}",
                    a.file
                );
                assert_eq!(a.sha256.len(), 64);
                assert!(a.size > 1_000_000);
            }
        }
        assert!(
            variant("cpu").is_some() && variant("vulkan").is_some() && variant("cuda").is_some()
        );
        assert!(VARIANTS.iter().any(|v| v.id == pick().id));
    }

    fn tar_gz(path: &Path, files: &[(&str, &[u8], u32)]) {
        let f = std::fs::File::create(path).unwrap();
        let mut b = tar::Builder::new(flate2::write::GzEncoder::new(
            f,
            flate2::Compression::fast(),
        ));
        for (name, data, mode) in files {
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(*mode);
            h.set_cksum();
            b.append_data(&mut h, name, *data).unwrap();
        }
        b.into_inner().unwrap().finish().unwrap();
    }

    #[test]
    fn an_archive_unpacks_and_its_server_is_found() {
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("x.tar.gz");
        tar_gz(
            &a,
            &[
                ("llama-b1/llama-server", b"#!", 0o755),
                ("llama-b1/libggml.so", b"x", 0o644),
            ],
        );
        let into = d.path().join("u");
        unpack(&a, &into).unwrap();
        let s = find_server(&into).unwrap();
        assert!(s.ends_with("llama-b1/llama-server") || cfg!(windows));
    }

    #[test]
    fn the_cuda_runtime_lands_next_to_the_server() {
        let d = tempfile::tempdir().unwrap();
        let u = d.path().join("u");
        tar_gz(
            &d.path().join("a.tar.gz"),
            &[("llama-b1/llama-server", b"#!", 0o755)],
        );
        tar_gz(
            &d.path().join("b.tar.gz"),
            &[("cudart-x64/libcudart.so.13", b"x", 0o644)],
        );
        unpack(&d.path().join("a.tar.gz"), &u).unwrap();
        unpack(&d.path().join("b.tar.gz"), &u).unwrap();
        std::fs::write(u.join("top.so"), "x").unwrap();
        let s = u.join("llama-b1").join("llama-server");
        gather(&u, &s).unwrap();
        assert!(u.join("llama-b1/libcudart.so.13").is_file());
        assert!(u.join("llama-b1/top.so").is_file());
    }

    #[test]
    fn an_archive_entry_leading_outside_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("evil.tar.gz");
        let f = std::fs::File::create(&a).unwrap();
        let mut b = tar::Builder::new(flate2::write::GzEncoder::new(
            f,
            flate2::Compression::fast(),
        ));
        let mut h = tar::Header::new_gnu();
        h.set_size(1);
        h.set_mode(0o644);
        // `append_data` refuses `..` itself, so the name is written into the header directly.
        h.as_gnu_mut().unwrap().name[..12].copy_from_slice(b"../escape.tx");
        h.set_cksum();
        b.append(&h, &b"x"[..]).unwrap();
        b.into_inner().unwrap().finish().unwrap();
        let into = d.path().join("u");
        let _ = unpack(&a, &into);
        assert!(!d.path().join("escape.tx").exists());
    }

    #[test]
    fn only_a_completely_unpacked_build_counts_as_installed() {
        let d = tempfile::tempdir().unwrap();
        let v = variant("cpu").unwrap();
        let b = dir(d.path(), v);
        std::fs::create_dir_all(b.join("bin")).unwrap();
        std::fs::write(b.join("bin").join(program_name()), "x").unwrap();
        assert!(installed(d.path(), v).is_none());
        std::fs::write(b.join(".complete"), BUILD).unwrap();
        assert!(installed(d.path(), v).is_some());
    }

    /// A server that serves `data` in pieces: the first connection breaks after `cut` bytes.
    async fn flaky(data: Vec<u8>, cut: usize) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        tokio::spawn(async move {
            let mut first = true;
            loop {
                let Ok((mut s, _)) = l.accept().await else {
                    return;
                };
                let mut buf = vec![0u8; 4096];
                let n = s.read(&mut buf).await.unwrap();
                let req = String::from_utf8_lossy(&buf[..n]).to_lowercase();
                let from: usize = req
                    .lines()
                    .find_map(|l| l.strip_prefix("range: bytes="))
                    .and_then(|r| {
                        r.trim_end_matches('-')
                            .trim_end_matches("-\r")
                            .split('-')
                            .next()
                            .map(|x| x.trim().parse().unwrap())
                    })
                    .unwrap_or(0);
                let body = &data[from..];
                let status = if from > 0 {
                    "206 Partial Content"
                } else {
                    "200 OK"
                };
                let head = format!(
                    "HTTP/1.1 {status}\r\ncontent-length: {}\r\ncontent-range: bytes {from}-{}/{}\r\nconnection: close\r\n\r\n",
                    body.len(),
                    data.len() - 1,
                    data.len()
                );
                s.write_all(head.as_bytes()).await.unwrap();
                if first {
                    first = false;
                    s.write_all(&body[..cut]).await.unwrap();
                    continue;
                }
                s.write_all(body).await.unwrap();
            }
        });
        format!("http://{addr}/f")
    }

    #[tokio::test]
    async fn a_broken_download_continues_and_is_checked() {
        let data: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        let sum = data_encoding::HEXLOWER.encode(&Sha256::digest(&data));
        let sum: &'static str = Box::leak(sum.into_boxed_str());
        let url = flaky(data.clone(), 70_000).await;
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("f");
        let asset = Asset {
            file: "f",
            size: data.len() as u64,
            sha256: sum,
        };
        download(
            &crate::local::client::http().unwrap(),
            &url,
            &f,
            &asset,
            |_| {},
        )
        .await
        .unwrap();
        assert_eq!(std::fs::read(&f).unwrap(), data);
        let wrong = Asset {
            sha256: "00",
            ..asset
        };
        let url = flaky(data, 10).await;
        let e = download(
            &crate::local::client::http().unwrap(),
            &url,
            &f,
            &wrong,
            |_| {},
        )
        .await
        .unwrap_err();
        assert_eq!(e, crate::tr!(LocalDownloadDamaged, file = "f").to_string());
    }
}
