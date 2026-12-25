//! Getting to know a computer: by its QR code or by an address and a code. Nothing is stored until the person has
//! compared the words here and the computer has let this device in.

use std::sync::Arc;

use serde::Serialize;
use tokio::sync::oneshot;
use workflowice_direct::remote::pairing::{Code as TypedCode, Invitation, PairOffer};

use super::super::confirm;
use super::super::pair::{Intro, grant, parse_grant};
use super::net::Pending;
use super::{Computer, RemoteClient, fault, lock};
use crate::error::{AppError, AppResult};
use crate::i18n::Msg;
use crate::store::remote::{self as trust, Kind, KnownHost, Level};
use crate::tr;

/// What the person compares with the computer's screen.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Offer {
    /// What the computer calls itself; nobody has checked it.
    pub name: String,
    pub words: [&'static str; 4],
}

impl RemoteClient {
    /// `text` of a QR code.
    pub async fn pair_qr(
        &self,
        text: &str,
        name: &str,
        confirm_key: Option<&[u8]>,
    ) -> AppResult<Offer> {
        if self.0.owner.kind() != Kind::Phone {
            return Err(AppError::Invalid(tr!(RemotePairPhoneOnly)));
        }
        let invitation = Invitation::parse_qr(text).map_err(|_| wrong_code())?;
        self.pair(invitation, name, confirm_key).await
    }

    /// An address and a code as typed by the person.
    pub async fn pair_code(
        &self,
        address: &str,
        code: &str,
        name: &str,
        confirm_key: Option<&[u8]>,
    ) -> AppResult<Offer> {
        let addr = address.trim().parse().map_err(|_| wrong_code())?;
        let code = TypedCode::parse(code).map_err(|_| wrong_code())?;
        self.pair(Invitation::Code { addr, code }, name, confirm_key)
            .await
    }

    async fn pair(
        &self,
        invitation: Invitation,
        name: &str,
        confirm_key: Option<&[u8]>,
    ) -> AppResult<Offer> {
        let kind = self.0.owner.kind();
        let confirm_key = confirm_key.and_then(confirm::point);
        if kind == Kind::Phone && confirm_key.is_none() {
            return Err(AppError::Invalid(tr!(RemotePairPhoneOnly)));
        }
        let me = Intro {
            kind,
            name: name.into(),
            confirm_key,
        };
        let net = self.net().await?;
        *lock(&net.offer) = None;
        let offer = net
            .client
            .pair(&invitation, &me.encode())
            .await
            .map_err(fault::pairing)?;
        let view = Offer {
            name: host_name(&offer),
            words: offer.words().list(),
        };
        *lock(&net.offer) = Some(Pending::Offered(Box::new(offer)));
        Ok(view)
    }

    /// The words are the same. Waits for the person at the computer.
    pub async fn pair_confirm(&self) -> AppResult<Computer> {
        let gone = || fault::pairing(workflowice_direct::remote::Error::Expired);
        let net = self.net().await?;
        let (give_up, given_up) = oneshot::channel();
        let offer = match lock(&net.offer).replace(Pending::Confirming(give_up)) {
            Some(Pending::Offered(o)) => o,
            _ => return Err(gone()),
        };
        let name = host_name(&offer);
        let paired = tokio::select! {
            p = offer.confirm() => p,
            _ = given_up => return Err(AppError::Remote("remote_pair_declined", Msg::RemotePairDeclined.into())),
        };
        *lock(&net.offer) = None;
        let paired = paired.map_err(fault::pairing)?;
        if paired.grant == grant(Level::None) {
            // This key was revoked and never comes back: pair again with a new one. The page makes a new key for
            // confirming, too.
            net.with(trust::new_device_secret)?;
            self.session(false);
            return Err(AppError::Remote(
                "remote_pair_again",
                Msg::RemotePairAgain.into(),
            ));
        }
        let now = crate::store::now_ms();
        let host = KnownHost {
            key: paired.host.to_string(),
            name,
            addrs: paired.addrs,
            level: parse_grant(&paired.grant),
            added: now,
            last_seen: Some(now),
        };
        net.with(|c| trust::save_host(c, &host))?;
        // A link from before (paired again) may still think it was turned away.
        net.client.forget(&paired.host);
        Ok(host.into())
    }

    /// The words differ, or the person changed their mind.
    pub fn pair_cancel(&self) {
        let net: Option<Arc<_>> = lock(&self.0.net).clone();
        if let Some(net) = net
            && let Some(Pending::Offered(o)) = lock(&net.offer).take()
        {
            o.refuse();
        }
    }
}

fn wrong_code() -> AppError {
    AppError::Remote("remote_pair_code", Msg::RemotePairWrongCode.into())
}

fn host_name(offer: &PairOffer) -> String {
    Intro::parse(offer.info()).map_or_else(|| "?".into(), |i| i.name)
}
