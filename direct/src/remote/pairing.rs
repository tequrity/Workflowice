//! Pairing: how two devices come to know each other's keys.
//!
//! The invitation (a QR code, or an address with a short typed code) only opens the door. What protects against
//! somebody in the middle is the person: both screens show four words derived from both keys and from random numbers
//! that neither side could choose after seeing the other's. Nothing is pinned until both people have said yes. The
//! exact messages and the reasons are in `docs/dev/remote-session.md`; do not change one without the other.

use super::{
    client::Client,
    frame::{Cut, FrameRx, FrameTx},
    host::Shared,
    *,
};
use ring::{
    digest, hmac,
    rand::{SecureRandom, SystemRandom},
};
use std::{
    net::{Ipv4Addr, Ipv6Addr},
    sync::LazyLock,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::oneshot,
    task::JoinHandle,
    time::{Instant, sleep_until, timeout},
};

/// How long a window stays open at most.
pub const WINDOW: Duration = Duration::from_secs(10 * 60);
/// Wrong codes after which the window closes.
pub const ATTEMPTS: u32 = 5;
/// The largest device description or grant.
pub const MAX_INFO: usize = 256;
/// Addresses in one QR code.
pub const MAX_ADDRS: usize = 8;

const VERSION: u8 = 1;
const MAX_MESSAGE: usize = 1024;
/// How long one machine step may take.
const STEP: Duration = Duration::from_secs(10);
/// How long the people may take to compare the words.
const DECISION: Duration = Duration::from_secs(5 * 60);
const BINDING_LABEL: &[u8] = b"workflowice/remote-pair/1 binding";

/// 2048 English words, sorted, no two alike in their first four letters (BIP-39, MIT; the source and the checksum are
/// in `docs/dev/remote-session.md`).
static WORDS: LazyLock<Vec<&'static str>> =
    LazyLock::new(|| include_str!("words.txt").lines().collect());

/// The four words a person compares: 44 bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Words(pub [u16; 4]);

impl Words {
    pub fn list(&self) -> [&'static str; 4] {
        self.0.map(|i| WORDS[usize::from(i & 2047)])
    }
}

impl fmt::Display for Words {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.list().join(" "))
    }
}

/// Everything the words depend on. Every field has a fixed length, so two different transcripts never give the same
/// bytes. Names and other free text stay out on purpose: a middleman could vary them until the words match.
pub(super) struct Transcript {
    pub host: EndpointId,
    pub client: EndpointId,
    pub commit: [u8; 32],
    pub client_nonce: [u8; 32],
    pub host_nonce: [u8; 32],
}

impl Transcript {
    pub fn words(&self) -> Words {
        let h = sha256(&[
            b"workflowice/remote-pair/1 words\0",
            self.host.as_bytes(),
            self.client.as_bytes(),
            &self.commit,
            &self.client_nonce,
            &self.host_nonce,
        ]);
        let bits = h[..8]
            .iter()
            .fold(0u64, |acc, b| (acc << 8) | u64::from(*b));
        Words([53, 42, 31, 20].map(|shift| ((bits >> shift) & 2047) as u16))
    }
}

/// The client's promise of its nonce, made before it sees the host's.
pub(super) fn commitment(host: &EndpointId, client: &EndpointId, nonce: &[u8; 32]) -> [u8; 32] {
    sha256(&[
        b"workflowice/remote-pair/1 commit\0",
        host.as_bytes(),
        client.as_bytes(),
        nonce,
    ])
}

fn sha256(parts: &[&[u8]]) -> [u8; 32] {
    let mut c = digest::Context::new(&digest::SHA256);
    for p in parts {
        c.update(p);
    }
    let mut out = [0u8; 32];
    out.copy_from_slice(c.finish().as_ref());
    out
}

pub(super) fn random<const N: usize>() -> Result<[u8; N]> {
    let mut b = [0u8; N];
    SystemRandom::new()
        .fill(&mut b)
        .map_err(|_| system("no random numbers"))?;
    Ok(b)
}

