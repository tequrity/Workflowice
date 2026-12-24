#![no_main]
//! Pairing messages, QR texts and typed codes: whatever is accepted means exactly what was written.
use libfuzzer_sys::fuzz_target;
use workflowice_direct::remote::pairing::{Code, Hello, Invitation, MAX_INFO, Reply};

fuzz_target!(|data: &[u8]| {
    if let Ok(h) = Hello::parse(data) {
        assert!(h.info.len() <= MAX_INFO);
        assert_eq!(h.encode(), data);
    }
    if let Ok(r) = Reply::parse(data) {
        assert!(r.info.len() <= MAX_INFO);
        assert_eq!(r.encode(), data);
    }
    if let Ok(s) = std::str::from_utf8(data) {
        if let Ok(i) = Invitation::parse_qr(s) {
            assert_eq!(i.qr_text().unwrap(), s.trim());
        }
        if let Ok(c) = Code::parse(s) {
            assert_eq!(Code::parse(&c.to_string()).unwrap(), c);
        }
    }
});
