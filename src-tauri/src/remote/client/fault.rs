//! Why work with another computer didn't succeed, as an error for the page: a stable code and a text in this device's
//! language, whatever the computer's is.

use workflowice_direct::remote::Error;

use super::super::wire::{Answer, Code, Fault, Reply};
use crate::error::{AppError, AppResult};
use crate::i18n::{Msg, Text};
use crate::tr;

pub fn code(c: Code) -> AppError {
    let (code, msg) = match c {
        Code::Version | Code::Malformed => ("remote_version", Msg::RemoteVersion),
        Code::NotAllowed => ("remote_not_allowed", Msg::RemoteNotAllowed),
        Code::NoAccess => ("remote_no_access", Msg::RemoteNoAccess),
        Code::Confirm => ("remote_confirm", Msg::RemoteConfirm),
        Code::BadConfirmation => ("remote_bad_confirmation", Msg::RemoteConfirmFailed),
        Code::Never => ("remote_never", Msg::RemoteNever),
        Code::NotFound => ("remote_not_found", Msg::RemoteFailed),
        Code::Invalid => ("remote_invalid", Msg::RemoteFailed),
        Code::Conflict => ("remote_conflict", Msg::FileChangedMeanwhile),
        Code::ScreenChanged => ("remote_screen_changed", Msg::AgentScreenChanged),
        Code::AgentAsks => ("remote_agent_asks", Msg::AgentAsks),
        Code::TooLarge => ("remote_too_large", Msg::RemoteTooLarge),
        Code::Busy => ("remote_busy", Msg::RemoteBusy),
        Code::Locked => ("remote_locked", Msg::RemoteLocked),
        Code::Failed => ("remote_failed", Msg::RemoteFailed),
    };
    AppError::Remote(code, msg.into())
}

/// What the computer said, with its own reason if this version knows the text.
fn fault(f: Fault) -> AppError {
    let plain = code(f.code);
    let Some(text) = f.key.and_then(|k| Text::named(&k, &f.params)) else {
        return plain;
    };
    let text = match f.code {
        // The text names what wasn't found.
        Code::NotFound => tr!(ErrNotFound, what = text),
        _ => text,
    };
    AppError::Remote(plain.code(), text)
}

pub fn answer(r: Result<Reply, Code>) -> AppResult<Answer> {
    match r {
        Ok(Reply::Ok(a)) => Ok(a),
        Ok(Reply::Fault(f)) => Err(fault(f)),
        Err(c) => Err(code(c)),
    }
}

/// The connection broke after something was sent.
pub fn unknown_outcome() -> AppError {
    AppError::Remote("remote_unknown", Msg::RemoteSentUnknown.into())
}

pub fn transport(e: Error) -> AppError {
    let (code, msg) = match e {
        Error::Refused => ("remote_no_access", Msg::RemoteNoAccess),
        Error::TooLarge => ("remote_too_large", Msg::RemoteTooLarge),
        _ => ("remote_offline", Msg::RemoteOffline),
    };
    AppError::Remote(code, msg.into())
}

pub fn pairing(e: Error) -> AppError {
    let (code, msg) = match e {
        Error::WrongCode => ("remote_pair_code", Msg::RemotePairWrongCode),
        Error::Declined => ("remote_pair_declined", Msg::RemotePairDeclined),
        // A closed window and one that never was look the same from outside.
        Error::Expired | Error::TooManyAttempts | Error::Refused | Error::Closed => {
            ("remote_pair_expired", Msg::RemotePairExpired)
        }
        e => return transport(e),
    };
    AppError::Remote(code, msg.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_computers_reason_is_shown_in_this_devices_language() {
        let f = |code, key: Option<&str>| Fault {
            code,
            key: key.map(Into::into),
            params: [("agent".to_string(), "x".to_string())].into(),
        };
        let e = fault(f(Code::Invalid, Some("UnknownAgent")));
        assert_eq!(
            (e.code(), e.to_string().as_str()),
            ("remote_invalid", "Невідомий агент: x")
        );
        let e = fault(f(Code::NotFound, Some("WhatChannel")));
        assert_eq!(e.to_string(), "Не знайдено: канал");
        let e = fault(f(Code::Invalid, Some("FromTheFuture")));
        assert!(e.is(Msg::RemoteFailed));
        assert_eq!(fault(f(Code::Confirm, None)).code(), "remote_confirm");
    }
}
