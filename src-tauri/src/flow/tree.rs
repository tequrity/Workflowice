//! Everything a Flow channel started: the process "tree" that "Stop" ends as a whole.
//!
//! - Linux: the channel process leads its own session (portable-pty starts it with `setsid`); the signal goes to every
//!   process in the session ([`end_session`]).
//! - Windows: there are no process groups like on Linux, and `TerminateProcess` ends only the direct child (node),
//!   leaving the agent's shells and dev servers alive. So right after launch the channel process is put into a
//!   Job Object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`: everything it starts later lands in the same Job.
//!   "Stop" is `TerminateJobObject`; closing the Job handle (channel deleted, app exited or crashed) does the
//!   same through Windows.
//!
//! Windows limitation: a child the channel process creates in the few milliseconds between launch and
//! `AssignProcessToJobObject` won't land in the Job (portable-pty can't start a process suspended). Shells
//! and agents start nothing in that window. A process that explicitly asks to leave the Job
//! (`CREATE_BREAKAWAY_FROM_JOB`) leaves it.

use std::sync::Mutex;

/// How to end the channel's process tree. Runs at most once: after "Stop" the process or session id may already
/// belong to another program, and a repeated signal when the channel closes would hit it.
pub struct Tree {
    end: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

impl Tree {
    /// Termination as an arbitrary action (for tests and for platforms without a process tree).
    pub fn from_fn(end: impl FnOnce() + Send + 'static) -> Self {
        Self {
            end: Mutex::new(Some(Box::new(end))),
        }
    }

    /// Nothing besides the process itself (it's ended by `ChildKiller`).
    pub fn none() -> Self {
        Self {
            end: Mutex::new(None),
        }
    }

    /// The tree of a freshly started channel process.
    #[cfg(target_os = "linux")]
    pub fn of(child: &(dyn portable_pty::Child + Send + Sync)) -> Self {
        let pid = child.process_id();
        Self::from_fn(move || end_session(pid))
    }

    #[cfg(windows)]
    pub fn of(child: &(dyn portable_pty::Child + Send + Sync)) -> Self {
        match child.as_raw_handle().map(job::Job::adopt) {
            Some(Ok(job)) => Self::from_fn(move || job.terminate()),
            Some(Err(e)) => {
                log::warn!(
                    "Flow: couldn't put the channel process in a Job Object ({e}); \"Stop\" will end only that process"
                );
                Self::none()
            }
            None => Self::none(),
        }
    }

    #[cfg(not(any(target_os = "linux", windows)))]
    pub fn of(_child: &(dyn portable_pty::Child + Send + Sync)) -> Self {
        Self::none()
    }

    /// End the whole tree (a second call does nothing).
    pub fn end(&self) {
        let f = self.end.lock().ok().and_then(|mut g| g.take());
        if let Some(f) = f {
            f();
        }
    }
}

/// Stops everything the channel started, not just the process itself: a signal to the direct child doesn't reach
/// background processes (`sleep &`, dev servers, `nohup`). The channel process leads its own session (portable-pty and
/// tmux start it with `setsid`), and an interactive shell's background jobs live in their own groups within the same
/// session, so the signal goes to every process in the session. SIGHUP and SIGTERM right away; whoever is alive after 3
/// s gets SIGKILL.
#[cfg(target_os = "linux")]
pub fn end_session(pid: Option<u32>) {
    let Some(sid) = pid
        .and_then(|p| libc::pid_t::try_from(p).ok())
        .filter(|p| *p > 1)
    else {
        return;
    };
    let signal = move |sig| {
        for p in session_members(sid) {
            // SAFETY: only sends a signal to a process in our child's session.
            unsafe {
                libc::kill(p, sig);
            }
        }
    };
    signal(libc::SIGHUP);
    signal(libc::SIGTERM);
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(3));
        signal(libc::SIGKILL);
    });
}

#[cfg(not(target_os = "linux"))]
pub fn end_session(_pid: Option<u32>) {}

/// Processes of session `sid` (via /proc: field 6 of `stat` is the session id).
#[cfg(target_os = "linux")]
fn session_members(sid: libc::pid_t) -> Vec<libc::pid_t> {
    let Ok(dir) = std::fs::read_dir("/proc") else {
        return vec![];
    };
    dir.flatten()
        .filter_map(|e| e.file_name().to_str()?.parse::<libc::pid_t>().ok())
        .filter(|p| {
            std::fs::read_to_string(format!("/proc/{p}/stat"))
                .ok()
                .and_then(|st| {
                    st.rsplit_once(')')?
                        .1
                        .split_whitespace()
                        .nth(3)?
                        .parse::<libc::pid_t>()
                        .ok()
                })
                == Some(sid)
        })
        .collect()
}

