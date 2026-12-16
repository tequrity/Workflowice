//! File bytes from the UI. On desktop the call goes through Tauri's custom protocol, and the body is raw bytes. On
//! Android Tauri sends calls only via `postMessage` (the WebView can't read a custom protocol request body), so the UI
//! sends `{ b64 }` there: base64 in one call for a small file, and for a large one chunks (`upload_chunk`) followed by
//! the command with an `x-upload` header. An array of numbers (how Tauri turns a `Uint8Array` into JSON) is accepted
//! too, although it's four times larger.
//!
//! All commands that take a file parse it here: chat attachments, avatar, sound, note files.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::Value;
use tauri::ipc::InvokeBody;

use crate::error::{AppError, AppResult};
use crate::tr;

/// Limit for one file assembled from chunks, because phone memory is limited.
pub const MAX_BYTES: usize = 512 * 1024 * 1024;
/// An unfinished upload (the UI reloaded midway) is forgotten after this long.
const STALE: Duration = Duration::from_secs(10 * 60);

struct Staged {
    bytes: Vec<u8>,
    touched: Instant,
}

static STAGED: Mutex<Option<HashMap<String, Staged>>> = Mutex::new(None);

fn with_staged<T>(f: impl FnOnce(&mut HashMap<String, Staged>) -> T) -> T {
    let mut g = STAGED.lock().unwrap_or_else(|e| e.into_inner());
    let map = g.get_or_insert_with(HashMap::new);
    map.retain(|_, s| s.touched.elapsed() < STALE);
    f(map)
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

fn decode_b64(s: &str) -> AppResult<Vec<u8>> {
    data_encoding::BASE64
        .decode(s.as_bytes())
        .map_err(|_| AppError::Invalid(tr!(ErrFileBytesExpected)))
}

/// Bytes from the call body: raw (desktop), `{ "b64": … }` (Android) or an array of numbers. `upload` names a file
/// assembled from chunks (the `x-upload` header), in which case the body is not read.
pub fn bytes_of<'a>(body: &'a InvokeBody, upload: Option<&str>) -> AppResult<Cow<'a, [u8]>> {
    if let Some(id) = upload.filter(|s| !s.is_empty()) {
        return with_staged(|m| m.remove(id))
            .map(|s| Cow::Owned(s.bytes))
            .ok_or_else(|| AppError::Invalid(tr!(ErrUploadLost)));
    }
    match body {
        InvokeBody::Raw(b) => Ok(Cow::Borrowed(b)),
        InvokeBody::Json(Value::Object(o)) => match o.get("b64") {
            Some(Value::String(s)) => decode_b64(s).map(Cow::Owned),
            _ => Err(AppError::Invalid(tr!(ErrFileBytesExpected))),
        },
        InvokeBody::Json(Value::Array(a)) => a
            .iter()
            .map(|v| v.as_u64().filter(|n| *n <= 255).map(|n| n as u8))
            .collect::<Option<Vec<u8>>>()
            .map(Cow::Owned)
            .ok_or_else(|| AppError::Invalid(tr!(ErrFileBytesExpected))),
        _ => Err(AppError::Invalid(tr!(ErrFileBytesExpected))),
    }
}

/// File bytes from a command call (see [`bytes_of`]).
pub fn request_bytes<'a>(req: &'a tauri::ipc::Request<'_>) -> AppResult<Cow<'a, [u8]>> {
    let upload = req.headers().get("x-upload").and_then(|v| v.to_str().ok());
    bytes_of(req.body(), upload)
}

