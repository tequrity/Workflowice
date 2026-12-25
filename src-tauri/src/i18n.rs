//! Core texts shown to the user: tray menu, reminders, the report for copying, agent conversation logs, the "WebView2
//! missing" window and all command errors and messages. Languages and codes are the same as in the UI
//! (`src/i18n/index.tsx`). The table is `i18n/texts.rs`: each row is an array for all 12 languages, so the compiler
//! won't let a language be skipped. An empty string means "not translated yet" and falls back to English (as in the
//! UI); tests check that there are no empty ones and that the variables match.
//!
//! Errors carry a key and variables (`Text`, the `tr!` macro). The text is composed when it's shown, in the language
//! selected at that moment (`set_current`, called at startup and on every language change), so switching the language
//! needs no restart.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    Uk,
    En,
    Id,
    De,
    Es,
    Fr,
    PtBr,
    Hi,
    Bn,
    Ar,
    Ja,
    ZhCn,
}

/// The order is the same as in the UI picker; also the index into a table row.
pub const ALL: [Lang; 12] = [
    Lang::Uk,
    Lang::En,
    Lang::Id,
    Lang::De,
    Lang::Es,
    Lang::Fr,
    Lang::PtBr,
    Lang::Hi,
    Lang::Bn,
    Lang::Ar,
    Lang::Ja,
    Lang::ZhCn,
];

const CODES: [&str; 12] = [
    "uk", "en", "id", "de", "es", "fr", "pt-BR", "hi", "bn", "ar", "ja", "zh-CN",
];

impl Lang {
    /// Code from the settings (`uk`, `en`, `pt-BR`…). Unknown or empty means English.
    pub fn parse(s: &str) -> Self {
        ALL.iter()
            .zip(CODES)
            .find(|(_, c)| c.eq_ignore_ascii_case(s))
            .map(|(l, _)| *l)
            .unwrap_or(Lang::En)
    }

    /// Language from the system locale (`de_DE.UTF-8`, `pt-BR`, `zh_CN`): an exact match, then the primary subtag,
    /// otherwise `None`.
    pub fn from_locale(loc: &str) -> Option<Self> {
        let tag = loc.split(['.', '@']).next().unwrap_or("").replace('_', "-");
        if tag.is_empty() || tag == "C" || tag == "POSIX" {
            return None;
        }
        if let Some((l, _)) = ALL
            .iter()
            .zip(CODES)
            .find(|(_, c)| c.eq_ignore_ascii_case(&tag))
        {
            return Some(*l);
        }
        let base = tag.split('-').next().unwrap_or("").to_ascii_lowercase();
        let rest = tag.to_ascii_lowercase();
        if base == "zh" {
            // Traditional Chinese must not fall back to Simplified (as in the UI).
            return (!["-tw", "-hk", "-mo", "-hant"]
                .iter()
                .any(|t| rest.contains(t)))
            .then_some(Lang::ZhCn);
        }
        ALL.iter()
            .zip(CODES)
            .find(|(_, c)| c.split('-').next() == Some(base.as_str()))
            .map(|(l, _)| *l)
    }

    pub fn code(self) -> &'static str {
        CODES[self as usize]
    }
}

/// Text table: `Name => [12 strings]`. Produces `enum Msg` (the stable key is the variant name), the `MSGS` list
/// and `row` — a row's texts in all languages.
macro_rules! texts {
    ($($name:ident => [$($s:literal),* $(,)?]),* $(,)?) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum Msg {
            $($name),*
        }

        pub const MSGS: &[Msg] = &[$(Msg::$name),*];

        impl Msg {
            /// Stable text key (goes to the UI alongside the error message).
            pub fn key(self) -> &'static str {
                match self {
                    $(Msg::$name => stringify!($name)),*
                }
            }
        }

        pub(super) fn row(m: Msg) -> [&'static str; 12] {
            match m {
                $(Msg::$name => [$($s),*]),*
            }
        }
    };
}

mod texts;
use texts::row;
pub use texts::{MSGS, Msg};

