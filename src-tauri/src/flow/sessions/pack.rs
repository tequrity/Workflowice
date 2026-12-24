//! A conversation pack: an agent session exported for people and for any other agent — a folder with the conversation
//! as `conversation.md`, its pictures, sound and video in `media/` (linked from the text), and, when the session came
//! from a file, that original file in `original/` so the same agent can take the session back as is. Importing a pack
//! into another agent's session means handing that agent the folder to read (see [`prompt`]).

use std::path::{Path, PathBuf};

use crate::flow::transcripts::{self, Conversation, Meta};
use crate::i18n::{Lang, Msg, t};

/// The text file of a pack.
pub const TEXT: &str = "conversation.md";

/// Writes the pack into a new folder `<parent>/<name>`; an existing folder of that name gets ` (2)`, ` (3)`… instead of
/// being touched. Returns the folder.
pub fn write(
    c: &Conversation,
    meta: &Meta,
    lang: Lang,
    original: Option<&Path>,
    parent: &Path,
    name: &str,
) -> std::io::Result<PathBuf> {
    let base = transcripts::safe(name);
    let mut dir = parent.join(&base);
    let mut n = 2;
    while dir.exists() {
        dir = parent.join(format!("{base} ({n})"));
        n += 1;
    }
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join(TEXT), transcripts::to_markdown(c, meta, lang))?;
    if c.turns.iter().any(|t| !t.media.is_empty()) {
        let m = dir.join("media");
        std::fs::create_dir_all(&m)?;
        for (i, turn) in c.turns.iter().enumerate() {
            for (k, f) in turn.media.iter().enumerate() {
                std::fs::write(m.join(transcripts::media_name(i, k, &f.mime)), &f.bytes)?;
            }
        }
    }
    if let Some(src) = original {
        let o = dir.join("original");
        std::fs::create_dir_all(&o)?;
        if let Some(fname) = src.file_name() {
            std::fs::copy(src, o.join(fname))?;
        }
    }
    Ok(dir)
}

/// The text the agent of the current session gets to take a conversation over: where the conversation is (`text`, the
/// pack's `conversation.md` or a lone `.md`), its files if a `media/` folder lies next to it, and that it should
/// continue from there. One line (it is typed into the agent's prompt); paths are quoted so spaces stay inside one path.
pub fn prompt(lang: Lang, text: &Path) -> String {
    let mut s = crate::i18n::fmt(
        lang,
        Msg::FlowImportPrompt,
        &[("file", &format!("\"{}\"", text.display()))],
    );
    if let Some(media) = text
        .parent()
        .map(|p| p.join("media"))
        .filter(|m| m.is_dir())
    {
        s.push(' ');
        s.push_str(&crate::i18n::fmt(
            lang,
            Msg::FlowImportMedia,
            &[("dir", &format!("\"{}\"", media.display()))],
        ));
    }
    s.push(' ');
    s.push_str(t(lang, Msg::FlowImportContinue));
    s
}

/// Whether a folder is a pack (has `conversation.md`); a lone `.md` file is accepted as a conversation too.
pub fn text_of(path: &Path) -> Option<PathBuf> {
    if path.is_dir() {
        let f = path.join(TEXT);
        return f.is_file().then_some(f);
    }
    (path.is_file()
        && path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("md")))
    .then(|| path.to_path_buf())
}
