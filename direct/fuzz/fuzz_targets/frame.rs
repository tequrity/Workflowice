#![no_main]
//! A frame: never larger than allowed, never read past the end, and encoding gives the same bytes back.
use libfuzzer_sys::fuzz_target;
use workflowice_direct::remote::frame::{Kind, decode, encode, parse_upload};

fuzz_target!(|data: &[u8]| {
    let Some((kind, rest)) = data.split_first() else {
        return;
    };
    let Ok(kind) = Kind::parse(*kind) else { return };
    for max in [kind.max_first(), kind.max_in(), kind.max_out()] {
        if let Ok(Some(f)) = decode(rest, max) {
            assert!(f.len() <= max);
            assert_eq!(encode(f, max).unwrap(), rest[..4 + f.len()]);
            if let Ok((_, open)) = parse_upload(f) {
                assert_eq!(open.len() + 8, f.len());
            }
        }
    }
});
