//! Flow channel agents: one command template per agent. A new agent is a new entry in [`AGENTS`], with no changes to
//! the rest of the code. The app only runs the agent's CLI in a terminal and intercepts nothing.

use crate::tr;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use super::spec::Spec;
use super::windows;
use crate::error::{AppError, AppResult};

/// How to continue the last conversation in a folder.
#[derive(Debug, Clone, Copy)]
enum Resume {
    /// With these arguments; if the CLI exits with an error right away (nothing to continue), the channel is started
    /// again without them (see `flow_start`).
    Try(&'static [&'static str]),
    /// Claude: `--continue` only if this folder already had conversations, otherwise the CLI exits with an error.
    ClaudeHistory,
}

pub struct Agent {
    pub id: &'static str,
    pub name: &'static str,
    pub program: &'static str,
    /// Arguments that turn off the agent's permission prompts; used only when the user chose that
    /// ([`SKIP_PERMISSIONS_SETTING`]). Empty: the app never asks this agent to skip them.
    skip_permissions: &'static [&'static str],
    resume: Resume,
    /// Environment variable for the API key (the key is stored in the profile and given to the agent only at launch).
    pub key_env: Option<&'static str>,
    /// Sign-in marker: a credentials file (presence only; the app doesn't read its contents).
    signed_in: SignIn,
    /// Official install into the user's folder (no admin rights): Linux and Windows.
    pub install: Install,
}

#[derive(Debug, Clone, Copy)]
enum SignIn {
    /// A file in the agent's settings folder: the variable that overrides it, the default folder under home, file name.
    File {
        env: &'static str,
        home_dir: &'static str,
        file: &'static str,
    },
    /// Sign-in is stored in a way that can't be checked without reading contents (the agent's database): "unknown".
    Unknown,
}

#[derive(Debug, Clone, Copy)]
pub struct Install {
    pub unix: Option<&'static str>,
    pub windows: Option<&'static str>,
    /// What's required beforehand (e.g. `npm`).
    pub needs: Option<&'static str>,
}

pub const CUSTOM: &str = "custom";
/// The own agent: the app talks to the model itself, nothing runs in a terminal (see `local_commands`).
pub const LOCAL: &str = "local";

/// Profile setting: start Claude Code without its permission prompts. Off unless the user turned it on; profiles
/// created before the setting existed get it on from migration 17 (`db.rs`), because that is how they already worked.
pub const SKIP_PERMISSIONS_SETTING: &str = "flowClaudeSkipPermissions";

pub const AGENTS: &[Agent] = &[
    Agent {
        id: "claude",
        name: "Claude Code",
        program: "claude",
        skip_permissions: &["--dangerously-skip-permissions"],
        resume: Resume::ClaudeHistory,
        key_env: Some("ANTHROPIC_API_KEY"),
        signed_in: SignIn::File {
            env: "CLAUDE_CONFIG_DIR",
            home_dir: ".claude",
            file: ".credentials.json",
        },
        install: Install {
            unix: Some("curl -fsSL https://claude.ai/install.sh | bash"),
            windows: Some("irm https://claude.ai/install.ps1 | iex"),
            needs: None,
        },
    },
    Agent {
        id: "opencode",
        name: "OpenCode",
        program: "opencode",
        skip_permissions: &[],
        resume: Resume::Try(&["--continue"]),
        key_env: None,
        signed_in: SignIn::Unknown,
        install: Install {
            unix: Some("curl -fsSL https://opencode.ai/v2/install | bash"),
            windows: None,
            needs: None,
        },
    },
    Agent {
        id: "gemini",
        name: "Gemini CLI",
        program: "gemini",
        skip_permissions: &[],
        resume: Resume::Try(&["--resume"]),
        key_env: Some("GEMINI_API_KEY"),
        signed_in: SignIn::File {
            env: "GEMINI_CLI_HOME",
            home_dir: ".gemini",
            file: "oauth_creds.json",
        },
        install: Install {
            unix: Some("npm install -g --prefix \"$HOME/.local\" @google/gemini-cli"),
            windows: Some("npm install -g @google/gemini-cli"),
            needs: Some("npm"),
        },
    },
    Agent {
        id: "codex",
        name: "Codex",
        program: "codex",
        skip_permissions: &[],
        resume: Resume::Try(&["resume", "--last"]),
        key_env: Some("OPENAI_API_KEY"),
        signed_in: SignIn::File {
            env: "CODEX_HOME",
            home_dir: ".codex",
            file: "auth.json",
        },
        install: Install {
            unix: Some("curl -fsSL https://chatgpt.com/codex/install.sh | sh"),
            windows: Some("irm https://chatgpt.com/codex/install.ps1 | iex"),
            needs: None,
        },
    },
];

pub fn find(id: &str) -> Option<&'static Agent> {
    AGENTS.iter().find(|a| a.id == id)
}

/// The agent this command line installs (a channel made by "Install").
pub fn installed_by(command: &str) -> Option<&'static Agent> {
    AGENTS
        .iter()
        .find(|a| a.install_command().is_some_and(|c| command.contains(c)))
}

