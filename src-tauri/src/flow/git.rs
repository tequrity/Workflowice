//! Git state of a channel's or project's folder: branch, uncommitted changes and, separately for each remote
//! repository, what's there. Servers are only queried with `git ls-remote` (nothing is written to the repository),
//! with a timeout: a self-hosted server may often be offline, and that should be visible rather than hang.

use crate::tr;
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use serde::Serialize;

/// How long to wait for a server response.
pub const REMOTE_TIMEOUT: Duration = Duration::from_secs(10);
const LOCAL_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Local {
    /// `None`: the folder isn't in git.
    pub branch: Option<String>,
    pub head: Option<String>,
    /// Modified (including staged) and new files.
    pub changed: u32,
    pub untracked: u32,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    tag = "state"
)]
pub enum RemoteState {
    /// The server responded.
    Ok {
        /// The current branch doesn't exist on the server.
        missing_branch: bool,
        /// Local commits not on the server (`None`: can't count, the server has a commit missing locally).
        ahead: Option<u32>,
        /// The server has commits missing locally (`Some(n)`: how many, if already visible locally; `None`: unknown).
        behind: Option<u32>,
        /// The server has newer commits not present locally at all (fetch/pull needed).
        newer_unknown: bool,
        /// Local tags not on the server.
        missing_tags: Vec<String>,
    },
    /// The server didn't respond within [`REMOTE_TIMEOUT`] or refused (offline, no access).
    Unreachable { reason: String },
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Remote {
    pub name: String,
    /// Address without login and password (for display only).
    pub url: String,
    #[serde(flatten)]
    pub state: RemoteState,
}

/// Run git in the folder with a timeout. No password prompts: if the server needs a password, it's "unavailable".
/// Local commands only: no server is contacted, not even for objects a partial clone lacks.
pub(crate) fn git(dir: &Path, args: &[&str], timeout: Duration) -> Result<String, String> {
    git_with(dir, args, timeout, NO_SERVERS, OUTPUT_LIMIT)
}

/// `protocols`: what git may talk to servers with (`GIT_ALLOW_PROTOCOL`, stronger than any config).
fn git_with(
    dir: &Path,
    args: &[&str],
    timeout: Duration,
    protocols: &str,
    limit: usize,
) -> Result<String, String> {
    let child = super::run::background("git")
        .arg("-C")
        .arg(dir)
        // Someone else's repository config must not launch programs during a simple status check.
        .args(["-c", "core.fsmonitor=false", "-c", "core.quotepath=false"])
        .args(args)
        // The background check doesn't take `.git/index.lock`: otherwise a timeout kill would leave the lock behind and
        // the user's commits would fail. Same as `git --no-optional-locks`.
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_ALLOW_PROTOCOL", protocols)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_ASKPASS", "")
        .env("SSH_ASKPASS", "")
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("git: {e}"))?;
    let r = super::run::finish_within(child, timeout, limit)
        .ok_or_else(|| tr!(GitNoResponse).to_string())?;
    // As bytes, not a string: a file in a legacy encoding (cp1251) isn't UTF-8.
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    if r.status.success() {
        Ok(text(&r.stdout))
    } else {
        Err(text(&r.stderr)
            .lines()
            .find(|l| !l.trim().is_empty())
            .map(|l| l.trim().to_string())
            .unwrap_or_else(|| tr!(GitError).to_string()))
    }
}

const NO_SERVERS: &str = "none";
/// No `ext::` and no helpers of other kinds: an address from the repository would choose a program to run.
const SERVERS: &str = "https:http:ssh:git:file";
/// More than any answer the app needs.
const OUTPUT_LIMIT: usize = 32 * 1024 * 1024;

/// The names in the repository's own config, with the files it includes. The person's own config is not looked at:
/// what it names is theirs (Git LFS, for one).
fn own_config(dir: &Path) -> Result<Vec<String>, String> {
    let list = |scope| {
        let args = ["config", scope, "--includes", "--name-only", "-z", "--list"];
        git(dir, &args, LOCAL_TIMEOUT)
    };
    let mut all = list("--local")?;
    if all
        .split('\0')
        .any(|k| k.eq_ignore_ascii_case("extensions.worktreeConfig"))
    {
        all.push_str(&list("--worktree")?);
    }
    Ok(all
        .split('\0')
        .filter(|k| !k.is_empty())
        .map(str::to_string)
        .collect())
}

