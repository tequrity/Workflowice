//! Core errors. They reach the UI as `{ code, key, params, message }`: `code` is for logic, `key` and `params` are the
//! stable text key from `i18n/texts.rs` and its variables (`null` for raw text), `message` is the text shown to the
//! user in the currently selected language.

use serde::ser::SerializeStruct;

use crate::i18n::{self, Msg, Text};
use crate::tr;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("{}", Text::from(Msg::ErrWrongSecret))]
    WrongSecret,
    #[error("{}", Text::from(Msg::ErrLocked))]
    Locked,
    /// What exactly was not found — usually `tr!(What…)`.
    #[error("{}", tr!(ErrNotFound, what = .0))]
    NotFound(Text),
    #[error("{0}")]
    Invalid(Text),
    #[error("{0}")]
    Conflict(Text),
    #[error("{}", tr!(ErrCrypto, detail = .0))]
    Crypto(Text),
    #[error("{}", tr!(ErrDb, detail = .0))]
    Db(#[from] rusqlite::Error),
    #[error("{}", tr!(ErrIo, detail = .0))]
    Io(#[from] std::io::Error),
    #[error("{}", tr!(ErrJson, detail = .0))]
    Json(#[from] serde_json::Error),
    /// The sync server is unreachable: not a failure, sync retries later.
    #[error("{0}")]
    Offline(Text),
    /// Work on another computer (remote Flow) didn't succeed: a stable code for the page and the reason.
    #[error("{1}")]
    Remote(&'static str, Text),
    #[error("{0}")]
    Other(Text),
}

/// The system opener (xdg-open, "Open with") failed. A bare "os error 2" tells the user nothing: the most common cause
/// on Linux is missing xdg-utils or a file manager.
pub fn open_failed(e: impl std::fmt::Display) -> AppError {
    let raw = e.to_string();
    if raw.contains("os error 2") || raw.contains("No such file") || raw.contains("not found") {
        AppError::Other(tr!(OpenNoHandler))
    } else {
        AppError::Other(tr!(OpenFailed, raw = raw))
    }
}

impl AppError {
    pub fn code(&self) -> &'static str {
        match self {
            AppError::WrongSecret => "wrong_secret",
            AppError::Locked => "locked",
            AppError::NotFound(_) => "not_found",
            AppError::Invalid(_) => "invalid",
            AppError::Conflict(_) => "conflict",
            AppError::Crypto(_) => "crypto",
            AppError::Db(_) => "db",
            AppError::Io(_) => "io",
            AppError::Json(_) => "json",
            AppError::Offline(_) => "offline",
            AppError::Remote(code, _) => code,
            AppError::Other(_) => "other",
        }
    }

    /// The keyed text this error carries (for wrappers — the inner one: "what wasn't found", the encryption detail).
    pub fn text(&self) -> Option<&Text> {
        match self {
            AppError::NotFound(t)
            | AppError::Invalid(t)
            | AppError::Conflict(t)
            | AppError::Crypto(t)
            | AppError::Offline(t)
            | AppError::Remote(_, t)
            | AppError::Other(t) => Some(t),
            _ => None,
        }
    }

    /// Stable key and message variables: a wrapper (`ErrNotFound`, `ErrDb`…) with the detail in `what`/`detail`, or
    /// the key of the text itself; raw text — `None`.
    fn key_and_vars(&self, lang: i18n::Lang) -> Option<(Msg, Vec<(&'static str, String)>)> {
        let wrap = |m: Msg, name: &'static str, d: String| Some((m, vec![(name, d)]));
        match self {
            AppError::WrongSecret => Some((Msg::ErrWrongSecret, vec![])),
            AppError::Locked => Some((Msg::ErrLocked, vec![])),
            AppError::NotFound(t) => wrap(Msg::ErrNotFound, "what", t.render(lang)),
            AppError::Crypto(t) => wrap(Msg::ErrCrypto, "detail", t.render(lang)),
            AppError::Db(e) => wrap(Msg::ErrDb, "detail", e.to_string()),
            AppError::Io(e) => wrap(Msg::ErrIo, "detail", e.to_string()),
            AppError::Json(e) => wrap(Msg::ErrJson, "detail", e.to_string()),
            AppError::Invalid(t)
            | AppError::Conflict(t)
            | AppError::Offline(t)
            | AppError::Remote(_, t)
            | AppError::Other(t) => t.msg().map(|m| (m, t.vars().to_vec())),
        }
    }

    /// The error for the app log: the stable code, the text key and the English text, whatever the UI language is.
    /// Users attach the log to public bug reports, so anything that may identify them or their records (names, titles,
    /// paths, addresses) is left out: a variable goes in only if it's listed in [`log_value`].
    pub fn log_line(&self) -> String {
        let (key, text) = match self {
            // The message quotes the data that failed to parse.
            AppError::Json(e) => (
                Some(Msg::ErrJson),
                log_msg(Msg::ErrJson, &[("detail", json_place(e))]),
            ),
            AppError::NotFound(t) => wrapped(Msg::ErrNotFound, "what", t),
            AppError::Crypto(t) => wrapped(Msg::ErrCrypto, "detail", t),
            AppError::Invalid(t)
            | AppError::Conflict(t)
            | AppError::Offline(t)
            | AppError::Remote(_, t)
            | AppError::Other(t) => (t.msg(), log_text(t)),
            _ => match self.key_and_vars(i18n::Lang::En) {
                Some((m, v)) => (Some(m), log_msg(m, &v)),
                None => (None, String::new()),
            },
        };
        match key {
            Some(k) => format!("{} [{}]: {text}", self.code(), k.key()),
            None => format!("{}: {text}", self.code()),
        }
    }

    /// A message that can be shown later in the language selected at that time (sync status): keyed text as is,
    /// wrappers by the wrapper's key with the detail.
    pub fn to_text(&self) -> Text {
        match self.key_and_vars(i18n::current()) {
            Some((m, v)) => Text::Key(m, v),
            None => Text::Raw(self.to_string()),
        }
    }

    /// Whether this error has the given text key (instead of comparing language-dependent strings).
    pub fn is(&self, m: Msg) -> bool {
        self.text().is_some_and(|t| t.is(m))
    }
}

const HIDDEN: &str = "<hidden>";

fn json_place(e: &serde_json::Error) -> String {
    format!("{:?} at {}:{}", e.classify(), e.line(), e.column())
}

/// A wrapper's log text. The key is the inner text's key if it has one ("what wasn't found").
fn wrapped(outer: Msg, var: &str, inner: &Text) -> (Option<Msg>, String) {
    let vars = [(var, log_text(inner))];
    let v: Vec<(&str, &str)> = vars.iter().map(|(k, v)| (*k, v.as_str())).collect();
    (
        inner.msg().or(Some(outer)),
        i18n::fmt(i18n::Lang::En, outer, &v),
    )
}

fn log_text(t: &Text) -> String {
    match t {
        Text::Key(m, vars) => log_msg(*m, vars),
        Text::Raw(s) => scrub(s),
    }
}

fn log_msg(m: Msg, vars: &[(&'static str, String)]) -> String {
    let safe: Vec<(&str, String)> = vars.iter().map(|(k, v)| (*k, log_value(k, v))).collect();
    let v: Vec<(&str, &str)> = safe.iter().map(|(k, v)| (*k, v.as_str())).collect();
    i18n::fmt(i18n::Lang::En, m, &v)
}

/// Which message variables may go to the log. A new variable stays hidden until it's listed here.
fn log_value(name: &str, value: &str) -> String {
    match name {
        // Numbers, versions and our own identifiers.
        "max" | "mb" | "min" | "port" | "status" | "version" | "current" | "latest" | "v"
        | "agent" | "action" | "kind" | "table" | "ref_type" | "from" | "to" => value.to_string(),
        // Descriptions of failures from the system and libraries.
        "detail" | "e" | "m" | "raw" | "why" | "reason" => scrub(value),
        _ => HIDDEN.to_string(),
    }
}

fn is_address(word: &str) -> bool {
    let w = word.trim_end_matches([',', ';', ':', '.']);
    w.parse::<std::net::IpAddr>().is_ok() || w.parse::<std::net::SocketAddr>().is_ok()
}

/// Error text from outside the app, without paths, addresses and quoted values; one line, at most 300 characters.
fn scrub(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(c) = rest.chars().next() {
        let word = rest
            .find(|c: char| c.is_whitespace() || matches!(c, '"' | '(' | ')' | '\''))
            .unwrap_or(rest.len());
        if c == '"' {
            // Up to the closing quote (an escaped one doesn't close), or to the end if there is none.
            let mut escaped = false;
            let end = rest[1..].find(|c: char| {
                let closes = c == '"' && !escaped;
                escaped = c == '\\' && !escaped;
                closes
            });
            out.push_str(HIDDEN);
            rest = end.map_or("", |e| &rest[e + 2..]);
        } else if rest[..word].contains(['/', '\\', '@']) || is_address(&rest[..word]) {
            // A path may contain spaces: cut up to where the text certainly continues.
            let end = [": ", ")", "'", "\"", "\n"]
                .iter()
                .filter_map(|d| rest.find(d))
                .min()
                .unwrap_or(rest.len());
            out.push_str(HIDDEN);
            rest = &rest[end..];
        } else {
            let end = word.max(c.len_utf8());
            out.push_str(if c.is_whitespace() { " " } else { &rest[..end] });
            rest = &rest[end..];
        }
    }
    out.chars().take(300).collect()
}

impl serde::Serialize for AppError {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        // An error shown to the user also goes to the app log: "Not found" and input hints as warnings, real failures
        // as errors.
        match self {
            // The page asks again and again while a computer is off.
            AppError::Remote("remote_offline" | "remote_confirm", _) => {
                log::debug!("{}", self.log_line())
            }
            AppError::NotFound(_)
            | AppError::Invalid(_)
            | AppError::Conflict(_)
            | AppError::Locked
            | AppError::Offline(_)
            | AppError::Remote(..) => {
                log::warn!("{}", self.log_line())
            }
            _ => log::error!("{}", self.log_line()),
        }
        let kv = self.key_and_vars(i18n::current());
        let mut st = s.serialize_struct("AppError", 4)?;
        st.serialize_field("code", self.code())?;
        st.serialize_field("key", &kv.as_ref().map(|(m, _)| m.key()))?;
        st.serialize_field(
            "params",
            &kv.map(|(_, v)| {
                v.into_iter()
                    .map(|(k, v)| (k.to_string(), v))
                    .collect::<std::collections::BTreeMap<_, _>>()
            }),
        )?;
        st.serialize_field("message", &self.to_string())?;
        st.end()
    }
}

impl From<tauri::Error> for AppError {
    fn from(e: tauri::Error) -> Self {
        AppError::Other(e.to_string().into())
    }
}

pub type AppResult<T> = Result<T, AppError>;

#[cfg(test)]
mod open_failed_tests {
    use super::*;

    #[test]
    fn missing_opener_is_explained_in_plain_words() {
        let e = open_failed("Failed to run xdg-open: No such file or directory (os error 2)");
        assert!(e.to_string().contains("xdg-utils"), "{e}");
        assert!(!e.to_string().contains("os error"), "{e}");
    }

    #[test]
    fn other_failures_keep_their_reason() {
        let e = open_failed("permission denied");
        assert_eq!(e.to_string(), "Не вдалося відкрити: permission denied");
    }
}

#[cfg(test)]
mod log_tests {
    use super::*;

    #[test]
    fn the_log_line_is_english_with_a_stable_code_in_any_ui_language() {
        for lang in i18n::ALL {
            i18n::set_current(lang);
            assert_eq!(
                AppError::Invalid(tr!(PasswordTooShort, min = 10)).log_line(),
                "invalid [PasswordTooShort]: The password must be at least 10 characters long"
            );
            let e = AppError::NotFound(tr!(WhatNewerVersion)).log_line();
            assert!(e.starts_with("not_found [WhatNewerVersion]: "), "{e}");
            assert!(e.is_ascii(), "{e}");
        }
    }

    #[test]
    fn names_titles_paths_and_addresses_stay_out_of_the_log() {
        let json = serde_json::from_str::<u32>("\"Sample Person\"").unwrap_err();
        for e in [
            AppError::Conflict(tr!(ProfileExists, login = "sample-person")),
            AppError::Other(tr!(
                OpenFailed,
                raw = "cannot open /home/sample person/x: denied"
            )),
            AppError::Other("can't read C:\\Users\\Sample Person\\x".into()),
            AppError::Other("bad value \"Sample \\\" Person\" here".into()),
            AppError::Other("unterminated \"Sample Person".into()),
            AppError::Offline("error for url (https://sample.example/v1/push)".into()),
            AppError::NotFound(tr!(WhatFolder, path = "/home/sample")),
            AppError::Offline("connect to 192.0.2.7:8443, sample@example.test".into()),
            AppError::Json(json),
        ] {
            let l = e.log_line().to_lowercase();
            assert!(!l.contains("sample") && !l.contains("person"), "{l}");
            assert!(!l.contains("192.0.2.7"), "{l}");
        }
    }

    #[test]
    fn the_cause_of_a_failure_stays_readable_on_one_line() {
        let e = AppError::Other(tr!(
            OpenFailed,
            raw = "cannot open /home/a b/c: permission denied\n(os error 13)"
        ));
        let l = e.log_line();
        assert!(
            l.ends_with("cannot open <hidden>: permission denied (os error 13)"),
            "{l}"
        );
        let io = AppError::Io(std::io::Error::from_raw_os_error(28));
        assert!(io.log_line().contains("os error 28"), "{}", io.log_line());
    }
}
