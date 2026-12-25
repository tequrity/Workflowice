<p align="center"><img src="docs/img/logo.png" height="64" alt="Workflowice"></p>

<h1 align="center">Workflowice</h1>

<p align="center"><b>Your workday in one window.</b><br>
A private, encrypted work log that feels like a chat — with timers, reports, a planner, notes and AI coding agents.</p>

<p align="center">
<img src="https://img.shields.io/badge/version-0.67.0-5b5ff0" alt="Version">
<img src="https://img.shields.io/badge/platforms-Linux%20·%20Windows%20·%20Android-4a5568" alt="Platforms: Linux, Windows, Android">
<img src="https://img.shields.io/badge/data-encrypted-2e9e6b" alt="Encrypted data">
<img src="https://img.shields.io/badge/languages-12-4a5568" alt="12 languages">
<a href="LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0-b5482f" alt="License: AGPL-3.0"></a>
</p>

<p align="center">
<picture>
<source media="(prefers-color-scheme: dark)" srcset="docs/img/readme/chat-dark.png">
<img src="docs/img/readme/chat.png" alt="The chat: entries of the day, task timers, the calendar and today's events">
</picture>
</p>

Write down what you are doing, the way you would message a friend. Each entry can become a task with a timer, and at the
end of the day your report is already written. Apart from AI agents and sync, everything works offline. Your records are
stored encrypted on your device and leave it only if you turn on sync. There is no account to create.

