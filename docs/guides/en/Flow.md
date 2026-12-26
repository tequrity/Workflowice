# Flow

## What this page is

This is where AI agents work: Claude Code, OpenCode, Gemini CLI, Codex or any command of your own. Each **channel** is an agent in a real terminal, running in one project folder. On the left is the "Channels" card, in the middle the selected channel's terminal with its name and folder above it. On the right are the agent's metrics ("Tokens", "Week", "Controls") and below them your "Projects" folder with its own scroll.

## What you can do here

- talk to the agent in a chat window in the app's style, or switch to its terminal (<kbd>Chat</kbd> / <kbd>Terminal</kbd> above the agent);
- start an agent in a project folder with ▶ and stop it with ■;
- keep several channels running and switch with <kbd>Ctrl+1</kbd>…<kbd>Ctrl+9</kbd>;
- close a channel with its cross, a middle click or the right-click menu; rename a channel;
- open regular terminals (the terminal icon in the "Channels" card, or middle-click an empty spot in the channel list);
- see on the right how many tokens the agent used today, over 7 or 30 days, how much of its input came from cache (the ring) and how the work went day by day;
- see where an agent wrote something while you were elsewhere (blue dot) and where it is **waiting for you** (yellow dot + notification);
- see each project's git state: uncommitted files and, separately for every server (GitHub, Forgejo…), whether everything is pushed;
- create folders and `.md` notes in the projects folder, rename them or move them to the trash;
- start a new session with the agent, resume any earlier one or compact a long conversation — in the channel menu ⋯;
- paste a screenshot, a video or any file into the conversation — <kbd>Ctrl+V</kbd> or drag it onto the agent's window;
- move a conversation from one agent to another, including from ChatGPT, Claude.ai or Gemini;
- open `.md` files (a plan, `README.md`, `PLAN.md`) in the editor right here.

## How to start working on a project

1. On the right, press <kbd>Choose projects folder</kbd> and pick the folder with your projects (once; change it in Settings → Flow).
2. Press ▶ <kbd>Start</kbd> next to a project. A channel named after the folder appears and the agent starts in it.
3. Talk to the agent in the terminal as usual. If you already talked to Claude in this folder, the conversation continues.
4. To stop the agent, press ■ <kbd>Stop</kbd> next to the project or at the top of the channel. Everything the agent started (dev servers, background commands) ends with it — on Linux and on Windows. The screen stays until you start the channel again.

## How to close a channel

1. Hover over a channel in the list on the left — a cross appears in place of its number.
2. Click the cross. Or middle-click the channel, or right-click → <kbd>Close</kbd>.
3. If something is running in the channel, the app asks first — press <kbd>Stop and close</kbd>. The agent or terminal stops and the channel disappears from the list.

The agent's conversation isn't lost: ▶ next to the project on the right opens a new channel and Claude continues the same conversation.

Right-clicking a channel also lets you <kbd>Rename</kbd>, <kbd>Stop</kbd> or <kbd>Start</kbd> it and open <kbd>Channel settings</kbd>.

![Channel menu](../../img/flow-channel-menu.png)

## How to open a regular terminal

1. In the "Channels" card press the terminal icon next to <kbd>+</kbd>. Or middle-click an empty spot in the channel list.
2. "Terminal 1" (then 2, 3…) appears in the list, already open in your home folder.
3. It's your usual shell with your settings: zsh reads `~/.zshrc`, bash its own files, just like the system terminal.
4. Rename it with right-click → <kbd>Rename</kbd>. Close it like any channel (cross, middle click, menu).

The terminal runs in tmux like the agents: closing the app doesn't stop it. Time in a terminal doesn't count as agents' work.

![Terminal in Flow](../../img/flow-terminal.png)

## How to create a channel yourself

1. In the "Channels" card press <kbd>+</kbd> (<kbd>New channel</kbd>).
2. Enter a name, press <kbd>Choose folder</kbd> and pick an agent.
3. For <kbd>Custom command</kbd>, type a command (for example `npm run dev`) or leave it empty for a plain terminal.
4. Press <kbd>Save</kbd>, then <kbd>Start</kbd>.

