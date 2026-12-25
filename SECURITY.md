# Security policy

## Reporting a vulnerability

Please **do not open a public issue** for security problems. Use GitHub's private vulnerability reporting instead:

1. Open the [**Security** tab](https://github.com/tequrity/Workflowice/security) of the repository.
2. Click **Report a vulnerability**.
3. Describe the problem: affected version and platform, steps to reproduce, and the impact you expect.

Use made-up data in your report. Never attach a real profile, recovery key, sync connection string or API key.

We will discuss the report with you privately and publish an advisory once a fix is available.

## Supported versions

Only the latest release receives security fixes.

## In scope

- the desktop and Android apps: profile encryption, key handling, updates, attachment handling;
- the sync protocol, the sync server (`server/`) and sync sharing from a PC;
- the direct sync of own-agent conversations between PCs (discovery beacons, joining by code, the peer protocol);
- access to Flow from other devices (pairing, access levels, confirmation on the phone, revoking);
- the deployment and packaging scripts.

Vulnerabilities in the AI agents you run inside Flow should be reported to their own vendors.

## Known limits by design

- Profile names, logins and colors are stored unencrypted, because they are shown before you sign in.
- Notes kept in a plain folder and agent conversation logs are **not** encrypted. Both are opt-in, and the app warns about it.
- An agent started in Flow runs with your user's permissions. **Settings → Agents** can start Claude Code with `--dangerously-skip-permissions`, so that it runs any command without asking. This is off in new profiles and on in profiles created before the switch existed, because earlier versions always did this.
- An attachment opened in another app is written decrypted to the app's private cache folder. The copy is removed when the profile is locked and when the app starts. Programs running under your account can read it until then.
- Updates from GitHub are off until you turn them on. GitHub then sees your IP address whenever the app checks for an update, unless you set a proxy. Desktop packages are installed only with the project's signature; Android accepts only an APK signed like the installed app, and the app checks that itself before it installs the file or saves it for you to install.
- The sync server cannot read your records, but it does see metadata such as device names, sizes and timing.
- A malicious sync server can withhold, delay or lose changes, and devices may not notice. It cannot read or forge records without the vault key.
- With own-agent conversation sync on, a PC announces itself on its local network every few seconds. The beacon is sealed with a group key, but others on the network can see that a Workflowice PC is there. PCs of one sync vault derive the group key from the vault key; every PC that was ever connected keeps it. The group key does not let anyone in: a PC with an unknown key only appears as a request, and gets nothing until you press **Allow**. The name in a request is whatever that PC claims, so compare the keys. Only private and VPN addresses are answered.
- **Forget** closes a PC's open connections at once and refuses its key for good. The other PCs learn of it through sync or directly, and until then they still let it in: a PC that is off learns when it is back online. PCs on versions 0.62–0.64 do not understand this message: they keep letting the forgotten PC in until you forget it there too, and they still let in any PC that holds the group key. Update all your PCs. Conversations the forgotten PC already has stay on it.
- **Access to Flow from other devices** is off by default. A device with the level **Control** can do whatever you can do at that PC, because it can type anything into a terminal; limiting files to the projects folder is no protection from it. Agents started without permission prompts work without them from afar too. **View only** can't change anything, but sees all that is on the agents' screens and in the project files, secrets included.
- What protects this access: your comparison of the four words when a device connects, the device's own key, the fingerprint or screen lock on a phone, and revoking. A PC as a client asks for no confirmation: whoever can use its open profile can use the access. A device says itself whether it is a phone or a PC, so check the kind shown before you allow it.
- If a phone is stolen, revoke it in **Access to Flow** and in **Sync**: these are separate. A stolen phone also needs the thief to pass its fingerprint or screen lock, at the start, after 15 minutes without activity and every 8 hours. Within these times an unlocked phone with the app open can be used.
- The phone's confirmation key is kept by the phone's secure hardware. The few phones without it keep the key in Android's own protected storage, which is weaker against somebody who has taken over the phone's system; the PC can't tell the difference.
- The app hides Flow of another computer from screenshots, recordings and windows of other apps. Before Android 12 such windows can't be hidden; there, touches that go through a window covering the app are ignored.
- Only private and VPN addresses are let in. This is checked when a connection begins and when it changes to a new path. If a router changes the address on the same path in the middle of a connection, the app isn't told. The connection still needs the approved device's key.
- While access is on, others on your network can see that the port is open. After a restart of the PC there is no access until somebody opens the profile on it.
- The list of removed keys can only take access away. A stolen device that still holds the vault key, or a PC you allowed, can add false entries to it. That disconnects your PCs from each other but opens nothing. You see which PC an entry names as its origin (this name is not proven), and you undo it by connecting the PC again with a code, which gives it a new key.
- A flood of false entries does not protect a device: once the list holds 2000 keys, a PC still takes in an entry about any device or PC it has let in.
- Restoring a profile from a backup turns remote access off and clears who was allowed, because the backup may be older than a removal. Phones and PCs have to be let in again. This works for **Restore** in the app; if you copy a profile folder back by hand, check the allowed devices yourself.
- Connecting with a code: the code has 50 bits, works for 10 minutes, once, and is withdrawn after 5 wrong attempts. Anyone on the network can send wrong attempts and so spoil a code, but not use it. Between PCs on 0.65 or later, a recording of the exchange is useless afterwards. If one of the PCs runs 0.62–0.64, or if someone on the network blocks the newer exchange, the older one is used. A recording of that can be attacked offline to get the group key; this takes about 2^50 slow guesses.
- Revoking a device blocks its access to the server but does not change the vault key. A revoked device keeps the records it already has, and if it also gains access to the server's data, it can still decrypt it, including later changes. To get a new key, turn sync off with the option to erase the server data, then connect every device again.