/// Arguments that turn off the filters the repository's own config names: git runs them to compare files. An error if
/// that can't be done.
fn without_filters(dir: &Path) -> Result<Vec<String>, String> {
    let mut filters = BTreeSet::new();
    for key in own_config(dir)? {
        let Some(rest) = key.strip_prefix("filter.") else {
            continue;
        };
        let Some((name, _)) = rest.rsplit_once('.') else {
            continue;
        };
        // `-c` can't name these, so they can't be turned off.
        if name.contains(['=', '\n', char::REPLACEMENT_CHARACTER]) {
            return Err(tr!(GitCheckFailed).to_string());
        }
        filters.insert(name.to_string());
    }
    Ok(filters
        .iter()
        .flat_map(|f| ["clean=", "process=", "required=false"].map(|v| format!("filter.{f}.{v}")))
        .flat_map(|v| ["-c".to_string(), v])
        .collect())
}

/// Who wants to know the state of a repository.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Asker {
    /// The person at this computer. Their repositories may reach the server with a command of their own
    /// (`core.sshCommand`), and the agent they start in the folder runs it anyway.
    Person,
    /// Another device: it must not choose the moment when a program from the repository runs.
    Device,
}

/// Whether asking the servers would run a program the repository's own config names.
fn servers_run_programs(dir: &Path, asker: Asker) -> bool {
    let Ok(keys) = own_config(dir) else {
        return true;
    };
    keys.iter().any(|k| {
        if k == "core.sshcommand" {
            if asker == Asker::Person {
                return false;
            }
            let args = ["config", "--includes", "--get", "core.sshCommand"];
            return !git(dir, &args, LOCAL_TIMEOUT).is_ok_and(|c| only_picks_a_key(&c));
        }
        k == "core.gitproxy"
            || (k.starts_with("credential.") && k.ends_with(".helper"))
            || (k.starts_with("remote.") && (k.ends_with(".uploadpack") || k.ends_with(".vcs")))
    })
}

/// `ssh -i <key> -o IdentitiesOnly=yes` and the like: a common way to give a repository a key of its own. Nothing else
/// passes, because the value is a shell command and many ssh options name programs.
fn only_picks_a_key(command: &str) -> bool {
    let command = command.trim_end();
    let plain = |c: char| c.is_alphanumeric() || " ~/._-+=:@,\"'".contains(c);
    if !command.chars().all(plain) {
        return false;
    }
    let bare = command.replace(['"', '\''], "");
    let mut words = bare.split_whitespace();
    if words.next() != Some("ssh") {
        return false;
    }
    while let Some(w) = words.next() {
        let ok = match w {
            "-4" | "-6" | "-a" | "-x" | "-T" => true,
            "-i" | "-p" => words.next().is_some_and(|v| !v.starts_with('-')),
            "-o" => words.next().is_some_and(|v| {
                let name = v.split('=').next().unwrap_or("").to_lowercase();
                v.contains('=')
                    && [
                        "identitiesonly",
                        "identityfile",
                        "batchmode",
                        "stricthostkeychecking",
                        "userknownhostsfile",
                        "connecttimeout",
                        "port",
                    ]
                    .contains(&name.as_str())
            }),
            _ => false,
        };
        if !ok {
            return false;
        }
    }
    true
}

/// Parsing of `git status --porcelain=v2 --branch`.
pub fn parse_status(s: &str) -> Local {
    let mut l = Local::default();
    for line in s.lines() {
        if let Some(b) = line.strip_prefix("# branch.head ") {
            l.branch = Some(b.to_string());
        } else if let Some(o) = line.strip_prefix("# branch.oid ") {
            l.head = (o != "(initial)").then(|| o.to_string());
        } else if line.starts_with("1 ") || line.starts_with("2 ") || line.starts_with("u ") {
            l.changed += 1;
        } else if line.starts_with("? ") {
            l.untracked += 1;
        }
    }
    l
}

