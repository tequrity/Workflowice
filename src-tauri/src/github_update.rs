//! App updates from the project's public GitHub releases: the second source after the user's own sync server, for when
//! there is none or it is unreachable. Off until the user turns it on, because GitHub sees the address of whoever asks.
//! Requests carry nothing about the user or the profile. With a proxy set (for example Tor), everything goes through it
//! and nothing goes around it: if the proxy is down, the check fails.
//!
//! Trust doesn't rest on GitHub: desktop packages are signed with the key built into the app, and Android installs an
//! update only if it is signed like the installed app.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use reqwest::{Client, ClientBuilder, Url};
use serde::Deserialize;

use crate::error::{AppError, AppResult};
use crate::fetch;
use crate::store::settings;
use crate::sync::engine::{save_apk, version_code};
use crate::sync::net::AppRelease;
use crate::tr;

/// Settings: whether to ask GitHub, and the proxy for it (empty: connect directly).
pub const ENABLED_SETTING: &str = "updateGithub";
pub const PROXY_SETTING: &str = "updateProxy";

const RELEASES: &str = "https://github.com/tequrity/Workflowice/releases";
/// An APK is ~30 MB; more than this is not our file.
const MAX_APK: u64 = 300 << 20;

/// `latest.json` of a release: the Tauri updater's static format, keyed by package kind.
#[derive(Debug, Deserialize)]
struct Manifest {
    version: String,
    platforms: HashMap<String, serde_json::Value>,
}

#[derive(Debug, Clone)]
pub struct Github {
    releases: String,
    proxy: Option<Url>,
}

/// The GitHub source if the user turned it on.
pub fn source(conn: &rusqlite::Connection) -> AppResult<Option<Github>> {
    let on = settings::get(conn, ENABLED_SETTING)?.and_then(|v| v.as_bool());
    if on != Some(true) {
        return Ok(None);
    }
    let proxy = settings::get(conn, PROXY_SETTING)?
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default();
    Ok(Some(Github {
        releases: RELEASES.into(),
        proxy: proxy_url(&proxy)?,
    }))
}

/// Proxy address as the user typed it. `socks5` becomes `socks5h`, so that names are resolved by the proxy too and the
/// DNS request doesn't give the check away.
fn proxy_url(text: &str) -> AppResult<Option<Url>> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let bad = || AppError::Invalid(tr!(BadUpdateProxy));
    let text = match text.strip_prefix("socks5://") {
        Some(rest) => format!("socks5h://{rest}"),
        None => text.to_string(),
    };
    let url = Url::parse(&text).map_err(|_| bad())?;
    let known = matches!(url.scheme(), "http" | "https" | "socks5h");
    if !known || url.host_str().is_none_or(str::is_empty) {
        return Err(bad());
    }
    Ok(Some(url))
}

/// GitHub's certificate is checked against the Mozilla roots built into the app, the same on every system.
pub(crate) fn tls() -> AppResult<rustls::ClientConfig> {
    let roots = rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    Ok(rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| AppError::Other(format!("TLS: {e}").into()))?
        .with_root_certificates(roots)
        .with_no_client_auth())
}

fn failed(e: impl std::fmt::Display) -> AppError {
    AppError::Other(tr!(UpdateFailed, m = e))
}

