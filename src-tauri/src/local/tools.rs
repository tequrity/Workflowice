//! What the own agent may do in a project: read, list and search files on its own; write, edit and run commands only
//! with the user's consent (see `agent.rs`). Every path is resolved inside the project folder, and a path that leads
//! outside it, including through a symbolic link, is refused. Results are plain text for the model, in English, cut to
//! a size the model's context can hold.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};

/// Folders that are never listed or searched: generated, vendored or version-control data the model doesn't need.
const SKIPPED: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    "dist",
    "build",
    ".venv",
    "venv",
    "__pycache__",
    ".next",
    ".cache",
    ".gradle",
    ".idea",
    "vendor",
];
/// A file larger than this is not read whole or searched: it is a dump, a log or a binary.
const MAX_FILE: u64 = 2 << 20;
/// Lines `read_file` gives by default; more is asked for with `offset`.
const READ_LINES: usize = 400;
/// A longer line is cut: minified code would fill the context with one line.
const LINE_CHARS: usize = 400;
const LIST_ENTRIES: usize = 400;
const SEARCH_HITS: usize = 200;
/// A command's output kept for the model: the beginning and the end, where the errors are.
const OUTPUT_CHARS: usize = 30_000;
pub const COMMAND_TIMEOUT: Duration = Duration::from_secs(120);
const COMMAND_TIMEOUT_MAX: u64 = 1800;

/// The tools in the OpenAI function-calling format.
pub fn schema() -> Value {
    json!([
        tool(
            "list_dir",
            "List files and folders in the project. Folders end with '/'. Generated folders like .git, node_modules and target are skipped.",
            json!({
                "path": {"type": "string", "description": "Folder relative to the project root; '.' is the root."},
                "depth": {"type": "integer", "description": "How many levels deep, 1 to 4. Default 2."}
            }),
            &[]
        ),
        tool(
            "read_file",
            "Read a text file with line numbers. Long files are read in parts with offset and limit.",
            json!({
                "path": {"type": "string", "description": "File relative to the project root."},
                "offset": {"type": "integer", "description": "First line, counted from 1. Default 1."},
                "limit": {"type": "integer", "description": "How many lines. Default 400."}
            }),
            &["path"]
        ),
        tool(
            "search",
            "Search file contents with a regular expression (Rust regex syntax). Returns path:line: text.",
            json!({
                "pattern": {"type": "string", "description": "Regular expression."},
                "path": {"type": "string", "description": "Folder or file to search in, relative to the project root. Default '.'."},
                "glob": {"type": "string", "description": "Only file names matching this pattern, e.g. '*.rs'."}
            }),
            &["pattern"]
        ),
        tool(
            "write_file",
            "Create a file or replace its whole content. Prefer edit_file for changes to an existing file. The user approves each write.",
            json!({
                "path": {"type": "string", "description": "File relative to the project root."},
                "content": {"type": "string", "description": "The complete new content."}
            }),
            &["path", "content"]
        ),
        tool(
            "edit_file",
            "Replace exact text in a file. old_text must occur exactly once unless replace_all is true; include enough surrounding lines to make it unique. The user approves each edit.",
            json!({
                "path": {"type": "string", "description": "File relative to the project root."},
                "old_text": {"type": "string", "description": "The exact text to replace, including whitespace."},
                "new_text": {"type": "string", "description": "The replacement."},
                "replace_all": {"type": "boolean", "description": "Replace every occurrence. Default false."}
            }),
            &["path", "old_text", "new_text"]
        ),
        tool(
            "run_command",
            "Run a shell command in the project folder and return its output and exit code. The user approves each command. Not for interactive programs.",
            json!({
                "command": {"type": "string", "description": "The command line."},
                "timeout": {"type": "integer", "description": "Seconds before the command is stopped. Default 120, at most 1800."}
            }),
            &["command"]
        ),
    ])
}