/// What the invitation carries: 128 random bits in a QR code, or a short code a person types.
#[derive(Clone, PartialEq, Eq)]
pub(super) enum Secret {
    Qr([u8; 16]),
    Code(Code),
}

/// Whose proof it is.
#[derive(Clone, Copy)]
pub(super) enum Role {
    Client,
    Host,
}

impl Secret {
    fn key(&self) -> hmac::Key {
        let bytes = match self {
            Self::Qr(s) => [b"qr\0".as_slice(), s].concat(),
            Self::Code(c) => [b"code\0".as_slice(), &c.0].concat(),
        };
        hmac::Key::new(hmac::HMAC_SHA256, &bytes)
    }

    fn message(role: Role, binding: &[u8; 32], commit: &[u8; 32], nonce: &[u8; 32]) -> Vec<u8> {
        let label: &[u8] = match role {
            Role::Client => b"workflowice/remote-pair/1 client proof\0",
            Role::Host => b"workflowice/remote-pair/1 host proof\0",
        };
        [label, binding, commit, nonce].concat()
    }

    /// Shows knowledge of the secret on this connection only: `binding` differs on every other one. The client does
    /// not know the host's nonce yet and passes zeros.
    pub fn prove(
        &self,
        role: Role,
        binding: &[u8; 32],
        commit: &[u8; 32],
        nonce: &[u8; 32],
    ) -> [u8; 32] {
        let tag = hmac::sign(&self.key(), &Self::message(role, binding, commit, nonce));
        let mut out = [0u8; 32];
        out.copy_from_slice(tag.as_ref());
        out
    }

    /// Compares in constant time.
    fn check(
        &self,
        role: Role,
        binding: &[u8; 32],
        commit: &[u8; 32],
        nonce: &[u8; 32],
        proof: &[u8; 32],
    ) -> bool {
        let m = Self::message(role, binding, commit, nonce);
        hmac::verify(&self.key(), &m, proof).is_ok()
    }
}

/// A typed code: 8 characters, 40 random bits, without letters that look like digits.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Code([u8; 8]);

const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

impl Code {
    fn new() -> Result<Self> {
        // 256 is a multiple of 32, so the remainder is not biased.
        Ok(Self(random::<8>()?.map(|b| ALPHABET[usize::from(b % 32)])))
    }

    /// Forgives case, spaces, dashes and the usual mix-ups (O for 0, I and L for 1).
    pub fn parse(s: &str) -> Result<Self> {
        let mut out = [0u8; 8];
        let mut n = 0;
        for c in s.chars().filter(|c| !c.is_whitespace() && *c != '-') {
            let c = match c.to_ascii_uppercase() {
                'O' => '0',
                'I' | 'L' => '1',
                c => c,
            };
            let b = u8::try_from(c).map_err(|_| Error::Protocol("not a code"))?;
            if !ALPHABET.contains(&b) || n == out.len() {
                return Err(Error::Protocol("not a code"));
            }
            out[n] = b;
            n += 1;
        }
        if n < out.len() {
            return Err(Error::Protocol("not a code"));
        }
        Ok(Self(out))
    }
}

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, b) in self.0.iter().enumerate() {
            if i == 4 {
                f.write_str("-")?;
            }
            write!(f, "{}", char::from(*b))?;
        }
        Ok(())
    }
}

impl fmt::Debug for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Code(..)")
    }
}

/// What the client needs to knock.
#[derive(Clone, PartialEq, Eq)]
pub enum Invitation {
    /// From a QR code.
    Qr {
        host: EndpointId,
        addrs: Vec<SocketAddr>,
        secret: [u8; 16],
    },
    /// An address and a code, both typed by the person.
    Code { addr: SocketAddr, code: Code },
}

impl fmt::Debug for Invitation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Qr { host, .. } => write!(f, "Invitation::Qr({}, ..)", host.fmt_short()),
            Self::Code { addr, .. } => write!(f, "Invitation::Code({addr}, ..)"),
        }
    }
}

const QR_PREFIX: &str = "WFREMOTE1:";

