//! `%XX` decoding (request headers, links in notes) — shared by commands and notes.

/// Decodes `%XX` into UTF-8; broken sequences are left as is.
pub fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Ok(v) =
                u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("zz"), 16)
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::decode as percent_decode;

    #[test]
    fn percent_decode_handles_utf8_and_broken_sequences() {
        assert_eq!(
            percent_decode("%D1%81%D0%BA%D1%80%D1%96%D0%BD%201.png"),
            "скрін 1.png"
        );
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(percent_decode("%zz"), "%zz");
    }
}