fn tool(name: &str, description: &str, props: Value, required: &[&str]) -> Value {
    json!({"type": "function", "function": {
        "name": name,
        "description": description,
        "parameters": {"type": "object", "properties": props, "required": required}
    }})
}

/// What a call would do, for the user's consent. Reading needs none.
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    Read,
    /// A file is written: its path, the content before (`None`: a new file) and after.
    Write {
        path: String,
        before: Option<String>,
        after: String,
    },
    Command {
        command: String,
    },
}

/// A tool call the model asked for, with its arguments already parsed.
#[derive(Debug, Clone)]
pub struct Call {
    pub name: String,
    pub args: Value,
}

/// The project folder the agent works in.
#[derive(Debug, Clone)]
pub struct Workspace {
    root: PathBuf,
}

impl Workspace {
    pub fn new(root: &Path) -> Result<Self, String> {
        let root = root
            .canonicalize()
            .map_err(|e| format!("project folder {}: {e}", root.display()))?;
        if !root.is_dir() {
            return Err(format!("{} is not a folder", root.display()));
        }
        Ok(Self { root })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// A path inside the project. Relative paths are taken from the root; an absolute path is accepted only if it is
    /// inside. `..` may not climb above the root, and the nearest existing folder on the way must resolve (symbolic
    /// links followed) inside the root, so a link can't lead the agent out.
    pub fn resolve(&self, path: &str) -> Result<PathBuf, String> {
        let p = path.trim();
        let p = if p.is_empty() { "." } else { p };
        let given = Path::new(p);
        let joined = if given.is_absolute() {
            given.to_path_buf()
        } else {
            self.root.join(given)
        };
        let mut clean = PathBuf::new();
        for c in joined.components() {
            match c {
                Component::ParentDir => {
                    if !clean.pop() {
                        return Err(outside(path));
                    }
                }
                Component::CurDir => {}
                other => clean.push(other),
            }
        }
        if !clean.starts_with(&self.root) {
            return Err(outside(path));
        }
        let mut existing = clean.as_path();
        while !existing.exists() {
            existing = existing.parent().ok_or_else(|| outside(path))?;
        }
        let real = existing
            .canonicalize()
            .map_err(|e| format!("{path}: {e}"))?;
        if !real.starts_with(&self.root) {
            return Err(outside(path));
        }
        // `join("")` would add a trailing separator, and a file path with one is "not a directory".
        match clean.strip_prefix(existing) {
            Ok(rest) if !rest.as_os_str().is_empty() => Ok(real.join(rest)),
            _ => Ok(real),
        }
    }

    /// The path as the model sees it: relative to the root, with `/`.
    fn shown(&self, p: &Path) -> String {
        let r = p.strip_prefix(&self.root).unwrap_or(p);
        let s = r.to_string_lossy().replace('\\', "/");
        if s.is_empty() { ".".into() } else { s }
    }

    /// What the call would do; an error is a call the model got wrong (unknown tool, missing argument, a path outside),
    /// returned to it as the tool result.
    pub fn effect(&self, call: &Call) -> Result<Effect, String> {
        match call.name.as_str() {
            "list_dir" | "read_file" | "search" => Ok(Effect::Read),
            "write_file" => {
                let path = self.resolve(&arg(call, "path")?)?;
                let after = arg(call, "content")?;
                Ok(Effect::Write {
                    path: self.shown(&path),
                    before: read_text(&path).ok(),
                    after,
                })
            }
            "edit_file" => {
                let path = self.resolve(&arg(call, "path")?)?;
                let before = read_text(&path)?;
                let after = edited(&before, call)?;
                Ok(Effect::Write {
                    path: self.shown(&path),
                    before: Some(before),
                    after,
                })
            }
            "run_command" => Ok(Effect::Command {
                command: arg(call, "command")?,
            }),
            other => Err(format!(
                "unknown tool {other}; the tools are list_dir, read_file, search, write_file, edit_file, run_command"
            )),
        }
    }

    /// Carries out a call (consent, if needed, was already given). The text is the tool result for the model.
    pub fn run(&self, call: &Call, env: &HashMap<String, String>) -> String {
        let r = match call.name.as_str() {
            "list_dir" => self.list_dir(call),
            "read_file" => self.read_file(call),
            "search" => self.search(call),
            "write_file" | "edit_file" => self.write(call),
            "run_command" => self.command(call, env),
            _ => self.effect(call).map(|_| String::new()),
        };
        r.unwrap_or_else(|e| format!("Error: {e}"))
    }

    fn list_dir(&self, call: &Call) -> Result<String, String> {
        let dir = self.resolve(&opt(call, "path").unwrap_or_else(|| ".".into()))?;
        if !dir.is_dir() {
            return Err(format!("{} is not a folder", self.shown(&dir)));
        }
        let depth = call
            .args
            .get("depth")
            .and_then(Value::as_u64)
            .unwrap_or(2)
            .clamp(1, 4) as usize;
        let mut out = Vec::new();
        let mut more = false;
        let walk = walkdir::WalkDir::new(&dir)
            .min_depth(1)
            .max_depth(depth)
            .sort_by_file_name()
            .into_iter()
            .filter_entry(|e| !skipped(e));
        for e in walk.flatten() {
            if out.len() >= LIST_ENTRIES {
                more = true;
                break;
            }
            let slash = if e.file_type().is_dir() { "/" } else { "" };
            out.push(format!("{}{slash}", self.shown(e.path())));
        }
        if out.is_empty() {
            return Ok(format!("{} is empty", self.shown(&dir)));
        }
        if more {
            out.push(format!(
                "… more than {LIST_ENTRIES} entries; list a subfolder"
            ));
        }
        Ok(out.join("\n"))
    }

    fn read_file(&self, call: &Call) -> Result<String, String> {
        let path = self.resolve(&arg(call, "path")?)?;
        let text = read_text(&path)?;
        let offset = call
            .args
            .get("offset")
            .and_then(Value::as_u64)
            .unwrap_or(1)
            .max(1) as usize;
        let limit = call
            .args
            .get("limit")
            .and_then(Value::as_u64)
            .unwrap_or(READ_LINES as u64)
            .clamp(1, 2000) as usize;
        let total = text.lines().count();
        if total == 0 {
            return Ok(format!("{} is empty", self.shown(&path)));
        }
        if offset > total {
            return Err(format!("{} has only {total} lines", self.shown(&path)));
        }
        let mut out: Vec<String> = text
            .lines()
            .enumerate()
            .skip(offset - 1)
            .take(limit)
            .map(|(i, l)| format!("{:>6}\t{}", i + 1, cut(l, LINE_CHARS)))
            .collect();
        let last = offset - 1 + out.len();
        if last < total {
            out.push(format!(
                "… lines {}–{total} not shown; read on with offset {}",
                last + 1,
                last + 1
            ));
        }
        Ok(out.join("\n"))
    }

    fn search(&self, call: &Call) -> Result<String, String> {
        let re = regex::RegexBuilder::new(&arg(call, "pattern")?)
            .size_limit(1 << 20)
            .build()
            .map_err(|e| format!("bad pattern: {e}"))?;
        let from = self.resolve(&opt(call, "path").unwrap_or_else(|| ".".into()))?;
        let glob = opt(call, "glob").map(|g| glob_regex(&g)).transpose()?;
        let mut hits = Vec::new();
        let walk = walkdir::WalkDir::new(&from)
            .sort_by_file_name()
            .into_iter()
            .filter_entry(|e| !skipped(e));
        'files: for e in walk.flatten() {
            if !e.file_type().is_file() || e.metadata().map(|m| m.len() > MAX_FILE).unwrap_or(true)
            {
                continue;
            }
            if let Some(g) = &glob
                && !g.is_match(&e.file_name().to_string_lossy())
            {
                continue;
            }
            let Ok(text) = read_text(e.path()) else {
                continue;
            };
            for (i, line) in text.lines().enumerate() {
                if re.is_match(line) {
                    if hits.len() >= SEARCH_HITS {
                        hits.push(format!(
                            "… more than {SEARCH_HITS} matches; narrow the pattern or the path"
                        ));
                        break 'files;
                    }
                    hits.push(format!(
                        "{}:{}: {}",
                        self.shown(e.path()),
                        i + 1,
                        cut(line.trim(), LINE_CHARS)
                    ));
                }
            }
        }
        Ok(if hits.is_empty() {
            "No matches".into()
        } else {
            hits.join("\n")
        })
    }

