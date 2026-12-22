//! The model on this computer: llama.cpp's `llama-server` started by the app with the model file the user chose, and
//! stopped by them (or when the app quits), which frees the video and main memory it took. It listens only on
//! 127.0.0.1, on a free port, and answers only with a key made for this start, so other programs and other users of
//! the computer can't use it.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;

/// Lines of the server's own output kept to explain a failure.
const LOG_LINES: usize = 60;
/// Loading a large model from a slow disk takes minutes.
pub const LOAD_TIMEOUT: Duration = Duration::from_secs(900);

/// How to start the model.
#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    pub server: PathBuf,
    pub model: PathBuf,
    /// Context size in tokens; 0 lets llama.cpp choose what fits.
    pub context: u64,
    /// Extra command-line arguments from "Advanced", for people who tune llama.cpp themselves.
    pub extra: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum Status {
    Stopped,
    /// Downloading llama.cpp (bytes so far, total).
    Installing {
        done: u64,
        total: Option<u64>,
    },
    Loading,
    Ready {
        model: String,
        context: u64,
    },
    Failed {
        message: String,
        log: Vec<String>,
    },
}

/// The running server.
pub struct Running {
    child: Child,
    pub port: u16,
    pub key: String,
    pub model: String,
    log: Arc<Mutex<VecDeque<String>>>,
    _key_file: tempfile::NamedTempFile,
}

impl Running {
    pub fn base(&self) -> String {
        format!("http://127.0.0.1:{}/v1", self.port)
    }

