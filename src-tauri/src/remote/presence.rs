//! Confirming the person's presence, on the phone's side. The key is made and kept by the phone's hardware
//! (`PresencePlugin.kt`), one per profile, and signs only after a fingerprint or the screen lock.
//!
//! Everything between the hardware and the computer goes through here and not through the page: the page can ask for a
//! confirmation, but it sees neither the public key, nor what is signed, nor the signature, and can't put another key
//! or another computer's name in their place. The plugin's commands are in no capability, so the page can't call them.

use std::future::Future;

use serde::{Deserialize, Serialize};

use super::client::RemoteClient;
use crate::error::{AppError, AppResult};
use crate::i18n::Msg;
use crate::tr;

/// How asking the person ended. The names are the same in `PresenceRules.kt` and `src/lib/presence.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum End {
    Confirmed,
    Cancelled,
    /// Too many wrong fingers: wait half a minute.
    Lockout,
    /// Until the phone is unlocked with its code.
    LockoutLong,
    /// The phone has no screen lock.
    NoLock,
    /// Android 9 and 10: no fingerprint is enrolled, and nothing else will do there.
    NoFingerprint,
    /// The phone can't do it at all.
    Unsupported,
    /// The key is gone or no longer valid (another fingerprint, the screen lock was removed): pair again.
    KeyLost,
    /// Android closed or rebuilt the window meanwhile.
    Interrupted,
    /// Another question is on the screen.
    Busy,
    /// The computer didn't accept the signature: too late, or it knows another key of this phone.
    Rejected,
    Failed,
}

/// Whether the phone can confirm at all, known without asking the person.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    /// What has to be put right first.
    pub problem: Option<End>,
    /// The screen lock will do, too, not only a fingerprint.
    pub code: bool,
}

/// What the person reads in Android's window.
pub struct Prompt {
    pub title: String,
    pub text: String,
    pub cancel: String,
}

/// The phone's hardware keys.
pub trait Keys: Sync {
    fn state(&self) -> impl Future<Output = State> + Send;
    /// The public key of `profile` in the X.509 form; made if there is none or it is no longer valid.
    fn public(&self, profile: &str) -> impl Future<Output = Result<Vec<u8>, End>> + Send;
    /// Ask the person and sign.
    fn sign(
        &self,
        profile: &str,
        message: &[u8],
        prompt: Prompt,
    ) -> impl Future<Output = Result<Vec<u8>, End>> + Send;
    fn forget(&self, profile: &str) -> impl Future<Output = ()> + Send;
}

/// The key to introduce this phone with.
pub async fn pairing_key(client: &RemoteClient, keys: &impl Keys) -> AppResult<Vec<u8>> {
    let profile = client.profile()?;
    keys.public(&profile).await.map_err(|end| {
        log::warn!("presence: no key to pair with: {end:?}");
        AppError::Remote("remote_key", Msg::RemotePresenceNoKey.into())
    })
}

/// After `remote_pair_again`: a key that was revoked never comes back.
pub async fn renew(client: &RemoteClient, keys: &impl Keys) -> AppResult<()> {
    keys.forget(&client.profile()?).await;
    Ok(())
}

/// Ask the person and tell the computer. An error is about the computer or the way to it; everything about the person
/// and the phone is an [`End`].
pub async fn confirm(client: &RemoteClient, keys: &impl Keys, computer: &str) -> AppResult<End> {
    let bad = |e: &AppError| e.code() == "remote_bad_confirmation";
    let profile = client.profile()?;
    let name = client.known(computer)?.name;
    let message = match client.challenge(computer).await {
        // Too many failures on this connection; a new one starts from the beginning.
        Err(e) if bad(&e) => {
            client.reconnect(computer).await?;
            client.challenge(computer).await?
        }
        m => m?,
    };
    let prompt = Prompt {
        title: tr!(RemotePresenceTitle, computer = name).to_string(),
        text: tr!(RemotePresenceText).to_string(),
        cancel: tr!(RemotePresenceCancel).to_string(),
    };
    let signature = match keys.sign(&profile, &message, prompt).await {
        Ok(s) => s,
        Err(end) => return Ok(end),
    };
    match client.confirm(computer, &signature).await {
        Ok(()) => Ok(End::Confirmed),
        Err(e) if bad(&e) => Ok(End::Rejected),
        Err(e) => Err(e),
    }
}

#[cfg(target_os = "android")]
pub use phone::{Phone, plugin};

#[cfg(target_os = "android")]
mod phone {
    use tauri::plugin::{Builder, PluginHandle, TauriPlugin};
    use tauri::{Manager, Wry};

    use super::*;

    /// The keys behind `PresencePlugin.kt`.
    pub struct Phone(PluginHandle<Wry>);

    pub fn plugin() -> TauriPlugin<Wry> {
        Builder::new("presence")
            .setup(|app, api| {
                let handle =
                    api.register_android_plugin("org.workflowice.Workflowice", "PresencePlugin")?;
                app.manage(Phone(handle));
                Ok(())
            })
            .build()
    }

    /// What Kotlin answers: `value` (Base64) comes with [`End::Confirmed`].
    #[derive(Deserialize)]
    struct Answer {
        end: End,
        value: Option<String>,
    }

    impl Phone {
        async fn ask(&self, command: &str, args: serde_json::Value) -> Result<Vec<u8>, End> {
            let a: Answer = self
                .0
                .run_mobile_plugin_async(command, args)
                .await
                .map_err(|e| {
                    log::error!("presence: {command}: {e}");
                    End::Failed
                })?;
            if a.end != End::Confirmed {
                return Err(a.end);
            }
            let value = a.value.unwrap_or_default();
            data_encoding::BASE64
                .decode(value.as_bytes())
                .map_err(|_| End::Failed)
        }
    }

    impl Keys for Phone {
        async fn state(&self) -> State {
            self.0
                .run_mobile_plugin_async("state", ())
                .await
                .unwrap_or_else(|e| {
                    log::error!("presence: state: {e}");
                    State {
                        problem: Some(End::Failed),
                        code: false,
                    }
                })
        }

        async fn public(&self, profile: &str) -> Result<Vec<u8>, End> {
            self.ask("key", serde_json::json!({ "profile": profile }))
                .await
        }

        async fn sign(
            &self,
            profile: &str,
            message: &[u8],
            prompt: Prompt,
        ) -> Result<Vec<u8>, End> {
            let args = serde_json::json!({
                "profile": profile,
                "message": data_encoding::BASE64.encode(message),
                "title": prompt.title,
                "text": prompt.text,
                "cancel": prompt.cancel,
            });
            self.ask("sign", args).await
        }

        async fn forget(&self, profile: &str) {
            // Failures are logged; a key without its profile's database opens nothing.
            let _ = self
                .ask("forget", serde_json::json!({ "profile": profile }))
                .await;
        }
    }
}