/// Appends a chunk (base64) to the file being assembled. `offset` is how many bytes were already sent: a chunk out of
/// place (repeat, gap) is rejected rather than silently corrupting the file.
pub fn append(id: &str, offset: usize, data: &str) -> AppResult<usize> {
    if !valid_id(id) {
        return Err(AppError::Invalid(tr!(ErrUploadLost)));
    }
    let chunk = decode_b64(data)?;
    with_staged(|m| {
        let s = m.entry(id.to_string()).or_insert_with(|| Staged {
            bytes: Vec::new(),
            touched: Instant::now(),
        });
        if s.bytes.len() != offset {
            m.remove(id);
            return Err(AppError::Invalid(tr!(ErrUploadLost)));
        }
        if s.bytes.len() + chunk.len() > MAX_BYTES {
            m.remove(id);
            return Err(AppError::Invalid(tr!(
                ErrFileTooBig,
                max = MAX_BYTES / 1024 / 1024
            )));
        }
        s.bytes.extend_from_slice(&chunk);
        s.touched = Instant::now();
        Ok(s.bytes.len())
    })
}

/// Forgets an unfinished upload (an error midway).
pub fn cancel(id: &str) {
    with_staged(|m| m.remove(id));
}

#[tauri::command]
pub async fn upload_chunk(id: String, offset: usize, data: String) -> AppResult<usize> {
    append(&id, offset, &data)
}

#[tauri::command]
pub async fn upload_cancel(id: String) -> AppResult<()> {
    cancel(&id);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn raw_body_is_taken_as_is_without_copying() {
        let body = InvokeBody::Raw(vec![1, 2, 255]);
        let b = bytes_of(&body, None).unwrap();
        assert!(matches!(b, Cow::Borrowed(_)));
        assert_eq!(&*b, &[1, 2, 255]);
    }

    #[test]
    fn android_base64_body_is_decoded() {
        let body = InvokeBody::Json(json!({ "b64": "AQL/" }));
        assert_eq!(&*bytes_of(&body, None).unwrap(), &[1, 2, 255]);
    }

    #[test]
    fn json_array_of_numbers_is_accepted() {
        let body = InvokeBody::Json(json!([1, 2, 255]));
        assert_eq!(&*bytes_of(&body, None).unwrap(), &[1, 2, 255]);
    }

    #[test]
    fn anything_else_is_refused_with_a_keyed_message() {
        for body in [
            InvokeBody::Json(json!({ "name": "x" })),
            InvokeBody::Json(json!([1, 256])),
            InvokeBody::Json(json!({ "b64": "не base64" })),
            InvokeBody::Json(json!("AQL/")),
        ] {
            let e = bytes_of(&body, None).unwrap_err();
            assert!(e.is(crate::i18n::Msg::ErrFileBytesExpected), "{e}");
        }
    }

    #[test]
    fn chunks_are_joined_in_order_and_taken_once() {
        let id = "test-join-1";
        assert_eq!(append(id, 0, "AQI=").unwrap(), 2);
        assert_eq!(append(id, 2, "/w==").unwrap(), 3);
        let empty = InvokeBody::Json(json!({}));
        assert_eq!(&*bytes_of(&empty, Some(id)).unwrap(), &[1, 2, 255]);
        let again = bytes_of(&empty, Some(id)).unwrap_err();
        assert!(again.is(crate::i18n::Msg::ErrUploadLost));
    }

    #[test]
    fn chunk_out_of_place_drops_the_upload() {
        let id = "test-gap-1";
        append(id, 0, "AQI=").unwrap();
        assert!(
            append(id, 5, "AQI=")
                .unwrap_err()
                .is(crate::i18n::Msg::ErrUploadLost)
        );
        // After a rejection the upload starts over instead of continuing with a gap.
        assert!(bytes_of(&InvokeBody::Json(json!({})), Some(id)).is_err());
    }

    #[test]
    fn bad_ids_are_refused() {
        assert!(append("../x", 0, "AQI=").is_err());
        assert!(append("", 0, "AQI=").is_err());
    }

    #[test]
    fn cancel_forgets_the_upload() {
        let id = "test-cancel-1";
        append(id, 0, "AQI=").unwrap();
        cancel(id);
        assert!(bytes_of(&InvokeBody::Json(json!({})), Some(id)).is_err());
    }
}
