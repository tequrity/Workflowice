//! An error of this computer as a device may see it: a text by its key, never a path or a detail of the system.

use super::super::wire::{Code, Fault};
use crate::error::AppError;
use crate::i18n::{Msg, Text};

/// A value without the folders of this computer: of a full path only the last name is left.
pub fn tidy(v: &str) -> String {
    let is_full = v.starts_with(['/', '\\'])
        || v.as_bytes().get(1) == Some(&b':')
            && v.as_bytes().first().is_some_and(u8::is_ascii_alphabetic);
    if !is_full {
        return v.to_string();
    }
    let end = v.trim_end_matches(['/', '\\']);
    end.rsplit(['/', '\\']).next().unwrap_or("").to_string()
}

pub fn fault(e: &AppError) -> Fault {
    if e.is(Msg::AgentScreenChanged) {
        return Code::ScreenChanged.into();
    }
    if e.is(Msg::AgentAsks) {
        return Code::AgentAsks.into();
    }
    let (code, text) = match e {
        AppError::NotFound(t) => (Code::NotFound, t),
        AppError::Invalid(t) => (Code::Invalid, t),
        AppError::Conflict(t) => (Code::Conflict, t),
        AppError::Other(t) => (Code::Failed, t),
        AppError::Locked => return Code::Locked.into(),
        // A database or a disk error: its text is for this computer's log.
        e => {
            log::warn!("remote: {}", e.log_line());
            return Code::Failed.into();
        }
    };
    match text {
        // What the system or another program said may name anything.
        Text::Key(m, vars)
            if !vars
                .iter()
                .any(|(k, _)| matches!(*k, "e" | "raw" | "detail")) =>
        {
            Fault {
                code,
                key: Some(m.key().into()),
                params: vars.iter().map(|(k, v)| (k.to_string(), tidy(v))).collect(),
            }
        }
        _ => {
            log::warn!("remote: {}", e.log_line());
            code.into()
        }
    }
}

impl From<AppError> for Fault {
    fn from(e: AppError) -> Self {
        fault(&e)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tr;

    #[test]
    fn a_device_learns_the_reason_but_no_path_and_no_system_error() {
        let f = fault(&AppError::NotFound(tr!(
            WhatFolder,
            path = "/home/alice/work/site"
        )));
        assert_eq!(f.code, Code::NotFound);
        assert_eq!(f.key.as_deref(), Some("WhatFolder"));
        assert_eq!(f.params["path"], "site");
        assert_eq!(
            fault(&AppError::NotFound(tr!(
                WhatFolder,
                path = r"C:\Users\alice"
            )))
            .params["path"],
            "alice"
        );
        for e in [
            AppError::Io(std::io::Error::other("/home/alice/x: denied")),
            AppError::Other("open /home/alice/x".into()),
            AppError::Other(tr!(OpenFailed, raw = "/home/alice/x")),
        ] {
            let f = fault(&e);
            assert!(f.key.is_none() && f.params.is_empty(), "{f:?}");
        }
    }
}
