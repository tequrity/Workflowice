use ring::rand::SystemRandom;
use ring::signature::{ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair, KeyPair};
use workflowice_direct::{key_id, public_id};

use super::*;

/// The key a phone's hardware would hold.
pub fn phone_key() -> EcdsaKeyPair {
    let (alg, rng) = (&ECDSA_P256_SHA256_ASN1_SIGNING, SystemRandom::new());
    let doc = EcdsaKeyPair::generate_pkcs8(alg, &rng).unwrap();
    EcdsaKeyPair::from_pkcs8(alg, doc.as_ref(), &rng).unwrap()
}

pub fn sign(key: &EcdsaKeyPair, message: &[u8]) -> Vec<u8> {
    key.sign(&SystemRandom::new(), message)
        .unwrap()
        .as_ref()
        .to_vec()
}

fn id(n: u8) -> EndpointId {
    key_id(&public_id(&[n; 32])).unwrap()
}

fn peer(key: u8, conn: u64) -> Peer {
    Peer {
        key: id(key),
        conn,
        binding: [conn as u8; 32],
        addr: "127.0.0.1:1".parse().unwrap(),
    }
}

fn device(key: u8, kind: Kind, level: Level, confirm_key: Option<&EcdsaKeyPair>) -> Device {
    Device {
        id: i64::from(key),
        key: id(key).to_string(),
        name: "Пристрій".into(),
        kind,
        level,
        confirm_key: confirm_key.map(|k| k.public_key().as_ref().to_vec()),
        added: 0,
        last_seen: None,
        revoked: None,
    }
}

const HOST: u8 = 100;

struct Phone {
    gate: Gate,
    key: EcdsaKeyPair,
    peer: Peer,
    t0: Moment,
}

impl Phone {
    fn new() -> Self {
        let (gate, key, peer) = (Gate::new(Times::default()), phone_key(), peer(1, 7));
        gate.set(peer.key, device(1, Kind::Phone, Level::Control, Some(&key)));
        gate.connected(&peer);
        Self {
            gate,
            key,
            peer,
            t0: Moment::now(),
        }
    }

    fn signed(&self, nonce: &[u8; NONCE], binding: &[u8; 32], host: u8) -> Vec<u8> {
        sign(
            &self.key,
            &confirm::message(nonce, binding, &id(host), &self.peer.key),
        )
    }

    fn confirm(&self, at: Moment) {
        let n = self.gate.challenge(&self.peer, at).unwrap();
        let s = self.signed(&n, &self.peer.binding, HOST);
        self.gate.confirm(&self.peer, &id(HOST), &s, at).unwrap();
    }

    fn after(&self, secs: u64) -> Result<(), Code> {
        let at = self.t0.after(Duration::from_secs(secs));
        self.gate.check(&self.peer, Need::Control, at).map(|_| ())
    }
}

#[test]
fn nobody_unknown_gets_anything() {
    let (g, now) = (Gate::new(Times::default()), Moment::now());
    for need in [Need::Session, Need::View, Need::Control] {
        assert_eq!(g.check(&peer(1, 1), need, now), Err(Code::NoAccess));
    }
    assert!(!g.pay(&id(1), 0.0, now));
    assert!(g.seat(&id(1), Seat::Op).is_err());
    assert_eq!(g.challenge(&peer(1, 1), now), Err(Code::NoAccess));
    // Known, but not on this connection; and another device on a known connection.
    g.set(id(1), device(1, Kind::Computer, Level::Control, None));
    g.set(id(2), device(2, Kind::Computer, Level::Control, None));
    g.connected(&peer(1, 1));
    assert!(g.check(&peer(1, 1), Need::Control, now).is_ok());
    assert_eq!(
        g.check(&peer(1, 2), Need::Session, now),
        Err(Code::NoAccess)
    );
    assert_eq!(
        g.check(&peer(2, 1), Need::Session, now),
        Err(Code::NoAccess)
    );
    g.disconnected(1);
    assert_eq!(
        g.check(&peer(1, 1), Need::Session, now),
        Err(Code::NoAccess)
    );
}

#[test]
fn a_level_gives_what_it_says_and_changes_at_once() {
    let (g, p, now) = (Gate::new(Times::default()), peer(1, 1), Moment::now());
    g.set(p.key, device(1, Kind::Computer, Level::View, None));
    g.connected(&p);
    assert!(g.check(&p, Need::View, now).is_ok());
    assert_eq!(g.check(&p, Need::Control, now), Err(Code::NotAllowed));
    g.set(p.key, device(1, Kind::Computer, Level::Control, None));
    assert!(g.check(&p, Need::Control, now).is_ok());
    g.set(p.key, device(1, Kind::Computer, Level::None, None));
    assert_eq!(g.check(&p, Need::Session, now), Err(Code::NoAccess));
    let mut revoked = device(1, Kind::Computer, Level::Control, None);
    revoked.revoked = Some(1);
    g.set(p.key, revoked);
    assert_eq!(g.check(&p, Need::Session, now), Err(Code::NoAccess));
}

