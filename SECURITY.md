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
- the deployment and packaging scripts.

Vulnerabilities in the AI agents you run inside Flow should be reported to their own vendors.

## Known limits by design

- Profile names, logins and colors are stored unencrypted, because they are shown before you sign in.
- Notes kept in a plain folder and agent conversation logs are **not** encrypted. Both are opt-in, and the app warns about it.
- An agent started in Flow runs with your user's permissions. **Settings → Agents** can start Claude Code with `--dangerously-skip-permissions`, so that it runs any command without asking. This is off in new profiles and on in profiles created before the switch existed, because earlier versions always did this.
- An attachment opened in another app is written decrypted to the app's private cache folder. The copy is removed when the profile is locked and when the app starts. Programs running under your account can read it until then.
- Updates from GitHub are off until you turn them on. GitHub then sees your IP address whenever the app checks for an update, unless you set a proxy. Desktop packages are installed only with the project's signature; Android accepts only an APK signed like the installed app.
- The sync server cannot read your records, but it does see metadata such as device names, sizes and timing.
- A malicious sync server can withhold, delay or lose changes, and devices may not notice. It cannot read or forge records without the vault key.
- With own-agent conversation sync on, a PC announces itself on its local network every few seconds. The beacon is sealed with the group key, but others on the network can see that a Workflowice PC is there. PCs of one sync vault share a group key derived from the vault key. If a PC that holds the group key is lost, turning sync off and on again does not change that key; use **Forget** on the other PCs, so they no longer let the lost PC in.
- Revoking a device blocks its access to the server but does not change the vault key. A revoked device keeps the records it already has, and if it also gains access to the server's data, it can still decrypt it, including later changes. To get a new key, turn sync off with the option to erase the server data, then connect every device again.