#[cfg(windows)]
mod job {
    use std::os::windows::io::RawHandle;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_BREAKAWAY_OK,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JobObjectExtendedLimitInformation, SetInformationJobObject, TerminateJobObject,
    };

    /// Job Object handle. Closing the last handle ends all processes in the Job (`KILL_ON_JOB_CLOSE`), so even an app
    /// crash leaves no channel processes behind. The handle isn't inherited by children (security attributes are
    /// `null`), otherwise the Job would live as long as any of them.
    pub struct Job(HANDLE);

    // SAFETY: a Windows kernel handle isn't tied to a thread.
    unsafe impl Send for Job {}

    impl Job {
        pub fn adopt(process: RawHandle) -> std::io::Result<Self> {
            // SAFETY: WinAPI calls with result checks; the Job handle is closed in Drop.
            unsafe {
                let h = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if h.is_null() {
                    return Err(std::io::Error::last_os_error());
                }
                let job = Job(h);
                let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                // A process that explicitly asks to leave the Job (`CREATE_BREAKAWAY_FROM_JOB`) is allowed to:
                // otherwise Windows would refuse to start it and the agent's tool would break.
                info.BasicLimitInformation.LimitFlags =
                    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_BREAKAWAY_OK;
                if SetInformationJobObject(
                    job.0,
                    JobObjectExtendedLimitInformation,
                    (&raw const info).cast(),
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                ) == 0
                {
                    return Err(std::io::Error::last_os_error());
                }
                if AssignProcessToJobObject(job.0, process as HANDLE) == 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(job)
            }
        }

        /// End all processes in the Job; the handle is closed right after (Drop).
        pub fn terminate(self) {
            // SAFETY: the Job handle is alive as long as `self` is.
            unsafe {
                TerminateJobObject(self.0, 1);
            }
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY: the handle was created in `adopt` and is closed once.
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn the_tree_is_ended_once_even_if_stopped_and_then_closed() {
        let n = Arc::new(AtomicUsize::new(0));
        let c = n.clone();
        let t = Tree::from_fn(move || {
            c.fetch_add(1, Ordering::SeqCst);
        });
        t.end();
        t.end();
        assert_eq!(n.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_channel_without_a_tree_stops_quietly() {
        Tree::none().end();
    }

    /// Windows: "Stop" also ends a grandchild, a process started by the channel process (like node or the agent's dev
    /// server). Run in a Windows VM: `cargo test --lib flow::tree` (see `docs/operations.md`).
    #[cfg(windows)]
    #[test]
    fn stop_ends_the_grandchild_on_windows() {
        use crate::flow::pty::Terminals;
        use crate::flow::spec::Spec;
        use std::sync::mpsc;
        use std::time::Duration;
        use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
        use windows_sys::Win32::System::Threading::{
            OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
        };

        let t = Terminals::default();
        // The grandchild is a ~1000 s ping in the same window; its process id is in the output.
        let script = "$p = Start-Process -PassThru -NoNewWindow ping -ArgumentList '-n','1000','127.0.0.1' \
                      -RedirectStandardOutput NUL; Write-Host ('PID=' + $p.Id + '='); Start-Sleep 1000";
        t.start(
            7,
            &Spec {
                program: "powershell.exe".into(),
                args: vec!["-NoProfile".into(), "-Command".into(), script.into()],
                cwd: std::env::temp_dir(),
                env: vec![],
                own_screen: false,
            },
            (80, 24),
            |_| {},
            |_| {},
        )
        .unwrap();
        let (tx, rx) = mpsc::channel();
        t.attach(7, None, move |b| {
            let _ = tx.send(b.to_vec());
        })
        .unwrap();
        let mut out = String::new();
        // The grandchild's id is between "PID=" and "=".
        let pid: u32 = loop {
            out.push_str(&String::from_utf8_lossy(
                &rx.recv_timeout(Duration::from_secs(30)).expect("output"),
            ));
            let found = out
                .split_once("PID=")
                .and_then(|(_, r)| r.split_once('='))
                .and_then(|(p, _)| p.trim().parse().ok());
            if let Some(p) = found {
                break p;
            }
        };
        // SAFETY: only waits for the process to exit, by its id.
        let h = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
        assert!(!h.is_null(), "grandchild started");
        t.stop(7);
        let gone = unsafe { WaitForSingleObject(h, 10_000) } == WAIT_OBJECT_0;
        unsafe { CloseHandle(h) };
        assert!(
            gone,
            "the channel's grandchild ended together with the channel"
        );
    }
}