fn home(env: &HashMap<String, String>) -> Option<PathBuf> {
    env.get("HOME")
        .or_else(|| env.get("USERPROFILE"))
        .filter(|h| !h.is_empty())
        .map(PathBuf::from)
}

impl Agent {
    /// Whether signed in: `Some(true/false)` by presence of the credentials file, `None` when it can't be checked.
    /// For Gemini the variable sets the home folder (`$GEMINI_CLI_HOME/.gemini`); for the rest, the settings folder
    /// itself.
    pub fn signed_in(&self, env: &HashMap<String, String>) -> Option<bool> {
        let SignIn::File {
            env: var,
            home_dir,
            file,
        } = self.signed_in
        else {
            return None;
        };
        let custom = env.get(var).filter(|v| !v.is_empty()).map(PathBuf::from);
        let dir = match (custom, var) {
            (Some(h), "GEMINI_CLI_HOME") => h.join(home_dir),
            (Some(d), _) => d,
            (None, _) => home(env)?.join(home_dir),
        };
        Some(dir.join(file).is_file())
    }

    /// Install command for this system.
    pub fn install_command(&self) -> Option<&'static str> {
        if cfg!(windows) {
            self.install.windows
        } else {
            self.install.unix
        }
    }

    pub fn resumes(&self) -> bool {
        matches!(self.resume, Resume::Try(_))
    }
}

/// Where the program is (searched via `PATH`; on Windows also `.cmd`/`.exe`).
pub fn which(program: &str, env: &HashMap<String, String>) -> Option<PathBuf> {
    let path = env.get("PATH").or_else(|| env.get("Path"))?;
    let exts: &[&str] = if cfg!(windows) {
        &[".exe", ".cmd", ".bat", ""]
    } else {
        &[""]
    };
    std::env::split_paths(path)
        .flat_map(|d| exts.iter().map(move |e| d.join(format!("{program}{e}"))))
        .find(|p| p.is_file())
}

/// How long to wait for an agent's `--version` and for the shell's environment.
const PROBE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// Version: the first word that looks like a version number in the first line of `--version`. Waits up to 5 s.
pub fn version(program: &Path, env: &HashMap<String, String>) -> Option<String> {
    use std::process::Stdio;
    let child = super::run::background(program)
        .arg("--version")
        .env_clear()
        .envs(env)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let r = super::run::finish(child, PROBE_TIMEOUT)?;
    version_of(&String::from_utf8_lossy(&r.stdout))
}

pub fn version_of(text: &str) -> Option<String> {
    text.split_whitespace()
        .map(|w| {
            w.trim_start_matches(['v', 'V'])
                .trim_end_matches([',', ')'])
        })
        .find(|w| {
            w.split('.').count() >= 2
                && w.split('.')
                    .all(|p| !p.is_empty() && p.chars().next().is_some_and(|c| c.is_ascii_digit()))
        })
        .map(str::to_string)
}

/// The channel's agent isn't in the user's PATH: an explanation for them (instead of the channel just showing
/// "[exited]" and "Process exited (code 0)"). `None` if the agent exists or it's a "custom command".
pub fn not_installed(agent: &str, env: &HashMap<String, String>) -> Option<String> {
    let a = find(agent)?;
    which(a.program, env)
        .is_none()
        .then(|| tr!(AgentNotInstalled, agent = a.name).to_string())
}

/// The agent's own command that compacts its conversation (the page has the same list in `flowSessions.ts`).
pub fn compact_command(id: &str) -> Option<&'static str> {
    match id {
        "claude" | "codex" | "opencode" => Some("/compact"),
        "gemini" => Some("/compress"),
        _ => None,
    }
}

pub fn is_known(id: &str) -> bool {
    id == CUSTOM || id == LOCAL || AGENTS.iter().any(|a| a.id == id)
}

/// Name of Claude's conversations folder for a working folder: every character except Latin letters and digits becomes
/// `-`, as in Claude Code itself (`/home/me/.runtime/x` → `-home-me--runtime-x`). Counted in UTF-16, as in JavaScript:
/// a character outside the BMP (emoji) gives two `-`.
pub fn claude_project_key(cwd: &Path) -> String {
    cwd.to_string_lossy()
        .encode_utf16()
        .map(|u| {
            if u < 128 && (u as u8).is_ascii_alphanumeric() {
                u as u8 as char
            } else {
                '-'
            }
        })
        .collect()
}

/// Claude settings folder: `CLAUDE_CONFIG_DIR` or `~/.claude`.
pub fn claude_config_dir(env: &HashMap<String, String>) -> Option<PathBuf> {
    if let Some(d) = env.get("CLAUDE_CONFIG_DIR").filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(d));
    }
    env.get("HOME")
        .or_else(|| env.get("USERPROFILE"))
        .map(|h| Path::new(h).join(".claude"))
}