Change a channel with ⚙ at its top or by double-clicking it in the list. Drag channels to reorder them: a blue line shows where the channel will land.

## How to work with project files

1. Click a folder on the right to expand it.
2. Right-click or <kbd>⋯</kbd>: <kbd>New folder</kbd>, <kbd>New .md note</kbd>, <kbd>Rename</kbd>, <kbd>Move to trash</kbd>.
3. Click an `.md` file to open it in the middle; it saves by itself. Go back with <kbd>Back to terminal</kbd>.

## How to see what is pushed

Git marks are under the channel name and in the terminal header. Hover to see the details.

- <kbd>✎3</kbd> — 3 files changed or added and not committed;
- <kbd>origin ✓</kbd> — the `origin` server has everything;
- <kbd>forgejo ↑2</kbd> — 2 commits not pushed to `forgejo` yet; “tag” — a tag (e.g. a new version) is not pushed;
- <kbd>origin ↓</kbd> — the server has newer commits than you;
- <kbd>forgejo ⚠</kbd> (dashed) — the server did not answer within 10 seconds (off or no network).

The project on the right has a single mark: the most important of these. Servers are checked every 5 minutes, when you return to the window, after an agent exits and with the ↻ button next to the marks. The app only reads the servers' state and never changes your repositories.

## How to talk to the agent in the chat

Claude Code, Codex, Gemini CLI and OpenCode channels open as a chat: your messages on the right, the agent's answers as text, and what it did (read, changed, ran) as short lines. Click a line to see the change in the file or the command's output.

1. Write a message at the bottom and press <kbd>Enter</kbd> (<kbd>Shift+Enter</kbd> for a new line).
2. A file: the paper clip, <kbd>Ctrl+V</kbd>, or drop it on the chat.
3. While the agent works, what it is doing shows above the box; <kbd>Stop the answer</kbd> interrupts it.
4. When the agent asks for permission or offers a choice, the <kbd>The agent is waiting for you</kbd> card appears with its screen and key buttons (1, 2, 3, arrows, <kbd>Enter</kbd>, <kbd>Esc</kbd>). For anything more, <kbd>Open the terminal</kbd>.
5. The <kbd>Chat</kbd> / <kbd>Terminal</kbd> switch above the agent shows the same agent and the same conversation; the app remembers the choice for each channel.

![Chat with an agent](../../img/flow-chat.png)

The agent works just as it does in the terminal, with your sign-in and its own settings: the chat reads the agent's own record of the conversation and types your messages into its terminal.

![The agent is waiting for you](../../img/flow-chat-waiting.png)

## When an agent is waiting for you

If an agent finished or is asking for permission while you are in another channel, page or window, the channel dot turns yellow, a sound plays, a system notification appears and the app flashes in the taskbar. The mark goes away as soon as you open the channel.

- Turn notifications off in Settings → Flow; pick the sound in Settings → Notifications (<kbd>No sound</kbd> to turn it off).
- The app considers an agent waiting when it rings the terminal bell, or worked and then went quiet for 10 seconds.

The number of agents waiting for you is visible from other pages too: a yellow number next to <kbd>Flow</kbd> in the left menu. A red dot there means an agent exited with an error and you have not opened the channel yet.

Agents run in tmux (if it is installed): close the window or lock the profile and the agent keeps working; when you open the app again, the channel attaches to the same session. Reloading the window (<kbd>F5</kbd>) does not interrupt agents either.

After the computer shuts down (or the power goes out), or without tmux after the app closes, channels that were running start again by themselves as soon as you sign in, and continue their conversation. Channels you stopped with <kbd>Stop</kbd>, or whose agent exited on its own (e.g. `/exit`), aren't restored. Turn it off in "Settings → Flow → Restore agents after a restart".

## How to work with the agents of another computer

Flow on a phone or on another PC shows the channels of your computer: the same agents and the same conversations, not a copy. The agents themselves run on that computer.

