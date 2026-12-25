//! Commands of the device that works with other computers. `computer` is the computer's id from [`remote_computers`].

use tauri::ipc::{Channel as IpcChannel, InvokeResponseBody};
use tauri::{AppHandle, Emitter, Manager, State};

use super::client::{Computer, News, Offer, Owner, Probe, RemoteClient};
use super::wire::{Answer, Op, Seen};
use crate::error::{AppError, AppResult};
use crate::percent;
use crate::state::AppState;
use crate::tr;

/// UI event with a [`News`].
pub const EVENT: &str = "remote-event";

pub struct App(pub AppHandle);

impl Owner for App {
    fn state(&self) -> &AppState {
        self.0.state::<AppState>().inner()
    }

    fn emit(&self, news: News) {
        let _ = self.0.emit(EVENT, news);
    }
}

type C<'a> = State<'a, RemoteClient>;

fn b64(s: &str) -> AppResult<Vec<u8>> {
    data_encoding::BASE64
        .decode(s.as_bytes())
        .map_err(|_| AppError::Invalid(tr!(ErrFileBytesExpected)))
}

#[tauri::command]
pub async fn remote_computers(client: C<'_>) -> AppResult<Vec<Computer>> {
    client.computers()
}

#[tauri::command]
pub async fn remote_probe(client: C<'_>, computer: String) -> AppResult<Probe> {
    client.probe(&computer).await
}

/// By the text of a QR code (`text`), or by `address` and `code`. `confirm_key`: a phone's public key for confirming
/// presence, Base64 (X.509 or the bare point).
#[tauri::command]
pub async fn remote_pair_start(
    client: C<'_>,
    text: Option<String>,
    address: Option<String>,
    code: Option<String>,
    name: String,
    confirm_key: Option<String>,
) -> AppResult<Offer> {
    let key = confirm_key.as_deref().map(b64).transpose()?;
    match (text, address, code) {
        (Some(t), ..) => client.pair_qr(&t, &name, key.as_deref()).await,
        (None, a, c) => {
            let (a, c) = (a.unwrap_or_default(), c.unwrap_or_default());
            client.pair_code(&a, &c, &name, key.as_deref()).await
        }
    }
}

#[tauri::command]
pub async fn remote_pair_confirm(client: C<'_>) -> AppResult<Computer> {
    client.pair_confirm().await
}

#[tauri::command]
pub async fn remote_pair_cancel(client: C<'_>) -> AppResult<()> {
    client.pair_cancel();
    Ok(())
}

#[tauri::command]
pub async fn remote_call(client: C<'_>, computer: String, op: Op) -> AppResult<Answer> {
    client.call(&computer, op).await
}

/// What the phone's key has to sign, Base64.
#[tauri::command]
pub async fn remote_challenge(client: C<'_>, computer: String) -> AppResult<String> {
    let m = client.challenge(&computer).await?;
    Ok(data_encoding::BASE64.encode(&m))
}

/// The signature (ECDSA P-256 with SHA-256, DER), Base64.
#[tauri::command]
pub async fn remote_confirm(client: C<'_>, computer: String, signature: String) -> AppResult<()> {
    client.confirm(&computer, &b64(&signature)?).await
}

/// Terminal bytes go to `sink` raw; see `wire::term` for the first byte.
#[tauri::command]
pub async fn remote_attach(
    client: C<'_>,
    computer: String,
    channel: String,
    seen: Option<Seen>,
    sink: IpcChannel<InvokeResponseBody>,
) -> AppResult<u64> {
    let send = move |b: Vec<u8>| sink.send(InvokeResponseBody::Raw(b)).is_ok();
    client
        .attach(&computer, &channel, seen, Box::new(send))
        .await
}

#[tauri::command]
pub async fn remote_input(
    client: C<'_>,
    terminal: u64,
    data: String,
    typed: bool,
) -> AppResult<()> {
    client.input(terminal, data.as_bytes(), typed).await
}

#[tauri::command]
pub async fn remote_resize(client: C<'_>, terminal: u64, cols: u16, rows: u16) -> AppResult<()> {
    client.resize(terminal, cols, rows)
}

#[tauri::command]
pub async fn remote_drawn(client: C<'_>, terminal: u64, bytes: usize) -> AppResult<()> {
    client.drawn(terminal, bytes)
}

#[tauri::command]
pub async fn remote_detach(client: C<'_>, terminal: u64) -> AppResult<()> {
    client.detach(terminal);
    Ok(())
}

#[tauri::command]
pub async fn remote_watch(client: C<'_>, computer: String) -> AppResult<()> {
    client.watch(&computer).await
}

#[tauri::command]
pub async fn remote_unwatch(client: C<'_>, computer: String) -> AppResult<()> {
    client.unwatch(&computer);
    Ok(())
}

/// File bytes in the body; `x-computer`, `x-channel` and `x-name` in the headers. Returns the name for `sendMessage`.
#[tauri::command]
pub async fn remote_upload(client: C<'_>, request: tauri::ipc::Request<'_>) -> AppResult<String> {
    let header = |k: &str| {
        let v = request.headers().get(k).and_then(|v| v.to_str().ok());
        percent::decode(v.unwrap_or(""))
    };
    let (computer, channel, name) = (header("x-computer"), header("x-channel"), header("x-name"));
    let bytes = crate::upload::request_bytes(&request)?;
    client.upload(&computer, &channel, &name, &bytes).await
}

#[tauri::command]
pub async fn remote_save_text(
    client: C<'_>,
    computer: String,
    path: String,
    hash: String,
    text: String,
) -> AppResult<String> {
    client.save_text(&computer, &path, &hash, &text).await
}

/// The app is back on screen.
#[tauri::command]
pub async fn remote_wake(client: C<'_>) -> AppResult<()> {
    client.wake().await;
    Ok(())
}

#[tauri::command]
pub async fn remote_disconnect(client: C<'_>, computer: String) -> AppResult<()> {
    client.disconnect(&computer);
    Ok(())
}

#[tauri::command]
pub async fn remote_forget(client: C<'_>, computer: String) -> AppResult<()> {
    client.forget(&computer)
}
