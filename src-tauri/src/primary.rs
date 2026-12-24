//! Linux primary selection: text selected in the Flow terminal can be pasted with the middle mouse button, here and in
//! other applications. The webview can't do this itself, since JavaScript only writes to the regular clipboard. Windows
//! and macOS have no such buffer, so this does nothing there.

/// One clipboard object for the whole app run: on Linux the selection lives only as long as its owner, so a temporary
/// object would drop it right after writing.
#[cfg(target_os = "linux")]
static CLIPBOARD: std::sync::Mutex<Option<arboard::Clipboard>> = std::sync::Mutex::new(None);

#[cfg(target_os = "linux")]
pub fn set(text: &str) -> Result<(), String> {
    use arboard::{LinuxClipboardKind, SetExtLinux};
    let mut g = CLIPBOARD.lock().map_err(|e| e.to_string())?;
    if g.is_none() {
        *g = Some(arboard::Clipboard::new().map_err(|e| e.to_string())?);
    }
    let c = g.as_mut().ok_or("clipboard is unavailable")?;
    c.set()
        .clipboard(LinuxClipboardKind::Primary)
        .text(text.to_string())
        .map_err(|e| e.to_string())
}

#[cfg(not(target_os = "linux"))]
pub fn set(_text: &str) -> Result<(), String> {
    Ok(())
}

/// Text from the regular clipboard, for the paste keys the webview does not handle itself (see `pasteUnlessNative` in the
/// UI). Nothing on other systems: there the webview always does.
#[cfg(target_os = "linux")]
pub fn clipboard_text() -> Result<String, String> {
    match arboard::Clipboard::new().and_then(|mut c| c.get_text()) {
        Err(arboard::Error::ContentNotAvailable) => Ok(String::new()),
        r => r.map_err(|e| e.to_string()),
    }
}

#[cfg(not(target_os = "linux"))]
pub fn clipboard_text() -> Result<String, String> {
    Ok(String::new())
}

/// A picture in the regular clipboard (a screenshot) as PNG; `None` if there is none.
#[cfg(target_os = "linux")]
pub fn clipboard_png() -> Option<Vec<u8>> {
    let img = arboard::Clipboard::new().ok()?.get_image().ok()?;
    let (w, h) = (
        u32::try_from(img.width).ok()?,
        u32::try_from(img.height).ok()?,
    );
    let buf = image::RgbaImage::from_raw(w, h, img.bytes.into_owned())?;
    let mut out = std::io::Cursor::new(Vec::new());
    buf.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

#[cfg(not(target_os = "linux"))]
pub fn clipboard_png() -> Option<Vec<u8>> {
    None
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    /// Manual check on a live session (replaces the user's selection): `cargo test primary -- --ignored`.
    #[test]
    #[ignore]
    fn selection_reaches_the_middle_button() {
        use arboard::{GetExtLinux, LinuxClipboardKind};
        super::set("перевірка Workflowice").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        let got = arboard::Clipboard::new()
            .unwrap()
            .get()
            .clipboard(LinuxClipboardKind::Primary)
            .text()
            .unwrap();
        assert_eq!(got, "перевірка Workflowice");
    }

    /// Manual check as well: replaces the user's clipboard.
    #[test]
    #[ignore]
    fn the_regular_clipboard_is_read_for_the_paste_keys() {
        let mut owner = arboard::Clipboard::new().unwrap();
        owner.set_text("вставка Workflowice").unwrap();
        assert_eq!(super::clipboard_text().unwrap(), "вставка Workflowice");
    }
}