1. On the PC with the agents: Settings → **Access to Flow** → turn access on → <kbd>Connect a device</kbd>.
2. On the phone or the other PC: <kbd>Flow</kbd> → <kbd>Add computer</kbd>. On the phone scan the code; on a PC enter the address and the code.
3. Compare the four words on both screens. If they are the same, choose the access level on the PC and press <kbd>The words match, allow</kbd>. If they differ, cancel.
4. On the phone confirm that it's you, with a fingerprint or the screen lock. The phone asks again after 15 minutes without activity and at least once every 8 hours.
5. Pick a channel. On the phone those that wait for you come first; <kbd>Yes</kbd>, <kbd>No</kbd>, <kbd>Esc</kbd> and <kbd>Ctrl+C</kbd> are above the field, the terminal and the files at the top. On a PC the channels of other computers are below your own, and a plum frame reminds you where your words go.

![A channel of another computer on a PC](../../img/flow-remote.png)

![Flow on a phone](../../img/phone-flow.png)

Good to know:

- Both devices must be on the same network or in your VPN. There is no access over the internet without a VPN.
- After that PC restarts, somebody has to open the profile on it.
- While the agent asks a question, the message field is locked, so that a message doesn't become an accidental answer.
- If the agent lets you choose several options, the numbers only tick them. When everything is ticked, press <kbd>Send the choice</kbd>.
- Files you attach are sent to that computer.
- Notifications that an agent waits come only while the app is open.
- With the level “View only” you can watch but not write.

## How to choose whether Claude Code asks for permission

Claude Code normally asks in the terminal before it runs a command or changes a file (its own settings decide exactly when). In a new profile the app leaves this as it is. To let it work without asking:

1. Open <kbd>Settings</kbd> → <kbd>Agents</kbd> and turn on <kbd>Let Claude Code work without asking for permission</kbd> on the Claude Code card.
2. Stop the channel and start it again.

**Be careful:** Claude Code is then started with `--dangerously-skip-permissions`. It runs any command and changes or deletes any file your account can access, without asking first. Text it reads in a project or on a web page can also influence what it does.

The other agents are started without such flags and follow their own settings.

## How to work with your own agent

