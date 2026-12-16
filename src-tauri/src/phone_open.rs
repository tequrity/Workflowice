//! A file for the page to open or share on the phone.

use serde::Serialize;

/// Phone: a temporary copy that the page hands to Android to open in another app.
#[derive(Serialize)]
pub struct PhoneOpen {
    pub path: String,
    pub mime: String,
}

impl PhoneOpen {
    pub fn new(path: &std::path::Path, mime: &str) -> Self {
        Self {
            path: path.to_string_lossy().into_owned(),
            mime: mime.into(),
        }
    }
}