    fn write(&self, call: &Call) -> Result<String, String> {
        let Effect::Write {
            path,
            before,
            after,
        } = self.effect(call)?
        else {
            return Err("not a write".into());
        };
        let full = self.resolve(&path)?;
        if let Some(dir) = full.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{path}: {e}"))?;
        }
        std::fs::write(&full, after.as_bytes()).map_err(|e| format!("{path}: {e}"))?;
        Ok(match before {
            None => format!("Created {path} ({} lines)", after.lines().count()),
            Some(_) => format!("Saved {path} ({} lines)", after.lines().count()),
        })
    }

    fn command(&self, call: &Call, env: &HashMap<String, String>) -> Result<String, String> {
        let line = arg(call, "command")?;
        let secs = call
            .args
            .get("timeout")
            .and_then(Value::as_u64)
            .unwrap_or(COMMAND_TIMEOUT.as_secs())
            .clamp(1, COMMAND_TIMEOUT_MAX);
        let (program, args) = shell_command(&line, env);
        let child = crate::flow::run::background(&program)
            .args(&args)
            .current_dir(&self.root)
            .env_clear()
            .envs(env)
            // Programs that page or ask for colours would wait for a terminal that isn't there.
            .env("PAGER", "cat")
            .env("GIT_PAGER", "cat")
            .env("NO_COLOR", "1")
            .env("TERM", "dumb")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| format!("could not start {program}: {e}"))?;
        let Some(done) = crate::flow::run::finish(child, Duration::from_secs(secs)) else {
            return Ok(format!(
                "The command did not finish within {secs} s and was stopped."
            ));
        };
        let mut text = String::from_utf8_lossy(&done.stdout).into_owned();
        let err = String::from_utf8_lossy(&done.stderr);
        if !err.trim().is_empty() {
            if !text.is_empty() && !text.ends_with('\n') {
                text.push('\n');
            }
            text.push_str(&err);
        }
        let code = done
            .status
            .code()
            .map_or("killed by a signal".to_string(), |c| c.to_string());
        Ok(format!(
            "Exit code: {code}\n{}",
            head_tail(&text, OUTPUT_CHARS)
        ))
    }
}

