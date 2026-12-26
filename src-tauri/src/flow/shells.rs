//! The shell that plain terminals open. The user picks it in Settings from the ones installed here; without a choice
//! it is PowerShell on Windows and the account's own shell elsewhere. Only an installed shell from this list is ever
//! started, so a stale or foreign value in the settings falls back to the default.

use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::agents::{login_shell, which};

/// Setting: path of the chosen shell; empty means the default.
pub const SETTING: &str = "flowShell";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Shell {
    pub path: String,
    pub name: String,
}

/// Program and arguments of an interactive terminal.
pub fn interactive(choice: Option<&str>, env: &HashMap<String, String>) -> (String, Vec<String>) {
    let list = installed(env);
    let program = choice
        .filter(|c| list.iter().any(|s| s.path == *c))
        .map(str::to_string)
        .unwrap_or_else(|| default_shell(&list, env));
    let args = args_for(&program, cfg!(windows));
    (program, args)
}

fn default_shell(list: &[Shell], env: &HashMap<String, String>) -> String {
    if cfg!(windows)
        && let Some(s) = list.first()
    {
        return s.path.clone();
    }
    login_shell(env)
}

fn args_for(program: &str, windows: bool) -> Vec<String> {
    let args: &[&str] = match (windows, stem(program).as_str()) {
        (true, "pwsh" | "powershell") => &["-NoLogo"],
        (true, "bash") => &["-l", "-i"],
        (true, _) => &[],
        (false, _) => &["-l"],
    };
    args.iter().map(|a| a.to_string()).collect()
}

/// File name without the folder and `.exe`, in lower case. Splits on both separators so it is testable everywhere.
fn stem(program: &str) -> String {
    let name = program.rsplit(['/', '\\']).next().unwrap_or(program);
    let name = name.to_lowercase();
    name.strip_suffix(".exe").unwrap_or(&name).to_string()
}

/// Shells installed here; on Windows the first one is the default.
pub fn installed(env: &HashMap<String, String>) -> Vec<Shell> {
    if cfg!(windows) {
        windows_shells(env)
    } else {
        unix_shells(
            &std::fs::read_to_string("/etc/shells").unwrap_or_default(),
            |p| p.is_file(),
        )
    }
}

fn windows_shells(env: &HashMap<String, String>) -> Vec<Shell> {
    let var = |name: &str| {
        env.iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| PathBuf::from(v))
    };
    let system = var("SystemRoot").map(|r| r.join("System32"));
    let file = |p: Option<PathBuf>| p.filter(|p| p.is_file());
    [
        ("PowerShell 7", which("pwsh", env)),
        (
            "Windows PowerShell",
            file(
                system
                    .as_ref()
                    .map(|s| s.join("WindowsPowerShell\\v1.0\\powershell.exe")),
            )
            .or_else(|| which("powershell", env)),
        ),
        (
            "cmd",
            file(var("COMSPEC")).or_else(|| file(system.map(|s| s.join("cmd.exe")))),
        ),
        (
            "Git Bash",
            file(var("ProgramFiles").map(|p| p.join("Git\\bin\\bash.exe"))),
        ),
    ]
    .into_iter()
    .filter_map(|(name, path)| {
        Some(Shell {
            path: path?.to_string_lossy().into_owned(),
            name: name.to_string(),
        })
    })
    .collect()
}

/// `/etc/shells` without programs that are not a shell to work in and without the same shell under a second path
/// (`/bin/bash` and `/usr/bin/bash`).
fn unix_shells(text: &str, exists: impl Fn(&Path) -> bool) -> Vec<Shell> {
    let mut out: Vec<Shell> = Vec::new();
    for path in text.lines().map(str::trim).filter(|l| l.starts_with('/')) {
        let name = stem(path);
        if matches!(
            name.as_str(),
            "tmux" | "screen" | "nologin" | "false" | "git-shell" | "rbash"
        ) || out.iter().any(|s| s.name == name)
            || !exists(Path::new(path))
        {
            continue;
        }
        out.push(Shell {
            path: path.to_string(),
            name,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_has_each_shell_once_and_no_multiplexers() {
        let text = "# /etc/shells\n/bin/sh\n/usr/bin/sh\n/bin/bash\n/usr/bin/tmux\n/usr/sbin/nologin\n/bin/gone\n/usr/bin/zsh\n";
        let names: Vec<String> = unix_shells(text, |p| !p.ends_with("gone"))
            .into_iter()
            .map(|s| s.path)
            .collect();
        assert_eq!(names, ["/bin/sh", "/bin/bash", "/usr/bin/zsh"]);
    }

    #[test]
    fn every_shell_gets_its_own_arguments() {
        let a = |p: &str, w| args_for(p, w).join(" ");
        assert_eq!(
            a("C:\\Program Files\\PowerShell\\7\\pwsh.exe", true),
            "-NoLogo"
        );
        assert_eq!(a("C:\\Windows\\System32\\cmd.exe", true), "");
        assert_eq!(a("C:\\Program Files\\Git\\bin\\bash.exe", true), "-l -i");
        assert_eq!(a("/usr/bin/zsh", false), "-l");
    }

    #[cfg(unix)]
    #[test]
    fn the_choice_wins_and_an_unknown_one_falls_back_to_the_default() {
        let env = HashMap::from([("SHELL".to_string(), "/usr/bin/my-shell".to_string())]);
        assert_eq!(interactive(None, &env).0, "/usr/bin/my-shell");
        assert_eq!(
            interactive(Some("/tmp/not-a-shell"), &env).0,
            "/usr/bin/my-shell"
        );
        if let Some(s) = installed(&env).first() {
            assert_eq!(interactive(Some(&s.path), &env).0, s.path);
        }
    }

    /// Windows: an empty terminal opens PowerShell and shows its prompt even though nobody answers the console's
    /// startup questions. Run in a Windows VM: `cargo test --lib flow::shells`.
    #[cfg(windows)]
    #[test]
    fn every_installed_shell_shows_a_prompt_without_a_viewer() {
        use crate::flow::{pty::Terminals, spec::Spec};
        let env: HashMap<String, String> = std::env::vars().collect();
        assert!(
            interactive(None, &env)
                .0
                .to_lowercase()
                .contains("powershell")
        );
        for (id, shell) in (1i64..).zip(installed(&env)) {
            let (program, args) = interactive(Some(&shell.path), &env);
            let t = Terminals::default();
            let spec = Spec {
                program,
                args,
                cwd: std::env::temp_dir(),
                env: env.clone().into_iter().collect(),
                own_screen: false,
            };
            t.start(id, &spec, (80, 24), |_| {}, |_| {}).unwrap();
            let until = std::time::Instant::now() + std::time::Duration::from_secs(40);
            let prompt = loop {
                let (tx, rx) = std::sync::mpsc::channel::<Vec<u8>>();
                t.attach(id, None, move |b| {
                    let _ = tx.send(b.to_vec());
                })
                .unwrap();
                let screen = String::from_utf8_lossy(&rx.recv().unwrap()).into_owned();
                t.detach(id, None);
                if screen.contains("Temp") || screen.contains('$') {
                    break true;
                }
                if std::time::Instant::now() > until {
                    break false;
                }
                std::thread::sleep(std::time::Duration::from_millis(300));
            };
            t.stop(id);
            assert!(prompt, "{}: no prompt", shell.name);
        }
    }
}