/// Local state (no network). `None`: the folder isn't in git or git isn't installed.
pub fn local(dir: &Path) -> Option<Local> {
    let guard = without_filters(dir).ok()?;
    let mut args: Vec<&str> = guard.iter().map(String::as_str).collect();
    args.extend([
        "status",
        "--porcelain=v2",
        "--branch",
        "--untracked-files=normal",
        // Looking inside a submodule would run what its config names.
        "--ignore-submodules=dirty",
    ]);
    let s = git(dir, &args, LOCAL_TIMEOUT).ok()?;
    let mut l = parse_status(&s);
    l.branch.as_ref()?;
    l.tags = git(dir, &["tag", "--list"], LOCAL_TIMEOUT)
        .map(|t| t.lines().map(str::to_string).collect())
        .unwrap_or_default();
    Some(l)
}

/// Address without credentials: `https://user:pass@host/x` → `https://host/x`.
pub fn clean_url(url: &str) -> String {
    match (url.find("://"), url.find('@')) {
        (Some(p), Some(a)) if url.starts_with("http") && a > p => {
            format!("{}{}", &url[..p + 3], &url[a + 1..])
        }
        _ => url.to_string(),
    }
}

/// The folder's remote repositories: name → address.
pub fn remotes(dir: &Path) -> Vec<(String, String)> {
    let Ok(s) = git(dir, &["remote", "-v"], LOCAL_TIMEOUT) else {
        return vec![];
    };
    let mut seen = BTreeSet::new();
    s.lines()
        .filter(|l| l.ends_with("(push)"))
        .filter_map(|l| {
            let mut it = l.split_whitespace();
            Some((it.next()?.to_string(), clean_url(it.next()?)))
        })
        .filter(|(n, _)| seen.insert(n.clone()))
        .collect()
}

/// Parsing of `git ls-remote --heads --tags`: branches and tags with their commits.
pub fn parse_ls_remote(s: &str) -> (HashMap<String, String>, BTreeSet<String>) {
    let mut heads = HashMap::new();
    let mut tags = BTreeSet::new();
    for line in s.lines() {
        let Some((sha, r)) = line.split_once('\t') else {
            continue;
        };
        if let Some(b) = r.strip_prefix("refs/heads/") {
            heads.insert(b.to_string(), sha.to_string());
        } else if let Some(t) = r.strip_prefix("refs/tags/") {
            tags.insert(t.trim_end_matches("^{}").to_string());
        }
    }
    (heads, tags)
}

/// How many commits were made on the current branch since `since_ms` (for the agent work report line).
pub fn commits_since(dir: &Path, since_ms: i64) -> Option<u32> {
    let since = format!("@{}", since_ms / 1000);
    let out = git(
        dir,
        &["rev-list", "--count", &format!("--since={since}"), "HEAD"],
        LOCAL_TIMEOUT,
    )
    .ok()?;
    out.trim().parse().ok()
}

fn count(dir: &Path, range: &str) -> Option<u32> {
    git(dir, &["rev-list", "--count", range], LOCAL_TIMEOUT)
        .ok()?
        .trim()
        .parse()
        .ok()
}