/// The user's shell runs the line, so pipes, `&&` and quotes work as typed.
fn shell_command(line: &str, env: &HashMap<String, String>) -> (String, Vec<String>) {
    if cfg!(windows) {
        let shell = env
            .get("ComSpec")
            .or_else(|| env.get("COMSPEC"))
            .cloned()
            .unwrap_or_else(|| "cmd.exe".into());
        (shell, vec!["/C".into(), line.into()])
    } else {
        let shell = env
            .get("SHELL")
            .filter(|s| !s.is_empty())
            .cloned()
            .unwrap_or_else(|| "/bin/sh".into());
        (shell, vec!["-c".into(), line.into()])
    }
}

fn outside(path: &str) -> String {
    format!("{path} is outside the project folder; only paths inside it are allowed")
}

fn skipped(e: &walkdir::DirEntry) -> bool {
    e.depth() > 0
        && e.file_type().is_dir()
        && SKIPPED.contains(&e.file_name().to_string_lossy().as_ref())
}

fn arg(call: &Call, name: &str) -> Result<String, String> {
    call.args
        .get(name)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| format!("{}: the argument {name} is missing", call.name))
}

fn opt(call: &Call, name: &str) -> Option<String> {
    call.args
        .get(name)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// A text file. Binary or too large files are refused: their bytes would only fill the context.
fn read_text(path: &Path) -> Result<String, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if meta.is_dir() {
        return Err(format!("{} is a folder; use list_dir", path.display()));
    }
    if meta.len() > MAX_FILE {
        return Err(format!(
            "{} is larger than {} MB",
            path.display(),
            MAX_FILE >> 20
        ));
    }
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if bytes.iter().take(8192).any(|&b| b == 0) {
        return Err(format!("{} is a binary file", path.display()));
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// The file after `edit_file`.
fn edited(before: &str, call: &Call) -> Result<String, String> {
    let old = arg(call, "old_text")?;
    let new = arg(call, "new_text")?;
    if old.is_empty() {
        return Err("old_text is empty; use write_file to create a file".into());
    }
    // Models often send Unix line ends for a Windows file: match them as the file has them.
    let (old, new) = if before.contains("\r\n") && !old.contains("\r\n") {
        (old.replace('\n', "\r\n"), new.replace('\n', "\r\n"))
    } else {
        (old, new)
    };
    let all = call
        .args
        .get("replace_all")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    match before.matches(&old).count() {
        0 => Err(
            "old_text was not found in the file; read the file again and copy the text exactly"
                .into(),
        ),
        1 => Ok(before.replacen(&old, &new, 1)),
        n if all => {
            let _ = n;
            Ok(before.replace(&old, &new))
        }
        n => Err(format!(
            "old_text occurs {n} times; add surrounding lines to make it unique, or set replace_all"
        )),
    }
}

/// `*.rs`, `test_?.py`, `*.{ts,tsx}` as a regular expression for a file name.
fn glob_regex(glob: &str) -> Result<regex::Regex, String> {
    let mut re = String::from("^");
    let mut group = false;
    for c in glob.chars() {
        match c {
            '*' => re.push_str(".*"),
            '?' => re.push('.'),
            '{' => {
                group = true;
                re.push('(');
            }
            '}' if group => {
                group = false;
                re.push(')');
            }
            ',' if group => re.push('|'),
            c => re.push_str(&regex::escape(&c.to_string())),
        }
    }
    re.push('$');
    regex::Regex::new(&re).map_err(|e| format!("bad glob {glob}: {e}"))
}

fn cut(line: &str, max: usize) -> String {
    if line.chars().count() <= max {
        return line.to_string();
    }
    let s: String = line.chars().take(max).collect();
    format!("{s}… (line cut)")
}

/// The first and the last part of a long text.
pub fn head_tail(text: &str, max: usize) -> String {
    let n = text.chars().count();
    if n <= max {
        return text.to_string();
    }
    let half = max / 2;
    let head: String = text.chars().take(half).collect();
    let tail: String = text.chars().skip(n - half).collect();
    format!("{head}\n… {} characters skipped …\n{tail}", n - max)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ws() -> (tempfile::TempDir, Workspace) {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("src/deep")).unwrap();
        std::fs::create_dir_all(d.path().join("node_modules/x")).unwrap();
        std::fs::write(
            d.path().join("src/main.rs"),
            "fn main() {\n    println!(\"hi\");\n}\n",
        )
        .unwrap();
        std::fs::write(d.path().join("src/deep/a.txt"), "alpha\nbeta\n").unwrap();
        std::fs::write(d.path().join("node_modules/x/main.rs"), "fn main() {}\n").unwrap();
        let w = Workspace::new(d.path()).unwrap();
        (d, w)
    }

    fn call(name: &str, args: Value) -> Call {
        Call {
            name: name.into(),
            args,
        }
    }

    fn env() -> HashMap<String, String> {
        std::env::vars().collect()
    }

    #[test]
    fn paths_outside_the_project_are_refused() {
        let (d, w) = ws();
        assert!(w.resolve("../x").is_err());
        assert!(w.resolve("src/../../x").is_err());
        assert!(w.resolve("/etc/passwd").is_err());
        assert!(w.resolve("src/../src/main.rs").is_ok());
        assert!(
            w.resolve(&d.path().join("src/main.rs").to_string_lossy())
                .is_ok()
        );
        assert!(w.resolve("new/file.txt").unwrap().starts_with(w.root()));
    }

    #[cfg(unix)]
    #[test]
    fn a_symbolic_link_out_of_the_project_is_refused() {
        let (d, w) = ws();
        let out = tempfile::tempdir().unwrap();
        std::fs::write(out.path().join("secret"), "s").unwrap();
        std::os::unix::fs::symlink(out.path(), d.path().join("link")).unwrap();
        assert!(w.resolve("link/secret").is_err());
        assert!(w.resolve("link/new").is_err());
        let r = w.run(&call("read_file", json!({"path": "link/secret"})), &env());
        assert!(r.starts_with("Error:") && r.contains("outside"), "{r}");
    }

    #[test]
    fn listing_skips_generated_folders_and_marks_folders() {
        let (_d, w) = ws();
        let r = w.run(&call("list_dir", json!({"path": "."})), &env());
        assert!(r.contains("src/\n") || r.contains("src/"), "{r}");
        assert!(r.contains("src/main.rs"), "{r}");
        assert!(!r.contains("node_modules"), "{r}");
        assert!(
            !r.contains("a.txt"),
            "depth 2 stops above src/deep/a.txt: {r}"
        );
    }

    #[test]
    fn reading_numbers_lines_and_says_where_to_continue() {
        let (d, w) = ws();
        let text: String = (1..=10).map(|i| format!("line {i}\n")).collect();
        std::fs::write(d.path().join("ten.txt"), text).unwrap();
        let r = w.run(
            &call(
                "read_file",
                json!({"path": "ten.txt", "offset": 3, "limit": 2}),
            ),
            &env(),
        );
        assert!(
            r.contains("     3\tline 3") && r.contains("     4\tline 4") && !r.contains("line 5\n"),
            "{r}"
        );
        assert!(r.contains("offset 5"), "{r}");
    }

    #[test]
    fn a_binary_file_is_not_read() {
        let (d, w) = ws();
        std::fs::write(d.path().join("b.bin"), [0u8, 1, 2, 0]).unwrap();
        let r = w.run(&call("read_file", json!({"path": "b.bin"})), &env());
        assert!(r.contains("binary"), "{r}");
    }

    #[test]
    fn search_finds_lines_skips_generated_folders_and_honours_glob() {
        let (_d, w) = ws();
        let r = w.run(&call("search", json!({"pattern": "fn main"})), &env());
        assert_eq!(r, "src/main.rs:1: fn main() {");
        let r = w.run(
            &call("search", json!({"pattern": "a", "glob": "*.{txt,md}"})),
            &env(),
        );
        assert!(
            r.contains("src/deep/a.txt:1: alpha") && !r.contains("main.rs"),
            "{r}"
        );
        let r = w.run(&call("search", json!({"pattern": "("})), &env());
        assert!(r.contains("bad pattern"), "{r}");
    }

    #[test]
    fn an_edit_must_match_exactly_once() {
        let (d, w) = ws();
        std::fs::write(d.path().join("e.txt"), "a\nb\na\n").unwrap();
        let twice = call(
            "edit_file",
            json!({"path": "e.txt", "old_text": "a", "new_text": "c"}),
        );
        assert!(w.effect(&twice).unwrap_err().contains("2 times"));
        let missing = call(
            "edit_file",
            json!({"path": "e.txt", "old_text": "zzz", "new_text": "c"}),
        );
        assert!(w.effect(&missing).unwrap_err().contains("not found"));
        let one = call(
            "edit_file",
            json!({"path": "e.txt", "old_text": "b", "new_text": "B"}),
        );
        assert_eq!(
            w.effect(&one).unwrap(),
            Effect::Write {
                path: "e.txt".into(),
                before: Some("a\nb\na\n".into()),
                after: "a\nB\na\n".into()
            }
        );
        let all = call(
            "edit_file",
            json!({"path": "e.txt", "old_text": "a", "new_text": "c", "replace_all": true}),
        );
        w.run(&all, &env());
        assert_eq!(
            std::fs::read_to_string(d.path().join("e.txt")).unwrap(),
            "c\nb\nc\n"
        );
    }

    #[test]
    fn an_edit_keeps_windows_line_ends() {
        let (d, w) = ws();
        std::fs::write(d.path().join("w.txt"), "one\r\ntwo\r\n").unwrap();
        w.run(
            &call(
                "edit_file",
                json!({"path": "w.txt", "old_text": "one\ntwo", "new_text": "1\n2"}),
            ),
            &env(),
        );
        assert_eq!(
            std::fs::read_to_string(d.path().join("w.txt")).unwrap(),
            "1\r\n2\r\n"
        );
    }

    #[test]
    fn writing_creates_folders_and_reports_new_or_saved() {
        let (d, w) = ws();
        let c = call(
            "write_file",
            json!({"path": "new/dir/f.txt", "content": "x\n"}),
        );
        assert!(matches!(
            w.effect(&c).unwrap(),
            Effect::Write { before: None, .. }
        ));
        assert!(w.run(&c, &env()).starts_with("Created new/dir/f.txt"));
        assert_eq!(
            std::fs::read_to_string(d.path().join("new/dir/f.txt")).unwrap(),
            "x\n"
        );
        assert!(w.run(&c, &env()).starts_with("Saved"));
    }

    #[test]
    fn writing_needs_consent_reading_does_not() {
        let (_d, w) = ws();
        assert_eq!(
            w.effect(&call("read_file", json!({"path": "src/main.rs"})))
                .unwrap(),
            Effect::Read
        );
        assert_eq!(
            w.effect(&call("run_command", json!({"command": "ls"})))
                .unwrap(),
            Effect::Command {
                command: "ls".into()
            }
        );
        assert!(
            w.effect(&call("rm_rf", json!({})))
                .unwrap_err()
                .contains("unknown tool")
        );
        assert!(
            w.effect(&call("write_file", json!({"path": "x"})))
                .unwrap_err()
                .contains("content")
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_command_runs_in_the_project_and_reports_its_exit_code() {
        let (_d, w) = ws();
        let r = w.run(
            &call(
                "run_command",
                json!({"command": "pwd; echo oops >&2; exit 3"}),
            ),
            &env(),
        );
        assert!(r.starts_with("Exit code: 3"), "{r}");
        assert!(
            r.contains(&w.root().to_string_lossy().to_string()) && r.contains("oops"),
            "{r}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_command_that_runs_too_long_is_stopped() {
        let (_d, w) = ws();
        let r = w.run(
            &call("run_command", json!({"command": "sleep 5", "timeout": 1})),
            &env(),
        );
        assert!(r.contains("did not finish within 1 s"), "{r}");
    }

    #[test]
    fn long_output_keeps_its_beginning_and_end() {
        let t: String = "a".repeat(100) + &"b".repeat(100);
        let r = head_tail(&t, 20);
        assert!(
            r.starts_with("aaaaaaaaaa\n")
                && r.ends_with("\nbbbbbbbbbb")
                && r.contains("180 characters skipped")
        );
    }

    #[test]
    fn the_schema_lists_every_tool_once() {
        let s = schema();
        let names: Vec<&str> = s
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["function"]["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            [
                "list_dir",
                "read_file",
                "search",
                "write_file",
                "edit_file",
                "run_command"
            ]
        );
    }
}
