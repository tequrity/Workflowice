//! Connection string from the server (`wfsync1:`) and new-device QR (`wfsync1p:`).
//!
//! Inside is base64url JSON: the server name (`h`), its `IP:port` addresses (`a` — the app connects to them directly,
//! no DNS needed), the CA root (`ca`, DER) — the only root the app trusts for that name. The server string carries a
//! one-time invite code (`c`); the QR carries the vault (`v`), a one-time pairing code (`s`) and the vault encryption
//! key (`k`), which goes from the PC to the phone directly, bypassing the server.

use crate::tr;
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

pub const LINK_PREFIX: &str = "wfsync1:";
pub const PAIR_PREFIX: &str = "wfsync1p:";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Server {
    /// Server name for certificate verification.
    pub h: String,
    /// `IP:port` addresses, in attempt order.
    pub a: Vec<String>,
    /// CA root, DER in base64url. Empty in the short string for the terminal QR, which has only a fingerprint
    /// (`Invite::f`): the device fetches the root from the server and verifies it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub ca: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Invite {
    #[serde(flatten)]
    pub server: Server,
    /// Invite code.
    pub c: String,
    /// SHA-256 of the CA root (base64url), instead of the root itself, in the short string for the terminal QR: with a
    /// large root (RSA) the QR would be taller than the screen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub f: Option<String>,
}

impl Invite {
    /// Root fingerprint if the string is short (no root in it) — then the root must be fetched from the server.
    pub fn fingerprint(&self) -> Option<Vec<u8>> {
        if !self.server.ca.is_empty() {
            return None;
        }
        self.f.as_deref().and_then(|f| decode_b64(f).ok())
    }

