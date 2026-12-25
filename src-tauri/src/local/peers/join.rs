//! Connecting a computer with a code: the person reads it on one computer and types it on the other, so both are let in
//! at once, with no request to answer.
//!
//! The code has 50 bits. It is stretched with Argon2id and works for ten minutes, once, and for five attempts. The
//! answer is sealed with a key from an ephemeral X25519 exchange, and the code only proves who takes part in it: a
//! recording of the exchange is of no use later, even to someone who works out the code, and stepping into the middle
//! would take guessing the code within its ten minutes. Versions 0.62–0.64 sealed the answer with the code itself, so a
//! recording could be attacked offline at leisure. That exchange is gone since 0.66: such a request is never opened, the
//! person is only told to update that computer.

use std::collections::HashSet;
use std::net::IpAddr;
use std::time::{Duration, Instant};

use ring::agreement::{EphemeralPrivateKey, UnparsedPublicKey, X25519, agree_ephemeral};
use ring::hkdf;
use ring::rand::SystemRandom;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use super::beacon::{Hello, pack, unpack};
use super::{hex32, other};
use crate::crypto::{self, KEY_LEN, KdfParams};
use crate::error::AppResult;

/// How a request of 0.62–0.64 begins.
pub const OLD_JOIN: &[u8; 4] = b"WFJ1";
pub const JOIN2: &[u8; 4] = b"WFJ2";
const WELCOME2: &[u8; 4] = b"WFW2";
const INNER: &[u8; 4] = b"WFI2";

/// How long a join code is valid.
pub const CODE_VALID: Duration = Duration::from_secs(600);
/// Wrong attempts after which the code is withdrawn.
pub const ATTEMPTS: usize = 5;
/// How long a lost answer is repeated to the computer that has just joined.
const REPEAT: Duration = Duration::from_secs(60);
/// Addresses remembered in [`Window::current`] at most.
const CURRENT: usize = 64;

type Key = Zeroizing<[u8; KEY_LEN]>;

/// What the computer that shows the code sends back.
#[derive(Clone, Serialize, Deserialize)]
pub struct Welcome {
    pub id: String,
    pub port: u16,
    pub name: String,
    pub group: String,
}

#[derive(Serialize, Deserialize)]
struct Hello2 {
    #[serde(flatten)]
    hello: Hello,
    /// The ephemeral public key.
    x: String,
}

#[derive(Serialize, Deserialize)]
struct Sealed {
    x: String,
    body: String,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "camelCase")]
pub enum Answer {
    Welcome(Welcome),
    /// The key was removed from the person's computers: come again with a new one. The code still works.
    NewKey,
}

/// The key a join code stands for: slow to guess.
pub fn code_key(code: &str) -> AppResult<Key> {
    let norm: String = code
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    let params = if cfg!(test) {
        KdfParams {
            memory_kib: 64,
            iterations: 1,
            parallelism: 1,
        }
    } else {
        KdfParams {
            memory_kib: 19 * 1024,
            iterations: 2,
            parallelism: 1,
        }
    };
    crypto::derive_key(norm.as_bytes(), b"workflowice peer join v1", params)
}

/// A new join code: 10 letters and digits (50 bits), shown as `XXXXX-XXXXX`.
pub fn new_code() -> String {
    let raw = data_encoding::BASE32_NOPAD.encode(&crypto::random_bytes::<7>());
    let c: String = raw.chars().take(10).collect();
    format!("{}-{}", &c[..5], &c[5..])
}

fn ephemeral() -> AppResult<(EphemeralPrivateKey, String)> {
    let mine = EphemeralPrivateKey::generate(&X25519, &SystemRandom::new()).map_err(other)?;
    let public = mine.compute_public_key().map_err(other)?;
    Ok((mine, crypto::to_hex(public.as_ref())))
}

/// The key of one exchange: from the shared secret, the code and everything both sides have seen.
fn session_key(
    mine: EphemeralPrivateKey,
    theirs: &str,
    code: &[u8; KEY_LEN],
    request: &[u8],
    answer_x: &str,
) -> Option<Key> {
    let theirs = UnparsedPublicKey::new(&X25519, hex32(theirs)?);
    let seen = Sha256::digest(request);
    agree_ephemeral(mine, &theirs, |secret| {
        let info: [&[u8]; 3] = [b"workflowice peer join v2\n", &seen, answer_x.as_bytes()];
        let mut key = Zeroizing::new([0u8; KEY_LEN]);
        hkdf::Salt::new(hkdf::HKDF_SHA256, code)
            .extract(secret)
            .expand(&info, hkdf::HKDF_SHA256)
            .and_then(|k| k.fill(&mut key[..]))
            .ok()
            .map(|()| key)
    })
    .ok()
    .flatten()
}