impl Invitation {
    /// The text of the QR code (capital letters and digits only, which keeps the picture small). `None` for a typed
    /// code: that one is shown as it is.
    pub fn qr_text(&self) -> Option<String> {
        let Self::Qr {
            host,
            addrs,
            secret,
        } = self
        else {
            return None;
        };
        let mut b = Vec::new();
        b.extend_from_slice(host.as_bytes());
        b.extend_from_slice(secret);
        for a in addrs.iter().take(MAX_ADDRS) {
            match a.ip() {
                IpAddr::V4(ip) => {
                    b.push(4);
                    b.extend_from_slice(&ip.octets());
                }
                IpAddr::V6(ip) => {
                    b.push(6);
                    b.extend_from_slice(&ip.octets());
                }
            }
            b.extend_from_slice(&a.port().to_be_bytes());
        }
        Some(format!(
            "{QR_PREFIX}{}",
            data_encoding::BASE32_NOPAD.encode(&b)
        ))
    }

    /// Reads the text of a QR code.
    pub fn parse_qr(s: &str) -> Result<Self> {
        const BAD: Error = Error::Protocol("not an invitation");
        let s = s.trim().strip_prefix(QR_PREFIX).ok_or(BAD)?;
        // The longest valid text, so that a huge one is not even decoded.
        if s.len() > (48 + MAX_ADDRS * 19) * 8 / 5 + 8 {
            return Err(BAD);
        }
        let b = data_encoding::BASE32_NOPAD
            .decode(s.as_bytes())
            .map_err(|_| BAD)?;
        let (host, rest) = b.split_first_chunk::<32>().ok_or(BAD)?;
        let host = EndpointId::from_bytes(host).map_err(|_| BAD)?;
        let (secret, mut rest) = rest.split_first_chunk::<16>().ok_or(BAD)?;
        let mut addrs = Vec::new();
        while let Some((family, tail)) = rest.split_first() {
            let (ip, tail): (IpAddr, _) = match family {
                4 => {
                    let (ip, t) = tail.split_first_chunk::<4>().ok_or(BAD)?;
                    (Ipv4Addr::from(*ip).into(), t)
                }
                6 => {
                    let (ip, t) = tail.split_first_chunk::<16>().ok_or(BAD)?;
                    (Ipv6Addr::from(*ip).into(), t)
                }
                _ => return Err(BAD),
            };
            let (port, tail) = tail.split_first_chunk::<2>().ok_or(BAD)?;
            addrs.push(SocketAddr::new(ip, u16::from_be_bytes(*port)));
            rest = tail;
        }
        if addrs.is_empty() || addrs.len() > MAX_ADDRS {
            return Err(BAD);
        }
        Ok(Self::Qr {
            host,
            addrs,
            secret: *secret,
        })
    }
}

/// Client → host: the promise of a nonce, the proof of the secret, a description of the device.
#[derive(Debug, PartialEq, Eq)]
pub struct Hello {
    pub commit: [u8; 32],
    pub proof: [u8; 32],
    pub info: Vec<u8>,
}

impl Hello {
    pub fn encode(&self) -> Vec<u8> {
        [&[VERSION], self.commit.as_slice(), &self.proof, &self.info].concat()
    }
    pub fn parse(b: &[u8]) -> Result<Self> {
        let (version, rest) = b.split_first().ok_or(Error::Protocol("empty hello"))?;
        if *version != VERSION {
            return Err(Error::Protocol("another version of pairing"));
        }
        let (commit, proof, info) = two_and_info(rest)?;
        Ok(Self {
            commit,
            proof,
            info,
        })
    }
}

/// Host → client: its nonce, its own proof of the secret, a description of the computer.
#[derive(Debug, PartialEq, Eq)]
pub struct Reply {
    pub nonce: [u8; 32],
    pub proof: [u8; 32],
    pub info: Vec<u8>,
}

impl Reply {
    pub fn encode(&self) -> Vec<u8> {
        [self.nonce.as_slice(), &self.proof, &self.info].concat()
    }
    pub fn parse(b: &[u8]) -> Result<Self> {
        let (nonce, proof, info) = two_and_info(b)?;
        Ok(Self { nonce, proof, info })
    }
}