/// Text in `lang`; untranslated (empty) — in English.
pub fn t(lang: Lang, m: Msg) -> &'static str {
    let r = row(m);
    let s = r[lang as usize];
    if s.is_empty() {
        r[Lang::En as usize]
    } else {
        s
    }
}

/// Text with `{name}` variables substituted. A single pass: `{…}` inside a substituted value (a path, program output)
/// stays as is, and an unknown variable stays as it was in the template.
pub fn fmt(lang: Lang, m: Msg, vars: &[(&str, &str)]) -> String {
    let tpl = t(lang, m);
    let mut out = String::with_capacity(tpl.len() + 16);
    let mut rest = tpl;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let hit = after.find('}').and_then(|close| {
            vars.iter()
                .find(|(k, _)| *k == &after[..close])
                .map(|(_, v)| (*v, close))
        });
        match hit {
            Some((v, close)) => {
                out.push_str(v);
                rest = &after[close + 1..];
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

// --- Current language ---

#[cfg(not(test))]
static CURRENT: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(Lang::En as u8);

// In tests each thread has its own language, so a language-switching test doesn't affect parallel ones. They start in
// Ukrainian, the language of the texts most of them check.
#[cfg(test)]
thread_local! {
    static CURRENT: std::cell::Cell<u8> = const { std::cell::Cell::new(Lang::Uk as u8) };
}

/// The language core messages are currently composed in.
pub fn current() -> Lang {
    #[cfg(not(test))]
    let i = CURRENT.load(std::sync::atomic::Ordering::Relaxed);
    #[cfg(test)]
    let i = CURRENT.with(|c| c.get());
    ALL.get(i as usize).copied().unwrap_or(Lang::En)
}

pub fn set_current(lang: Lang) {
    #[cfg(not(test))]
    CURRENT.store(lang as u8, std::sync::atomic::Ordering::Relaxed);
    #[cfg(test)]
    CURRENT.with(|c| c.set(lang as u8));
}

/// Language from the app settings (`uiLang`). If not chosen yet (empty), the system language, as the UI does on first
/// launch; English if that isn't supported.
pub fn set_current_code(code: &str, system_locale: Option<&str>) {
    let lang = if code.trim().is_empty() {
        system_locale
            .and_then(Lang::from_locale)
            .unwrap_or(Lang::En)
    } else {
        Lang::parse(code)
    };
    set_current(lang);
}

// --- Message text: key and variables, or raw text ---

/// A message for the user. `Key` is a stable key from the table plus variables, composed in the language selected at
/// display time; `Raw` is text that can't be translated (another program's output, a system error, a name).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Text {
    Key(Msg, Vec<(&'static str, String)>),
    Raw(String),
}

impl Text {
    pub fn render(&self, lang: Lang) -> String {
        match self {
            Text::Key(m, vars) => {
                let v: Vec<(&str, &str)> = vars.iter().map(|(k, v)| (*k, v.as_str())).collect();
                fmt(lang, *m, &v)
            }
            Text::Raw(s) => s.clone(),
        }
    }

    /// A keyed text named by another device. `None`: this version doesn't have it. Variables it doesn't have are left
    /// out, and missing ones are empty.
    pub fn named(key: &str, params: &std::collections::BTreeMap<String, String>) -> Option<Self> {
        let m = MSGS.iter().copied().find(|m| m.key() == key)?;
        let vars = t(Lang::En, m)
            .split('{')
            .skip(1)
            .filter_map(|p| p.split_once('}').map(|(name, _)| name))
            .map(|name| (name, params.get(name).cloned().unwrap_or_default()))
            .collect();
        Some(Text::Key(m, vars))
    }

    pub fn msg(&self) -> Option<Msg> {
        match self {
            Text::Key(m, _) => Some(*m),
            Text::Raw(_) => None,
        }
    }

    pub fn is(&self, m: Msg) -> bool {
        self.msg() == Some(m)
    }

    pub fn vars(&self) -> &[(&'static str, String)] {
        match self {
            Text::Key(_, v) => v,
            Text::Raw(_) => &[],
        }
    }
}

impl std::fmt::Display for Text {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.render(current()))
    }
}

/// Reaches the UI as ready text in the currently selected language.
impl serde::Serialize for Text {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.render(current()))
    }
}

impl From<String> for Text {
    fn from(s: String) -> Self {
        Text::Raw(s)
    }
}

impl From<&str> for Text {
    fn from(s: &str) -> Self {
        Text::Raw(s.to_string())
    }
}

impl From<Msg> for Text {
    fn from(m: Msg) -> Self {
        Text::Key(m, Vec::new())
    }
}

/// `tr!(Key)` or `tr!(Key, name = value, …)` — a message from the table; a value is anything with `Display`.
#[macro_export]
macro_rules! tr {
    ($k:ident) => {
        $crate::i18n::Text::Key($crate::i18n::Msg::$k, Vec::new())
    };
    ($k:ident, $($n:ident = $v:expr),+ $(,)?) => {
        $crate::i18n::Text::Key($crate::i18n::Msg::$k, vec![$((stringify!($n), format!("{}", $v))),+])
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars(s: &str) -> Vec<String> {
        let mut v: Vec<String> = s
            .split('{')
            .skip(1)
            .filter_map(|p| p.split_once('}').map(|(n, _)| n.to_string()))
            .collect();
        v.sort();
        v
    }

    #[test]
    fn every_language_has_every_text_with_the_same_variables() {
        for &m in MSGS {
            let r = row(m);
            for l in ALL {
                let s = r[l as usize];
                assert!(!s.trim().is_empty(), "{m:?} {l:?} is empty");
                assert_eq!(
                    vars(s),
                    vars(r[0]),
                    "{m:?} {l:?}: variables differ from the Ukrainian ones"
                );
            }
        }
    }

    #[test]
    fn codes_round_trip_and_unknown_is_english() {
        for l in ALL {
            assert_eq!(Lang::parse(l.code()), l);
        }
        assert_eq!(Lang::parse("uk"), Lang::Uk);
        assert_eq!(Lang::parse("ru"), Lang::En);
        assert_eq!(Lang::parse(""), Lang::En);
        assert_eq!(Lang::parse("PT-br"), Lang::PtBr);
    }

    #[test]
    fn system_locale_maps_to_a_supported_language() {
        assert_eq!(Lang::from_locale("de_DE.UTF-8"), Some(Lang::De));
        assert_eq!(Lang::from_locale("pt_PT.UTF-8"), Some(Lang::PtBr));
        assert_eq!(Lang::from_locale("zh_CN.UTF-8"), Some(Lang::ZhCn));
        assert_eq!(Lang::from_locale("zh_TW.UTF-8"), None);
        assert_eq!(Lang::from_locale("ar_EG"), Some(Lang::Ar));
        assert_eq!(Lang::from_locale("ru_RU.UTF-8"), None);
        assert_eq!(Lang::from_locale("C.UTF-8"), None);
        assert_eq!(Lang::from_locale(""), None);
    }

    #[test]
    fn substitutes_variables() {
        assert_eq!(
            fmt(Lang::De, Msg::ReminderAt, &[("time", "14:30")]),
            "Erinnerung für 14:30 – öffnen Sie Workflowice"
        );
    }

    #[test]
    fn a_text_named_by_another_device_is_shown_in_this_ones_language() {
        let params = |k: &str| [(k.to_string(), "x".to_string())].into();
        set_current(Lang::De);
        let t = Text::named("UnknownAgent", &params("agent")).unwrap();
        assert_eq!(t, crate::tr!(UnknownAgent, agent = "x"));
        assert_eq!(
            Text::named("UnknownAgent", &params("other")).unwrap(),
            crate::tr!(UnknownAgent, agent = "")
        );
        assert_eq!(Text::named("NoSuchText", &params("agent")), None);
    }

    #[test]
    fn missing_text_falls_back_to_english() {
        // The first test guarantees that the table has no empty strings, so the fallback rule is checked on `t` itself
        // with a non-empty English string.
        assert_eq!(t(Lang::En, Msg::TrayQuit), "Quit");
        assert_eq!(t(Lang::Ja, Msg::TrayQuit), "終了");
    }

    #[test]
    fn substitution_is_single_pass_and_keeps_unknown_braces() {
        // A path with `{…}` in its name isn't substituted a second time, and an unknown variable stays visible.
        assert_eq!(
            fmt(
                Lang::En,
                Msg::LaunchFailed,
                &[("program", "{e}"), ("e", "boom")]
            ),
            "Could not start “{e}”: boom"
        );
        assert_eq!(
            fmt(Lang::En, Msg::FolderMissing, &[]),
            "The folder “{path}” does not exist"
        );
    }

    #[test]
    fn tmux_texts_have_no_format_specials() {
        // These texts go into a tmux format: "#" and "}" would break the condition, commas are escaped when writing config.
        for m in [
            Msg::TmuxStoppedByButton,
            Msg::TmuxKilledBySignal,
            Msg::TmuxExitedWithCode,
        ] {
            for l in ALL {
                let s = t(l, m).replace("{signal}", "").replace("{code}", "");
                assert!(!s.contains(['#', '}', '{']), "{m:?} {l:?}: {s}");
            }
        }
    }

    #[test]
    fn export_folder_name_is_a_valid_file_name_in_every_language() {
        for l in ALL {
            let s = t(l, Msg::ExportFolderName);
            assert!(
                !s.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']),
                "{l:?}: {s}"
            );
        }
    }

    #[test]
    fn switching_the_language_switches_the_next_messages() {
        let e = crate::error::AppError::Invalid(crate::tr!(UnknownAgent, agent = "x"));
        set_current(Lang::Uk);
        assert_eq!(e.to_string(), "Невідомий агент: x");
        set_current(Lang::En);
        assert_eq!(e.to_string(), "Unknown agent: x");
        let nf = crate::error::AppError::NotFound(crate::tr!(WhatProfile));
        assert_eq!(nf.to_string(), "Not found: profile");
        set_current(Lang::De);
        assert_ne!(nf.to_string(), "Not found: profile");
        set_current_code("", Some("ja_JP.UTF-8"));
        assert_eq!(current(), Lang::Ja);
        set_current_code("", Some("pl_PL.UTF-8"));
        assert_eq!(current(), Lang::En, "unsupported system language");
        set_current_code("", None);
        assert_eq!(current(), Lang::En, "unknown system language");
        set_current_code("", Some("uk_UA.UTF-8"));
        assert_eq!(current(), Lang::Uk, "Ukrainian system");
        set_current_code("uk", Some("pl_PL.UTF-8"));
        assert_eq!(current(), Lang::Uk, "the saved choice wins over the system");
        set_current_code("fr", None);
        assert_eq!(current(), Lang::Fr);
        // Raw text (another program's output) is not translated.
        assert_eq!(
            crate::error::AppError::Other("tmux: boom".into()).to_string(),
            "tmux: boom"
        );
        set_current(Lang::Uk);
    }

    #[test]
    fn errors_carry_a_stable_key_and_variables_to_the_interface() {
        set_current(Lang::En);
        let v = serde_json::to_value(crate::error::AppError::Conflict(crate::tr!(
            ProfileExists,
            login = "ann"
        )))
        .unwrap();
        set_current(Lang::Uk);
        assert_eq!(v["code"], "conflict");
        assert_eq!(v["key"], "ProfileExists");
        assert_eq!(v["params"]["login"], "ann");
        assert_eq!(
            v["message"],
            "A profile with the login “ann” already exists"
        );
        let raw = serde_json::to_value(crate::error::AppError::Other("x".into())).unwrap();
        assert!(raw["key"].is_null());
    }

    // --- Scan: no user-facing Ukrainian texts in the core code outside the table ---

    /// Calls whose text is seen only in the log or by a developer (or it's a panic).
    const LOG_ONLY: &[&str] = &[
        "warn",
        "error",
        "info",
        "debug",
        "trace",
        "eprintln",
        "println",
        "eprint",
        "print",
        "expect",
        "assert",
        "assert_eq",
        "assert_ne",
        "panic",
        "unreachable",
        "ignore",
        "debug_assert",
    ];

    /// Deliberate exceptions: (file, start of the text, why).
    const ALLOWED: &[(&str, &str, &str)] = &[
        (
            "notes/transfer.rs",
            "Вхідні",
            "folder name on disk, shared by all devices and languages",
        ),
        (
            "flow/sessions/gemini.rs",
            "Отправлен запрос ",
            "a title prefix Google Takeout writes in Russian, read from the export, never shown",
        ),
    ];

    /// Code without test modules: a `#[cfg(test)] mod … { … }` block and a `#[cfg(test)] mod …;` line are replaced with
    /// empty lines, which preserves line numbers. Cutting the file at the first test module instead would leave
    /// everything after it unchecked.
    fn cut_tests(src: &str) -> String {
        let lines: Vec<&str> = src.split_inclusive('\n').collect();
        let mut out = String::with_capacity(src.len());
        let mut i = 0;
        while i < lines.len() {
            let l = lines[i];
            let next = lines.get(i + 1).map(|n| {
                n.trim_start()
                    .trim_start_matches("pub(crate) ")
                    .trim_start_matches("pub ")
            });
            let test_mod = l.trim_start().starts_with("#[cfg(")
                && l.contains("test")
                && next.is_some_and(|n| n.starts_with("mod "));
            if !test_mod {
                out.push_str(l);
                i += 1;
                continue;
            }
            let mut j = i + 1;
            if lines[j].trim_end().ends_with(';') {
                j += 1;
            } else {
                let (mut depth, mut opened) = (0i32, false);
                while j < lines.len() {
                    depth += brace_balance(lines[j]);
                    opened |= lines[j].contains('{');
                    j += 1;
                    if opened && depth <= 0 {
                        break;
                    }
                }
            }
            for _ in i..j {
                out.push('\n');
            }
            i = j;
        }
        out
    }

    /// Difference between opening and closing braces in a code line — ignoring braces in string and char literals and
    /// comments.
    fn brace_balance(line: &str) -> i32 {
        let b = line.as_bytes();
        let (mut i, mut d) = (0, 0);
        while i < b.len() {
            match b[i] {
                b'/' if b.get(i + 1) == Some(&b'/') => break,
                b'"' => {
                    i += 1;
                    while i < b.len() && b[i] != b'"' {
                        i += if b[i] == b'\\' { 2 } else { 1 };
                    }
                }
                b'\'' if b.get(i + 2) == Some(&b'\'') => i += 2,
                b'{' => d += 1,
                b'}' => d -= 1,
                _ => {}
            }
            i += 1;
        }
        d
    }

    /// Cyrillic literals outside the log: (line, text).
    fn visible_cyrillic(src: &str) -> Vec<(usize, String)> {
        let b = src.as_bytes();
        let (mut i, mut out, mut stack) = (0, Vec::new(), Vec::<String>::new());
        let cyr = |s: &str| s.chars().any(|c| ('\u{400}'..='\u{4ff}').contains(&c));
        while i < b.len() {
            let rest = &src[i..];
            if rest.starts_with("//") {
                i += rest.find('\n').unwrap_or(rest.len());
            } else if rest.starts_with("/*") {
                i += rest.find("*/").map_or(rest.len(), |e| e + 2);
            } else if rest.starts_with('r')
                && rest[1..].trim_start_matches('#').starts_with('"')
                && !src[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_')
            {
                let hashes = rest[1..].chars().take_while(|c| *c == '#').count();
                let close = format!("\"{}", "#".repeat(hashes));
                let start = 2 + hashes;
                let end = rest[start..].find(&close).map_or(rest.len(), |e| start + e);
                let lit = &rest[start..end];
                if cyr(lit) && !stack.last().is_some_and(|c| LOG_ONLY.contains(&c.as_str())) {
                    out.push((src[..i].matches('\n').count() + 1, lit.to_string()));
                }
                i += end + close.len();
            } else if let Some(r) = rest.strip_prefix('\'') {
                // A char ('a', '\n') or a lifetime ('a).
                let ch = r.chars().next().map_or(0, |c| c.len_utf8());
                let skip = if let Some(esc) = r.strip_prefix('\\') {
                    esc.find('\'').map_or(1, |e| e + 3)
                } else if r[ch..].starts_with('\'') {
                    ch + 2
                } else {
                    1
                };
                i += skip;
            } else if rest.starts_with('"') {
                let mut j = 1;
                while j < rest.len() && b[i + j] != b'"' {
                    j += if b[i + j] == b'\\' { 2 } else { 1 };
                }
                let lit = &rest[1..j];
                if cyr(lit) && !stack.last().is_some_and(|c| LOG_ONLY.contains(&c.as_str())) {
                    out.push((src[..i].matches('\n').count() + 1, lit.to_string()));
                }
                i += j + 1;
            } else {
                let c = rest.chars().next().unwrap();
                match c {
                    '(' | '[' | '{' => {
                        let before = src[..i].trim_end_matches([' ', '!']);
                        let ident: String = before
                            .chars()
                            .rev()
                            .take_while(|c| c.is_alphanumeric() || *c == '_')
                            .collect::<Vec<_>>()
                            .into_iter()
                            .rev()
                            .collect();
                        stack.push(if c == '(' { ident } else { String::new() });
                    }
                    ')' | ']' | '}' => {
                        stack.pop();
                    }
                    _ => {}
                }
                i += c.len_utf8();
            }
        }
        out
    }

    fn rs_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                rs_files(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }

    #[test]
    fn no_ukrainian_text_for_people_is_left_outside_the_table() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        rs_files(&root, &mut files);
        let mut found = Vec::new();
        for p in files {
            let rel = p
                .strip_prefix(&root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            let name = p.file_name().unwrap().to_string_lossy();
            if rel.starts_with("i18n") || name.ends_with("tests.rs") || name == "test_dev.rs" {
                continue;
            }
            let src = std::fs::read_to_string(&p).unwrap();
            for (line, lit) in visible_cyrillic(&cut_tests(&src)) {
                let ok = ALLOWED.iter().any(|(f, start, _)| {
                    *f == rel
                        && (start.is_empty()
                            || lit == *start
                            || (start.chars().count() >= 8 && lit.starts_with(start)))
                });
                if !ok {
                    found.push(format!(
                        "{rel}:{line}: {}",
                        lit.chars().take(80).collect::<String>()
                    ));
                }
            }
        }
        assert!(
            found.is_empty(),
            "Ukrainian texts outside i18n/texts.rs (add a key or a justified exception):\n{}",
            found.join("\n")
        );
    }

    #[test]
    fn the_scanner_looks_past_an_early_test_module() {
        // A test module at the start of a file must not hide the rest of it from the scan.
        let src = "#[cfg(test)]\nmod early_tests {\n    fn f() { let s = \"}\"; let c = '{'; }\n}\n#[cfg(test)]\nmod more;\nfn g() { Err(AppError::Invalid(\"після тестів\".into())) }\n";
        let cut = cut_tests(src);
        assert_eq!(cut.lines().count(), src.lines().count());
        assert_eq!(
            visible_cyrillic(&cut),
            vec![(7, "після тестів".to_string())]
        );
    }

    #[test]
    fn the_scanner_sees_errors_and_skips_logs() {
        let src = "fn a() { log::warn!(\"журнал {x}\"); Err(AppError::Invalid(\"для людини\".into())) }\n// коментар \"текст\"\n";
        let v = visible_cyrillic(src);
        assert_eq!(v, vec![(1, "для людини".to_string())]);
    }
}