/// The code being shown, on the computer that shows it.
struct Window {
    code: String,
    key: Key,
    until: Instant,
    wrong: HashSet<[u8; 32]>,
    /// Where current requests came from. 0.65 sends an old one as well when it gets no answer: it isn't outdated.
    current: HashSet<IpAddr>,
}

/// A request that knows the code.
pub struct Knock {
    pub hello: Hello,
    key: Key,
    request: Vec<u8>,
    /// The other side's ephemeral key.
    x: String,
}

impl Knock {
    /// The packet to send back.
    pub fn reply(&self, answer: &Answer) -> Option<Vec<u8>> {
        let (mine, public) = ephemeral().ok()?;
        let key = session_key(mine, &self.x, &self.key, &self.request, &public)?;
        let body = pack(INNER, &key, answer).ok()?;
        let sealed = Sealed {
            x: public,
            body: crypto::to_hex(&body),
        };
        pack(WELCOME2, &self.key, &sealed).ok()
    }
}

#[derive(Default)]
pub struct Pairing {
    window: Option<Window>,
    /// The last code was withdrawn after too many wrong attempts; said until the next one is shown.
    pub guessed: bool,
    /// A computer on 0.62–0.64 tried to join. Anyone on the network can cause this, so it is only a hint.
    pub outdated: bool,
    answered: Option<([u8; 32], Vec<u8>, Instant)>,
}

impl Pairing {
    pub fn open(&mut self, now: Instant) -> AppResult<String> {
        let code = new_code();
        *self = Self {
            window: Some(Window {
                key: code_key(&code)?,
                code: code.clone(),
                until: now + CODE_VALID,
                wrong: HashSet::new(),
                current: HashSet::new(),
            }),
            ..Self::default()
        };
        Ok(code)
    }

    /// The code, while it is valid.
    pub fn code(&self, now: Instant) -> Option<String> {
        let w = self.window.as_ref().filter(|w| w.until > now)?;
        Some(w.code.clone())
    }

    /// The answer already given to this very packet: it was lost on the way.
    pub fn repeat(&self, data: &[u8], now: Instant) -> Option<Vec<u8>> {
        let (hash, reply, at) = self.answered.as_ref()?;
        let same = hash[..] == Sha256::digest(data)[..] && now.duration_since(*at) < REPEAT;
        same.then(|| reply.clone())
    }

    /// A request of 0.62–0.64 came. Its content is not looked at.
    pub fn old_knock(&mut self, from: IpAddr, now: Instant) {
        let open = self.window.as_ref().filter(|w| w.until > now);
        self.outdated |= open.is_some_and(|w| !w.current.contains(&from));
    }

    /// A request to join. A computer repeats its packet while it waits, so the same packet counts as one attempt.
    pub fn knock(&mut self, data: &[u8], from: IpAddr, now: Instant) -> Option<Knock> {
        let w = self.window.as_mut().filter(|w| w.until > now)?;
        if w.current.len() < CURRENT {
            w.current.insert(from);
        }
        let Some(Hello2 { hello, x }) = unpack(JOIN2, &w.key, data) else {
            w.wrong.insert(Sha256::digest(data).into());
            if w.wrong.len() >= ATTEMPTS {
                self.window = None;
                self.guessed = true;
            }
            return None;
        };
        Some(Knock {
            hello,
            key: w.key.clone(),
            request: data.to_vec(),
            x,
        })
    }

    /// A computer joined: the code is used up.
    pub fn done(&mut self, knock: &Knock, reply: &[u8], now: Instant) {
        self.window = None;
        self.outdated = false;
        let hash = Sha256::digest(&knock.request).into();
        self.answered = Some((hash, reply.to_vec(), now));
    }
}

/// The computer where the code was typed.
pub struct Attempt {
    key: Key,
    mine: Option<EphemeralPrivateKey>,
    pub request: Vec<u8>,
}

impl Attempt {
    pub fn new(key: Key, hello: Hello) -> AppResult<Self> {
        let (mine, x) = ephemeral()?;
        let request = pack(JOIN2, &key, &Hello2 { hello, x })?;
        Ok(Self {
            key,
            mine: Some(mine),
            request,
        })
    }