[Features](#features) · [Screenshots](#screenshots) · [Install](#install) · [Sync](#sync-between-devices) · [Development](#development) · [License](#license)

## A day with Workflowice

1. **Morning.** Unlock your profile. Today's chat is in the middle, with the calendar and today's events next to it.
2. **During the day.** Type what you are working on. Press <kbd>▶</kbd> to start a timer, <kbd>⏸</kbd> to pause and <kbd>✓</kbd> to finish. Several tasks can run at once.
3. **Details.** Add steps, notes and files to a task without leaving the chat.
4. **Events.** Plan calls and deadlines; reminders pop up when you ask for them.
5. **Evening.** Open the report, adjust it if you like, and copy it as Markdown.

## Features

| | |
|---|---|
| 💬 **Chat** | A work log in messenger form: formatting, tables, photos, files, emoji, and a timer for any entry. |
| 📝 **Report** | Built automatically from the chat. Edit it, restore earlier versions, copy it or save it as `.md`. |
| 📅 **Planner** | Month and week views, drag and drop, recurring events, several reminders per event, comments. |
| 🗒️ **Notes** | Nested folders, tables, checklists, media, `[[links]]`, `#tags`, templates and history. Kept encrypted, or as a plain Markdown folder that works with Obsidian. |
| 🧩 **Processes** | Break any task or event into steps, and include them in the report when you need the detail. |
| 📊 **Statistics** | Working time, finished tasks and events by day, week, month or any range. |
| 🤖 **Flow** | Run AI coding agents — Claude Code, Codex, Gemini CLI, OpenCode or your own command — one channel per project, as a chat in the app's style or as the agent's real terminal. Or your own agent on a model you run yourself (any `.gguf` through llama.cpp, or an OpenAI-compatible server), with nothing sent to the cloud. See when an agent is waiting for you, the project's git status and what changed. For Claude Code only: token usage, estimated cost and search in past conversations. |
| 🔒 **Encryption** | Each profile's records and attachments are encrypted, and the key is protected by the profile's own password. A recovery key helps if you forget it, and all profiles can be backed up to one file. See [what is not encrypted](SECURITY.md#known-limits-by-design). |
| 🔄 **Sync** | Optional, through your own server or directly from your PC. Records are end-to-end encrypted; a server still sees metadata such as device names, sizes and timing. Start a timer on the PC and stop it on the phone. |
| 📡 **Remote Flow** | Work with the agents of your PC from your phone or another PC: the same channels and conversations, the terminal, changes and files. Directly over your network or VPN, with no server or relay in between. Off until you turn it on. |
| 📱 **Android** | Chat, reports, processes, planner, notes and statistics on your phone, and the agents of your PC in Flow, with QR pairing and fingerprint unlock. |
| 🎨 **13 styles** | From soft neumorphism to Cybermorph, Matrix, Frosted Glass, Grimoire, Winter Forest and Demon Hunter, each in light and dark. Accent, contrast, fonts and effects are adjustable. |
| 🌐 **12 languages** | English, Українська, Deutsch, Français, Español, Português (Brasil), Bahasa Indonesia, हिन्दी, বাংলা, العربية, 日本語, 简体中文. |

Press the <kbd>?</kbd> button or <kbd>F1</kbd> on any page for its guide. You can also
[read the guides here](docs/guides/en/): [Chat](docs/guides/en/Chat.md) · [Report](docs/guides/en/Report.md) ·
[Processes](docs/guides/en/Processes.md) · [Planner](docs/guides/en/Planner.md) · [Notes](docs/guides/en/Notes.md) ·
[Flow](docs/guides/en/Flow.md) · [Statistics](docs/guides/en/Stats.md) · [Settings](docs/guides/en/Settings.md).

### AI agents and permissions

Agents run with your user account's permissions. By default, Workflowice starts each agent with the agent's own rules
for asking before it runs a command. For Claude Code you can turn these prompts off in **Settings → Agents**
(`--dangerously-skip-permissions`): it then runs any command and changes or deletes any file your account can access
without asking, so use this only for projects and content you trust. The switch is off in new profiles. Profiles created
before the switch existed keep it on, because earlier versions always started Claude Code this way. Review it there.

The own agent (**Settings → Own agent**) reads and searches only inside the channel folder. It changes files and runs
commands only after you press **Allow** on each request, unless you turn on the two switches there that let it do so
without asking. Commands run with your account's permissions, like any other agent. Its conversations can sync
between your own computers directly, on one network or through your VPN, with no server and no relay in between
(**Settings → Own agent → Conversation sync**).

### Working from another device

**Settings → Access to Flow** lets a phone or another PC work with the agents on this one. It is off by default, answers
only on private and VPN addresses, and lets in only devices you have approved after comparing four words on both
screens. A phone also asks for your fingerprint or screen lock. Choose **View only** or **Control** for each device;
**Control** is as good as sitting at the keyboard, because anything can be typed into a terminal. You can see who is
connected on every page, and revoking a device cuts it off at once. See [the limits](SECURITY.md#known-limits-by-design).

## Screenshots

<table>
<tr>
<td width="50%"><img src="docs/img/readme/report.png" alt="Daily report"><br><sub><b>Report</b> — collected from the chat, ready to copy</sub></td>
<td width="50%"><img src="docs/img/readme/flow.png" alt="An AI agent in the Flow chat"><br><sub><b>Flow</b> — AI agents as a chat or in their real terminals, one channel per project</sub></td>
</tr>
<tr>
<td width="50%"><img src="docs/img/readme/planner.png" alt="Planner, month view"><br><sub><b>Planner</b> — a month with recurring events</sub></td>
<td width="50%"><img src="docs/img/readme/notes.png" alt="Notes"><br><sub><b>Notes</b> — folders, icons, checklists, links and tags</sub></td>
</tr>
<tr>
<td width="50%"><img src="docs/img/readme/stats.png" alt="Statistics of a day"><br><sub><b>Statistics</b> — where the day went, task by task</sub></td>
<td width="50%"><img src="docs/img/readme/processes.png" alt="Processes"><br><sub><b>Processes</b> — the steps behind a task</sub></td>
</tr>
</table>

### On your phone

<p align="center">
<img src="docs/img/readme/phone-chat.png" alt="Chat on a phone" width="200">
<img src="docs/img/readme/phone-flow.png" alt="An agent of the PC asks a question on the phone" width="200">
<img src="docs/img/readme/phone-report.png" alt="Report on a phone" width="200">
<img src="docs/img/readme/phone-planner.png" alt="Planner on a phone" width="200">
<img src="docs/img/readme/phone-notes.png" alt="Notes on a phone" width="200">
</p>

### Styles

Seven of the thirteen; every style has a light and a dark version.

<table>
<tr>
<td width="50%"><img src="docs/img/readme/style-grimoire.png" alt="Planner in the Grimoire style"><br><sub><b>Grimoire</b> — dark</sub></td>
<td width="50%"><img src="docs/img/readme/style-winter.png" alt="Chat in the Winter Forest style"><br><sub><b>Winter Forest</b> — light</sub></td>
</tr>
<tr>
<td width="50%"><img src="docs/img/readme/style-glass.png" alt="Notes in the Frosted Glass style"><br><sub><b>Frosted Glass</b> — dark</sub></td>
<td width="50%"><img src="docs/img/readme/style-cyber.png" alt="Flow in the Cybermorph style"><br><sub><b>Cybermorph</b> — light</sub></td>
</tr>
<tr>
<td width="50%"><img src="docs/img/readme/style-diesel.png" alt="Chat in the Diesel style"><br><sub><b>Diesel</b> — dark</sub></td>
<td width="50%"><img src="docs/img/readme/style-matrix.png" alt="Statistics in the Matrix style"><br><sub><b>Matrix</b> — dark</sub></td>
</tr>
<tr>
<td width="50%"><img src="docs/img/readme/style-hunter.png" alt="Chat in the Demon Hunter style"><br><sub><b>Demon Hunter</b> — dark</sub></td>
<td width="50%"><img src="docs/img/readme/style-hunter-light.png" alt="Planner in the Demon Hunter style"><br><sub><b>Demon Hunter</b> — light</sub></td>
</tr>
</table>

<sub>All screenshots are generated automatically from made-up demo data.</sub>

## Install

Ready-made packages are on the [Releases](https://github.com/tequrity/Workflowice/releases) page. If there is none for your
platform, [build it from source](#build-packages). The app can update itself: from your own sync server, or from GitHub if
you allow it in **Settings → About**.

| System | Installer | Without installing |
|---|---|---|
| Debian 12+, Ubuntu | `Workflowice_<version>_amd64.deb` | `Workflowice_<version>_amd64.AppImage` |
| Fedora | `Workflowice-<version>-1.x86_64.rpm` | the same AppImage |
| Windows 10/11 (x64) | `Workflowice_<version>_x64_en-US.msi` | `Workflowice_<version>_x64_portable.zip` |
| Android 9+ (64-bit ARM) | `Workflowice_<version>_arm64.apk` | — |

**Debian and Ubuntu**

```bash
sudo apt install ./Workflowice_<version>_amd64.deb
```

**Fedora**

```bash
sudo dnf install ./Workflowice-<version>-1.x86_64.rpm
```

**AppImage**

```bash
chmod +x Workflowice_<version>_amd64.AppImage
./Workflowice_<version>_amd64.AppImage
```

To keep the data next to the AppImage, create an empty file named `portable.txt` beside it.

**Windows.** Run the `.msi`; it installs WebView2 if it is missing. The packages are not code-signed yet, so SmartScreen
may warn you: choose <kbd>More info</kbd> → <kbd>Run anyway</kbd>. For the portable version, unpack the `zip` and run
`Workflowice.exe`; your data stays in the `data` folder next to it.

**Android.** Copy the APK to the phone, open it, and allow installation from that source when Android asks.

New versions install over old ones and keep your data.

### Where your data lives

| System | Installed | Portable |
|---|---|---|
| Linux | `~/.local/share/org.workflowice.Workflowice` | `data` next to the AppImage, if `portable.txt` is there |
| Windows | `%APPDATA%\org.workflowice.Workflowice` | `data` next to `Workflowice.exe` |

Save the recovery key shown when you create a profile. If you lose both the password and this key, the profile cannot be
opened again.

## Sync between devices

Sync is off until you turn it on. It covers the chat with attachments, tasks, reports, the planner and the notes kept in
the profile. There are two ways to use it, and in both the records are end-to-end encrypted:

- **From your PC, without a server.** Open **Settings → Sync** and press <kbd>Turn on sharing</kbd>. Your other devices sync over the local network or a VPN while the app is open and your profile is unlocked.
- **Through your own server.** On any Linux machine with Docker Compose v2, run this in a clone of the repository:

  ```bash
  ./Workflowice.sh server deploy
  ```

  It builds the container, sets up HTTPS and prints a one-time connection string. Paste the string into
  **Settings → Sync** and press <kbd>Connect</kbd>.

  To reach the server from any network without a VPN or an open HTTPS port, turn on its
  [direct connection](docs/operations.md#direct-connection-no-vpn-or-tunnel) and the <kbd>Direct connection</kbd>
  switch on each device.

To add a phone or another PC, press <kbd>Add device</kbd> and scan the QR code or copy the string. Settings, Flow and notes
in a plain folder are not synced (own-agent conversations have their own direct sync between PCs), and Flow on
Android shows the agents of your PCs. Revoking a device does not change the encryption
key; see [SECURITY.md](SECURITY.md#known-limits-by-design). See [Sync server](docs/operations.md#sync-server) for updates, backups and troubleshooting.

## Development

Workflowice is built with [Tauri 2](https://tauri.app), Rust, React and TypeScript. You need Linux x86_64 and
[Rust](https://rustup.rs); the script installs everything else in your home directory, without sudo.

```bash
git clone https://github.com/tequrity/Workflowice.git
cd Workflowice
./Workflowice.sh setup   # tools, dependencies and git hooks; lists any missing system packages
./Workflowice.sh dev     # run with hot reload on separate development data
./Workflowice.sh test    # all automated tests
```

### Build packages

| Platform | Command | Needs |
|---|---|---|
| Linux | `./Workflowice.sh build linux` | `setup` |
| Windows | `npm ci`, then `./Workflowice.sh build windows` in Git Bash | Node.js, Rust (MSVC), Visual Studio C++ build tools and Strawberry Perl |
| Android | `./Workflowice.sh android setup` once, then `./Workflowice.sh build android` | several GB of disk space and TPM 2.0 for the signing key |

Packages are written to `builds/`. Read more in the [command reference](docs/operations.md), the
[architecture overview](docs/architecture.md) and the [changelog](CHANGELOG.md).

## Contributing

Workflowice is designed and maintained by [tequrity](https://github.com/tequrity); most of the code is written by
[Claude](https://claude.com/claude-code), Anthropic's AI model, which is credited as a co-author of the commits.

Bug reports, ideas and pull requests are welcome; start with [CONTRIBUTING.md](CONTRIBUTING.md). Please report security
problems privately, as described in [SECURITY.md](SECURITY.md).

## License

Workflowice is free software under the [GNU Affero General Public License v3.0](LICENSE) (`AGPL-3.0-only`). If you
distribute a modified version, or let others use one over a network, you must offer them its source code under the same
license. Bundled icons and fonts keep [their own licenses](docs/licenses.md).

The AI tools and other products named here are trademarks of their respective owners; Workflowice is not affiliated with or endorsed by them.