/// Whether this folder had Claude conversations (at least one `*.jsonl`).
pub fn has_claude_history(config: &Path, cwd: &Path) -> bool {
    let dir = config.join("projects").join(claude_project_key(cwd));
    std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .any(|e| e.path().extension().is_some_and(|x| x == "jsonl"))
        })
        .unwrap_or(false)
}

/// Agent command (without a shell): program and arguments.
pub fn command(
    agent: &str,
    cwd: &Path,
    env: &HashMap<String, String>,
) -> AppResult<(String, Vec<String>)> {
    command_with(agent, cwd, env, Launch::default())
}

/// How to start an agent. By default it continues the last conversation and keeps its permission prompts.
#[derive(Debug, Clone)]
pub struct Launch {
    /// `false`: don't continue the conversation (a new session, or a relaunch when there was nothing to continue).
    pub resume: bool,
    /// Resume this session of the agent (see `sessions`) instead of the last one; ignored without `resume`.
    pub session: Option<String>,
    /// Start without permission prompts, if the agent has such an option.
    pub skip_permissions: bool,
    /// Program and arguments for a plain terminal (see `shells::interactive`); `None`: the account's own shell.
    pub shell: Option<(String, Vec<String>)>,
}

impl Default for Launch {
    fn default() -> Self {
        Self {
            resume: true,
            session: None,
            skip_permissions: false,
            shell: None,
        }
    }
}

pub fn command_with(
    agent: &str,
    cwd: &Path,
    env: &HashMap<String, String>,
    launch: Launch,
) -> AppResult<(String, Vec<String>)> {
    let a = find(agent).ok_or_else(|| AppError::Invalid(tr!(UnknownAgent, agent = agent)))?;
    let mut args: Vec<String> = Vec::new();
    let chosen = launch
        .session
        .as_deref()
        .filter(|id| launch.resume && super::sessions::valid_id(id))
        .and_then(|id| Some(super::sessions::store(agent)?.resume_args(id)));
    match (chosen, a.resume) {
        (Some(c), _) => args.extend(c),
        (None, Resume::Try(r)) if launch.resume => args.extend(r.iter().map(|s| s.to_string())),
        (None, Resume::Try(_)) => {}
        (None, Resume::ClaudeHistory) if !launch.resume => {}
        (None, Resume::ClaudeHistory) => {
            if claude_config_dir(env).is_some_and(|c| has_claude_history(&c, cwd)) {
                args.push("--continue".into());
            }
        }
    }
    if launch.skip_permissions {
        args.extend(a.skip_permissions.iter().map(|s| s.to_string()));
    }
    Ok((a.program.to_string(), args))
}

/// What to run in the channel. Agents run directly (PATH from the user's shell finds the program); a "custom command"
/// runs through the shell, since it may contain `|`, `&&`, quotes; an empty "custom command" is just the shell.
pub fn spec(
    agent: &str,
    custom: &str,
    cwd: &Path,
    env: &HashMap<String, String>,
) -> AppResult<Spec> {
    spec_with(agent, custom, cwd, env, Launch::default())
}

pub fn spec_with(
    agent: &str,
    custom: &str,
    cwd: &Path,
    env: &HashMap<String, String>,
    launch: Launch,
) -> AppResult<Spec> {
    if !cwd.is_dir() {
        return Err(AppError::Invalid(tr!(FolderMissing, path = cwd.display())));
    }
    let shell = login_shell(env);
    let mut extra = None;
    let (program, args) = if agent == CUSTOM {
        let c = custom.trim();
        if c.is_empty() {
            launch
                .shell
                .unwrap_or_else(|| (shell.clone(), vec!["-l".into()]))
        } else if cfg!(windows) {
            let (line, var) = windows::cmd_line(c, env);
            extra = var;
            (shell.clone(), vec!["/C".into(), line])
        } else {
            (shell.clone(), vec!["-c".into(), c.into()])
        }
    } else {
        let (p, a) = command_with(agent, cwd, env, launch)?;
        if cfg!(windows) {
            // An npm CLI on Windows is `claude.cmd`; run it via cmd so it's found through PATHEXT.
            (shell.clone(), [vec!["/C".to_string(), p], a].concat())
        } else {
            (p, a)
        }
    };
    let mut env: Vec<(String, String)> = env.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    env.extend(extra);
    env.sort();
    Ok(Spec {
        program,
        args,
        cwd: cwd.to_path_buf(),
        env,
        own_screen: false,
    })
}

/// The user's shell (zsh, bash, fish…): `$SHELL`, or if it isn't passed (launch from some environments) the
/// account's shell from `getent passwd`; only if that's missing too, `/bin/sh`. Started with `-l` in a real
/// terminal, so it reads its own config files (`~/.zshrc`, `~/.bashrc` via the profile, etc.).
pub(super) fn login_shell(env: &HashMap<String, String>) -> String {
    if cfg!(windows) {
        return env
            .get("COMSPEC")
            .cloned()
            .unwrap_or_else(|| "cmd.exe".into());
    }
    if let Some(s) = env.get("SHELL").filter(|s| !s.is_empty()) {
        return s.clone();
    }
    env.get("USER")
        .or_else(|| env.get("LOGNAME"))
        .and_then(|u| account_shell(u))
        .unwrap_or_else(|| "/bin/sh".into())
}

