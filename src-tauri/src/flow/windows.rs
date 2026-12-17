//! What Flow needs to know about Windows: how to hand a whole command line to `cmd`, what the one-line installers look
//! like and where freshly installed programs are. The text part is plain functions, so it is tested on every system.

use std::collections::HashMap;

/// Variable that carries a command line to `cmd`.
const COMMAND_VAR: &str = "WORKFLOWICE_COMMAND";

/// What to pass after `cmd /C`, and the variable it needs. Program arguments are quoted by the rules of the C runtime
/// (`"` becomes `\"`), which `cmd` doesn't understand: PowerShell got its command as a string and printed it instead of
/// running it. A line with quotes therefore goes through a variable, which `cmd` puts in place before parsing.
pub fn cmd_line(
    command: &str,
    env: &HashMap<String, String>,
) -> (String, Option<(String, String)>) {
    if !command.contains('"') {
        return (command.to_string(), None);
    }
    (
        format!("%{COMMAND_VAR}%"),
        Some((COMMAND_VAR.to_string(), expand(command, env))),
    )
}

/// `%NAME%` → its value, as `cmd` does (it won't do it again inside a variable). An unknown name stays as it is.
fn expand(text: &str, env: &HashMap<String, String>) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let value = rest[1..].find('%').and_then(|end| {
            let name = &rest[1..=end];
            let (_, v) = env.iter().find(|(k, _)| k.eq_ignore_ascii_case(name))?;
            Some((v, end + 2))
        });
        match value {
            Some((v, len)) => {
                out.push_str(v);
                rest = &rest[len..];
            }
            None => {
                out.push('%');
                rest = &rest[1..];
            }
        }
    }
    out + rest
}

/// Command line of a PowerShell installer (`irm … | iex`). These scripts download hundreds of megabytes without a word,
/// so a note is shown first and a clock runs below it until the installer prints something itself (the cursor moves).
/// The script runs inside a function: PowerShell starts an error message with the name of what failed, and without a
/// function that is this whole line.
pub fn install_line(script: &str, note: &str) -> String {
    // No timer of its own inside: a second PowerShell runspace in a command line that downloads and runs a script is
    // what antivirus heuristics look for (Defender named it a trojan). The app shows the time above the terminal.
    let note = note.replace('\'', "''").replace('"', "");
    format!(
        "powershell -NoProfile -ExecutionPolicy Bypass -Command \"Write-Host '{note}';function Install{{{script}}};Install\""
    )
}

/// PATH lists joined into one: the order is kept, a folder that repeats (in any letter case) is listed once.
#[cfg(any(windows, test))]
fn merge_paths<'a>(lists: impl IntoIterator<Item = &'a str>) -> String {
    let mut seen = std::collections::HashSet::new();
    lists
        .into_iter()
        .flat_map(|l| l.split(';'))
        .map(str::trim)
        .filter(|d| !d.is_empty() && seen.insert(d.trim_end_matches('\\').to_lowercase()))
        .collect::<Vec<_>>()
        .join(";")
}

/// Brings PATH up to date: installers change it in the registry, which a running app doesn't see, and Claude Code's
/// doesn't change it at all, only puts itself in `.local\bin` of the user's folder.
#[cfg(windows)]
pub fn refresh_path(env: &mut HashMap<String, String>) {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    let own: Vec<String> = env
        .extract_if(|k, _| k.eq_ignore_ascii_case("PATH"))
        .map(|(_, v)| v)
        .collect();
    let machine = registry_path(
        HKEY_LOCAL_MACHINE,
        r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment",
    );
    let user = registry_path(HKEY_CURRENT_USER, "Environment");
    let local = env
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("USERPROFILE"))
        .map(|(_, v)| format!(r"{v}\.local\bin"));
    let lists = own.iter().chain(&machine).chain(&user).chain(&local);
    let path = merge_paths(lists.map(String::as_str));
    env.insert("PATH".into(), path);
}

