# Changelog

All notable changes to Workflowice are documented in this file. The format is based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project follows
[Semantic Versioning](https://semver.org/).

## [0.67.1] — 2026-12-26

### Fixed

- **An agent's question that takes several answers can be answered from a phone.** The numbers only ticked the options, and
  nothing in the chat could send them. Now there is "Send the choice" below them, and the arrows, Space and Enter are always
  there. Two keys pressed quickly one after another are no longer refused.
- **The terminal on a phone no longer jumps.** Over a real network it kept asking for two sizes in turn, without end.
- The row of channels on a phone: only the open channel is highlighted. One that waits for an answer was yellow and looked
  like the open one; now it has a large dot.
- The report on a phone: all the buttons are in one row.
- **A line typed right after a terminal opens is no longer lost.** While tmux was still opening, it threw away what had
  been typed, on the PC as well as from a phone. The app now holds the input until tmux is ready.
- An agent or a command that ended successfully at once could be shown as ended with an error.
- Quitting a PC that shares sync waits until its database is closed.
- Access to Flow and conversation sync: a connection whose address can't be told for half a minute is ended. The device
  connects again by itself.
- **Access to Flow, the firewall hint**: the command is always about the usual port. If another program holds that port,
  the section says so. When access is off, the command that closes the port again is still there.

### Changed

- **Demon Hunter: what is chosen burns** — the open section, tab or switch is a forged plate with bronze edges instead of
  a rounded pill, with tongues of fire and flying embers; embers also rise on the main buttons. "Effect strength" and
  "Reduce motion" apply to them too.
- The firewall command for Flow opens only UDP. TCP is needed only to connect another PC with a code, so the command in
  that window opens both. The undo command removes both.

## [0.67.0] — 2026-12-25

### Added

- **A new style, Demon Hunter** — a land of ruins at dusk with one golden light behind the haze; cards of dark stone in
  heavy bronze with rubies, and a sword in a circle of runes behind the chat. The light version is the same land at dawn.
  Choose it in Settings → Appearance. Its name appears across the window for a few seconds when you enter.
- **Its effects**: the light behind the ruins slowly breathes, haze drifts between them, golden motes and embers rise,
  candlelight follows the pointer, the runes turn around the sword, the name of a section you enter comes out of the
  light, and the Send button flares with a seal. Embers, haze, the pointer's light and the inscription can each be turned
  off; "Effect strength" changes them all, and with "Reduce motion" nothing moves.
- **A great inscription when you finish a task or an event** in this style, with drums and a choir. The volume is that of
  the notifications, and "No sound" there silences it; "Great inscription with sound when a task is done" in Settings → Appearance turns it off.
- **Its sounds**: a drawn blade for notifications, a night chant for agents, a distant bell for reminders. They and
  "Thunder of victory" can also be chosen in any other style.

### Fixed

- Statistics: in a narrow window and on a phone a long working time ("126 h 22 min") no longer sticks out of its tile.

## [0.66.0] — 2026-12-25

### Added

- **Settings → Access to Flow says when the firewall may be in the way** — if a firewall runs on this PC and no device has
  ever got in, the commands that open the port are shown right away, ready to copy. They open it only for private
  networks and VPNs, and the commands to undo that are next to them. They also unfold by themselves when nobody answers
  a code for 20 seconds. The app never changes the firewall itself.

### Changed

- The firewall commands, also those in **Sync**, are now one command: one paste, one password.
- A `ufw` that is installed but switched off no longer counts as a firewall that blocks devices.

### Security

- **PCs on 0.62–0.64 can no longer be connected with a code** — their older exchange could be recorded and attacked later.
  To connect a new PC for own-agent conversations, both need 0.65 or newer; if an older one tries, the PC that shows the
  code says so. PCs that are already connected stay connected.

## [0.65.3] — 2026-12-25

### Fixed

- **"Start" always starts the agent** — pressed in the moment after the last agent ended, or for an agent that had ended
  while the app was closed, it could open what was left of the old session: the channel looked as if it was running, but
  no agent was there.
- **An agent that ended while the app was closed is no longer shown as running** — the channel shows its last screen and
  that it has ended.
- On Ubuntu 24.04 a channel could go on looking as if it were running after its agent had ended: the tmux there sometimes
  misses the end of a program. Workflowice now notices it itself, within a second or two.
- In a narrow window with a wide system font the "Add computer" button in Flow was cut off.

## [0.65.2] — 2026-12-25

### Changed

- **The terminal on a phone fits the phone** — lines wrap to its width, as over SSH with `tmux attach`, instead of
  showing the PC's wide window to be dragged left and right. The size belongs to whoever used the terminal last: click
  into it on the PC, and it is wide there again. It also returns when the phone leaves. Both the phone
  and the PC need 0.65.2.

### Fixed

- **Your messages were missing from the chat with Claude Code** when you wrote them while it was working. They now show
  at once, also while they still wait for the agent. Conversation logs have them, too.
- **The Flow chat shows what the terminal shows** — also what the agent hasn't recorded yet or never records: an answer
  while it is being written, progress, task lists, the output of commands such as `/cost`, and long questions in full.
- Questions Claude Code asks are shown in the chat with all their options, and a command keeps the words you wrote after
  it.
- On the phone, earlier parts of a long conversation load as you scroll up.
- **Flow of another computer follows you between networks** — when the phone or laptop changes from home Wi-Fi to a VPN,
  or back, the connection is restored within a few seconds instead of hanging. A phone asks for the fingerprint or the
  screen lock again then: a confirmation is good for one connection only.
- After several changes of network in a row the PC no longer refuses its own device.
- A VPN turned on at the PC after pairing: devices learn its new address while they are connected.

## [0.65.0] — 2026-12-25

### Added

- **Flow on your phone and on another PC** — work with the agents that run on your PC from anywhere on your network or
  VPN: the same channels and the same conversations, not a copy. Write to an agent, answer its question with **Yes** and
  **No**, stop it, open its terminal, look at the changes, files and git, add files from the phone. On a PC the channels
  of your other computers stand below its own, and a plum frame shows that your words go to another computer.
- **Settings → Access to Flow** — decide who may do that. It is off until you turn it on. A phone connects with a QR
  code, a PC with an address and a code; you compare four words on both screens and choose **View only** or **Control**.
  The phone asks for your fingerprint or screen lock, again after 15 minutes without activity and at least every 8 hours.
  Every page shows who is connected, a log shows what happened, and **Revoke** cuts a device off at once.
  **Control is full access to that PC**: anything can be typed into a terminal. There is no access over the internet
  without a VPN, and after a restart somebody has to open the profile on that PC first.
- **The phone installs its own updates again** — **Download and update** used to end in a folder with the file. It asks
  for the permission once; after the update a notification leads back, and an unfinished chat message is kept. If
  Android refuses, the file is saved to Downloads as before.
- **Android 17: access to the local network** — the app asks for it when an address at home or in a VPN is needed.
  Without it, sync with a PC could not connect. Older versions are asked nothing.

### Changed

- On the phone, Statistics and Settings are under **More** in the bottom bar.
- A new computer in the conversation sync needs **Allow** on both computers. An unknown one used to be let in if it knew
  the common key, so a forgotten computer could come back by itself.
- **Forget** disconnects a computer at once and tells your other computers. PCs on 0.62–0.64 don't understand this:
  update all of them, and until then press **Forget** on those too.
- A code for connecting computers closes after 5 wrong attempts, and an address without a port works.
- The buttons that answer an agent's question wait half a second after the question appears, so that a tap or a key meant
  for something else isn't taken for an answer.
- After you restore a backup, devices and computers have to be allowed again.

### Fixed

- An agent you stopped could start again by itself in the moment its session was closing.
- Git status and changes no longer run programs named in a repository's own settings.
- A copy of a profile on another computer gets its own key for conversation sync.
- Your own agent's **Allow** no longer takes the keyboard while you are typing: the next Space or Enter could approve a
  command you hadn't read.
- A link without an address in a chat no longer reloads the app and loses what you were typing.
- HTML in an agent's answer is shown as text. It could cover the app's buttons or lead the window to a site.
- Small coloured text (git marks, changes, selected tabs) is readable in every style, in light and dark.

## [0.64.0] — 2026-12-24

### Added

- **A chat window for agents in Flow** — Claude Code, Codex, Gemini CLI and OpenCode channels now open as a chat in the
  app's style instead of a bare terminal: your messages on the right, the agent's answers as formatted text, and what
  it did (read, edited, ran, searched) as short lines that open to the diff or the command's output. Write at the
  bottom (Enter sends, Shift+Enter for a new line), attach or paste files, stop an answer. When the agent asks for
  permission or offers a choice, a card shows its screen with key buttons (1, 2, 3, arrows, Enter, Esc) and **Open the
  terminal**. The **Chat / Terminal** switch above the agent shows the same agent and conversation and is remembered per
  channel.
- The agent still runs as its own unmodified program in the terminal, with your sign-in: the chat reads the agent's own
  record of the conversation and types your messages into the terminal, so nothing about how you sign in or what you
  pay changes.

### Changed

- Your own agent's chat uses the same action lines and message cards as the agent chat.

## [0.63.0] — 2026-12-24

### Added

- **Sessions in the Flow channel menu** — click ⋯ next to a channel (or right-click it). **New session** restarts the
  agent with a clean conversation (long conversations make agents confused more often); the old one stays.
  **Resume a session…** lists the agent's sessions in this folder by their first words, date and size, and opens the
  one you pick. Also **Continue the last one**, **Compact the conversation** (the agent's own `/compact`, or
  `/compress` in Gemini CLI), **Copy the session ID**, **Open the project folder** and **Duplicate the channel**. Works
  with Claude Code, Codex, Gemini CLI and OpenCode. If the agent is working when you start a new session, Workflowice
  asks first.
- **A quiet hint when a conversation gets long** — a bar above the terminal offers **New session** or **Compact the
  conversation**; hide it with ✕.
- **Paste or drop any file into an agent** — a screenshot from the clipboard (<kbd>Ctrl+V</kbd>), or any file dragged
  onto the agent's window: HTML, CSS, a spreadsheet, a PDF, a video. The agent gets the file's path in its prompt. A
  video also gets 8 frames as pictures, because agents can look at pictures but not at video. Pasted files are kept in
  the app's cache folder, readable only by your account, and removed after 7 days. Files over 512 MB are refused.
- **Move a conversation between agents** — **Export the conversation…** saves it as a folder: `conversation.md`, its
  pictures, sound and video in `media/`, and the agent's own file in `original/`. **Import a conversation…** in another
  agent's channel hands it the conversation to continue; into the same agent (for example on your other computer) the
  session comes back exactly as it was. The own agent's conversations can be exported too.
- **Import from ChatGPT, Claude.ai and Gemini** — pick the service's own data export (`.zip`: ChatGPT "Export data",
  Claude.ai "Export data", Google Takeout "My Activity → Gemini Apps") and choose a conversation from the list.
  ChatGPT brings text, pictures and sound; Claude.ai text and attached documents' text (its export has no pictures);
  Gemini prompts, answers and attached files, put together into conversations by their link or, without one, by time.