fn account_shell(user: &str) -> Option<String> {
    let out = std::process::Command::new("getent")
        .args(["passwd", user])
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    shell_from_passwd(&String::from_utf8_lossy(&out.stdout), user)
}

/// The shell field (seventh) from this user's `passwd` line.
fn shell_from_passwd(text: &str, user: &str) -> Option<String> {
    text.lines()
        .map(|l| l.split(':').collect::<Vec<_>>())
        .find(|f| f.len() >= 7 && f[0] == user)
        .map(|f| f[6].trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Environment variables of the user's shell (PATH with `~/.local/bin`, `CLAUDE_CONFIG_DIR`, etc.): the app is often
/// started from a shortcut or autostart where they're missing. Read via `$SHELL -l -i -c 'env -0'` with a timeout and
/// cached; [`refresh_shell_env`] re-reads them (after installing an agent). On failure, the app's own environment.
pub fn shell_env() -> Arc<HashMap<String, String>> {
    let base = static_env()
        .read()
        .ok()
        .and_then(|g| g.clone())
        .unwrap_or_else(refresh_base);
    with_overrides(base)
}

/// Variables the app sets itself from profile settings (the Claude folder), on top of the shell's variables.
fn overrides() -> &'static RwLock<HashMap<String, String>> {
    static O: std::sync::OnceLock<RwLock<HashMap<String, String>>> = std::sync::OnceLock::new();
    O.get_or_init(|| RwLock::new(HashMap::new()))
}

/// Sets (`Some`) or removes (`None`) a variable that agents and the app see instead of the shell's variable.
pub fn set_override(name: &str, value: Option<&str>) {
    if let Ok(mut o) = overrides().write() {
        match value {
            Some(v) => o.insert(name.to_string(), v.to_string()),
            None => o.remove(name),
        };
    }
}

fn with_overrides(base: Arc<HashMap<String, String>>) -> Arc<HashMap<String, String>> {
    let o = overrides().read().map(|o| o.clone()).unwrap_or_default();
    if o.is_empty() {
        return base;
    }
    let mut env = (*base).clone();
    env.extend(o);
    Arc::new(env)
}

fn static_env() -> &'static RwLock<Option<Arc<HashMap<String, String>>>> {
    static ENV: RwLock<Option<Arc<HashMap<String, String>>>> = RwLock::new(None);
    &ENV
}

/// Re-read the shell's variables (so a freshly installed agent is found); the result includes the app's overrides.
pub fn refresh_shell_env() -> Arc<HashMap<String, String>> {
    with_overrides(refresh_base())
}

fn refresh_base() -> Arc<HashMap<String, String>> {
    let mut base: HashMap<String, String> = std::env::vars().collect();
    if !cfg!(windows)
        && let Some(extra) = read_shell_env(&login_shell(&base))
    {
        base.extend(extra);
    }
    // Variables the app sets for itself aren't needed by agents.
    base.retain(|k, _| !k.starts_with("WORKFLOWICE_") && k != "APPIMAGE" && k != "APPDIR");
    #[cfg(windows)]
    windows::refresh_path(&mut base);
    let env = Arc::new(base);
    if let Ok(mut g) = static_env().write() {
        *g = Some(env.clone());
    }
    env
}