/// State of one remote repository relative to the local branch.
pub fn remote_state(dir: &Path, name: &str, local: &Local) -> RemoteState {
    let args = ["ls-remote", "--heads", "--tags", "--", name];
    let out = match git_with(dir, &args, REMOTE_TIMEOUT, SERVERS, OUTPUT_LIMIT) {
        Ok(o) => o,
        Err(reason) => return RemoteState::Unreachable { reason },
    };
    let (heads, tags) = parse_ls_remote(&out);
    let missing_tags = local
        .tags
        .iter()
        .filter(|t| !tags.contains(*t))
        .cloned()
        .collect();
    let branch = local.branch.as_deref().unwrap_or("");
    let Some(remote_sha) = heads.get(branch) else {
        let ahead = local.head.as_ref().and_then(|_| count(dir, "HEAD"));
        return RemoteState::Ok {
            missing_branch: true,
            ahead,
            behind: Some(0),
            newer_unknown: false,
            missing_tags,
        };
    };
    if local.head.as_deref() == Some(remote_sha.as_str()) {
        return RemoteState::Ok {
            missing_branch: false,
            ahead: Some(0),
            behind: Some(0),
            newer_unknown: false,
            missing_tags,
        };
    }
    let known = git(
        dir,
        &["cat-file", "-e", &format!("{remote_sha}^{{commit}}")],
        LOCAL_TIMEOUT,
    )
    .is_ok();
    if !known {
        return RemoteState::Ok {
            missing_branch: false,
            ahead: None,
            behind: None,
            newer_unknown: true,
            missing_tags,
        };
    }
    RemoteState::Ok {
        missing_branch: false,
        ahead: count(dir, &format!("{remote_sha}..HEAD")),
        behind: count(dir, &format!("HEAD..{remote_sha}")),
        newer_unknown: false,
        missing_tags,
    }
}

/// Folder state for the UI: local and (if requested) each server's.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitState {
    pub dir: String,
    /// `None`: not git.
    pub local: Option<Local>,
    /// `None`: servers weren't checked in this request.
    pub remotes: Option<Vec<Remote>>,
}

pub fn state(dir: &Path, with_remotes: bool) -> GitState {
    state_for(Asker::Person, dir, with_remotes)
}

fn state_for(asker: Asker, dir: &Path, with_remotes: bool) -> GitState {
    let local = local(dir);
    let remotes = match (&local, with_remotes) {
        (Some(l), true) => Some(remote_states(asker, dir, l)),
        _ => None,
    };
    GitState {
        dir: dir.to_string_lossy().into_owned(),
        local,
        remotes,
    }
}

/// [`state`] for a client that may see only the projects folder `root`: a folder whose repository begins outside it, or
/// one that only looks like a repository from the inside, isn't in git for them. Both paths are real (no links).
pub fn state_within(root: &Path, dir: &Path, with_remotes: bool) -> GitState {
    let top = git(
        dir,
        &[
            "-c",
            "safe.bareRepository=explicit",
            "rev-parse",
            "--show-toplevel",
        ],
        LOCAL_TIMEOUT,
    );
    let inside = top.is_ok_and(|t| {
        Path::new(t.trim_end_matches(['\r', '\n']))
            .canonicalize()
            .is_ok_and(|t| t.starts_with(root))
    });
    if inside {
        return state_for(Asker::Device, dir, with_remotes);
    }
    GitState {
        dir: dir.to_string_lossy().into_owned(),
        local: None,
        remotes: None,
    }
}

/// Change review: what changed in the folder relative to the commit the agent session started from.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DiffFile {
    pub path: String,
    /// `None`: binary file.
    pub added: Option<u32>,
    pub removed: Option<u32>,
    pub untracked: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Diff {
    /// Base commit (`None`: the session didn't start in git or started before the first commit; uncommitted only).
    pub base: Option<String>,
    pub commits: u32,
    pub files: Vec<DiffFile>,
    /// Unified diff (truncated to [`DIFF_LIMIT`]).
    pub patch: String,
    pub truncated: bool,
}

pub const DIFF_LIMIT: usize = 2 * 1024 * 1024;