    pub fn log(&self) -> Vec<String> {
        self.log
            .lock()
            .map(|l| l.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// Whether the process is still alive.
    pub fn alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    /// Ends the process and waits for it, so its memory is free when this returns.
    pub fn stop(mut self) {
        stop_child(&mut self.child);
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        stop_child(&mut self.child);
    }
}

fn stop_child(child: &mut Child) {
    if !matches!(child.try_wait(), Ok(None)) {
        return;
    }
    #[cfg(target_os = "linux")]
    {
        // A gentle stop first: llama.cpp frees the GPU cleanly on SIGTERM.
        unsafe {
            libc::kill(child.id() as libc::pid_t, libc::SIGTERM);
        }
        let until = Instant::now() + Duration::from_secs(5);
        while Instant::now() < until {
            if !matches!(child.try_wait(), Ok(None)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// A free port on 127.0.0.1.
fn free_port() -> std::io::Result<u16> {
    Ok(std::net::TcpListener::bind("127.0.0.1:0")?
        .local_addr()?
        .port())
}

fn random_key() -> String {
    let mut b = [0u8; 24];
    getrandom::fill(&mut b).expect("system random");
    data_encoding::HEXLOWER.encode(&b)
}

/// The arguments for `llama-server`.
pub fn args(o: &Options, port: u16, key_file: &Path) -> Vec<String> {
    let mut a: Vec<String> = vec![
        "--model".into(),
        o.model.to_string_lossy().into_owned(),
        "--host".into(),
        "127.0.0.1".into(),
        "--port".into(),
        port.to_string(),
        "--api-key-file".into(),
        key_file.to_string_lossy().into_owned(),
        // One conversation at a time gets the whole context; more slots would split it.
        "--parallel".into(),
        "1".into(),
        // The model's reasoning arrives apart from the answer (shown folded).
        "--reasoning-format".into(),
        "deepseek".into(),
        "--jinja".into(),
        "--no-webui".into(),
    ];
    if o.context > 0 {
        a.extend(["--ctx-size".into(), o.context.to_string()]);
    }
    a.extend(o.extra.iter().cloned());
    a
}

/// Starts the server and waits until the model is loaded. `alive` is asked now and then; returning `false` (the user
/// pressed Stop) ends the wait and the process.
pub fn start(
    o: &Options,
    mut alive: impl FnMut() -> bool,
) -> Result<Running, (String, Vec<String>)> {
    if !o.model.is_file() {
        return Err((
            crate::tr!(LocalModelMissing, path = o.model.display()).to_string(),
            Vec::new(),
        ));
    }
    let port = free_port().map_err(|e| (e.to_string(), Vec::new()))?;
    let key = random_key();
    let mut key_file = tempfile::NamedTempFile::new().map_err(|e| (e.to_string(), Vec::new()))?;
    std::io::Write::write_all(&mut key_file, key.as_bytes())
        .map_err(|e| (e.to_string(), Vec::new()))?;
    let dir = o.server.parent().map(Path::to_path_buf).unwrap_or_default();
    let mut cmd = crate::flow::run::background(&o.server);
    cmd.args(args(o, port, key_file.path()))
        .current_dir(&dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // The libraries of the build lie next to the program.
    #[cfg(target_os = "linux")]
    cmd.env("LD_LIBRARY_PATH", &dir);
    let mut child = cmd.spawn().map_err(|e| {
        (
            crate::tr!(LocalServerNotStarted, path = o.server.display(), error = e).to_string(),
            Vec::new(),
        )
    })?;
    let log = Arc::new(Mutex::new(VecDeque::new()));
    let mut readers = Vec::new();
    for stream in [
        child
            .stdout
            .take()
            .map(|s| Box::new(s) as Box<dyn std::io::Read + Send>),
        child
            .stderr
            .take()
            .map(|s| Box::new(s) as Box<dyn std::io::Read + Send>),
    ]
    .into_iter()
    .flatten()
    {
        let log = log.clone();
        readers.push(std::thread::spawn(move || {
            for line in BufReader::new(stream).lines().map_while(Result::ok) {
                if let Ok(mut l) = log.lock() {
                    if l.len() >= LOG_LINES {
                        l.pop_front();
                    }
                    l.push_back(line);
                }
            }
        }));
    }
    let model = o
        .model
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut running = Running {
        child,
        port,
        key,
        model,
        log,
        _key_file: key_file,
    };
    let started = Instant::now();
    loop {
        if !running.alive() {
            // The readers end with the process's pipes: wait for its last words.
            for r in readers.drain(..) {
                let _ = r.join();
            }
            let log = running.log();
            return Err((failure(&log, true), log));
        }
        if !alive() {
            running.stop();
            return Err(("stopped".into(), Vec::new()));
        }
        if started.elapsed() > LOAD_TIMEOUT {
            let log = running.log();
            running.stop();
            return Err((
                crate::tr!(LocalLoadTimeout, minutes = LOAD_TIMEOUT.as_secs() / 60).to_string(),
                log,
            ));
        }
        if healthy(port) {
            return Ok(running);
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// `GET /health` answers 200 once the model is loaded (503 while loading).
fn healthy(port: u16) -> bool {
    use std::io::{Read, Write};
    let Ok(mut s) = std::net::TcpStream::connect_timeout(
        &([127, 0, 0, 1], port).into(),
        Duration::from_millis(300),
    ) else {
        return false;
    };
    let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
    if s.write_all(b"GET /health HTTP/1.0\r\nHost: 127.0.0.1\r\n\r\n")
        .is_err()
    {
        return false;
    }
    let mut head = [0u8; 16];
    matches!(s.read(&mut head), Ok(n) if n >= 12 && &head[9..12] == b"200")
}

/// The likely reason from llama.cpp's output, in words a person can act on.
pub fn failure(log: &[String], loading: bool) -> String {
    let text = log.join("\n").to_lowercase();
    if text.contains("out of memory")
        || text.contains("failed to allocate")
        || text.contains("cudamalloc failed")
    {
        crate::tr!(LocalOutOfMemory).to_string()
    } else if text.contains("failed to load model")
        || text.contains("invalid magic")
        || text.contains("gguf") && text.contains("error")
    {
        crate::tr!(LocalBadModel).to_string()
    } else if text.contains("address already in use") {
        crate::tr!(LocalPortTaken).to_string()
    } else {
        if loading {
            crate::tr!(LocalStoppedLoading)
        } else {
            crate::tr!(LocalStoppedRunning)
        }
        .to_string()
    }
}

/// The `.gguf` files in a folder that are models: a vision projector (`mmproj`) is not one, and of a model split into
/// parts only the first part is listed (llama.cpp loads the rest itself).
pub fn models_in(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file())
                .filter(|p| {
                    let n = p
                        .file_name()
                        .map(|n| n.to_string_lossy().to_lowercase())
                        .unwrap_or_default();
                    n.ends_with(".gguf")
                        && !n.contains("mmproj")
                        && !n.contains("imatrix")
                        && (!n.contains("-of-") || n.contains("-00001-of-"))
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_loadable_models_are_listed() {
        let d = tempfile::tempdir().unwrap();
        for n in [
            "a.Q4_K_M.gguf",
            "mmproj-f16.gguf",
            "big-00001-of-00003.gguf",
            "big-00002-of-00003.gguf",
            "x.imatrix.gguf",
            "notes.txt",
        ] {
            std::fs::write(d.path().join(n), "x").unwrap();
        }
        let names: Vec<String> = models_in(d.path())
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["a.Q4_K_M.gguf", "big-00001-of-00003.gguf"]);
    }

    #[test]
    fn the_server_listens_only_locally_with_a_key_and_one_slot() {
        let o = Options {
            server: "llama-server".into(),
            model: "/m/a.gguf".into(),
            context: 65536,
            extra: vec!["-ngl".into(), "20".into()],
        };
        let a = args(&o, 4321, Path::new("/k"));
        let pair = |k: &str| a.iter().position(|x| x == k).map(|i| a[i + 1].clone());
        assert_eq!(pair("--host").as_deref(), Some("127.0.0.1"));
        assert_eq!(pair("--port").as_deref(), Some("4321"));
        assert_eq!(pair("--api-key-file").as_deref(), Some("/k"));
        assert_eq!(pair("--parallel").as_deref(), Some("1"));
        assert_eq!(pair("--ctx-size").as_deref(), Some("65536"));
        assert_eq!(&a[a.len() - 2..], ["-ngl", "20"]);
        assert!(!a.iter().any(|x| x.contains(&o.server.to_string_lossy().to_string()) && x != "llama-server"));
        let auto = args(&Options { context: 0, ..o }, 1, Path::new("/k"));
        assert!(!auto.contains(&"--ctx-size".to_string()));
    }

    #[test]
    fn a_failure_is_explained() {
        let mem = failure(
            &["ggml_vulkan: Device memory allocation failed to allocate 3 GiB".into()],
            true,
        );
        assert_eq!(mem, crate::tr!(LocalOutOfMemory).to_string());
        let bad = failure(
            &["llama_model_load: error loading model: invalid magic".into()],
            true,
        );
        assert_eq!(bad, crate::tr!(LocalBadModel).to_string());
        assert_eq!(
            failure(&[], true),
            crate::tr!(LocalStoppedLoading).to_string()
        );
        assert_eq!(
            failure(&[], false),
            crate::tr!(LocalStoppedRunning).to_string()
        );
    }

    #[test]
    fn a_missing_model_is_refused_before_starting() {
        let o = Options {
            server: "/bin/true".into(),
            model: "/nope/x.gguf".into(),
            context: 0,
            extra: vec![],
        };
        let e = start(&o, || true).err().unwrap();
        assert_eq!(
            e.0,
            crate::tr!(LocalModelMissing, path = "/nope/x.gguf").to_string()
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_server_that_exits_while_loading_reports_its_output() {
        let d = tempfile::tempdir().unwrap();
        let model = d.path().join("m.gguf");
        std::fs::write(&model, "x").unwrap();
        let fake = d.path().join("llama-server");
        std::fs::write(
            &fake,
            "#!/bin/sh\necho 'error loading model: invalid magic' >&2\nexit 1\n",
        )
        .unwrap();
        std::os::unix::fs::PermissionsExt::set_mode(
            &mut std::fs::metadata(&fake).unwrap().permissions(),
            0o755,
        );
        std::fs::set_permissions(&fake, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .unwrap();
        let o = Options {
            server: fake,
            model,
            context: 0,
            extra: vec![],
        };
        let (msg, log) = start(&o, || true).err().unwrap();
        assert!(msg.contains(".gguf"), "{msg}");
        assert!(log.iter().any(|l| l.contains("invalid magic")));
    }

    #[cfg(unix)]
    #[test]
    fn stopping_while_loading_ends_the_process() {
        let d = tempfile::tempdir().unwrap();
        let model = d.path().join("m.gguf");
        std::fs::write(&model, "x").unwrap();
        let fake = d.path().join("llama-server");
        std::fs::write(&fake, "#!/bin/sh\nexec sleep 30\n").unwrap();
        std::fs::set_permissions(&fake, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .unwrap();
        let o = Options {
            server: fake,
            model,
            context: 0,
            extra: vec![],
        };
        let t = Instant::now();
        let mut n = 0;
        let e = start(&o, || {
            n += 1;
            n < 3
        })
        .err()
        .unwrap();
        assert_eq!(e.0, "stopped");
        assert!(t.elapsed() < Duration::from_secs(8));
    }
}