fn read_shell_env(shell: &str) -> Option<HashMap<String, String>> {
    use std::process::{Command, Stdio};
    let child = Command::new(shell)
        .args(["-l", "-i", "-c", "env -0"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let Some(r) = super::run::finish(child, PROBE_TIMEOUT) else {
        log::warn!("shell {shell} didn't return environment variables within 5 s");
        return None;
    };
    Some(parse_env0(&r.stdout))
}

/// Output of `env -0`: `KEY=value` entries separated by a NUL byte (values may contain newlines).
pub fn parse_env0(bytes: &[u8]) -> HashMap<String, String> {
    String::from_utf8_lossy(bytes)
        .split('\0')
        .filter_map(|kv| kv.split_once('='))
        .filter(|(k, _)| !k.is_empty() && !k.contains(char::is_whitespace))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

/// Claude Code theme for a channel: light or dark to match Workflowice, while the user's variant (`-daltonized`,
/// `-ansi`) is kept. Claude Code can't detect the terminal background: in a light Workflowice its dark theme would draw
/// the user's messages as a dark gray bar and pick text colors for a dark background.
pub fn claude_theme(user: Option<&str>, dark: bool) -> String {
    let variant = user
        .and_then(|t| t.strip_prefix("dark").or_else(|| t.strip_prefix("light")))
        .filter(|v| matches!(*v, "" | "-daltonized" | "-ansi"))
        .unwrap_or("");
    format!("{}{variant}", if dark { "dark" } else { "light" })
}

/// Theme from the user's Claude Code settings (`settings.json` in its settings folder), if set.
pub fn claude_user_theme(env: &HashMap<String, String>) -> Option<String> {
    let text = std::fs::read_to_string(claude_config_dir(env)?.join("settings.json")).ok()?;
    serde_json::from_str::<serde_json::Value>(&text)
        .ok()?
        .get("theme")?
        .as_str()
        .map(String::from)
}

/// Arguments that start Claude Code with theme `theme`, via a file in `dir` (not a JSON string: quotes break in
/// `cmd /C` on Windows). `None` if the user's theme is already the same: nothing is overridden and `/theme` in the
/// channel keeps working.
pub fn claude_theme_args(
    user: Option<&str>,
    dark: bool,
    dir: &Path,
) -> AppResult<Option<Vec<String>>> {
    let theme = claude_theme(user, dark);
    if user == Some(theme.as_str()) {
        return Ok(None);
    }
    std::fs::create_dir_all(dir)?;
    let file = dir.join(format!("{theme}.json"));
    std::fs::write(&file, serde_json::json!({ "theme": theme }).to_string())?;
    Ok(Some(vec![
        "--settings".into(),
        file.to_string_lossy().into_owned(),
    ]))
}

/// Whether the running Claude Code draws with a dark theme: from the launch command
/// (`--settings …/claude-theme/<theme>.json`) or, if the theme wasn't overridden, from the user's theme (without one
/// Claude Code is dark). `None` if it can't be determined (`auto`, etc.).
pub fn launched_dark(command: &str, user: Option<&str>) -> Option<bool> {
    let theme = match command
        .split(['/', '\\'])
        .skip_while(|p| *p != "claude-theme")
        .nth(1)
    {
        Some(file) => file
            .split(['.', '\'', '"', ' '])
            .next()
            .unwrap_or_default()
            .to_string(),
        None => user.unwrap_or("dark").to_string(),
    };
    if theme.starts_with("dark") {
        Some(true)
    } else if theme.starts_with("light") {
        Some(false)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A program whose output doesn't fit a pipe buffer (64 KB) unless somebody reads it while the program runs.
    #[cfg(unix)]
    fn chatty(d: &Path, name: &str, script: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let p = d.join(name);
        std::fs::write(&p, format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    }

    #[test]
    #[cfg(unix)]
    fn a_version_followed_by_a_long_text_is_still_read() {
        let d = tempfile::tempdir().unwrap();
        let p = chatty(
            d.path(),
            "agent",
            "echo 'agent 1.2.3'; head -c 300000 /dev/zero | tr '\\0' x",
        );
        let path = std::env::var("PATH").unwrap();
        assert_eq!(
            version(&p, &env(&[("PATH", &path)])).as_deref(),
            Some("1.2.3")
        );
    }

    #[test]
    #[cfg(unix)]
    fn a_shell_environment_larger_than_a_pipe_buffer_is_read_in_full() {
        let d = tempfile::tempdir().unwrap();
        let p = chatty(
            d.path(),
            "shell",
            "printf 'BIG='; head -c 300000 /dev/zero | tr '\\0' x; printf '\\0LAST=1\\0'",
        );
        let env = read_shell_env(&p.to_string_lossy()).expect("environment read");
        assert_eq!(env["BIG"].len(), 300_000);
        assert_eq!(env["LAST"], "1");
    }

    fn env(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn claude_key_matches_claude_code_naming() {
        assert_eq!(
            claude_project_key(Path::new("/media/user/DISK/projects/Workflowice")),
            "-media-user-DISK-projects-Workflowice"
        );
        assert_eq!(
            claude_project_key(Path::new("/home/user/.runtime/Bakery")),
            "-home-user--runtime-Bakery"
        );
        assert_eq!(
            claude_project_key(Path::new("/home/q/Завантаж")),
            "-home-q-".to_string() + &"-".repeat(8)
        );
        assert_eq!(
            claude_project_key(Path::new("/a/my_app v2")),
            "-a-my-app-v2"
        );
    }

    #[test]
    fn claude_continues_only_where_there_were_conversations() {
        let cfg = tempfile::tempdir().unwrap();
        let work = tempfile::tempdir().unwrap();
        let e = env(&[("CLAUDE_CONFIG_DIR", cfg.path().to_str().unwrap())]);
        let (p, a) = command("claude", work.path(), &e).unwrap();
        assert_eq!(p, "claude");
        assert!(a.is_empty(), "new folder: no --continue");
        let proj = cfg
            .path()
            .join("projects")
            .join(claude_project_key(work.path()));
        std::fs::create_dir_all(&proj).unwrap();
        std::fs::write(proj.join("notes.txt"), "").unwrap();
        assert!(
            !command("claude", work.path(), &e)
                .unwrap()
                .1
                .contains(&"--continue".to_string()),
            "only .jsonl marks a conversation"
        );
        std::fs::write(proj.join("1b2c.jsonl"), "{}").unwrap();
        assert_eq!(
            command("claude", work.path(), &e).unwrap().1,
            vec!["--continue"]
        );
    }

    /// No agent is started without its permission prompts unless the user chose that; only Claude Code has the flag.
    #[test]
    fn permission_prompts_are_skipped_only_when_chosen() {
        let d = tempfile::tempdir().unwrap();
        let e = env(&[("CLAUDE_CONFIG_DIR", d.path().to_str().unwrap())]);
        let args = |id: &str, skip_permissions| {
            let launch = Launch {
                resume: false,
                session: None,
                skip_permissions,
                shell: None,
            };
            spec_with(id, "", d.path(), &e, launch).unwrap().args
        };
        for a in AGENTS {
            let off = args(a.id, false).join(" ");
            for word in ["dangerous", "yolo", "bypass", "auto"] {
                assert!(!off.contains(word), "{}: {off}", a.id);
            }
            let added = args(a.id, true).join(" ").replace(&off, "");
            let want = if a.id == "claude" {
                "--dangerously-skip-permissions"
            } else {
                ""
            };
            assert_eq!(added.trim(), want, "{}", a.id);
        }
    }

    #[test]
    fn claude_config_falls_back_to_home() {
        assert_eq!(
            claude_config_dir(&env(&[("HOME", "/home/x")])),
            Some(PathBuf::from("/home/x/.claude"))
        );
        assert_eq!(
            claude_config_dir(&env(&[("HOME", "/home/x"), ("CLAUDE_CONFIG_DIR", "/d/c")])),
            Some(PathBuf::from("/d/c"))
        );
        assert_eq!(claude_config_dir(&env(&[])), None);
    }

    /// "New session" starts Claude Code without `--continue` even where it had conversations; a chosen session is
    /// resumed by its id, and an id that isn't one never reaches the command line.
    #[test]
    fn claude_starts_fresh_or_resumes_the_chosen_session() {
        let cfg = tempfile::tempdir().unwrap();
        let cwd = tempfile::tempdir().unwrap();
        let dir = cfg
            .path()
            .join("projects")
            .join(claude_project_key(cwd.path()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.jsonl"), "{}\n").unwrap();
        let e = env(&[("CLAUDE_CONFIG_DIR", cfg.path().to_str().unwrap())]);
        let run = |resume, session: Option<&str>| {
            command_with(
                "claude",
                cwd.path(),
                &e,
                Launch {
                    resume,
                    session: session.map(str::to_string),
                    ..Launch::default()
                },
            )
            .unwrap()
            .1
        };
        assert_eq!(run(true, None), vec!["--continue"]);
        assert_eq!(run(false, None), Vec::<String>::new());
        assert_eq!(run(true, Some("5f0c-11")), vec!["--resume", "5f0c-11"]);
        assert_eq!(
            run(true, Some("--dangerously-skip-permissions x")),
            vec!["--continue"]
        );
        assert_eq!(
            run(false, Some("5f0c-11")),
            Vec::<String>::new(),
            "a new session ignores the choice"
        );
    }

    #[test]
    fn other_agents_resume_their_last_session() {
        let d = tempfile::tempdir().unwrap();
        let e = env(&[]);
        assert_eq!(
            command("opencode", d.path(), &e).unwrap(),
            ("opencode".into(), vec!["--continue".into()])
        );
        assert_eq!(
            command("gemini", d.path(), &e).unwrap(),
            ("gemini".into(), vec!["--resume".into()])
        );
        assert_eq!(
            command_with(
                "codex",
                d.path(),
                &e,
                Launch {
                    resume: false,
                    ..Launch::default()
                }
            )
            .unwrap(),
            ("codex".into(), vec![]),
            "relaunch: no continuation"
        );
        assert!(
            find("codex").unwrap().resumes() && !find("claude").unwrap().resumes(),
            "Claude checks conversations itself and isn't relaunched"
        );
        assert_eq!(
            command("codex", d.path(), &e).unwrap(),
            ("codex".into(), vec!["resume".into(), "--last".into()])
        );
        assert!(matches!(
            command("nope", d.path(), &e),
            Err(AppError::Invalid(_))
        ));
        assert!(is_known("custom") && is_known("claude") && !is_known("nope"));
    }

    #[cfg(unix)]
    #[test]
    fn custom_command_goes_through_the_shell_and_empty_opens_the_shell() {
        let d = tempfile::tempdir().unwrap();
        let e = env(&[("SHELL", "/bin/zsh"), ("PATH", "/usr/bin")]);
        let s = spec(CUSTOM, "npm run dev | tee log", d.path(), &e).unwrap();
        assert_eq!(
            (s.program.as_str(), s.args.clone()),
            (
                "/bin/zsh",
                vec!["-c".to_string(), "npm run dev | tee log".into()]
            )
        );
        assert!(s.env.contains(&("PATH".into(), "/usr/bin".into())));
        let s = spec(CUSTOM, "  ", d.path(), &e).unwrap();
        assert_eq!(
            (s.program.as_str(), s.args),
            ("/bin/zsh", vec!["-l".to_string()])
        );
        assert_eq!(spec("codex", "", d.path(), &e).unwrap().program, "codex");
    }

    #[cfg(unix)]
    #[test]
    fn without_shell_variable_the_account_shell_is_used() {
        let passwd =
            "root:x:0:0:root:/root:/bin/bash\nuser:x:1000:1000:,,,:/home/user:/usr/bin/zsh\n";
        assert_eq!(
            shell_from_passwd(passwd, "user").as_deref(),
            Some("/usr/bin/zsh")
        );
        assert_eq!(shell_from_passwd(passwd, "nobody"), None);
        assert_eq!(
            login_shell(&env(&[("SHELL", "/usr/bin/fish")])),
            "/usr/bin/fish",
            "$SHELL takes precedence"
        );
    }

    /// The terminal is the user's real shell with their config: zsh reads `~/.zshrc`.
    #[test]
    #[cfg(unix)]
    fn terminal_shell_reads_the_persons_zshrc() {
        use std::sync::mpsc;
        let Some(zsh) = ["/usr/bin/zsh", "/bin/zsh"]
            .into_iter()
            .find(|p| Path::new(p).is_file())
        else {
            return;
        };
        let home = tempfile::tempdir().unwrap();
        std::fs::write(
            home.path().join(".zshrc"),
            "export WF_ZSHRC=так\nPROMPT='wf> '\n",
        )
        .unwrap();
        let home_s = home.path().to_string_lossy().into_owned();
        let e = env(&[
            ("SHELL", zsh),
            ("HOME", &home_s),
            ("PATH", "/usr/bin:/bin"),
            ("TERM", "xterm-256color"),
        ]);
        let s = spec(CUSTOM, "", home.path(), &e).unwrap();
        let t = super::super::pty::Terminals::default();
        let (ex_tx, ex_rx) = mpsc::channel();
        t.start(1, &s, (80, 24), |_| {}, move |c| ex_tx.send(c).unwrap())
            .unwrap();
        let (tx, rx) = mpsc::channel();
        t.attach(1, None, move |b| tx.send(b.to_vec()).unwrap())
            .unwrap();
        t.write(1, b"echo \"zshrc=$WF_ZSHRC\"; exit\n").unwrap();
        let mut all = String::new();
        while !all.contains("zshrc=так") {
            all.push_str(&String::from_utf8_lossy(
                &rx.recv_timeout(std::time::Duration::from_secs(10))
                    .expect("shell output"),
            ));
        }
        assert_eq!(
            ex_rx
                .recv_timeout(std::time::Duration::from_secs(10))
                .unwrap(),
            0
        );
    }

    #[test]
    fn missing_folder_is_explained() {
        let e = env(&[]);
        let err = spec("claude", "", Path::new("/nonexistent/проєкт"), &e).unwrap_err();
        assert!(err.to_string().contains("проєкт"));
    }

    #[test]
    fn sign_in_is_judged_by_the_credentials_file_only() {
        let h = tempfile::tempdir().unwrap();
        let home = h.path().to_string_lossy().into_owned();
        let e = env(&[("HOME", &home)]);
        let codex = find("codex").unwrap();
        assert_eq!(codex.signed_in(&e), Some(false));
        std::fs::create_dir_all(h.path().join(".codex")).unwrap();
        std::fs::write(h.path().join(".codex/auth.json"), "{}").unwrap();
        assert_eq!(codex.signed_in(&e), Some(true));
        let cfg = h.path().join("claude-data");
        std::fs::create_dir_all(&cfg).unwrap();
        std::fs::write(cfg.join(".credentials.json"), "{}").unwrap();
        let e2 = env(&[
            ("HOME", &home),
            ("CLAUDE_CONFIG_DIR", cfg.to_str().unwrap()),
        ]);
        assert_eq!(find("claude").unwrap().signed_in(&e2), Some(true));
        assert_eq!(find("claude").unwrap().signed_in(&e), Some(false));
        let gh = h.path().join("g");
        std::fs::create_dir_all(gh.join(".gemini")).unwrap();
        std::fs::write(gh.join(".gemini/oauth_creds.json"), "{}").unwrap();
        assert_eq!(
            find("gemini").unwrap().signed_in(&env(&[
                ("HOME", &home),
                ("GEMINI_CLI_HOME", gh.to_str().unwrap())
            ])),
            Some(true)
        );
        assert_eq!(find("opencode").unwrap().signed_in(&e), None);
    }

    #[test]
    fn version_is_taken_from_the_first_version_like_word() {
        assert_eq!(
            version_of("2.1.334 (Claude Code)").as_deref(),
            Some("2.1.334")
        );
        assert_eq!(version_of("codex-cli 0.98.0").as_deref(), Some("0.98.0"));
        assert_eq!(version_of("opencode v2.0.1\n").as_deref(), Some("2.0.1"));
        assert_eq!(version_of("unknown"), None);
    }

    /// A channel with an uninstalled agent explains the problem instead of just showing "[exited]" and "code 0".
    #[cfg(unix)]
    #[test]
    fn missing_agent_is_explained_and_custom_command_is_not_checked() {
        let d = tempfile::tempdir().unwrap();
        let e = env(&[("PATH", &d.path().display().to_string())]);
        let m = not_installed("claude", &e).expect("Claude Code not found");
        assert!(
            m.contains("Claude Code не встановлено") && m.contains("Агенти"),
            "{m}"
        );
        assert_eq!(
            not_installed("custom", &e),
            None,
            "a custom command isn't an agent"
        );
        let p = d.path().join("claude");
        std::fs::write(&p, "#!/bin/sh\n").unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(not_installed("claude", &e), None, "installed");
    }

    #[cfg(unix)]
    #[test]
    fn program_is_found_on_path_with_its_version() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("fake-agent");
        std::fs::write(&p, "#!/bin/sh\necho 'fake-agent 1.4.2'\n").unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        let e = env(&[("PATH", &format!("/nonexistent:{}", d.path().display()))]);
        assert_eq!(which("fake-agent", &e), Some(p.clone()));
        assert_eq!(which("no-such-agent", &e), None);
        assert_eq!(version(&p, &e).as_deref(), Some("1.4.2"));
    }

    #[test]
    fn an_install_command_is_recognized_and_others_are_not() {
        for a in AGENTS {
            let Some(c) = a.install_command() else {
                continue;
            };
            assert_eq!(installed_by(&format!("wrap \"{c}\"")).unwrap().id, a.id);
        }
        assert!(installed_by("npm test").is_none());
        assert!(installed_by("").is_none());
    }

    #[test]
    fn every_agent_has_a_way_to_install_on_linux() {
        for a in AGENTS {
            assert!(a.install.unix.is_some(), "{}", a.id);
        }
    }

    #[test]
    fn env0_keeps_multiline_values() {
        let m = parse_env0(b"PATH=/a:/b\0MULTI=one\ntwo\0BROKEN\0=x\0");
        assert_eq!(m["PATH"], "/a:/b");
        assert_eq!(m["MULTI"], "one\ntwo");
        assert_eq!(m.len(), 2);
    }

    /// A variable set by the app overrides the shell's variable, and once removed, the shell's value is back.
    #[test]
    fn program_override_wins_over_the_shell_and_can_be_removed() {
        const V: &str = "WORKFLOWICE_TEST_OVERRIDE_ONLY";
        set_override(V, Some("/disk/claude"));
        assert_eq!(shell_env().get(V).map(String::as_str), Some("/disk/claude"));
        set_override(V, None);
        assert_eq!(shell_env().get(V), None);
    }

    #[test]
    fn claude_theme_follows_workflowice_and_keeps_the_variant() {
        assert_eq!(
            claude_theme(Some("dark-daltonized"), false),
            "light-daltonized"
        );
        assert_eq!(claude_theme(Some("light-ansi"), true), "dark-ansi");
        assert_eq!(claude_theme(Some("dark"), false), "light");
        assert_eq!(claude_theme(None, false), "light");
        assert_eq!(
            claude_theme(Some("щось-своє"), true),
            "dark",
            "unknown variant: the regular theme"
        );
    }

    #[test]
    fn claude_theme_args_point_to_a_settings_file_only_when_themes_differ() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(
            claude_theme_args(Some("dark-daltonized"), true, d.path()).unwrap(),
            None,
            "matches: no override"
        );
        let a = claude_theme_args(Some("dark-daltonized"), false, d.path())
            .unwrap()
            .unwrap();
        assert_eq!(a[0], "--settings");
        let v: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&a[1]).unwrap()).unwrap();
        assert_eq!(v, serde_json::json!({ "theme": "light-daltonized" }));
    }

    #[test]
    fn claude_user_theme_is_read_from_the_agent_settings() {
        let d = tempfile::tempdir().unwrap();
        let env = HashMap::from([(
            "CLAUDE_CONFIG_DIR".to_string(),
            d.path().to_string_lossy().into_owned(),
        )]);
        assert_eq!(claude_user_theme(&env), None);
        std::fs::write(
            d.path().join("settings.json"),
            r#"{"theme":"dark-daltonized","model":"x"}"#,
        )
        .unwrap();
        assert_eq!(claude_user_theme(&env).as_deref(), Some("dark-daltonized"));
    }

    #[test]
    fn launched_dark_is_read_from_the_start_command_or_the_persons_theme() {
        let light = "claude --continue --dangerously-skip-permissions --settings /home/u/.cache/wf/claude-theme/light-daltonized.json";
        assert_eq!(launched_dark(light, Some("dark-daltonized")), Some(false));
        assert_eq!(
            launched_dark(
                r"cmd /C claude --settings C:\Users\u\AppData\wf\claude-theme\dark.json",
                None
            ),
            Some(true)
        );
        assert_eq!(
            launched_dark("claude --continue", Some("dark-daltonized")),
            Some(true),
            "started before 0.29.1: the user's theme"
        );
        assert_eq!(launched_dark("claude", Some("light")), Some(false));
        assert_eq!(
            launched_dark("claude", None),
            Some(true),
            "without a theme Claude Code is dark"
        );
        assert_eq!(launched_dark("claude", Some("auto")), None);
    }
}