fn two_and_info(b: &[u8]) -> Result<([u8; 32], [u8; 32], Vec<u8>)> {
    const SHORT: Error = Error::Protocol("short pairing message");
    let (one, rest) = b.split_first_chunk::<32>().ok_or(SHORT)?;
    let (two, info) = rest.split_first_chunk::<32>().ok_or(SHORT)?;
    if info.len() > MAX_INFO {
        return Err(Error::TooLarge);
    }
    Ok((*one, *two, info.to_vec()))
}

/// What the person will use to start pairing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// A QR code for a phone.
    Qr,
    /// An address and a short code for another computer.
    Code,
}

pub struct PairingOptions {
    pub mode: Mode,
    /// Sent to a device that knows the code: what this computer is called. At most [`MAX_INFO`] bytes.
    pub info: Vec<u8>,
    /// How long the window stays open; never longer than [`WINDOW`].
    pub window: Duration,
}

impl PairingOptions {
    pub fn new(mode: Mode, info: Vec<u8>) -> Self {
        Self {
            mode,
            info,
            window: WINDOW,
        }
    }
}

/// The state of an open window, on the host.
pub(super) struct Window {
    id: u64,
    secret: Secret,
    info: Vec<u8>,
    until: Instant,
    failures: u32,
    /// The answer to whoever waits in [`PairingWindow::wait`].
    result: oneshot::Sender<Result<PairRequest>>,
    /// Dropped with the window: stops the task that guards it.
    _open: oneshot::Sender<()>,
}

/// An open pairing window. Good for one device; dropping it closes the window.
pub struct PairingWindow {
    id: u64,
    shared: Arc<Shared>,
    invitation: Invitation,
    result: oneshot::Receiver<Result<PairRequest>>,
    _guard: JoinHandle<()>,
}

impl PairingWindow {
    /// What to show: a QR code or a code. In code mode the address in it is one of this computer's; a person may use
    /// any other from `Host::addrs`.
    pub fn invitation(&self) -> &Invitation {
        &self.invitation
    }

    /// Wait for a device that knows the secret. An error means the window is closed: expired, too many wrong codes,
    /// or the one device it was good for broke off.
    pub async fn wait(&mut self) -> Result<PairRequest> {
        (&mut self.result).await.unwrap_or(Err(Error::Closed))
    }
}

impl Drop for PairingWindow {
    fn drop(&mut self) {
        close_window(&self.shared, Some(self.id), Error::Closed);
    }
}

pub(super) fn window_open(shared: &Shared) -> bool {
    lock(&shared.window)
        .as_ref()
        .is_some_and(|w| Instant::now() < w.until)
}

/// Close the window (`id` — only this one, `None` — whichever is open) and say why.
pub(super) fn close_window(shared: &Shared, id: Option<u64>, why: Error) {
    let mut w = lock(&shared.window);
    if w.as_ref().is_some_and(|w| id.is_none_or(|id| w.id == id))
        && let Some(w) = w.take()
    {
        let _ = w.result.send(Err(why));
    }
}