### Notes

- Workflowice reads the agents' session files but never changes them; an import only adds a file next to them
  (OpenCode: not at all — it gets the conversation as text). The agents' formats are their own and undocumented: if one
  changes, that agent's list stays empty while **New session** and **Continue the last one** keep working.
- An export is plain, unencrypted files. Check it for passwords or keys before passing it on.

## [0.62.1] — 2026-12-23

### Fixed

- **The Flow terminal works on Ubuntu 22.04** — its tmux (3.2a) does not know one setting Workflowice gives the
  terminal, and tmux then showed a config error over the agent's screen: keys, Ctrl+C and the mouse no longer reached
  the agent. The setting is now skipped where tmux does not know it. Restart running agents after updating (the
  conversation continues). Debian 12, Ubuntu 24.04 and newer were not affected.

## [0.62.0] — 2026-12-23

### Added

- **Own-agent conversations sync between your computers, directly** — turn on **Settings → Own agent → Conversation
  sync** on both computers. Conversations go straight from one computer to the other, on one network or through your
  own VPN. No sync server, relay or outside service is involved, and it does not work over the internet without a VPN.
  Computers of one sync find each other by themselves; any other computer joins once with a code that works for 10
  minutes and only once. While the agent works in a conversation on one computer, the other shows it but waits to
  continue it. A deleted conversation is deleted on the other computers too. If a firewall stops the computers from
  seeing each other, allow Workflowice (or UDP port 47621 and the port shown in the section).