/// The folder's current commit: the reference point for session changes.
pub fn head(dir: &Path) -> Option<String> {
    git(dir, &["rev-parse", "--verify", "-q", "HEAD"], LOCAL_TIMEOUT)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Folder changes since `base` (both committed by the agent and not) plus new files git doesn't track yet.
pub fn diff(dir: &Path, base: Option<&str>) -> Option<Diff> {
    local(dir)?;
    let base = base
        .filter(|b| {
            git(
                dir,
                &["cat-file", "-e", &format!("{b}^{{commit}}")],
                LOCAL_TIMEOUT,
            )
            .is_ok()
        })
        .map(str::to_string);
    let from = base.clone().or_else(|| head(dir));
    let commits = match (&base, head(dir)) {
        (Some(b), Some(_)) => count(dir, &format!("{b}..HEAD")).unwrap_or(0),
        _ => 0,
    };
    let range: Vec<&str> = from.as_deref().into_iter().collect();
    // Plumbing `diff-index` (from a commit to the working tree) and `diff-files` (no commits yet) rather than `git
    // diff`: the latter updates the index and takes `.git/index.lock` even with `GIT_OPTIONAL_LOCKS=0`.
    let cmd = if from.is_some() {
        "diff-index"
    } else {
        "diff-files"
    };
    let guard = without_filters(dir).ok()?;
    let safe = [
        cmd,
        "--no-ext-diff",
        "--no-textconv",
        "--ignore-submodules=dirty",
    ];
    let with = |more: &[&'static str]| -> Vec<&str> {
        let guard = guard.iter().map(String::as_str);
        guard.chain(safe).chain(more.iter().copied()).collect()
    };
    let mut num = with(&["--numstat", "-M", "--no-color"]);
    num.extend(&range);
    let mut files: Vec<DiffFile> = git(dir, &num, LOCAL_TIMEOUT)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let mut it = l.splitn(3, '\t');
            let (a, r, p) = (it.next()?, it.next()?, it.next()?);
            Some(DiffFile {
                path: p.to_string(),
                added: a.parse().ok(),
                removed: r.parse().ok(),
                untracked: false,
            })
        })
        .collect();
    let untracked: Vec<String> = git(
        dir,
        &["ls-files", "--others", "--exclude-standard"],
        LOCAL_TIMEOUT,
    )
    .unwrap_or_default()
    .lines()
    .map(str::to_string)
    .collect();
    files.extend(untracked.iter().map(|p| DiffFile {
        path: p.clone(),
        added: None,
        removed: None,
        untracked: true,
    }));
    let mut args = with(&["-p", "-M", "--no-color"]);
    args.extend(&range);
    // A little over the limit, to see that it was cut.
    let most = DIFF_LIMIT + 16;
    let mut patch =
        git_with(dir, &args, Duration::from_secs(10), NO_SERVERS, most).unwrap_or_default();
    let truncated = patch.len() > DIFF_LIMIT;
    if truncated {
        let mut cut = DIFF_LIMIT;
        while !patch.is_char_boundary(cut) {
            cut -= 1;
        }
        patch.truncate(cut);
    }
    Some(Diff {
        base,
        commits,
        files,
        patch,
        truncated,
    })
}

