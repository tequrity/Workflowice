//! The phone's side of confirming presence, with keys in memory instead of the hardware.

use super::*;
use crate::remote::presence::{self, End, Keys, Prompt, State};

/// A phone's hardware: makes keys and signs, unless told that the person or Android won't.
#[derive(Default)]
struct Hardware {
    key: Mutex<Option<EcdsaKeyPair>>,
    refuses: Mutex<Option<End>>,
    asked: Mutex<Vec<String>>,
}

impl Keys for Hardware {
    async fn state(&self) -> State {
        State {
            problem: None,
            code: true,
        }
    }
    async fn public(&self, _: &str) -> Result<Vec<u8>, End> {
        if let Some(end) = *self.refuses.lock().unwrap() {
            return Err(end);
        }
        let mut key = self.key.lock().unwrap();
        let key = key.get_or_insert_with(phone_key);
        Ok(key.public_key().as_ref().to_vec())
    }
    async fn sign(&self, _: &str, message: &[u8], prompt: Prompt) -> Result<Vec<u8>, End> {
        self.asked.lock().unwrap().push(prompt.title);
        if let Some(end) = *self.refuses.lock().unwrap() {
            return Err(end);
        }
        let key = self.key.lock().unwrap();
        Ok(sign(key.as_ref().ok_or(End::KeyLost)?, message))
    }
    async fn forget(&self, _: &str) {
        *self.key.lock().unwrap() = None;
    }
}

/// A phone let in with the key its hardware made.
async fn paired(pc: &Pc, c: &RemoteClient, keys: &Hardware) -> String {
    let point = presence::pairing_key(c, keys).await.unwrap();
    pc.host.pair(true).await.unwrap();
    let qr = pairing(pc).text.unwrap();
    let offer = c.pair_qr(&qr, "Phone", Some(&point)).await.unwrap();
    let (computer, ()) = tokio::join!(c.pair_confirm(), approve(pc, offer.words, Level::View));
    computer.unwrap().id
}

test!(the_person_confirms_and_the_computer_opens, {
    let pc = Pc::on().await;
    let (phone, keys) = (caller(Kind::Phone), Hardware::default());
    let c = &phone.client;
    let id = paired(&pc, c, &keys).await;
    assert!(c.probe(&id).await.unwrap().confirm);
    assert_eq!(
        presence::confirm(c, &keys, &id).await.unwrap(),
        End::Confirmed
    );
    assert!(c.call(&id, Op::Channels {}).await.is_ok());
    let name = &c.computers().unwrap()[0].name;
    let asked = keys.asked.lock().unwrap();
    assert!(
        asked[0].contains(name),
        "Android's window names the computer"
    );
});

test!(without_the_person_the_computer_stays_closed, {
    let pc = Pc::on().await;
    let (phone, keys) = (caller(Kind::Phone), Hardware::default());
    let c = &phone.client;
    let id = paired(&pc, c, &keys).await;
    for end in [End::Cancelled, End::Lockout, End::KeyLost] {
        *keys.refuses.lock().unwrap() = Some(end);
        assert_eq!(presence::confirm(c, &keys, &id).await.unwrap(), end);
        let e = c.call(&id, Op::Channels {}).await.unwrap_err();
        assert_eq!(e.code(), "remote_confirm");
    }
    assert!(!pc.words().contains(&"notConfirmed".to_string()));
});

test!(another_key_is_rejected_however_often_it_is_tried, {
    let pc = Pc::on().await;
    let (phone, keys) = (caller(Kind::Phone), Hardware::default());
    let c = &phone.client;
    let id = paired(&pc, c, &keys).await;
    let right = keys.key.lock().unwrap().replace(phone_key());
    // More than one connection allows: the phone must not end up unable to ask at all.
    for _ in 0..7 {
        assert_eq!(
            presence::confirm(c, &keys, &id).await.unwrap(),
            End::Rejected
        );
    }
    assert!(c.probe(&id).await.unwrap().confirm);
    *keys.key.lock().unwrap() = right;
    assert_eq!(
        presence::confirm(c, &keys, &id).await.unwrap(),
        End::Confirmed
    );
});

test!(a_revoked_phone_gets_a_new_hardware_key, {
    let pc = Pc::on().await;
    let (phone, keys) = (caller(Kind::Phone), Hardware::default());
    let c = &phone.client;
    let old = presence::pairing_key(c, &keys).await.unwrap();
    assert_eq!(presence::pairing_key(c, &keys).await.unwrap(), old);
    presence::renew(c, &keys).await.unwrap();
    assert_ne!(presence::pairing_key(c, &keys).await.unwrap(), old);
    // A phone that can't make one doesn't pair.
    *keys.refuses.lock().unwrap() = Some(End::NoLock);
    let e = presence::pairing_key(c, &keys).await.unwrap_err();
    assert_eq!(e.code(), "remote_key");
    drop(pc);
});

test!(an_unreachable_computer_is_an_error_and_nobody_is_asked, {
    let pc = Pc::on().await;
    let (phone, keys) = (caller(Kind::Phone), Hardware::default());
    let id = paired(&pc, &phone.client, &keys).await;
    pc.host.switch(false).await.unwrap();
    let e = presence::confirm(&phone.client, &keys, &id)
        .await
        .unwrap_err();
    assert_eq!(e.code(), "remote_offline");
    assert!(keys.asked.lock().unwrap().is_empty());
});