    /// Fill in the root received from the server (already checked against the fingerprint).
    pub fn with_root(mut self, der: &[u8]) -> AppResult<Self> {
        self.server.ca = encode_b64(der);
        self.server.check()?;
        Ok(self)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pair {
    #[serde(flatten)]
    pub server: Server,
    pub v: String,
    pub s: String,
    /// Vault key, base64url (32 bytes).
    pub k: String,
    /// Which source this is: `pc` — the desktop app serves sync itself. Absent — a server.
    /// Older versions skip the unknown field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub t: Option<String>,
}

/// Source type in the QR: a PC serving sync.
pub const SOURCE_PC: &str = "pc";

fn b64() -> data_encoding::Encoding {
    data_encoding::BASE64URL_NOPAD
}

pub fn encode_b64(b: &[u8]) -> String {
    b64().encode(b)
}

pub fn decode_b64(s: &str) -> AppResult<Vec<u8>> {
    b64()
        .decode(s.trim_end_matches('=').as_bytes())
        .map_err(|_| AppError::Invalid(tr!(LinkDamaged)))
}

fn bad() -> AppError {
    AppError::Invalid(tr!(NotALink))
}

impl Server {
    fn check(&self) -> AppResult<()> {
        self.check_place()?;
        if self.ca_der()?.len() < 100 {
            return Err(bad());
        }
        Ok(())
    }

    /// Name and addresses (without the root).
    fn check_place(&self) -> AppResult<()> {
        let host_ok = !self.h.is_empty()
            && self.h.len() <= 253
            && self.h.split('.').all(|p| {
                !p.is_empty()
                    && p.len() <= 63
                    && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            });
        if !host_ok || self.a.is_empty() || self.a.len() > 16 {
            return Err(bad());
        }
        for a in &self.a {
            a.parse::<std::net::SocketAddr>().map_err(|_| bad())?;
        }
        Ok(())
    }

    pub fn ca_der(&self) -> AppResult<Vec<u8>> {
        decode_b64(&self.ca)
    }

    pub fn addrs(&self) -> Vec<std::net::SocketAddr> {
        self.a.iter().filter_map(|a| a.parse().ok()).collect()
    }

    /// Port the server answers on (the same for all addresses).
    pub fn port(&self) -> u16 {
        self.addrs().first().map(|a| a.port()).unwrap_or(443)
    }
}

fn decode<T: for<'de> Deserialize<'de>>(s: &str, prefix: &str) -> AppResult<T> {
    let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    let body = s.strip_prefix(prefix).ok_or_else(bad)?;
    let json = decode_b64(body).map_err(|_| bad())?;
    serde_json::from_slice(&json).map_err(|_| bad())
}

fn encode<T: Serialize>(v: &T, prefix: &str) -> String {
    format!(
        "{prefix}{}",
        encode_b64(&serde_json::to_vec(v).unwrap_or_default())
    )
}

pub fn parse_invite(s: &str) -> AppResult<Invite> {
    let i: Invite = decode(s, LINK_PREFIX)?;
    if i.server.ca.is_empty() {
        i.server.check_place()?;
        if i.fingerprint().map(|f| f.len()) != Some(32) {
            return Err(bad());
        }
    } else {
        i.server.check()?;
    }
    if i.c.is_empty() || i.c.len() > 128 {
        return Err(bad());
    }
    Ok(i)
}

pub fn parse_pair(s: &str) -> AppResult<Pair> {
    let p: Pair = decode(s, PAIR_PREFIX)?;
    p.server.check()?;
    if p.v.is_empty() || p.s.is_empty() || decode_b64(&p.k)?.len() != 32 {
        return Err(bad());
    }
    Ok(p)
}

/// The addresses a string or QR leads to. The phone asks for local network access before connecting only if one of them
/// is private.
pub fn addresses(s: &str) -> AppResult<Vec<String>> {
    if s.trim_start().starts_with(PAIR_PREFIX) {
        Ok(parse_pair(s)?.server.a)
    } else {
        Ok(parse_invite(s)?.server.a)
    }
}

pub fn pair_string(p: &Pair) -> String {
    encode(p, PAIR_PREFIX)
}

#[cfg(test)]
pub fn invite_string(i: &Invite) -> String {
    encode(i, LINK_PREFIX)
}

/// QR code as SVG (for the "Add device" screen).
pub fn qr_svg(text: &str) -> AppResult<String> {
    let code = qrcode::QrCode::with_error_correction_level(text.as_bytes(), qrcode::EcLevel::L)
        .map_err(|e| AppError::Other(tr!(QrError, e = e)))?;
    Ok(code
        .render::<qrcode::render::svg::Color>()
        .min_dimensions(320, 320)
        .quiet_zone(true)
        .dark_color(qrcode::render::svg::Color("#000000"))
        .light_color(qrcode::render::svg::Color("#ffffff"))
        .build())
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn server() -> Server {
        Server {
            h: "sync.example.test".into(),
            a: vec!["192.168.1.10:8443".into(), "10.8.0.1:8443".into()],
            ca: encode_b64(&[7u8; 300]),
        }
    }

    #[test]
    fn invite_round_trips_and_tolerates_line_breaks_from_the_terminal() {
        let i = Invite {
            server: server(),
            c: "abcdef".into(),
            f: None,
        };
        let s = invite_string(&i);
        let wrapped = format!("  {}\n{}  ", &s[..30], &s[30..]);
        assert_eq!(parse_invite(&wrapped).unwrap(), i);
    }

    #[test]
    fn garbage_and_foreign_strings_are_rejected_with_a_hint() {
        for s in [
            "",
            "https://sync.example.test",
            "wfsync1:",
            "wfsync1:!!!",
            "wfsync1p:e30",
        ] {
            let e = parse_invite(s).unwrap_err().to_string();
            assert!(e.contains("wfsync1:"), "{s}: {e}");
        }
    }

    #[test]
    fn bad_host_or_address_is_rejected() {
        let mut i = Invite {
            server: server(),
            c: "x".into(),
            f: None,
        };
        i.server.h = "sync lan".into();
        assert!(parse_invite(&invite_string(&i)).is_err());
        let mut i = Invite {
            server: server(),
            c: "x".into(),
            f: None,
        };
        i.server.a = vec!["sync.example.test:443".into()];
        assert!(
            parse_invite(&invite_string(&i)).is_err(),
            "IP:port only — no DNS needed"
        );
    }

    #[test]
    fn pair_requires_a_32_byte_key() {
        let mut p = Pair {
            server: server(),
            v: "vault".into(),
            s: "secret".into(),
            k: encode_b64(&[1u8; 32]),
            t: None,
        };
        assert_eq!(parse_pair(&pair_string(&p)).unwrap(), p);
        p.k = encode_b64(&[1u8; 16]);
        assert!(parse_pair(&pair_string(&p)).is_err());
    }

    #[test]
    fn addresses_are_read_from_both_kinds_of_strings_and_garbage_is_an_error() {
        let i = Invite {
            server: server(),
            c: "abcdef".into(),
            f: None,
        };
        assert_eq!(addresses(&invite_string(&i)).unwrap(), server().a);
        let p = Pair {
            server: server(),
            v: "vault".into(),
            s: "secret".into(),
            k: encode_b64(&[1u8; 32]),
            t: None,
        };
        assert_eq!(
            addresses(&format!(" {}", pair_string(&p))).unwrap(),
            server().a
        );
        assert!(addresses("https://sync.example.test").is_err());
    }

    #[test]
    fn the_source_type_is_optional_and_older_qr_codes_still_parse() {
        let mut p = Pair {
            server: server(),
            v: "vault".into(),
            s: "secret".into(),
            k: encode_b64(&[1u8; 32]),
            t: Some(SOURCE_PC.into()),
        };
        assert_eq!(
            parse_pair(&pair_string(&p)).unwrap().t.as_deref(),
            Some("pc")
        );
        p.t = None;
        let old = pair_string(&p);
        assert!(
            !String::from_utf8(decode_b64(&old[PAIR_PREFIX.len()..]).unwrap())
                .unwrap()
                .contains("\"t\"")
        );
        assert_eq!(parse_pair(&old).unwrap().t, None);
        // An older app version sees a QR with a new field and skips it.
        #[derive(serde::Deserialize)]
        #[allow(dead_code)]
        struct OldPair {
            #[serde(flatten)]
            server: Server,
            v: String,
            s: String,
            k: String,
        }
        p.t = Some(SOURCE_PC.into());
        let with_t = pair_string(&p);
        let json = decode_b64(&with_t[PAIR_PREFIX.len()..]).unwrap();
        assert!(serde_json::from_slice::<OldPair>(&json).is_ok());
    }

    #[test]
    fn pair_payload_fits_a_scannable_qr() {
        // A real CA root (EC P-256) is ~450 bytes of DER; with RSA-2048 — ~900.
        let p = Pair {
            server: Server {
                ca: encode_b64(&[9u8; 950]),
                ..server()
            },
            v: "a".repeat(26),
            s: "b".repeat(32),
            k: encode_b64(&[1u8; 32]),
            t: Some(SOURCE_PC.into()),
        };
        let svg = qr_svg(&pair_string(&p)).unwrap();
        assert!(svg.starts_with("<?xml") || svg.starts_with("<svg"));
    }
}