- **A list of conversations per project** — **New conversation** no longer deletes the previous one. Earlier
  conversations stay in a list above the conversation, and the bin deletes the open one. Conversations belong to the
  project (its git repository, or the folder name without git), so all channels of a project share them, also on your
  other computer. Set **Project for conversations** in the channel's ⚙ if the folder is named differently there. A
  conversation continued on two computers while they could not see each other becomes two; the second is marked
  "branch from another computer". Conversations from 0.61 stay, as the first conversation of their channel's project.

### Changed

- Removing a Flow channel keeps its own-agent conversations with the project: they show again in any channel of the same
  project.

## [0.61.1] — 2026-12-22

### Fixed

- **Switches that are off are easy to see** — an off switch now has an outlined track and a grey knob in every style
  and theme. Before, in the three basic styles and in Matrix the knob was the colour of the card and almost vanished
  on dark cards; in Matrix it even looked green, as if on. Styles with their own switch design keep it, with a firmer
  rim in light Glass and light Citadel.

## [0.61.0] — 2026-12-22

### Added

- **Own agent on your own model** — a Workflowice agent that works with a model you run yourself, so nothing goes to
  the cloud and the model can be any `.gguf`, including one without topic restrictions for security reviews.
  **Settings → Own agent**: choose the folder with the model, press **Start**, and the first time Workflowice
  downloads llama.cpp for your graphics card (CUDA, Vulkan or processor only; pinned build, checked by SHA-256); the
  model loads with as many layers on the graphics card as fit. **Stop** ends the model and frees the graphics card
  and memory. Instead of a local model you can connect any server compatible with the OpenAI API (llama.cpp, vLLM,
  LM Studio, Ollama) by its address and key; the key is kept in the encrypted profile.