/// The `Path` value of a registry key, with the variables in it expanded.
#[cfg(windows)]
fn registry_path(root: windows_sys::Win32::System::Registry::HKEY, key: &str) -> Option<String> {
    use windows_sys::Win32::System::Registry::{RRF_RT_REG_SZ, RegGetValueW};
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (key, name) = (wide(key), wide("Path"));
    // PATH is limited to 32767 characters.
    let mut buf = vec![0u16; 32768];
    let mut bytes = (buf.len() * 2) as u32;
    // SAFETY: both names end with a zero, the buffer is as long as `bytes` says.
    let rc = unsafe {
        RegGetValueW(
            root,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if rc != 0 {
        return None;
    }
    // Up to the first zero: for a value with variables the returned size can be too large, with leftovers after the text.
    let end = buf.iter().position(|c| *c == 0)?;
    Some(String::from_utf16_lossy(&buf[..end]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env() -> HashMap<String, String> {
        HashMap::from([("UserProfile".to_string(), r"C:\Users\me".to_string())])
    }

    #[test]
    fn a_line_without_quotes_is_passed_as_it_is() {
        assert_eq!(
            cmd_line("npm test %X%", &env()),
            ("npm test %X%".into(), None)
        );
    }

    #[test]
    fn a_line_with_quotes_goes_through_a_variable_with_names_expanded() {
        let (arg, var) = cmd_line(r#""%USERPROFILE%\a b.exe" 5% %NOPE% | more"#, &env());
        assert_eq!(arg, "%WORKFLOWICE_COMMAND%");
        assert_eq!(var.unwrap().1, r#""C:\Users\me\a b.exe" 5% %NOPE% | more"#);
    }

    #[test]
    fn paths_are_joined_without_repeats() {
        assert_eq!(
            merge_paths([r"C:\A;C:\B\;", r"c:\b;C:\C", ""]),
            r"C:\A;C:\B\;C:\C"
        );
    }

    #[test]
    fn a_note_cannot_break_out_of_its_quotes() {
        let line = install_line("irm x | iex", "l'agent \"x\"");
        assert!(line.contains("Write-Host 'l''agent x';"));
        assert_eq!(line.matches('"').count(), 2);
    }

    #[test]
    fn the_install_line_starts_no_hidden_powershell() {
        let line = install_line("irm https://example.invalid/install.ps1 | iex", "Note");
        assert!(!line.contains("[powershell]::Create"), "{line}");
        assert!(!line.contains("BeginInvoke"), "{line}");
    }

    /// Runs a line in a terminal the way a Flow channel does and returns what it printed.
    #[cfg(windows)]
    fn run(command: &str) -> String {
        use crate::flow::{agents, pty::Terminals};
        use std::sync::{Arc, Mutex, mpsc};
        let env = agents::refresh_shell_env();
        let spec = agents::spec(agents::CUSTOM, command, &std::env::temp_dir(), &env).unwrap();
        let t = Terminals::default();
        let (tx, rx) = mpsc::channel();
        t.start(
            1,
            &spec,
            (120, 30),
            |_| {},
            move |c| {
                let _ = tx.send(c);
            },
        )
        .unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = seen.clone();
        t.attach(1, None, move |b| sink.lock().unwrap().extend_from_slice(b))
            .unwrap();
        rx.recv_timeout(std::time::Duration::from_secs(60))
            .expect("the command ended");
        std::thread::sleep(std::time::Duration::from_millis(500));
        let text = String::from_utf8_lossy(&seen.lock().unwrap()).into_owned();
        text
    }

    #[cfg(windows)]
    #[test]
    fn a_quoted_powershell_pipeline_is_run_and_not_printed() {
        let out = run(r#"powershell -NoProfile -Command "'wf-'+(6*7) | Write-Output""#);
        assert!(out.contains("wf-42"), "{out}");
    }

    #[cfg(windows)]
    #[test]
    fn a_silent_installer_shows_the_note_and_its_output() {
        let line = install_line(
            "Start-Sleep 4; 'done-'+(6*7) | Write-Output",
            "Завантажую Claude",
        );
        let out = run(&line);
        assert!(out.contains("Завантажую Claude"), "{out}");
        assert!(out.contains("done-42"), "{out}");
    }

    #[cfg(windows)]
    #[test]
    fn an_installer_error_does_not_print_the_whole_command() {
        // Nothing listens on port 9: the download fails at once, the way it does without a network.
        let line = install_line("irm http://127.0.0.1:9/install.ps1 | iex", "Note");
        let out = run(&line);
        assert!(out.contains("irm :"), "{out}");
        assert!(!out.contains("Write-Host"), "{out}");
        assert!(out.lines().count() < 12, "{out}");
    }

    #[cfg(windows)]
    #[test]
    fn the_path_has_the_registry_folders_and_the_local_bin() {
        let mut env = HashMap::from([
            ("Path".to_string(), r"C:\Own".to_string()),
            ("USERPROFILE".to_string(), r"C:\Users\me".to_string()),
        ]);
        refresh_path(&mut env);
        let path = env["PATH"].to_lowercase();
        assert!(path.starts_with(r"c:\own;"), "{path}");
        assert!(path.contains(r"\system32"), "{path}");
        assert!(path.ends_with(r"c:\users\me\.local\bin"), "{path}");
        assert!(!env.contains_key("Path"));
        assert!(!path.contains('\0'), "a zero breaks starting any program");
    }
}
