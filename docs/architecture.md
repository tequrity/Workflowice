# Architecture

Workflowice is a Tauri 2 app: a Rust core and a React interface in one window. The same code base produces the Linux,
Windows and Android apps. An optional sync server is a separate Rust program.

## Components

| Part | Location | Role |
|---|---|---|
| Core | `src-tauri/` | profiles, encryption, storage, reports, reminders, notes, Flow, sync |
| Interface | `src/` (React, TypeScript, Vite) | sign-in screens, pages, themes, languages; calls the core only through `src/api/index.ts` |
| Sync server | `server/` (axum, SQLite, Docker) | stores encrypted changes and passes them between devices |
| Android project | `src-tauri/gen/android/` | Gradle project, manifest and small Kotlin bridges |
| Tooling | `Workflowice.sh`, `scripts/` | setup, development, tests, packaging, server deployment |
| CI | `.github/workflows/` | `ci.yml` runs the tests; `release.yml` builds packages for `v*` tags |

### Core modules

| Area | Modules in `src-tauri/src/` |
|---|---|
| Profiles and encryption | `vault.rs`, `crypto.rs`, `profiles.rs` |
| Database and migrations | `db.rs` (SQLCipher), `store/` |
| Attachments | `files.rs` — encrypted in chunks, read and written as a stream |
| Report | `compose.rs` |
| Reminders | `reminders.rs`, recurring events in `store/series.rs` |
| Notes | `notes/` — one `NotesStore` trait with a database and a folder implementation; links and tags in `links.rs`, media in `media.rs` |
| Flow | `flow/` — terminals (`pty.rs`, `tmux.rs`), process trees (`tree.rs`), agent definitions (`agents.rs`), projects, git status, conversation logs and search, usage, working time |
| Sync | `sync/`, the background loop in `sync_runtime.rs`, and `sync_commands.rs`; sharing from a PC in `hub/` and `hub_commands.rs` |
| Localized messages | `i18n.rs`, `i18n/texts.rs`; errors in `error.rs` carry a key and variables, and become text in the current language |
| Flow service | `flow_service/` — everything Flow can do for a client: channels, launch, terminal, chat, sessions, files |
| Commands for the interface | `commands/` (one module per domain), `flow_commands.rs`, `flow_sessions.rs` |

### Layers

Modules must not form cycles. Storage (`store/`) knows nothing about Flow or the app state. `flow/` contains domain logic
only, without the app state or Tauri events. The top layer — the command modules, `flow_service/`, `flow_logs.rs`,
`flow_worklog.rs`, `state.rs` and `lib.rs` — connects everything. `./Workflowice.sh check-structure`, also part of `test`, fails on a
new cycle.

## Data

Data is stored apart from the program, so updates never touch it. The data directory is chosen in `paths.rs` and
`lib.rs`:

- **installed:** the standard user directory (`~/.local/share/org.workflowice.Workflowice` on Linux, `%APPDATA%\org.workflowice.Workflowice` on Windows);
- **portable:** `data/` next to the program (or the `.AppImage` file) when `portable.txt` is there;
- **custom:** a directory chosen in Settings, remembered in `data-location.json` in the system's configuration directory;
- **override:** the `WORKFLOWICE_DATA_DIR` environment variable, used for development and tests.

| What | Where | Encryption |
|---|---|---|
| Profile list (login, name, color) | `profiles.json` | none — needed before sign-in |
| Language and theme of the sign-in screen, tray setting | `app-settings.json` | none — no user records |
| Profile keys | `profiles/<id>/vault.json` | the data key is wrapped with a password-derived key (Argon2id) and with the recovery key (XChaCha20-Poly1305) |
| Entries, tasks, reports, events, steps, notes, search index, settings, Flow channels, agent API keys | `profiles/<id>/data.db` | SQLCipher with the data key |
| Attachments, avatar, custom sounds | `profiles/<id>/files/<uuid>.bin` | XChaCha20-Poly1305; each chunk is authenticated with its number and an end marker |
| Backups made before migrations | `profiles/<id>/backups/` | same as the database |
| Data of sync sharing from this PC | `profiles/<id>/hub/` | database encrypted with the profile key; the shared APK is not secret |
| Notes in a plain folder (opt-in) | the chosen folder: `Title.md`, `Title/` for children, `.workflowice/`, `.trash/` | **none** — the app warns first |
| Agent conversation logs (opt-in) | the chosen folder | **none** — the app warns first |
| Terminal output, conversation search cache | memory only | not written to disk by Workflowice |
| "Folder is open" marker | `.workflowice.lock` in the data directory | none — computer name and time only |

**Migrations.** The schema number is SQLite's `PRAGMA user_version`. An existing database is backed up before it is
migrated. A database with a newer schema is refused, so an old version cannot damage new data.

**Attachments in the interface** are served through the app's own `wffile://` scheme and decrypted in memory. A decrypted
copy reaches a temporary directory only when you open a file in another program, and is removed when the profile is locked.

## Flow

Each channel runs a command in a real terminal, in the project's directory. Where tmux is available, agents run on a
separate tmux server (`tmux -L workflowice`), so they survive closing the window. Stopping a channel ends its whole
process tree: the session on Linux, a Job Object on Windows. Working time, requests and commits are saved as
tasks: they appear in the statistics, but not in the report, which covers the user's own work.

Flow can serve more than one client, though today the only one is the app's window:

- **Service.** `flow_service::Flow` has every operation and knows nothing about Tauri. It finds the app state through the
  `Host` trait and reports events (channel status, changes of the channel list) to subscribed `EventSink`s. The Tauri
  commands are thin wrappers around it. `Caller::Local` or `Caller::Remote` says who asks.