- **The own agent in Flow** — choose **Own agent** for a channel, and instead of a terminal the channel shows a
  conversation. The agent lists, reads and searches the channel folder on its own; it changes files and runs commands
  only after **Allow** (the change is shown as a coloured diff first), or without asking if you turn that on in the
  settings. It cannot reach outside the channel folder, symlinks included. It follows the project's `AGENTS.md` or
  `CLAUDE.md`. Conversations are kept encrypted in the profile and are not synced. Not on the phone.

## [0.60.1] — 2026-12-18

### Changed

- **Updating the phone app takes one more tap** — **Download and update** now saves the checked file to Downloads and
  opens that folder; tap `Workflowice-update.apk` there to install it.

### Fixed

- **Google Play Protect no longer blocks the phone app** — it called updates harmful because the app had the
  permission to install apps, which it used for its own updates. The permission is gone. In an emulator with Google
  Play, two builds that differ only in this permission got “Harmful app blocked” with it and “This app looks safe”
  without it.

## [0.60.0] — 2026-12-18

### Added

- **Direct connection to the sync server, from any network** — a phone on mobile data or a laptop on someone else's
  Wi-Fi syncs with your server without a VPN, a tunnel or an open HTTPS port. Turn it on for the server
  (`WFS_DIRECT` in its `.env`, see [Direct connection](docs/operations.md#direct-connection-no-vpn-or-tunnel)) and with
  **Settings → Sync → Direct connection** on each device. Each device has its own key, and the server lets in only keys
  of linked devices; a revoked device is cut off at once. Inside, the same HTTPS with the same certificate check runs,
  and records stay encrypted with your key. A relay helps devices behind NAT find each other: the public iroh relays,
  your own relay, or none with a forwarded port. The line under the switch says whether the device is connected
  directly or through a relay. The first time, a device must reach the server the usual way, at home for example.

### Fixed

- **The phone app no longer contains desktop code** — the library in the APK included the Flow terminal and the commands
  that download and run the installers of AI agents, although the phone never uses them. To a virus scanner such code
  looks like a malware loader (it was not what Google Play Protect blocked, see 0.60.1). The build now
  leaves Flow out and refuses an APK that contains it.

## [0.59.3] — 2026-12-18

### Added

- **Control processes on the Processes page** — start, pause, resume, finish or cancel right on a card or above the steps; before, you could only add steps there.
- **Cancel a process** — on the Processes page and in the chat. The name is struck through in the chat, the list and the report; the time spent and all sub-items stay, so they can explain why. **Restore the process** takes it back. An older version on another device shows a cancelled process as finished.

### Fixed

- **The end of an agent's installation is visible** — when the installer is done, the terminal says so and the cursor no longer blinks as if it hung. The same line ends every custom command, with the error code if it failed. While it downloads, the time is shown above the terminal; the installer itself no longer runs a timer inside PowerShell, which Windows Defender took for a trojan when an installation failed.
- **A failed installation is explained** — instead of a page of code, a short message says what happened; Codex no longer ends with a question whether to start it, and a silent download no longer looks like “the agent is waiting for you”.
- **The first visit to a section is fast** — a section you open for the first time no longer waits a third of a second.
- **Overlapping labels in Flow** — the search label no longer runs under **Ctrl+Shift+F**, and the label in the token ring stays inside the ring, in every language.

## [0.59.2] — 2026-12-17

### Fixed

- **Installing agents on Windows** — **Settings → Agents → Install** now really installs Claude Code and Codex. Before, the terminal only showed the command and looked frozen.
- **Agents found at once on Windows** — an agent that has just been installed is found without restarting the app, even if its installer did not add it to PATH.
- **Visible progress** — while an installer downloads in silence, the terminal says what is going on and shows the elapsed time.
- **Custom commands on Windows** — a Flow command with quotation marks, for example a path with spaces, runs as you typed it.
- **Heavy interface on Windows** — the chat opens several times faster, especially on a busy day and a slower computer: messages outside the screen are no longer laid out, and the feed is drawn once instead of three times.
- **Background checks on Windows** — checking agents and the state of a project no longer starts a hidden console each time.

## [0.59.1] — 2026-12-17

### Fixed

- **Garbled terminal in Flow** — after a long output, a terminal you open again is drawn whole: text no longer appears in the wrong place and nothing is missing.
- **False scrollbar in Flow** — a full-screen program no longer gets a scrollbar that stops halfway.
- **Shortcuts with any keyboard layout** — pasting into a Flow terminal with **Ctrl+Shift+V** works with a Ukrainian or another non-Latin layout, and so do **Ctrl+Shift+C**, **Ctrl+Shift+F**, **Ctrl+P** and **Ctrl+S**.
- **Updates over a weak connection** — if the connection breaks while an update is downloading, on the PC or on the phone, the download continues from the same place instead of failing.
- **Update on Windows that was not allowed** — if you decline the Windows permission prompt or do not answer it, **Settings → About** now says that the new version was not installed and what to do.
- **Failed updates** — if an update cannot be installed, the reason stays in **Settings → About** instead of disappearing after a few seconds.
- **Font size and the terminal** — after you change the font size, programs in Flow learn the new terminal size at once.

## [0.59.0] — 2026-12-16

### Added

- **Updates from GitHub** — the app can update itself from the project's releases when your sync server is not connected, does not respond or has nothing newer. Turn it on in **Settings → About**. It is off by default, because GitHub sees your IP address; an optional proxy, for example Tor, hides it.
- **Shell for terminals** — choose which shell plain Flow terminals open in **Settings → Flow**: PowerShell, Command Prompt or Git Bash on Windows, any installed shell on Linux. Without a choice, Windows now opens PowerShell instead of Command Prompt.

### Fixed

- **Black terminal on Windows** — terminals and agents in Flow no longer stay black and unresponsive on Windows.
- **Projects folder on Windows** — Flow no longer lets you rename the projects folder itself.
- **Garbled terminal** — a Flow terminal that is opened after a restart, or after the window size changed, no longer shows shifted and broken lines.

## [0.58.1] — 2026-12-16

First public release.

### Added

- **Chat** — a work log that feels like a messenger: every entry can have a timer, steps, attachments and an emoji mark; several tasks can run at once.
- **Report** — a daily report that builds itself from the chat, with an editor, version history, and Markdown copy and export.
- **Planner** — month and week views, recurring events, several reminders per event, comments and outcomes.
- **Notes** — nested folders, tables, media, `[[links]]`, `#tags`, templates and history; stored encrypted or as a plain, Obsidian-compatible Markdown folder.
- **Processes and statistics** — step-by-step details for any task or event, and working time by day, week, month or custom range.
- **Flow** — AI coding agents (Claude Code, Codex, Gemini CLI, OpenCode or any command) in real terminals, one channel per project, with git status and session diffs; for Claude Code also token usage, cost estimates and conversation search.
- **Encryption** — each profile's records and attachments are encrypted under its own password, with a recovery key and full backups.
- **Sync** — optional, with end-to-end encrypted records, through a self-hosted Docker server or directly from your own PC.
- **Android app** — chat, reports, processes, planner, notes and statistics, with QR pairing and fingerprint unlock.
- **Appearance and languages** — 12 visual styles, each with a light and a dark theme, and 12 interface languages with built-in help.
- **Packages** — `.deb`, `.rpm` and AppImage for Linux, `.msi` and a portable `zip` for Windows, APK for Android; each contains the license and the notices of all third-party components.

### Changed since the pre-release builds

- **Claude Code permission prompts** — starting Claude Code without permission prompts is now a switch in **Settings → Agents**. It is off in new profiles. Existing profiles keep it on, as it always was; turn it off there if you want Claude Code to ask.
- **Quick commands** — the default commands are translated, change nothing in your project and are only inserted, not sent. Commands you saved stay as they are.
- **Language** — on a new installation, an unsupported system language now gives an English interface instead of a Ukrainian one.

### Fixed

- **Tables in the report** — editing a report no longer removes tables from it, and the steps stay under an entry after the report editor has reformatted its text.
- **Phone name** — a phone being linked for sync is called "Phone" by default, not "PC". Devices that are already linked keep their names.
- **Report on a phone** — the **Edit** button and its neighbors are no longer cut off at the edge: buttons that do not fit move to the next row, in every style and language.
- **Agents' working time** — the hint in Settings and the guides now say correctly that it is shown in **Statistics → Agents** and is not part of the report.
- **Flow badge** — the number next to **Flow** is readable in the light theme of every style.
- **Pause and quit** — if a timer cannot be paused, the app shows the error and stays open instead of quitting silently.