pub(super) async fn open(
    ep: &Endpoint,
    shared: &Arc<Shared>,
    bound: SocketAddr,
    mut addrs: Vec<SocketAddr>,
    options: PairingOptions,
) -> Result<PairingWindow> {
    if options.info.len() > MAX_INFO {
        return Err(Error::TooLarge);
    }
    let first = *addrs.first().ok_or(system("no address to offer"))?;
    addrs.truncate(MAX_ADDRS);
    close_window(shared, None, Error::Closed);
    let (secret, invitation, lookup) = match options.mode {
        Mode::Qr => {
            let secret = random()?;
            let invitation = Invitation::Qr {
                host: shared.id,
                addrs,
                secret,
            };
            (Secret::Qr(secret), invitation, None)
        }
        Mode::Code => {
            let code = Code::new()?;
            // The device does not know our key yet and iroh cannot call without one: it asks over TCP. The same port
            // number if it is free, because a firewall rule is then easier; the answer names the UDP port anyway.
            let lookup = match TcpListener::bind(bound).await {
                Ok(l) => l,
                Err(_) => TcpListener::bind((bound.ip(), 0)).await.map_err(system)?,
            };
            let port = lookup.local_addr().map_err(system)?.port();
            let invitation = Invitation::Code {
                addr: SocketAddr::new(first.ip(), port),
                code,
            };
            (Secret::Code(code), invitation, Some(lookup))
        }
    };
    let id = u64::from_be_bytes(random()?);
    let until = Instant::now() + options.window.min(WINDOW);
    let (result, waiting) = oneshot::channel();
    let (open, closed) = oneshot::channel::<()>();
    *lock(&shared.window) = Some(Window {
        id,
        secret,
        info: options.info,
        until,
        failures: 0,
        result,
        _open: open,
    });
    ep.set_alpns(vec![SESSION_ALPN.to_vec(), PAIR_ALPN.to_vec()]);
    let guard = tokio::spawn({
        let (ep, shared) = (ep.clone(), shared.clone());
        async move {
            tokio::select! {
                () = sleep_until(until) => close_window(&shared, Some(id), Error::Expired),
                _ = closed => {}
                () = answer_lookups(lookup, bound.port(), &shared) => {}
            }
            // A newer window may be open by now; then the protocol stays on offer.
            let w = lock(&shared.window);
            if w.is_none() {
                ep.set_alpns(vec![SESSION_ALPN.to_vec()]);
            }
        }
    });
    Ok(PairingWindow {
        id,
        shared: shared.clone(),
        invitation,
        result: waiting,
        _guard: guard,
    })
}

const LOOKUP_ASK: &[u8; 8] = b"WFPAIR1?";
const LOOKUP_ANSWER: &[u8; 8] = b"WFPAIR1!";
const LOOKUP_STEP: Duration = Duration::from_secs(3);

/// Tells whoever asks (from an allowed address, while the window is open) the public key and UDP port of this host. Nothing vouches
/// for the answer and nothing needs to: the words depend on the key, so a false one shows.
async fn answer_lookups(listener: Option<TcpListener>, port: u16, shared: &Arc<Shared>) {
    let Some(listener) = listener else {
        return std::future::pending().await;
    };
    let seats = Seats::new(4, 2);
    loop {
        let Ok((mut tcp, from)) = listener.accept().await else {
            // Out of descriptors, for one: do not spin.
            tokio::time::sleep(Duration::from_millis(200)).await;
            continue;
        };
        let ip = from.ip().to_canonical();
        if !shared.allowed(ip) {
            continue;
        }
        let Some(seat) = seats.take(ip) else { continue };
        let id = shared.id;
        tokio::spawn(async move {
            let _seat = seat;
            let _ = timeout(LOOKUP_STEP, async {
                let mut ask = [0u8; 8];
                tcp.read_exact(&mut ask).await?;
                if &ask == LOOKUP_ASK {
                    let answer =
                        [LOOKUP_ANSWER.as_slice(), id.as_bytes(), &port.to_be_bytes()].concat();
                    tcp.write_all(&answer).await?;
                }
                tcp.shutdown().await
            })
            .await;
        });
    }
}

/// The key of the host at `addr` and the address to call it on: the same computer, the UDP port from the answer.
async fn lookup(addr: SocketAddr) -> Result<(EndpointId, SocketAddr)> {
    let ask = async {
        let mut tcp = TcpStream::connect(addr).await?;
        tcp.write_all(LOOKUP_ASK).await?;
        let mut answer = [0u8; 42];
        tcp.read_exact(&mut answer).await?;
        Ok::<_, std::io::Error>(answer)
    };
    let answer = timeout(LOOKUP_STEP, ask)
        .await
        .map_err(|_| Error::Timeout)?
        .map_err(|e| Error::Unreachable(e.to_string()))?;
    let (key, port) = answer
        .strip_prefix(LOOKUP_ANSWER)
        .and_then(|rest| rest.split_first_chunk::<32>())
        .and_then(|(k, p)| Some((k, u16::from_be_bytes(p.try_into().ok()?))))
        .filter(|(_, port)| *port != 0)
        .ok_or(Error::Protocol("not a pairing host"))?;
    let key = EndpointId::from_bytes(key).map_err(|_| Error::Protocol("not a key"))?;
    Ok((key, SocketAddr::new(addr.ip(), port)))
}