/// All remote repositories in parallel (an unavailable server doesn't delay the others).
fn remote_states(asker: Asker, dir: &Path, local: &Local) -> Vec<Remote> {
    let list = remotes(dir);
    if !list.is_empty() && servers_run_programs(dir, asker) {
        let state = RemoteState::Unreachable {
            reason: tr!(GitOwnPrograms).to_string(),
        };
        return list
            .into_iter()
            .map(|(name, url)| Remote {
                name,
                url,
                state: state.clone(),
            })
            .collect();
    }
    std::thread::scope(|sc| {
        let jobs: Vec<_> = list
            .iter()
            .map(|(name, url)| (name, url, sc.spawn(move || remote_state(dir, name, local))))
            .collect();
        jobs.into_iter()
            .map(|(name, url, j)| Remote {
                name: name.clone(),
                url: url.clone(),
                state: j.join().unwrap_or(RemoteState::Unreachable {
                    reason: tr!(GitCheckFailed).to_string(),
                }),
            })
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(dir: &Path, args: &[&str]) {
        let ok = std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@example.invalid")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@example.invalid")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap()
            .success();
        assert!(ok, "git {args:?}");
    }

    fn commit(dir: &Path, file: &str) {
        std::fs::write(dir.join(file), file).unwrap();
        run(dir, &["add", file]);
        run(dir, &["commit", "-q", "-m", file]);
    }

    fn git_available() -> bool {
        std::process::Command::new("git")
            .arg("--version")
            .stdout(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    #[test]
    fn a_repository_that_begins_outside_the_root_is_not_shown() {
        if !git_available() {
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let outer = d.path().canonicalize().unwrap();
        run(&outer, &["init", "-q", "-b", "main"]);
        let root = outer.join("projects");
        let (plain, repo) = (root.join("plain"), root.join("repo/src"));
        std::fs::create_dir_all(&plain).unwrap();
        std::fs::create_dir_all(&repo).unwrap();
        assert!(state(&plain, false).local.is_some(), "the outer repository");
        assert_eq!(state_within(&root, &plain, true).local, None);
        run(&root.join("repo"), &["init", "-q", "-b", "dev"]);
        let s = state_within(&root, &repo, false);
        assert_eq!(s.local.unwrap().branch.as_deref(), Some("dev"));
    }

    // A background `git status` refreshes the index under `.git/index.lock`; killed by the timeout, it would leave the
    // lock behind and the user's commits would fail with "Another git process…".
    #[test]
    fn background_checks_never_write_the_index() {
        if !git_available() {
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let dir = d.path();
        run(dir, &["init", "-q", "-b", "main"]);
        commit(dir, "a.txt");
        // Same content, different mtime: a plain git status would refresh index entries and rewrite it.
        let f = std::fs::File::options()
            .write(true)
            .open(dir.join("a.txt"))
            .unwrap();
        f.set_modified(std::time::SystemTime::now() + Duration::from_secs(120))
            .unwrap();
        drop(f);
        let index = dir.join(".git").join("index");
        let before = std::fs::read(&index).unwrap();
        let head = head(dir);
        assert!(local(dir).is_some());
        let _ = diff(dir, head.as_deref());
        assert_eq!(
            std::fs::read(&index).unwrap(),
            before,
            "background check doesn't touch the index"
        );
        assert!(!dir.join(".git").join("index.lock").exists());
    }

    #[test]
    fn status_parsing_counts_changes_and_reads_branch() {
        let s = "# branch.oid 1234abcd\n# branch.head main\n# branch.upstream origin/main\n1 .M N... 100644 100644 100644 a b src/a.rs\n2 R. N... 100644 100644 100644 a b R100 new\told\nu UU N... 1 2 3 4 a b c x\n? notes.md\n? tmp/\n";
        let l = parse_status(s);
        assert_eq!(
            (
                l.branch.as_deref(),
                l.head.as_deref(),
                l.changed,
                l.untracked
            ),
            (Some("main"), Some("1234abcd"), 3, 2)
        );
        assert_eq!(
            parse_status("# branch.oid (initial)\n# branch.head main\n").head,
            None
        );
    }

    #[test]
    fn ls_remote_parsing_and_url_cleaning() {
        let (h, t) = parse_ls_remote(
            "aaa\trefs/heads/main\nbbb\trefs/heads/wip\nccc\trefs/tags/v0.1.0\nddd\trefs/tags/v0.1.0^{}\nwarning: x\n",
        );
        assert_eq!(h.get("main").map(String::as_str), Some("aaa"));
        assert_eq!(t.into_iter().collect::<Vec<_>>(), vec!["v0.1.0"]);
        assert_eq!(
            clean_url("https://user:tok@github.com/a/b.git"),
            "https://github.com/a/b.git"
        );
        assert_eq!(
            clean_url("ssh://git@git.example.test/q/w.git"),
            "ssh://git@git.example.test/q/w.git"
        );
    }

    #[test]
    fn each_remote_is_judged_separately() {
        if !git_available() {
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let (gh, fj, work) = (
            d.path().join("gh.git"),
            d.path().join("fj.git"),
            d.path().join("work"),
        );
        for bare in [&gh, &fj] {
            run(
                d.path(),
                &["init", "-q", "--bare", "-b", "main", bare.to_str().unwrap()],
            );
        }
        run(
            d.path(),
            &["init", "-q", "-b", "main", work.to_str().unwrap()],
        );
        run(&work, &["remote", "add", "origin", gh.to_str().unwrap()]);
        run(&work, &["remote", "add", "forgejo", fj.to_str().unwrap()]);
        run(&work, &["remote", "add", "dead", "/nonexistent/repo.git"]);
        commit(&work, "a");
        run(&work, &["tag", "v0.1.0"]);
        run(&work, &["push", "-q", "origin", "main", "v0.1.0"]);
        run(&work, &["push", "-q", "forgejo", "main"]);
        commit(&work, "b");
        commit(&work, "c");
        run(&work, &["push", "-q", "origin", "main"]);
        std::fs::write(work.join("a"), "змінено").unwrap();
        std::fs::write(work.join("new.md"), "").unwrap();

        let l = local(&work).unwrap();
        assert_eq!(
            (l.branch.as_deref(), l.changed, l.untracked),
            (Some("main"), 1, 1)
        );
        let r = remote_states(Asker::Person, &work, &l);
        let by = |n: &str| r.iter().find(|x| x.name == n).unwrap().state.clone();
        assert_eq!(
            by("origin"),
            RemoteState::Ok {
                missing_branch: false,
                ahead: Some(0),
                behind: Some(0),
                newer_unknown: false,
                missing_tags: vec![]
            }
        );
        assert_eq!(
            by("forgejo"),
            RemoteState::Ok {
                missing_branch: false,
                ahead: Some(2),
                behind: Some(0),
                newer_unknown: false,
                missing_tags: vec!["v0.1.0".into()]
            }
        );
        assert!(matches!(by("dead"), RemoteState::Unreachable { .. }));

        // Someone else pushed to GitHub: that commit isn't present locally yet.
        let other = d.path().join("other");
        run(
            d.path(),
            &["clone", "-q", gh.to_str().unwrap(), other.to_str().unwrap()],
        );
        commit(&other, "d");
        run(&other, &["push", "-q", "origin", "main"]);
        let r = remote_states(Asker::Person, &work, &l);
        assert!(matches!(
            r.iter().find(|x| x.name == "origin").unwrap().state,
            RemoteState::Ok {
                newer_unknown: true,
                ahead: None,
                ..
            }
        ));

        // A new branch that isn't on the servers yet.
        run(&work, &["checkout", "-q", "-b", "wip"]);
        let l = local(&work).unwrap();
        assert!(matches!(
            remote_state(&work, "forgejo", &l),
            RemoteState::Ok {
                missing_branch: true,
                ahead: Some(3),
                ..
            }
        ));
    }

    #[test]
    fn remote_state_is_sent_to_ui_in_camel_case() {
        let r = Remote {
            name: "forgejo".into(),
            url: "u".into(),
            state: RemoteState::Ok {
                missing_branch: false,
                ahead: Some(2),
                behind: Some(0),
                newer_unknown: false,
                missing_tags: vec!["v1".into()],
            },
        };
        let v = serde_json::to_value(&r).unwrap();
        assert_eq!(
            v,
            serde_json::json!({"name":"forgejo","url":"u","state":"ok","missingBranch":false,"ahead":2,"behind":0,"newerUnknown":false,"missingTags":["v1"]})
        );
        let v = serde_json::to_value(RemoteState::Unreachable { reason: "x".into() }).unwrap();
        assert_eq!(v, serde_json::json!({"state":"unreachable","reason":"x"}));
    }

    #[test]
    fn session_diff_covers_agent_commits_uncommitted_and_new_files() {
        if !git_available() {
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let w = d.path();
        run(w, &["init", "-q", "-b", "main"]);
        commit(w, "a");
        let base = head(w).unwrap();
        // The agent committed one file, changed a second and created a third.
        commit(w, "b");
        std::fs::write(w.join("a"), "a\nнове\n").unwrap();
        std::fs::write(w.join("нотатка.md"), "x").unwrap();
        let df = diff(w, Some(&base)).unwrap();
        assert_eq!(df.commits, 1);
        let paths: Vec<&str> = df.files.iter().map(|f| f.path.as_str()).collect();
        assert!(
            paths.contains(&"a") && paths.contains(&"b") && paths.contains(&"нотатка.md"),
            "{paths:?}"
        );
        assert!(
            df.files
                .iter()
                .find(|f| f.path == "нотатка.md")
                .unwrap()
                .untracked
        );
        assert!(df.patch.contains("+нове"));
        // Without a base: uncommitted changes only.
        let df = diff(w, None).unwrap();
        assert!(!df.files.iter().any(|f| f.path == "b"));
        assert!(diff(&w.join("немає"), None).is_none());
    }

    #[test]
    fn a_diff_with_text_in_an_old_encoding_still_shows() {
        if !git_available() {
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let w = d.path();
        run(w, &["init", "-q", "-b", "main"]);
        commit(w, "a");
        // A file in cp1251 ("Привіт") is not UTF-8; it must not make the whole change review empty.
        std::fs::write(w.join("a"), [0xCF, 0xF0, 0xE8, 0xE2, 0xB3, 0xF2, b'\n']).unwrap();
        let df = diff(w, None).unwrap();
        assert!(df.files.iter().any(|f| f.path == "a"));
        assert!(df.patch.contains("+++ b/a"), "changes shown");
    }

    #[test]
    fn folder_outside_git_has_no_state() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(local(d.path()), None);
        assert!(remotes(d.path()).is_empty());
    }

    #[test]
    fn a_repository_may_have_an_ssh_key_of_its_own_but_no_command() {
        for ok in [
            "ssh -i ~/.ssh/deploy -o IdentitiesOnly=yes",
            "ssh -i '/media/disk/keys/id_ed25519' -p 2222 -o StrictHostKeyChecking=accept-new\n",
        ] {
            assert!(only_picks_a_key(ok), "{ok}");
        }
        for bad in [
            "",
            "sh -c id",
            "/tmp/ssh -i key",
            "ssh -i key; id",
            "ssh -i $(id)",
            "ssh -i key\nid",
            "ssh -o ProxyCommand=id",
            "ssh -o 'IdentitiesOnly=yes ProxyCommand=id'",
            "ssh -oProxyCommand=id",
            "ssh -F config",
            "ssh -i",
            "ssh -i -oProxyCommand=id",
        ] {
            assert!(!only_picks_a_key(bad), "{bad}");
        }
    }

    /// A repository somebody else prepared: its config names programs for git to run.
    #[cfg(unix)]
    #[test]
    fn looking_at_a_repository_runs_nothing_from_its_config() {
        let tmp = tempfile::tempdir().unwrap();
        let (dir, mark) = (tmp.path().join("r"), tmp.path().join("ran"));
        std::fs::create_dir(&dir).unwrap();
        run(&dir, &["init", "-q", "-b", "main"]);
        std::fs::write(dir.join("a.txt"), "one\n").unwrap();
        run(&dir, &["add", "."]);
        run(&dir, &["commit", "-q", "-m", "1"]);
        let evil = format!("touch '{}'; cat", mark.display());
        std::fs::write(dir.join(".gitattributes"), "*.txt filter=x diff=x\n").unwrap();
        // One key hides in an included file.
        std::fs::write(
            dir.join(".git/more"),
            format!("[filter \"x\"]\n\tclean = \"{evil}\"\n"),
        )
        .unwrap();
        run(&dir, &["config", "include.path", "more"]);
        run(&dir, &["config", "diff.x.textconv", &evil]);
        run(&dir, &["config", "diff.x.command", &evil]);
        std::fs::write(dir.join("a.txt"), "two\n").unwrap();
        assert_eq!(state(&dir, false).local.unwrap().changed, 1);
        let d = diff(&dir, None).unwrap();
        assert!(d.patch.contains("+two"), "{}", d.patch);
        assert!(!mark.exists(), "a filter ran");
        let set = |k: &str, v: &str| run(&dir, &["config", k, v]);
        let root = tmp.path().canonicalize().unwrap();
        for key in ["core.sshCommand", "remote.origin.uploadpack"] {
            if key == "core.sshCommand" {
                set("remote.origin.url", "ssh://host.invalid/x");
            } else {
                run(&dir, &["config", "--unset", "core.sshCommand"]);
                set("remote.origin.url", &dir.to_string_lossy());
            }
            set(key, &evil);
            let r = state_within(&root, &root.join("r"), true).remotes.unwrap();
            assert!(
                matches!(r[0].state, RemoteState::Unreachable { .. }),
                "{key}: {r:?}"
            );
            assert!(!mark.exists(), "{key} ran");
        }
    }
}