    /// Read a packet that may be the answer.
    pub fn read(&mut self, data: &[u8]) -> Option<Answer> {
        // Opens only for someone who knows the code, so nobody else can use up the one-time key.
        let sealed = unpack::<Sealed>(WELCOME2, &self.key, data)?;
        let mine = self.mine.take()?;
        let key = session_key(mine, &sealed.x, &self.key, &self.request, &sealed.x)?;
        let body = data_encoding::HEXLOWER
            .decode(sealed.body.as_bytes())
            .ok()?;
        unpack(INNER, &key, &body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CODE: &str = "ABCDE-FGHJK";
    const IP: IpAddr = IpAddr::V4(std::net::Ipv4Addr::new(10, 0, 0, 5));

    fn hello() -> Hello {
        Hello::new("id".into(), 7, "laptop".into())
    }

    fn welcome() -> Answer {
        Answer::Welcome(Welcome {
            id: "k".into(),
            port: 5,
            name: "desk".into(),
            group: "the-group-key".into(),
        })
    }

    fn window() -> (Pairing, String) {
        let mut p = Pairing::default();
        let code = p.open(Instant::now()).unwrap();
        (p, code)
    }

    #[test]
    fn a_join_code_reads_the_same_in_any_case_and_with_any_dashes() {
        let c = new_code();
        assert_eq!(c.len(), 11);
        assert_eq!(
            *code_key(&c).unwrap(),
            *code_key(&c.to_lowercase().replace('-', " ")).unwrap()
        );
    }

    #[test]
    fn a_recording_does_not_give_the_group_key_even_with_the_code() {
        let (mut p, code) = window();
        let key = code_key(&code).unwrap();
        let mut b = Attempt::new(key.clone(), hello()).unwrap();
        let knock = p.knock(&b.request, IP, Instant::now()).unwrap();
        let reply = knock.reply(&welcome()).unwrap();
        // The listener has both packets and, later, the code: only the outer layer opens.
        let sealed: Sealed = unpack(WELCOME2, &key, &reply).unwrap();
        let body = data_encoding::HEXLOWER
            .decode(sealed.body.as_bytes())
            .unwrap();
        assert!(unpack::<Answer>(INNER, &key, &body).is_none());
        let (stranger, _) = ephemeral().unwrap();
        let guess = session_key(stranger, &sealed.x, &key, &b.request, &sealed.x).unwrap();
        assert!(unpack::<Answer>(INNER, &guess, &body).is_none());
        // The computer that asked reads it.
        assert!(matches!(b.read(&reply), Some(Answer::Welcome(w)) if w.group == "the-group-key"));
    }

    #[test]
    fn an_answer_to_another_request_is_not_accepted() {
        let (mut p, code) = window();
        let key = code_key(&code).unwrap();
        let first = Attempt::new(key.clone(), hello()).unwrap();
        let mut second = Attempt::new(key, hello()).unwrap();
        let reply = p
            .knock(&first.request, IP, Instant::now())
            .and_then(|k| k.reply(&welcome()))
            .unwrap();
        assert!(second.read(&reply).is_none());
    }

    #[test]
    fn a_repeated_wrong_packet_is_one_attempt_and_the_code_is_withdrawn_after_five() {
        let (mut p, _) = window();
        let now = Instant::now();
        for i in 0..ATTEMPTS {
            assert!(p.code(now).is_some() && !p.guessed);
            let a = Attempt::new(code_key(&format!("{CODE}{i}")).unwrap(), hello()).unwrap();
            for _ in 0..10 {
                assert!(p.knock(&a.request, IP, now).is_none());
            }
        }
        assert!(p.code(now).is_none() && p.guessed);
        // A new code starts over.
        p.open(now).unwrap();
        assert!(p.code(now).is_some() && !p.guessed);
    }

    #[test]
    fn a_used_or_expired_code_opens_nothing_but_a_lost_answer_is_repeated() {
        let (mut p, code) = window();
        let now = Instant::now();
        let a = Attempt::new(code_key(&code).unwrap(), hello()).unwrap();
        assert!(p.knock(&a.request, IP, now + CODE_VALID).is_none());
        let knock = p.knock(&a.request, IP, now).unwrap();
        p.done(&knock, b"reply", now);
        assert!(p.knock(&a.request, IP, now).is_none() && p.code(now).is_none());
        assert_eq!(p.repeat(&a.request, now).as_deref(), Some(&b"reply"[..]));
        assert!(p.repeat(&a.request, now + REPEAT).is_none());
    }

    #[test]
    fn an_old_request_opens_nothing_and_only_says_that_the_computer_is_outdated() {
        let now = Instant::now();
        let mut p = Pairing::default();
        p.old_knock(IP, now);
        assert!(!p.outdated, "no code is shown");
        let code = p.open(now).unwrap();
        let old = pack(OLD_JOIN, &code_key(&code).unwrap(), &hello()).unwrap();
        // Even with the right code inside.
        assert!(p.knock(&old, IP, now).is_none());
        p.old_knock(IP, now);
        assert!(!p.outdated, "0.65 sends both");
        p.old_knock([10, 0, 0, 9].into(), now);
        assert!(p.outdated && p.code(now).is_some());
        p.open(now).unwrap();
        assert!(!p.outdated);
    }
}