/// The host's half, for one connection.
pub(super) async fn serve(shared: &Arc<Shared>, conn: &Connection, ip: IpAddr) {
    let Some(_seat) = shared.pair_seats.take(ip) else {
        conn.close(close::REFUSED.into(), b"");
        return;
    };
    let code = match serve_steps(shared, conn).await {
        Ok(()) => {
            // The request is with the caller now; it holds the streams and closes the connection.
            conn.closed().await;
            return;
        }
        Err(Error::WrongCode) => close::WRONG_CODE,
        Err(_) => close::REFUSED,
    };
    conn.close(code.into(), b"");
}

async fn serve_steps(shared: &Arc<Shared>, conn: &Connection) -> Result<()> {
    let client = conn.remote_id();
    let binding = binding(conn, BINDING_LABEL, &shared.id, &client)?;
    let (send, recv) = timeout(STEP, conn.accept_bi())
        .await
        .map_err(|_| Error::Timeout)??;
    if recv.is_0rtt() {
        return Err(Error::Refused);
    }
    let mut tx = FrameTx::new(send, MAX_MESSAGE, STEP, Cut::default());
    let mut rx = FrameRx::new(recv, MAX_MESSAGE, STEP, Cut::default());
    rx.gap = Some(STEP);
    let hello = rx.next().await?.ok_or(Error::Truncated)?;
    // From here on the window is spent: whoever knows the secret gets one try at the words, not as many as it likes.
    let window = spend(shared, &hello, &binding)?;
    let r = after_proof(shared, conn, &window, &hello, &binding, (&mut tx, &mut rx)).await;
    let request = r.map(|(info, words)| PairRequest {
        key: client,
        info,
        words,
        tx,
        rx,
        conn: Closer(conn.clone()),
    });
    let failed = request.as_ref().err().cloned();
    // If nobody waits any more, the request is dropped here and its connection closed.
    let _ = window.result.send(request);
    failed.map_or(Ok(()), Err)
}

/// Check the proof and take the window. A wrong one counts; the fifth closes the window.
fn spend(shared: &Shared, hello: &[u8], binding: &[u8; 32]) -> Result<Window> {
    let mut slot = lock(&shared.window);
    let w = slot.as_mut().ok_or(Error::Refused)?;
    if Instant::now() >= w.until {
        return Err(Error::Expired);
    }
    let right = Hello::parse(hello).is_ok_and(|h| {
        w.secret
            .check(Role::Client, binding, &h.commit, &[0; 32], &h.proof)
    });
    if right {
        return slot.take().ok_or(Error::Refused);
    }
    w.failures += 1;
    if w.failures >= ATTEMPTS
        && let Some(w) = slot.take()
    {
        log::warn!("remote: {ATTEMPTS} wrong pairing codes, the window is closed");
        let _ = w.result.send(Err(Error::TooManyAttempts));
    }
    Err(Error::WrongCode)
}

async fn after_proof(
    shared: &Shared,
    conn: &Connection,
    window: &Window,
    hello: &[u8],
    binding: &[u8; 32],
    (tx, rx): (&mut FrameTx, &mut FrameRx),
) -> Result<(Vec<u8>, Words)> {
    let hello = Hello::parse(hello)?;
    let client = conn.remote_id();
    let nonce = random()?;
    let reply = Reply {
        nonce,
        proof: window
            .secret
            .prove(Role::Host, binding, &hello.commit, &nonce),
        info: window.info.clone(),
    };
    tx.send(&reply.encode()).await?;
    let opened = rx.next().await?.ok_or(Error::Truncated)?;
    let client_nonce =
        <[u8; 32]>::try_from(opened.as_slice()).map_err(|_| Error::Protocol("not a nonce"))?;
    if commitment(&shared.id, &client, &client_nonce) != hello.commit {
        return Err(Error::Protocol("the promised number was changed"));
    }
    let transcript = Transcript {
        host: shared.id,
        client,
        commit: hello.commit,
        client_nonce,
        host_nonce: nonce,
    };
    Ok((hello.info, transcript.words()))
}

