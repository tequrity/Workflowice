//! What two devices tell each other about themselves while pairing. It comes from a device nobody has let in yet, so it
//! is parsed strictly and shown to the person as a claim.

use super::confirm::{self, POINT};
use crate::store::remote::{Kind, Level};

const VERSION: u8 = 1;
const PHONE: u8 = 1;
const COMPUTER: u8 = 2;
/// In bytes; the transport allows 256 for everything.
const MAX_NAME: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Intro {
    pub kind: Kind,
    pub name: String,
    /// A phone's key for confirming presence. A computer has none.
    pub confirm_key: Option<[u8; POINT]>,
}

/// A name fit for the screen: one line, without characters that change the direction of the text around it, cut to size.
fn tidy(name: &str) -> String {
    let odd = |c: char| {
        c.is_control()
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
    };
    let mut out = String::new();
    for c in name.trim().chars().filter(|c| !odd(*c)) {
        if out.len() + c.len_utf8() > MAX_NAME {
            break;
        }
        out.push(c);
    }
    let out = out.trim().to_string();
    if out.is_empty() { "?".into() } else { out }
}

impl Intro {
    pub fn encode(&self) -> Vec<u8> {
        let mut b = vec![VERSION];
        match &self.confirm_key {
            Some(k) if self.kind == Kind::Phone => {
                b.push(PHONE);
                b.extend_from_slice(k);
            }
            _ => b.push(COMPUTER),
        }
        b.extend_from_slice(tidy(&self.name).as_bytes());
        b
    }

    pub fn parse(b: &[u8]) -> Option<Self> {
        let (kind, confirm_key, name) = match b {
            [VERSION, PHONE, rest @ ..] => {
                let (key, name) = rest.split_first_chunk::<POINT>()?;
                (Kind::Phone, Some(confirm::point(key)?), name)
            }
            [VERSION, COMPUTER, name @ ..] => (Kind::Computer, None, name),
            _ => return None,
        };
        if name.len() > MAX_NAME {
            return None;
        }
        Some(Self {
            kind,
            name: tidy(std::str::from_utf8(name).ok()?),
            confirm_key,
        })
    }
}

/// What the computer says it granted.
pub fn grant(level: Level) -> [u8; 1] {
    [match level {
        Level::None => 0,
        Level::View => 1,
        Level::Control => 2,
    }]
}

pub fn parse_grant(b: &[u8]) -> Level {
    match b {
        [1] => Level::View,
        [2] => Level::Control,
        _ => Level::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn phone(name: &str) -> Intro {
        let mut k = [9; POINT];
        k[0] = 4;
        Intro {
            kind: Kind::Phone,
            name: name.into(),
            confirm_key: Some(k),
        }
    }

    #[test]
    fn introductions_survive_the_way() {
        for i in [
            phone("Телефон"),
            Intro {
                kind: Kind::Computer,
                name: "PC".into(),
                confirm_key: None,
            },
        ] {
            assert_eq!(Intro::parse(&i.encode()), Some(i));
        }
        for l in [Level::None, Level::View, Level::Control] {
            assert_eq!(parse_grant(&grant(l)), l);
        }
        assert_eq!(parse_grant(b"xx"), Level::None);
    }

    #[test]
    fn a_phone_without_a_key_and_anything_malformed_are_refused() {
        let good = phone("P").encode();
        for n in 0..2 + POINT {
            assert_eq!(Intro::parse(&good[..n]), None, "{n}");
        }
        for bad in [
            vec![],
            vec![2, 2, b'x'],
            vec![1, 3, b'x'],
            [&[1, 2], [b'x'; 65].as_slice()].concat(),
            vec![1, 2, 0xff],
        ] {
            assert_eq!(Intro::parse(&bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_name_cannot_disturb_the_text_around_it() {
        let i = Intro {
            kind: Kind::Computer,
            name: format!("a\n\u{202e}b{}", "ж".repeat(200)),
            confirm_key: None,
        };
        let got = Intro::parse(&i.encode()).unwrap().name;
        assert!(got.starts_with("abж") && got.len() <= MAX_NAME, "{got}");
        assert_eq!(Intro::parse(&[1, 2, b'\n']).unwrap().name, "?");
    }
}
