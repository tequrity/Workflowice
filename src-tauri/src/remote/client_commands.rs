//! Commands of the device that works with other computers. `computer` is the computer's id from [`remote_computers`].

use tauri::ipc::{Channel as IpcChannel, InvokeResponseBody};
use tauri::{AppHandle, Emitter, Manager};

use super::client::{Computer, News, Offer, Owner, Probe, RemoteClient};
#[cfg(target_os = "android")]
use super::presence::{self, Keys};
use super::presence::{End, State};
use super::wire::{Answer, Op, Seen};
use crate::error::AppResult;
use crate::percent;
use crate::state::AppState;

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

type C<'a> = tauri::State<'a, RemoteClient>;

#[tauri::command]
pub async fn remote_computers(client: C<'_>) -> AppResult<Vec<Computer>> {
    client.computers()
}

#[tauri::command]
pub async fn remote_probe(client: C<'_>, computer: String) -> AppResult<Probe> {
    client.probe(&computer).await
}

/// The key this phone introduces itself with; it comes from the hardware, never from the page. A computer has none.
#[cfg(target_os = "android")]
async fn own_key(app: &AppHandle, client: &RemoteClient) -> AppResult<Option<Vec<u8>>> {
    let keys = app.state::<presence::Phone>();
    presence::pairing_key(client, &*keys).await.map(Some)
}
#[cfg(not(target_os = "android"))]
async fn own_key(_: &AppHandle, _: &RemoteClient) -> AppResult<Option<Vec<u8>>> {
    Ok(None)
}

/// By the text of a QR code (`text`), or by `address` and `code`. `name`: what this device calls itself; empty for the
/// usual one.
#[tauri::command]
pub async fn remote_pair_start(
    app: AppHandle,
    client: C<'_>,
    text: Option<String>,
    address: Option<String>,
    code: Option<String>,
    name: String,
) -> AppResult<Offer> {
    let name = match name.trim() {
        "" => crate::sync_commands::sync_default_name().await,
        n => n.to_string(),
    };
    let key = own_key(&app, &client).await?;
    match (text, address, code) {
        (Some(t), ..) => client.pair_qr(&t, &name, key.as_deref()).await,
        (None, a, c) => {
            let (a, c) = (a.unwrap_or_default(), c.unwrap_or_default());
            client.pair_code(&a, &c, &name, key.as_deref()).await
        }
    }
}

#[cfg_attr(not(target_os = "android"), allow(unused_variables))]
#[tauri::command]
pub async fn remote_pair_confirm(app: AppHandle, client: C<'_>) -> AppResult<Computer> {
    let paired = client.pair_confirm().await;
    #[cfg(target_os = "android")]
    if paired
        .as_ref()
        .is_err_and(|e| e.code() == "remote_pair_again")
    {
        presence::renew(&client, &*app.state::<presence::Phone>()).await?;
    }
    paired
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

/// Whether this phone can confirm the person's presence.
#[tauri::command]
pub async fn remote_presence_state(app: AppHandle) -> AppResult<State> {
    #[cfg(target_os = "android")]
    return Ok(app.state::<presence::Phone>().state().await);
    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        Ok(State {
            problem: Some(End::Unsupported),
            code: false,
        })
    }
}

/// Ask the person to confirm their presence and tell the computer.
#[tauri::command]
pub async fn remote_presence(app: AppHandle, client: C<'_>, computer: String) -> AppResult<End> {
    #[cfg(target_os = "android")]
    return presence::confirm(&client, &*app.state::<presence::Phone>(), &computer).await;
    #[cfg(not(target_os = "android"))]
    {
        let _ = (app, client, computer);
        Ok(End::Unsupported)
    }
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