/// Closes the connection when dropped, unless the pairing was finished.
struct Closer(Connection);

impl Drop for Closer {
    fn drop(&mut self) {
        self.0.close(close::BYE.into(), b"");
    }
}

/// On the host: a device that knows the secret is asking to be let in. Show [`words`](Self::words) and let the person
/// compare them with the device's screen before anything else. Dropping the request turns the device away.
pub struct PairRequest {
    key: EndpointId,
    info: Vec<u8>,
    words: Words,
    tx: FrameTx,
    rx: FrameRx,
    conn: Closer,
}

impl fmt::Debug for PairRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PairRequest({})", self.key.fmt_short())
    }
}

impl PairRequest {
    pub fn key(&self) -> EndpointId {
        self.key
    }
    /// What the device says about itself. Not verified: treat it as text from a stranger.
    pub fn info(&self) -> &[u8] {
        &self.info
    }
    pub fn words(&self) -> Words {
        self.words
    }
    /// Resolves when the device has gone away, to take the question off the screen.
    pub async fn gone(&self) {
        self.conn.0.closed().await;
    }

    /// The person on this computer has compared the words and said yes. Waits for the same from the other side. Only
    /// after `Ok` may the key be stored and given to `Host::add`; then call [`Approved::done`].
    pub async fn approve(mut self) -> Result<Approved> {
        self.rx.gap = Some(DECISION);
        let conn = self.conn.0.clone();
        match self.rx.next().await {
            Ok(Some(m)) if m == [1] => Ok(Approved {
                key: self.key,
                info: self.info,
                tx: self.tx,
                conn: self.conn,
            }),
            Ok(_) => Err(Error::Protocol("not a decision")),
            Err(e) => Err(why(&conn, e).await),
        }
    }

    /// The person on this computer said no (or the words differ).
    pub fn refuse(self) {
        self.conn.0.close(close::DECLINED.into(), b"");
    }
}

/// Both people agreed; the device waits to hear that it is in.
pub struct Approved {
    pub key: EndpointId,
    pub info: Vec<u8>,
    tx: FrameTx,
    conn: Closer,
}

impl fmt::Debug for Approved {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Approved({})", self.key.fmt_short())
    }
}

impl Approved {
    /// The key is stored. `grant` tells the device what it was given (the level, for its interface only). An error
    /// means the device may not have heard and will have to pair again; the key here is valid either way.
    pub async fn done(mut self, grant: &[u8]) -> Result<()> {
        if grant.len() > MAX_INFO {
            return Err(Error::TooLarge);
        }
        self.tx.send(&[&[1], grant].concat()).await?;
        // The device closes the connection once it has read this.
        timeout(STEP, self.conn.0.closed())
            .await
            .map_err(|_| Error::Timeout)?;
        Ok(())
    }
}

/// The reason the other side closed the connection, if it did; otherwise `e`. The end of a stream may arrive a moment
/// before the reason, so that is worth a short wait: "wrong code" tells a person more than "cut off".
async fn why(conn: &Connection, e: Error) -> Error {
    if !matches!(e, Error::Closed | Error::Truncated) {
        return e;
    }
    match timeout(Duration::from_millis(500), conn.closed()).await {
        Ok(reason) => reason.into(),
        Err(_) => e,
    }
}

/// On the client: the host knows the secret as well. Show [`words`](Self::words) and let the person compare them with
/// the computer's screen. Dropping the offer ends pairing.
pub struct PairOffer {
    key: EndpointId,
    addrs: Vec<SocketAddr>,
    info: Vec<u8>,
    words: Words,
    tx: FrameTx,
    rx: FrameRx,
    conn: Closer,
}

impl fmt::Debug for PairOffer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PairOffer({})", self.key.fmt_short())
    }
}

/// The client's result: only now may the host's key be stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paired {
    pub host: EndpointId,
    pub addrs: Vec<SocketAddr>,
    pub info: Vec<u8>,
    /// What the host says it granted. For the interface only: the host decides on every operation.
    pub grant: Vec<u8>,
}

