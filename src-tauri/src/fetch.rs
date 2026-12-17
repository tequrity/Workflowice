//! Downloads an app package. Over a weak link a single attempt rarely lives to the end, so a broken connection is
//! continued from the byte where it stopped. The caller verifies the result (signature or SHA-256), so a wrongly glued
//! file can't be installed.

use std::time::Duration;

use reqwest::header::{CONTENT_RANGE, RANGE};
use reqwest::{RequestBuilder, Response, StatusCode};

/// The first pause between attempts; each next one without progress is twice as long.
pub const PAUSE: Duration = Duration::from_secs(1);
/// Attempts in a row that brought no data before giving up.
const TRIES: u32 = 6;
/// No data for this long means the connection is dead, even if nobody closed it.
const SILENCE: Duration = Duration::from_secs(30);
/// Our packages are tens of megabytes, the AppImage about a hundred; more than this is not our file.
const MAX: u64 = 500 << 20;

/// HTTP/2 pings for a client that downloads: without them a retry reuses the connection that died silently.
pub fn watched(b: reqwest::ClientBuilder) -> reqwest::ClientBuilder {
    b.http2_keep_alive_interval(Duration::from_secs(10))
        .http2_keep_alive_timeout(Duration::from_secs(10))
}

#[derive(Debug)]
pub enum FetchError {
    /// The server answered with a refusal: repeating won't help.
    Status(StatusCode),
    Net(reqwest::Error),
    /// The connection kept falling silent, or the file is larger than any package.
    Broken(&'static str),
}

impl std::fmt::Display for FetchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Status(s) => write!(f, "{s}"),
            // reqwest's own text is only "error decoding response body"; the reason is in the sources.
            Self::Net(e) => {
                write!(f, "{e}")?;
                let mut src = std::error::Error::source(e);
                while let Some(s) = src {
                    write!(f, ": {s}")?;
                    src = s.source();
                }
                Ok(())
            }
            Self::Broken(s) => f.write_str(s),
        }
    }
}

/// Where the body of a partial answer starts and how long the whole file is: `bytes 100-199/200`.
fn range_of(r: &Response) -> Option<(u64, u64)> {
    let v = r.headers().get(CONTENT_RANGE)?.to_str().ok()?;
    let (span, total) = v.strip_prefix("bytes ")?.split_once('/')?;
    Some((span.split_once('-')?.0.parse().ok()?, total.parse().ok()?))
}

/// Downloads into memory. `get` builds a fresh request for each attempt; `progress` gets the bytes so far and the
/// total, if known. `pause` is normally [`PAUSE`].
pub async fn resume(
    get: impl Fn() -> RequestBuilder,
    pause: Duration,
    mut progress: impl FnMut(u64, Option<u64>),
) -> Result<Vec<u8>, FetchError> {
    let mut got: Vec<u8> = Vec::new();
    let mut total: Option<u64> = None;
    let mut idle = 0;
    loop {
        let before = got.len();
        let e = match part(&get, &mut got, &mut total, &mut progress).await {
            Ok(()) => return Ok(got),
            Err(FetchError::Status(s)) if !s.is_server_error() => {
                return Err(FetchError::Status(s));
            }
            Err(_) if got.len() as u64 > MAX => return Err(FetchError::Broken("file too large")),
            Err(e) => e,
        };
        idle = if got.len() > before { 1 } else { idle + 1 };
        if idle >= TRIES {
            return Err(e);
        }
        log::info!(
            "download interrupted at {} bytes ({e}), continuing",
            got.len()
        );
        tokio::time::sleep(pause * 2u32.pow(idle - 1)).await;
    }
}