impl Github {
    /// Applies this source's connection rules to a client (also the Tauri updater's one).
    pub fn configure(
        &self,
    ) -> AppResult<impl Fn(ClientBuilder) -> ClientBuilder + Send + Sync + 'static> {
        let tls = tls()?;
        let proxy = match &self.proxy {
            Some(url) => Some(reqwest::Proxy::all(url.clone()).map_err(failed)?),
            None => None,
        };
        // Plain HTTP happens only in tests, against a local server.
        let https = self.releases.starts_with("https://");
        Ok(move |b: ClientBuilder| {
            let b = b
                .use_preconfigured_tls(tls.clone())
                .https_only(https)
                .connect_timeout(Duration::from_secs(20));
            match &proxy {
                Some(p) => b.proxy(p.clone()),
                None => b,
            }
        })
    }

    fn client(&self) -> AppResult<Client> {
        self.configure()?(Client::builder().timeout(Duration::from_secs(30 * 60)))
            .build()
            .map_err(failed)
    }

    /// Downloads a file of a release, continuing after a broken connection.
    pub async fn download(
        &self,
        url: Url,
        progress: impl FnMut(u64, Option<u64>),
    ) -> AppResult<Vec<u8>> {
        let http = fetch::watched(self.configure()?(Client::builder()))
            .build()
            .map_err(failed)?;
        fetch::resume(|| http.get(url.clone()), fetch::PAUSE, progress)
            .await
            .map_err(failed)
    }

    /// Where the Tauri updater reads the description of the newest release.
    pub fn endpoint(&self) -> String {
        format!("{}/latest/download/latest.json", self.releases)
    }

    /// Whether `url` is a file of this project's releases.
    pub fn owns(&self, url: &Url) -> bool {
        url.as_str()
            .starts_with(&format!("{}/download/", self.releases))
    }

    /// `None`: there is no release yet, or it has no such file.
    async fn file<T: serde::de::DeserializeOwned>(&self, name: &str) -> AppResult<Option<T>> {
        let url = format!("{}/latest/download/{name}", self.releases);
        let r = self.client()?.get(url).send().await.map_err(failed)?;
        if r.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        let r = r.error_for_status().map_err(failed)?;
        r.json().await.map(Some).map_err(failed)
    }

    /// Version of a newer desktop package of this kind.
    pub async fn desktop(&self, kind: &str, current: &str) -> AppResult<Option<String>> {
        let m: Option<Manifest> = self.file("latest.json").await?;
        Ok(m.filter(|m| {
            m.platforms.contains_key(kind) && version_code(&m.version) > version_code(current)
        })
        .map(|m| m.version))
    }

    /// Descriptor of a newer APK.
    pub async fn android(&self, current: &str) -> AppResult<Option<AppRelease>> {
        let r: Option<AppRelease> = self.file("latest-android.json").await?;
        Ok(r.filter(|r| r.code > version_code(current) && r.size <= MAX_APK))
    }

    /// Downloads the APK and checks it against the descriptor.
    pub async fn download_android(
        &self,
        rel: &AppRelease,
        dir: &Path,
        progress: impl FnMut(u64, Option<u64>),
    ) -> AppResult<PathBuf> {
        let v = &rel.version;
        if !v.chars().all(|c| c.is_ascii_digit() || c == '.') {
            return Err(AppError::Conflict(tr!(UpdateMismatchServer)));
        }
        let url = format!("{0}/download/v{v}/Workflowice_{v}_arm64.apk", self.releases);
        let url = Url::parse(&url).map_err(failed)?;
        let bytes = self.download(url, progress).await?;
        save_apk(&bytes, rel, dir)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    /// A local server that answers requests one by one with the given bodies; `None` is 404.
    pub(crate) fn serve(bodies: Vec<Option<Vec<u8>>>) -> Github {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let releases = format!("http://{}/releases", l.local_addr().unwrap());
        std::thread::spawn(move || {
            for body in bodies {
                let (mut s, _) = l.accept().unwrap();
                let _ = s.read(&mut [0u8; 4096]);
                let (status, body) = match body {
                    Some(b) => ("200 OK", b),
                    None => ("404 Not Found", vec![]),
                };
                let head = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = s.write_all(&[head.as_bytes(), &body].concat());
            }
        });
        Github {
            releases,
            proxy: None,
        }
    }

    const MANIFEST: &str = r#"{"version":"0.60.0","platforms":{"linux-x86_64-deb":{"url":"https://x/y","signature":"s"}}}"#;

    #[tokio::test]
    async fn only_a_newer_release_with_this_package_kind_is_offered() {
        let body = || Some(MANIFEST.as_bytes().to_vec());
        let g = serve(vec![body(), body(), body(), None]);
        let deb = "linux-x86_64-deb";
        assert_eq!(
            g.desktop(deb, "0.59.9").await.unwrap().as_deref(),
            Some("0.60.0")
        );
        assert_eq!(
            g.desktop(deb, "0.60.0").await.unwrap(),
            None,
            "same version"
        );
        assert_eq!(
            g.desktop("windows-x86_64-msi", "0.1.0").await.unwrap(),
            None
        );
        assert_eq!(
            g.desktop(deb, "0.1.0").await.unwrap(),
            None,
            "no release yet"
        );
    }

    #[tokio::test]
    async fn an_apk_that_differs_from_its_description_is_refused() {
        use sha2::Digest;
        let d = tempfile::tempdir().unwrap();
        let rel = AppRelease {
            version: "0.60.0".into(),
            code: 60_000,
            size: 3,
            sha256: data_encoding::HEXLOWER.encode(&sha2::Sha256::digest(b"apk")),
        };
        let g = serve(vec![
            Some(b"apk".to_vec()),
            Some(b"bad".to_vec()),
            Some(vec![0; 9000]),
        ]);
        let p = g.download_android(&rel, d.path(), |_, _| {}).await.unwrap();
        assert_eq!(std::fs::read(p).unwrap(), b"apk");
        for _ in 0..2 {
            let e = g
                .download_android(&rel, d.path(), |_, _| {})
                .await
                .unwrap_err();
            assert!(matches!(e, AppError::Conflict(_)));
        }
    }

    #[test]
    fn the_proxy_address_is_checked_and_socks_resolves_names_itself() {
        assert_eq!(proxy_url("  ").unwrap(), None);
        let u = proxy_url("socks5://127.0.0.1:9050").unwrap().unwrap();
        assert_eq!(u.as_str(), "socks5h://127.0.0.1:9050");
        assert!(proxy_url("http://proxy.example:3128").unwrap().is_some());
        for bad in ["127.0.0.1:9050", "ftp://x", "socks5://", "hello"] {
            assert!(matches!(proxy_url(bad), Err(AppError::Invalid(_))), "{bad}");
        }
    }

    /// The proxy gets the name, not an address: neither the connection nor a DNS request goes around it.
    #[tokio::test]
    async fn with_a_proxy_nothing_goes_around_it() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let proxy = format!("socks5://{}", l.local_addr().unwrap());
        let seen = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut b = [0u8; 256];
            let _ = s.read(&mut b).unwrap();
            s.write_all(&[5, 0]).unwrap();
            let n = s.read(&mut b).unwrap();
            b[..n].to_vec()
        });
        let g = Github {
            releases: RELEASES.into(),
            proxy: proxy_url(&proxy).unwrap(),
        };
        assert!(g.desktop("linux-x86_64-deb", "0.1.0").await.is_err());
        let request = seen.join().unwrap();
        assert_eq!(request[3], 3, "the address type is a domain name");
        assert!(request.windows(10).any(|w| w == b"github.com"));
    }

    #[test]
    fn only_files_of_this_project_are_downloaded() {
        let g = Github {
            releases: RELEASES.into(),
            proxy: None,
        };
        let own = |u: &str| g.owns(&Url::parse(u).unwrap());
        assert!(own(
            "https://github.com/tequrity/Workflowice/releases/download/v1.0.0/a.deb"
        ));
        assert!(!own(
            "https://github.com/other/Workflowice/releases/download/v1.0.0/a.deb"
        ));
        assert!(!own("https://example.com/a.deb"));
    }

    #[test]
    fn github_is_not_asked_until_the_user_turns_it_on() {
        let c = crate::db::open_memory_for_tests();
        assert!(source(&c).unwrap().is_none());
        settings::set(&c, ENABLED_SETTING, &true.into()).unwrap();
        assert!(source(&c).unwrap().is_some());
    }
}