impl PairOffer {
    pub fn host(&self) -> EndpointId {
        self.key
    }
    /// What the computer says about itself. Not verified.
    pub fn info(&self) -> &[u8] {
        &self.info
    }
    pub fn words(&self) -> Words {
        self.words
    }
    /// Resolves when the host has said no or gone away.
    pub async fn gone(&self) {
        self.conn.0.closed().await;
    }

    /// The person holding this device has compared the words and said yes. Waits until the host has stored the key.
    pub async fn confirm(mut self) -> Result<Paired> {
        let conn = &self.conn.0;
        if let Err(e) = self.tx.send(&[1]).await {
            return Err(why(conn, e).await);
        }
        self.rx.gap = Some(DECISION);
        let answer = match self.rx.next().await {
            Ok(Some(answer)) => answer,
            Ok(None) => return Err(why(conn, Error::Truncated).await),
            Err(e) => return Err(why(conn, e).await),
        };
        let grant = match answer.split_first() {
            Some((1, grant)) if grant.len() <= MAX_INFO => grant.to_vec(),
            _ => return Err(Error::Protocol("not a decision")),
        };
        Ok(Paired {
            host: self.key,
            addrs: self.addrs,
            info: self.info,
            grant,
        })
    }

    /// The person said no (or the words differ).
    pub fn refuse(self) {
        self.conn.0.close(close::DECLINED.into(), b"");
    }
}

impl Client {
    /// Knock with an invitation. `info` describes this device to the host, at most [`MAX_INFO`] bytes. Nothing is
    /// trusted yet: the result only has words for the person to compare.
    pub async fn pair(&self, invitation: &Invitation, info: &[u8]) -> Result<PairOffer> {
        if info.len() > MAX_INFO {
            return Err(Error::TooLarge);
        }
        let (host, addrs, secret) = match invitation {
            Invitation::Qr {
                host,
                addrs,
                secret,
            } => (*host, addrs.clone(), Secret::Qr(*secret)),
            Invitation::Code { addr, code } => {
                if !self.allowed(addr.ip()) {
                    return Err(Error::Unreachable("the address is not a local one".into()));
                }
                let (host, udp) = lookup(*addr).await?;
                (host, vec![udp], Secret::Code(*code))
            }
        };
        let conn = self.dial(host, &addrs, PAIR_ALPN).await?;
        let closer = Closer(conn.clone());
        let me = self.id();
        let binding = binding(&conn, BINDING_LABEL, &host, &me)?;
        let nonce = random()?;
        let commit = commitment(&host, &me, &nonce);
        let steps = async {
            let (send, recv) = conn.open_bi().await?;
            let mut tx = FrameTx::new(send, MAX_MESSAGE, STEP, Cut::default());
            let mut rx = FrameRx::new(recv, MAX_MESSAGE, STEP, Cut::default());
            rx.gap = Some(STEP);
            let hello = Hello {
                commit,
                proof: secret.prove(Role::Client, &binding, &commit, &[0; 32]),
                info: info.to_vec(),
            };
            tx.send(&hello.encode()).await?;
            let reply = Reply::parse(&rx.next().await?.ok_or(Error::Truncated)?)?;
            if !secret.check(Role::Host, &binding, &commit, &reply.nonce, &reply.proof) {
                return Err(Error::WrongCode);
            }
            // Only now, with the host's nonce fixed, is ours shown.
            tx.send(&nonce).await?;
            Ok((tx, rx, reply))
        };
        let (tx, rx, reply) = match timeout(STEP, steps).await {
            Ok(Ok(done)) => done,
            Ok(Err(e)) => return Err(why(&conn, e).await),
            Err(_) => return Err(Error::Timeout),
        };
        let transcript = Transcript {
            host,
            client: me,
            commit,
            client_nonce: nonce,
            host_nonce: reply.nonce,
        };
        Ok(PairOffer {
            key: host,
            addrs,
            info: reply.info,
            words: transcript.words(),
            tx,
            rx,
            conn: closer,
        })
    }
}