async fn part(
    get: &impl Fn() -> RequestBuilder,
    got: &mut Vec<u8>,
    total: &mut Option<u64>,
    progress: &mut impl FnMut(u64, Option<u64>),
) -> Result<(), FetchError> {
    let silent = |_| FetchError::Broken("no data from the server");
    let mut rb = get();
    if !got.is_empty() {
        rb = rb.header(RANGE, format!("bytes={}-", got.len()));
    }
    let mut r = tokio::time::timeout(SILENCE, rb.send())
        .await
        .map_err(silent)?
        .map_err(FetchError::Net)?;
    if !r.status().is_success() {
        let s = r.status();
        // The file on the server became shorter: start over.
        if s == StatusCode::RANGE_NOT_SATISFIABLE {
            got.clear();
            return Err(FetchError::Broken("the file on the server has changed"));
        }
        return Err(FetchError::Status(s));
    }
    let len = match range_of(&r) {
        Some((from, all))
            if r.status() == StatusCode::PARTIAL_CONTENT
                && from == got.len() as u64
                && total.is_none_or(|t| t == all) =>
        {
            Some(all)
        }
        // The whole file again (an older server), or a different one in its place.
        _ if r.status() == StatusCode::PARTIAL_CONTENT => {
            got.clear();
            *total = None;
            return Err(FetchError::Broken("the file on the server has changed"));
        }
        _ => {
            got.clear();
            r.content_length()
        }
    };
    *total = len;
    while let Some(b) = tokio::time::timeout(SILENCE, r.chunk())
        .await
        .map_err(silent)?
        .map_err(FetchError::Net)?
    {
        got.extend_from_slice(&b);
        if got.len() as u64 > MAX {
            return Err(FetchError::Broken("file too large"));
        }
        progress(got.len() as u64, len);
    }
    match len {
        Some(n) if n != got.len() as u64 => Err(FetchError::Broken("the connection was closed")),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    const NOW: Duration = Duration::from_millis(1);

    /// A server that answers connections one by one: `(head, body)`, then closes the connection. Returns its address and
    /// the `Range` headers it saw.
    fn serve(answers: Vec<(String, &'static [u8])>) -> (String, Arc<Mutex<Vec<String>>>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/pkg", l.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        std::thread::spawn(move || {
            for (head, body) in answers {
                let (mut s, _) = l.accept().unwrap();
                let mut b = [0u8; 4096];
                let n = s.read(&mut b).unwrap();
                let req = String::from_utf8_lossy(&b[..n]).to_lowercase();
                let range = req.lines().find_map(|l| l.strip_prefix("range: "));
                log.lock().unwrap().push(range.unwrap_or("").to_string());
                let _ = s.write_all(
                    &[
                        format!("HTTP/1.1 {head}\r\nConnection: close\r\n\r\n").as_bytes(),
                        body,
                    ]
                    .concat(),
                );
            }
        });
        (url, seen)
    }

    async fn get(url: &str) -> Result<Vec<u8>, FetchError> {
        let http = reqwest::Client::builder()
            .use_preconfigured_tls(crate::github_update::tls().unwrap())
            .build()
            .unwrap();
        resume(|| http.get(url), NOW, |_, _| {}).await
    }

    #[tokio::test]
    async fn a_broken_download_continues_from_the_same_byte() {
        let (url, seen) = serve(vec![
            ("200 OK\r\nContent-Length: 10".into(), b"0123"),
            (
                "206 Partial Content\r\nContent-Range: bytes 4-9/10\r\nContent-Length: 6".into(),
                b"45",
            ),
            (
                "206 Partial Content\r\nContent-Range: bytes 6-9/10\r\nContent-Length: 4".into(),
                b"6789",
            ),
        ]);
        assert_eq!(get(&url).await.unwrap(), b"0123456789");
        assert_eq!(*seen.lock().unwrap(), ["", "bytes=4-", "bytes=6-"]);
    }

    #[tokio::test]
    async fn an_older_server_without_ranges_sends_the_whole_file_again() {
        let (url, _) = serve(vec![
            ("200 OK\r\nContent-Length: 10".into(), b"0123"),
            ("200 OK\r\nContent-Length: 10".into(), b"0123456789"),
        ]);
        assert_eq!(get(&url).await.unwrap(), b"0123456789");
    }

    #[tokio::test]
    async fn a_file_replaced_meanwhile_is_not_glued_to_the_old_part() {
        let (url, _) = serve(vec![
            ("200 OK\r\nContent-Length: 10".into(), b"0123"),
            (
                "206 Partial Content\r\nContent-Range: bytes 4-7/8\r\nContent-Length: 4".into(),
                b"EFGH",
            ),
            ("200 OK\r\nContent-Length: 8".into(), b"ABCDEFGH"),
        ]);
        assert_eq!(get(&url).await.unwrap(), b"ABCDEFGH");
    }

    #[tokio::test]
    async fn a_refusal_is_not_repeated() {
        let (url, seen) = serve(vec![("401 Unauthorized\r\nContent-Length: 0".into(), b"")]);
        assert!(matches!(
            get(&url).await,
            Err(FetchError::Status(StatusCode::UNAUTHORIZED))
        ));
        assert_eq!(seen.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn gives_up_when_the_attempts_bring_nothing() {
        let dead = || ("200 OK\r\nContent-Length: 10".to_string(), &b""[..]);
        let (url, seen) = serve((0..TRIES).map(|_| dead()).collect());
        assert!(get(&url).await.is_err());
        assert_eq!(seen.lock().unwrap().len(), TRIES as usize);
    }
}