#[test]
fn a_phone_confirms_before_anything_and_again_when_it_lapses() {
    let p = Phone::new();
    assert!(p.gate.check(&p.peer, Need::Session, p.t0).is_ok());
    assert_eq!(p.after(0), Err(Code::Confirm));
    p.confirm(p.t0);
    assert_eq!(p.after(14 * 60), Ok(()));
    assert_eq!(p.after(15 * 60), Err(Code::Confirm), "idle");
    // Something done after it lapsed doesn't bring it back.
    p.gate
        .acted(&p.peer, p.t0.after(Duration::from_secs(16 * 60)));
    assert_eq!(p.after(16 * 60), Err(Code::Confirm));
    // Doing something every ten minutes helps for eight hours.
    for m in (10..8 * 60).step_by(10) {
        p.gate
            .acted(&p.peer, p.t0.after(Duration::from_secs(m * 60)));
    }
    assert_eq!(p.after(8 * 3600 - 1), Ok(()));
    assert_eq!(p.after(8 * 3600), Err(Code::Confirm), "the longest");
}

#[test]
fn a_confirmation_belongs_to_one_connection() {
    let p = Phone::new();
    p.confirm(p.t0);
    let other = peer(1, 8);
    p.gate.connected(&other);
    assert_eq!(p.gate.check(&other, Need::View, p.t0), Err(Code::Confirm));
    // The same signature on the other connection: its binding differs.
    let n = p.gate.challenge(&other, p.t0).unwrap();
    let stolen = p.signed(&n, &p.peer.binding, HOST);
    let r = p.gate.confirm(&other, &id(HOST), &stolen, p.t0);
    assert_eq!(r, Err(Code::BadConfirmation));
}

#[test]
fn a_number_is_good_once_and_for_a_short_time() {
    let p = Phone::new();
    let host = id(HOST);
    let n = p.gate.challenge(&p.peer, p.t0).unwrap();
    let s = p.signed(&n, &p.peer.binding, HOST);
    let late = p.t0.after(Duration::from_secs(120));
    assert!(p.gate.confirm(&p.peer, &host, &s, late).is_err(), "expired");
    assert!(
        p.gate.confirm(&p.peer, &host, &s, p.t0).is_err(),
        "spent by the late attempt"
    );
    let n = p.gate.challenge(&p.peer, p.t0).unwrap();
    let s = p.signed(&n, &p.peer.binding, HOST);
    p.gate.confirm(&p.peer, &host, &s, p.t0).unwrap();
    assert!(
        p.gate.confirm(&p.peer, &host, &s, p.t0).is_err(),
        "replayed"
    );
    // A newer number replaces the older one.
    let old = p.gate.challenge(&p.peer, p.t0).unwrap();
    p.gate.challenge(&p.peer, p.t0).unwrap();
    let s = p.signed(&old, &p.peer.binding, HOST);
    assert!(p.gate.confirm(&p.peer, &host, &s, p.t0).is_err());
}

#[test]
fn signatures_for_another_computer_or_with_another_key_are_refused() {
    let p = Phone::new();
    let n = p.gate.challenge(&p.peer, p.t0).unwrap();
    let s = p.signed(&n, &p.peer.binding, HOST + 1);
    assert!(p.gate.confirm(&p.peer, &id(HOST), &s, p.t0).is_err());
    let n = p.gate.challenge(&p.peer, p.t0).unwrap();
    let m = confirm::message(&n, &p.peer.binding, &id(HOST), &p.peer.key);
    assert!(
        p.gate
            .confirm(&p.peer, &id(HOST), &sign(&phone_key(), &m), p.t0)
            .is_err()
    );
    assert_eq!(p.after(0), Err(Code::Confirm));
}

#[test]
fn after_five_wrong_signatures_the_connection_cannot_be_confirmed() {
    let p = Phone::new();
    for _ in 0..WRONG {
        p.gate.challenge(&p.peer, p.t0).unwrap();
        assert!(p.gate.confirm(&p.peer, &id(HOST), b"x", p.t0).is_err());
    }
    assert_eq!(p.gate.challenge(&p.peer, p.t0), Err(Code::BadConfirmation));
}

#[test]
fn requests_and_work_at_once_are_limited_per_device() {
    let (g, now) = (Gate::new(Times::default()), Moment::now());
    for n in [1, 2] {
        g.set(id(n), device(n, Kind::Computer, Level::View, None));
    }
    let now = now.after(Duration::from_secs(1));
    let paid = (0..1000).filter(|_| g.pay(&id(1), 1.0, now)).count();
    assert_eq!(paid, BURST as usize);
    assert!(g.pay(&id(2), 1.0, now), "another device has its own");
    assert!(g.pay(&id(1), 1.0, now.after(Duration::from_secs(1))));
    let held: Vec<_> = (0..UPLOADS)
        .map(|_| g.seat(&id(1), Seat::Upload).unwrap())
        .collect();
    assert_eq!(g.seat(&id(1), Seat::Upload).err(), Some(Code::Busy));
    drop(held);
    assert!(g.seat(&id(1), Seat::Upload).is_ok());
}

#[tokio::test]
async fn streams_learn_at_once_that_access_is_gone() {
    let (g, p) = (Arc::new(Gate::new(Times::default())), peer(1, 1));
    g.set(p.key, device(1, Kind::Computer, Level::Control, None));
    g.connected(&p);
    let (g2, p2) = (g.clone(), p.clone());
    let control = tokio::spawn(async move { g2.lost(&p2, Need::Control).await });
    let (g2, p2) = (g.clone(), p.clone());
    let view = tokio::spawn(async move { g2.lost(&p2, Need::View).await });
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(!control.is_finished());
    g.set(p.key, device(1, Kind::Computer, Level::View, None));
    let soon = Duration::from_secs(1);
    tokio::time::timeout(soon, control).await.unwrap().unwrap();
    assert!(!view.is_finished());
    g.remove(&p.key);
    tokio::time::timeout(soon, view).await.unwrap().unwrap();
}
