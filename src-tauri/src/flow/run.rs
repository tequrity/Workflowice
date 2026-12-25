//! Runs a short helper program (git, tmux, an agent's `--version`, the shell) with a time limit.

use std::io::Read;
use std::process::{Child, ExitStatus};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const POLL: Duration = Duration::from_millis(15);
/// How long after the program's exit to wait for the end of its output. Everything it wrote is already in the pipe;
/// the pipe itself may stay open longer if the program left something running in the background (a shell profile
/// starting an agent).
const DRAIN: Duration = Duration::from_secs(1);

/// A program started in the background. The app has no console, so Windows would open a window for every console
/// program it starts (git, an agent's `--version`): it flashes on the screen and slows the start down.
pub fn background(program: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
    #[allow(unused_mut)]
    let mut c = std::process::Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    c
}

pub struct Finished {
    pub status: ExitStatus,
    /// Empty if the stream wasn't piped.
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

/// Wait until `child` exits, reading its piped output at the same time: a program that has filled the pipe buffer
/// (64 KB) with nobody reading stops until the timeout. `None`: it didn't finish within `timeout` and was killed.
pub fn finish(child: Child, timeout: Duration) -> Option<Finished> {
    finish_within(child, timeout, usize::MAX)
}

/// [`finish`] that keeps at most `limit` bytes of each stream; the rest is read and thrown away.
pub fn finish_within(mut child: Child, timeout: Duration, limit: usize) -> Option<Finished> {
    let deadline = Instant::now() + timeout;
    let stdout = child.stdout.take().map(|s| Drain::start(s, limit));
    let stderr = child.stderr.take().map(|s| Drain::start(s, limit));
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(POLL),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };
    let until = Instant::now() + DRAIN;
    Some(Finished {
        status,
        stdout: stdout.map(|d| d.take(until)).unwrap_or_default(),
        stderr: stderr.map(|d| d.take(until)).unwrap_or_default(),
    })
}

/// One stream being read in its own thread.
struct Drain {
    data: Arc<Mutex<Vec<u8>>>,
    /// Disconnects when the stream ends.
    end: Receiver<()>,
}

impl Drain {
    fn start(mut from: impl Read + Send + 'static, limit: usize) -> Self {
        let data = Arc::new(Mutex::new(Vec::new()));
        let (alive, end) = channel();
        let to = data.clone();
        std::thread::spawn(move || {
            let _alive = alive;
            let mut buf = [0u8; 16 * 1024];
            loop {
                match from.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => match to.lock() {
                        Ok(mut d) => {
                            let room = limit - d.len();
                            d.extend_from_slice(&buf[..n.min(room)]);
                        }
                        Err(_) => break,
                    },
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                    Err(_) => break,
                }
            }
        });
        Self { data, end }
    }

    fn take(self, until: Instant) -> Vec<u8> {
        let _ = self
            .end
            .recv_timeout(until.saturating_duration_since(Instant::now()));
        self.data
            .lock()
            .map(|mut d| std::mem::take(&mut *d))
            .unwrap_or_default()
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    fn sh(script: &str) -> Child {
        Command::new("sh")
            .args(["-c", script])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    }

    #[test]
    fn output_larger_than_a_pipe_buffer_is_read_in_full_from_both_streams() {
        let big = "head -c 300000 /dev/zero | tr '\\0'";
        let r = finish(
            sh(&format!("{big} x; {big} y >&2")),
            Duration::from_secs(10),
        )
        .expect("finished in time");
        assert!(r.status.success());
        assert_eq!(r.stdout, vec![b'x'; 300_000]);
        assert_eq!(r.stderr, vec![b'y'; 300_000]);
    }

    #[test]
    fn output_over_the_limit_is_dropped_and_the_program_still_finishes() {
        let child = sh("head -c 300000 /dev/zero; echo done >&2");
        let r = finish_within(child, Duration::from_secs(10), 1000).expect("finished");
        assert!(r.status.success());
        assert_eq!(
            (r.stdout.len(), r.stderr.as_slice()),
            (1000, &b"done\n"[..])
        );
    }

    #[test]
    fn a_program_that_does_not_finish_is_killed_at_the_timeout() {
        let child = sh("exec sleep 30");
        let pid = child.id() as i32;
        let start = Instant::now();
        assert!(finish(child, Duration::from_millis(200)).is_none());
        assert!(start.elapsed() < Duration::from_secs(5));
        // SAFETY: signal 0 only checks whether the process exists.
        assert_eq!(unsafe { libc::kill(pid, 0) }, -1, "killed and reaped");
    }

    #[test]
    fn a_failure_keeps_its_status_and_message() {
        let r = finish(sh("echo why >&2; exit 3"), Duration::from_secs(5)).unwrap();
        assert_eq!(r.status.code(), Some(3));
        assert_eq!(r.stderr, b"why\n");
    }

    #[test]
    fn a_background_process_holding_the_output_open_does_not_delay_the_answer() {
        let start = Instant::now();
        let r = finish(sh("echo ready; sleep 20 &"), Duration::from_secs(15)).unwrap();
        assert_eq!(r.stdout, b"ready\n");
        assert!(start.elapsed() < Duration::from_secs(10));
    }
}