- **Viewers.** A channel keeps its last 512 KB of output. Every viewer has its own thread and its own position in that
  buffer, so a slow viewer holds up neither the program nor other viewers. One that falls out of the buffer gets the
  whole saved screen again, with the same `(epoch, end)` mark as after connecting. For the window an empty message
  announces this.
- **Size and marks.** The window decides the terminal's size; a remote viewer can only set it while the window doesn't
  show the channel. Remote viewing keeps the "waiting" and "unread" marks; input clears them.
- **Answering an agent.** `send_message` strips escape sequences and pastes the text with Enter as one action.
  `press_key` needs the hash of the `screen_snapshot` the person saw, and is refused if the screen has changed since;
  only Esc and Ctrl+C work without it.
- **Channel identity.** `uid` is random and never changes; other devices use it because an `id` can be reused. Every edit
  increases `revision`, and saving a stale one is refused.
- **Files.** `flow/projects.rs` opens everything relative to a handle of the projects folder (`cap-std`), so replacing a
  folder with a link halfway through doesn't lead outside. Remote callers can't reach `.git` either.

## Sync

Sync is end-to-end encrypted. Devices share a vault key that the server never receives.

1. Database triggers record local changes (`sync/capture.rs`), using globally unique names for rows.
2. Changes are packed and encrypted (`outbox.rs`, `seal.rs`), then sent over HTTPS pinned to the root certificate from the connection string (`net.rs`).
3. The server appends the encrypted batches to a log and notifies other devices with server-sent events.
4. Each device decrypts and merges the changes, ordering them with a hybrid logical clock (`hlc.rs`, `normalize.rs`, `rows.rs`).

The server stores encrypted batches, snapshots and attachment chunks, plus devices, tokens and invitations. When a PC
shares sync itself, it runs the same server library inside the app and keeps its database encrypted. Flow data, agent
keys and settings are not synced.

Own-agent conversations have a separate path that never touches the sync server (`local/peers.rs`,
`store/local_messages/`). PCs of one person talk directly over QUIC (`direct/src/talk.rs`), with no relay and no
address lookup. They find each other through a beacon on UDP 47621, sealed with a group key, or through an address
typed for a VPN. The group key of a sync vault is derived from the vault key, so its PCs hear each other with nothing to
set up. The group key only gives the right to ask: an unknown key becomes a request in memory (`peers/requests.rs`), and a
person allows or refuses it on each PC. Beacons are signed by the PC's own key and list its addresses, so a replay from
elsewhere is dropped (`peers/beacon.rs`). Any other PC joins with a 10-character code, which lets both in directly
(`peers/join.rs`): it is stretched with Argon2id and only authenticates an ephemeral X25519 exchange, works
once and for 10 minutes, and is withdrawn after 5 wrong attempts. PCs on 0.62–0.64 use an older exchange, which is still accepted. Who is let in is read
from the database under the same lock as the data it guards (`peers/book.rs`). The transport refuses addresses that are
not private before the handshake, and limits the connections of one PC.

A conversation belongs to a project (git `origin` or folder name), not to a channel. Messages are append-only
with stable ids, so copies merge by comparing ids. If two copies diverge, both PCs choose the same winner and turn the
other copy into a branch with a derived id, so they converge. A conversation with a turn running is announced as busy
and is not merged until the turn ends.

Removing a PC adds its key to `revocations`, a table that only grows (`revocations.rs`). It spreads through the encrypted
sync and directly between PCs with every exchange, and wakes the parts of the app that hold connections. Triggers and
`revocations::admit` refuse to delete or change an entry, so nothing that arrives can give access back; a removed PC
returns with a new key. Older versions skip the unknown table and lose nothing, but a snapshot they make leaves it out, so
each device sends the list again once a day.

App updates come from the sync server, or from GitHub releases if the user allows it (`github_update.rs`). Both go through
the Tauri updater with the same signature key.

Every installation has its own sync identity. If a profile is copied to another installation, the copy disconnects from
sync and gets a new key for conversation sync, so that two devices never share one token or key.

## Android

The Android app is the same interface and core, without Flow, the tray or autostart; that desktop code is behind
`cfg(desktop)`, and the build refuses an APK whose library contains it (`android_check_library`). Layout depends on the window width. Reminders use system notifications, and attachments from other
devices are downloaded when opened. The manifest asks for the minimum permissions and disables system backups.

Pairing codes are scanned on a separate native screen (`ScanActivity.kt`): CameraX delivers the frames and ZXing decodes
them, with no proprietary code or Google Play Services. The screen asks for the camera itself; without the permission or
a camera, the connection string is pasted by hand. The decoded text is untrusted and goes through the same validation as
a pasted string.

**Former product name.** Before version 0.13.0 the app was called TimeTracker. The old name stays in the encryption labels
of vaults and attachments, in the code that takes over old data (`legacy.rs`) and its test data, and as `time-tracker` in
`conflicts`, `replaces`, `provides` and `obsoletes` of the Linux packages, so that they replace the old package.
Renaming the labels would make old vaults and files unreadable.

## Interface details

- **Themes:** `src/theme/tokens.ts` turns the appearance settings into CSS variables; each themed style adds its own stylesheet in `src/theme/`.
- **Icons and emoji:** `node scripts/gen-icons.mjs` generates the data from pinned packages. Full icon sets load on demand. Licenses are listed in [licenses.md](licenses.md).
- **Reminders on the desktop:** each reminder is a small separate window in the lower-right corner of the work area.

## Versioning

`VERSION` is the single source of the version number. `./Workflowice.sh sync-version` copies it to the manifests and
packaging files, and `check-version` reports any mismatch. `rust-toolchain.toml` pins the Rust version. Development tools
live in `~/.local/share/Workflowice-dev/`, outside the repository.