Your own agent works with a model on your computer or server (how to start it: [Settings](Settings.md#how-to-run-your-own-agent-on-your-own-model)). Instead of a terminal, the channel shows a conversation drawn by the app itself.

![Own agent in Flow](../../img/flow-local.png)

1. Create a channel (or open ⚙ of an existing one) and choose the agent <kbd>Own agent</kbd>.
2. Write the task and press <kbd>Enter</kbd> (<kbd>Shift+Enter</kbd> starts a new line).
3. The agent lists, reads and searches the channel folder's files on its own; each action shows under the answer, click it to see the result.
4. Before changing a file the agent shows the changes (red: what it removes, green: what it adds), and before running a command, the command. Press <kbd>Allow</kbd> or <kbd>Decline</kbd>, or allow such actions for the rest of the conversation.
5. <kbd>Stop</kbd> interrupts the current answer. <kbd>New conversation</kbd> starts from a clean slate, and earlier ones stay in the list above the conversation: choose one to go back to it. The bin next to it deletes the open conversation.

The agent stays inside the channel folder. At the bottom you see how much of the conversation memory is used and how fast the model writes. When the memory runs out, the oldest parts of the conversation are shortened on their own. Conversations are kept encrypted in the profile.

Conversations belong to the project, not to the channel: they show in every channel of the same folder, and with conversation sync on, also in this project's channel on your other computer ([how to turn it on](Settings.md#how-to-sync-own-agent-conversations-between-your-computers)). The project is found from the git repository (its `origin` address), or without git from the folder name. If the folder is named differently on the other computer, enter the same <kbd>Project for conversations</kbd> in the channel's ⚙ on both. A conversation continued on two computers while they could not see each other becomes two: the second is marked "branch from another computer".

## How to paste a ready command

1. In the channel header click <kbd>Commands</kbd>.
2. Pick a command — the text goes into the agent's terminal (and is sent right away if set so).
3. Your own commands — <kbd>Edit commands…</kbd> in the same menu (opens "Settings → Flow").

## How to start a new session or resume an earlier one

Long conversations wear agents out: they get confused and make things up more often. Then it is better to start a new session — the old one doesn't go anywhere.

1. Click ⋯ next to the channel name (or right-click the channel).
2. Choose <kbd>New session</kbd> — the agent restarts with a clean conversation. If it is working right now, the app asks first.
3. To go back to an earlier one — <kbd>Resume a session…</kbd>: the list shows each one's title (the first words of the conversation), when it was and how big it is. Click the one you need.
4. Don't want to lose the conversation, but the agent is already drifting — <kbd>Compact the conversation</kbd>: the agent briefly retells itself what happened.

When a conversation gets long, a quiet bar with the same buttons appears above the terminal; hide it with ✕.

![Choosing a session](../../img/flow-session-menu.png)

The same menu has <kbd>Copy the session ID</kbd> (to open this conversation in a regular terminal), <kbd>Open the project folder</kbd> and <kbd>Duplicate the channel</kbd> — a second agent in the same folder.

## How to paste a screenshot, a video or any file

1. Copy a screenshot (or a file in the file manager).
2. Click into the agent's terminal and press <kbd>Ctrl+V</kbd> — or just drag the file onto the agent's window.
3. The file's path appears in the agent's prompt — add what to do with it and send.

Any file works: HTML, CSS, a spreadsheet, a PDF, an archive. The agent reads it itself. From a video the app also takes 8 frames — agents can look at pictures, not at video. Pasted files are kept in the app's own folder and removed by themselves after 7 days.

## How to move a conversation to another agent

1. In the channel menu ⋯ choose <kbd>Export the conversation…</kbd>, click the conversation and pick a folder. A folder with the conversation appears there: `conversation.md` (the whole conversation as text), `media/` (pictures, sound, video) and `original/` (the agent's own file).
2. In another agent's channel — <kbd>Import a conversation…</kbd> and pick `conversation.md` from that folder. The agent gets the conversation and continues from there.
3. Imported into the same agent (for example, on another computer), the conversation is restored exactly as it was.

**From ChatGPT, Claude.ai or Gemini.** First download your data in the service itself:

- ChatGPT — "Settings → Data controls → Export data", the archive comes by email;
- Claude.ai — "Settings → Privacy → Export data";
- Gemini — [Google Takeout](https://takeout.google.com), only "My Activity" → "Gemini Apps" (JSON is more reliable than HTML).

Then in a channel — <kbd>Import a conversation…</kbd>, pick the downloaded `.zip` and click the conversation in the list.

What comes over: ChatGPT — text, pictures and sound; Claude.ai — text and the contents of attached documents (its archive has no pictures, only their names); Gemini — prompts, answers and attached files. Gemini keeps single prompts rather than conversations: the app puts them together by the conversation link, and where there is none, by time (a pause of more than 30 minutes starts a new conversation).

> An export is plain files without encryption. Before passing them on, check that there are no passwords or keys in them.

## How to open a terminal next to the agent

1. The agent must run in tmux. In the channel header click the split button.
2. Choose <kbd>Terminal on the right</kbd> or <kbd>Terminal below</kbd> — a shell opens in the project folder.
3. Switch between parts with the mouse. Close it with `exit`; the agent keeps working.

## How to see what the agent changed

1. In the channel header click <kbd>Changes</kbd>.
2. At the top — the commit the changes are counted from and how many commits the agent made; below — the files (`+` lines added, `−` removed, "new" — not in git yet).
3. Click a file to expand or collapse its changes. Close with ✕.

![Changes this session](../../img/flow-diff.png)

The starting point is the folder state when the agent was last started. It is view-only: nothing is reverted.

## How much an agent costs

At a glance — on the right, no clicks needed: the "Tokens" card shows new tokens (what the agent read for the first time and wrote), output, how much was re-read from cache and the amount for the period chosen in "Controls" (<kbd>Today</kbd>, <kbd>7 days</kbd>, <kbd>30 days</kbd>), and the ring shows how much of the input the agent read from cache (the more, the cheaper). Re-read from cache is the whole conversation the agent reads again before every reply: it easily reaches tens of millions a day but costs ten times less, so it is not added to tokens. "Week" shows new tokens for each of the last 7 days, today's bar is the last one. The numbers refresh every two minutes.

In detail:

1. In the "Controls" card on the right click <kbd>Costs</kbd>.
2. Pick a period: <kbd>Today</kbd>, <kbd>7 days</kbd> or <kbd>30 days</kbd>.
3. You see the total, tokens per day and per model. Model prices are changed in "Settings → Flow → Model prices".

![Agent costs](../../img/flow-costs.png)

For now costs are counted only for Claude Code. With a Pro/Max subscription tokens are not billed — this is an estimate at API prices.

## How to find something in conversations with agents

1. Click the <kbd>Search conversations</kbd> field in the top card or press <kbd>Ctrl+Shift+F</kbd> (works in the terminal too).
2. Type a word or phrase — from 2 characters. Case does not matter.
3. The list shows who said it (<kbd>You</kbd> or <kbd>Agent</kbd>), the project and the time. Pick a row with ↑↓ and press <kbd>Enter</kbd> (or click).
4. The conversation opens in the centre at the found place, matches highlighted. Close with ✕.

![Search conversations](../../img/flow-search.png)

It searches all conversations with Claude Code on this computer, even if conversation logs are off. The first search may take a second.

## How the agent's working time is counted

While an agent works or you write to it, the chat shows a running timer of the task "channel · agent". If both the agent and you are silent for over 5 minutes, the timer stops at the last action and starts again when work continues. One task per channel per day.

- This time is not in the report, which is about your own work. Time, commits and spend for each channel are in <kbd>Statistics</kbd> → <kbd>Agents</kbd>.
- Don't want to count this channel today — click "Finish" on its task in the chat.
- To turn it off completely — "Settings → Flow → Track agents' working time".

## How to copy a long agent answer

Selection in the terminal itself does not go beyond the visible screen, so long output was copied only in part. To take all of it:

1. Click <kbd>Channel text</kbd> (the copy icon above the terminal).
2. A window opens with the whole channel history as plain text, scrolled to the bottom — to the newest.
3. Select what you need with the mouse (you can scroll while selecting) — it is copied right away; or click <kbd>Copy all</kbd>.
4. <kbd>Esc</kbd> or <kbd>Close</kbd> takes you back to the terminal.

Long lines in this text are not broken by screen wrapping, and an agent's tables become real tables once pasted into the chat.

## Keys in the terminal

- <kbd>Ctrl+C</kbd> works as in any terminal: it interrupts the agent;
- <kbd>Ctrl+Shift+C</kbd> copies the selection, <kbd>Ctrl+V</kbd> or <kbd>Ctrl+Shift+V</kbd> pastes;
- the middle mouse button pastes what you last selected (here or in another app) — once; the right button pastes nothing in the terminal;
- <kbd>Ctrl+1</kbd>…<kbd>Ctrl+9</kbd> switch channels, <kbd>F1</kbd> opens this help.
- Scroll the output: mouse wheel or <kbd>PageUp</kbd> / <kbd>Shift+PageUp</kbd>; <kbd>PageDown</kbd> or <kbd>q</kbd> takes you back to the bottom. In Claude Code and other full-screen programs that handle the mouse themselves, the program scrolls.
- Start typing while the history is scrolled up — the terminal jumps back to the bottom and the text goes to the program.
- <kbd>Commands</kbd>, <kbd>Changes</kbd> and <kbd>Costs</kbd> exist only in agent channels, not in a plain terminal.

## If something goes wrong

- **Claude Code is dark in the light theme** (your messages show as a dark grey bar). The app starts Claude Code with the same theme as its own — light or dark — keeping your variant (for example, colour-blind friendly). The agent takes its theme at start, so when it was started with another theme (before an update or a theme switch), a bar with <kbd>Restart</kbd> appears above the terminal — press it; the conversation continues.

- **Words you did not send appeared in an agent conversation** (for example, button names from another page). A paste reaches the agent only right after you press in the terminal — middle click, <kbd>Ctrl+V</kbd>, <kbd>Ctrl+Shift+V</kbd> or <kbd>Shift+Insert</kbd>. If such words still appear, report what you did just before and send the log (<kbd>Settings</kbd> → <kbd>About</kbd> → <kbd>Open the logs folder</kbd>): it shows when and where the paste came from (without the text itself).

- **Git says “Another git process seems to be running… index.lock”.** If no git is running now, delete `.git/index.lock` in the project folder and try again.
- **The channel ended right away (red dot).** Read the terminal. Usually the agent is not installed or not signed in: start it in the channel again and sign in as the agent asks.
- **“Could not start…”.** The agent program is missing. Install it or pick another agent in ⚙.
- **“The projects folder is not available”.** The drive with your projects is not connected. Connect it and press ↻ <kbd>Refresh</kbd>.
- **New files are not shown.** The list refreshes when you return to the app window, or with ↻.
- **The agent closed at once and then started again.** This is expected: there was no conversation to continue in this folder, so the app started the agent with a new one.
- **The agent is missing or not signed in.** See Settings → Agents: it shows each agent's state and has an <kbd>Install</kbd> button.
- **⚠ next to a server that works.** The server asks for a password or key the app cannot enter. Check that `git push` works in a terminal without a password (e.g. with an SSH key).
- **“Agent is waiting” arrives while the agent is still working.** The agent printed nothing for a while (e.g. waiting for the network). This is rare; notifications can be turned off in settings.
- **Agents stopped by themselves.** Without tmux they stop when the profile locks or the app closes; after you sign in they start again by themselves and continue the conversation (unless "Restore agents after a restart" is off). To keep agents running, install the `tmux` package and check the switch in "Settings → Flow".
- **Cannot select text with the mouse.** In tmux the mouse scrolls and switches panes; hold <kbd>Shift</kbd> while selecting.
- **No split button.** The agent runs without tmux. Turn tmux on in settings and start the channel again.
- **"The channel folder is not in git" in changes.** Changes are shown only for folders with git.
- **"The model is not running" in an own-agent channel.** Press <kbd>Start</kbd> in that strip or in "Settings → Own agent".
- **The own agent says "Not enough video or main memory".** Lower the conversation memory in "Settings → Own agent" or choose a smaller model (Q3 instead of Q4, for example).
- **The own agent answers very slowly.** The model doesn't fit on the graphics card and partly runs on the processor. Lower the conversation memory, close other programs that use the graphics card, or choose a smaller model.
- **Search finds nothing.** Only conversations with Claude Code are searched for now. Check the word is spelled as in the conversation.
- **The agent's timer runs although I'm not working.** The agent is printing something (e.g. a long build) — that is its work. Stop the agent ■ or turn tracking off in settings.
- **The chat says "This agent's conversation couldn't be read".** The agent changed how it stores conversations. Switch to <kbd>Terminal</kbd>: everything works there.
- **The chat doesn't show an answer the terminal has.** Some agents write the answer only at the end of a step; wait a few seconds. If several channels with the same agent work in one folder, the chat shows the latest conversation; pick the one you want in the ⋯ menu → <kbd>Resume a session…</kbd>.
- **"Resume a session…" shows an empty list.** There were no conversations with this agent in this folder yet, or the agent changed how it keeps sessions. "New session" and "Continue the last one" work either way.
- **A screenshot doesn't paste.** Click into the agent's terminal first. If the clipboard has a picture but nothing is pasted, save the screenshot as a file and drag it onto the window.
- **A video came without frames.** The system lacks a codec for this format. The agent still got the video's path; convert it to MP4 or WebM if you need the frames.
- **"This isn't an export archive…".** Pick the `.zip` the service sent, without unpacking it. For Gemini, the Takeout must include "My Activity".
- **"The conversations in the archive couldn't be read".** The service changed its export format. Report it in Issues on GitHub; meanwhile you can import the conversation as text: save it as a `.md` file and pick it in <kbd>Import a conversation…</kbd>.
- **"no price" in costs.** The model is not in the price table — add it in "Settings → Flow → Model prices".
- **The computer is off or not on the network.** Check that it is on and its profile is open, that both devices are on the same network or VPN, and that its firewall lets through the port (UDP) shown in Settings → Access to Flow.
- **“Yes” and “No” don't work.** The app didn't recognise the options and doesn't guess. Choose with the keys below the question, or open the terminal.
