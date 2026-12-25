# Workflowice on a phone (Android)

## What it is

Workflowice for Android: chat, reports, processes, planner, notes and statistics. Records are encrypted with the profile password, as on the PC. They travel between the PC and the phone through your [sync server](sync-server.md), or directly from a PC that shares sync itself.

What is different from the PC:

- Flow shows the agents of your PC; the agents themselves, their settings, the choice of data folder and autostart are only on the PC;
- Statistics and Settings are under <kbd>More</kbd> in the bottom bar;
- when the app is minimized, sync only sends what you typed and then sleeps, which saves battery; news from the PC appears as soon as you open the app;
- reminders arrive even when the app is closed, but without the event's name — only the time;
- Back first closes an open window, menu or help, then leaves an open note or settings section, then returns to the previous page; only in the chat, with nothing open, does it minimize the app (it is not closed, so it opens instantly next time);
- while the keyboard is open, the bottom bar with sections hides;
- the timer strip above the chat starts folded into one line (the ˅ arrow unfolds it, ˄ folds it; the phone remembers your choice), and folds by itself while the keyboard is open. Tap a timer in the strip to write into its process without opening the process panel;
- attachments from other devices are downloaded when you open them, which saves traffic and space.

You need Android 9 or newer on a 64-bit phone. Root is not needed.

## What you can do here

- install the app from an APK file;
- connect the phone to sync by scanning a QR code from the PC — through a sync server, or directly to a PC that shares sync;
- write to the agents on the PC, answer their questions, see the terminal, the changes and the files;
- sign in with a fingerprint instead of the password;
- update the app from your sync server or from a PC that shares sync, keeping your records;
- save a report to a file: it goes to Downloads → Workflowice → your login, and <kbd>Share</kbd> saves it anywhere else or sends it;
- send the app's log to the developer: <kbd>About</kbd> → <kbd>Share the log</kbd>;
- keep the signing key safe (only if you build the app yourself).

## How to install

You need the file `Workflowice_<version>_arm64.apk`. If you build the app yourself, it is in `builds/android/` on the build PC.

1. Copy the APK to the phone: over USB to the Downloads folder, through a messenger, or from a shared folder.
2. **Samsung only (One UI 6 and newer):** Settings → **Security and privacy** → **Auto Blocker** → turn it off. While it is on, Samsung does not install apps from outside the stores.
3. Open the APK in your file manager. When asked about unknown sources, press <kbd>Settings</kbd>, turn on **Allow from this source** and go back.
4. Press <kbd>Install</kbd>. If Play Protect offers to scan the app, agree. If it warns about an unknown developer, press <kbd>Install anyway</kbd>: the app is signed with the key of whoever built it, not with a Google Play key.
5. **Turn Auto Blocker back on** (step 2).
6. Open Workflowice and create a profile: name, login, password. Save the recovery key that the app shows.

![First start on a phone](../../img/android-welcome.png)

## How to connect the phone to sync

You need a PC that is already connected to the sync server.

1. On the PC: Settings → **Sync** → <kbd>Add device</kbd>. A QR code appears; it is valid for 5 minutes.
2. On the phone: Settings → **Sync** → <kbd>Scan QR from PC</kbd>.
3. The camera screen opens and explains why the camera is needed, and Android asks for access (only the first time). Press <kbd>While using the app</kbd>. The camera works only on this screen; no images are saved or sent.
4. Point the camera at the QR code. To change your mind, press <kbd>Cancel</kbd> or Back. The phone connects by itself, and the records from the PC appear in a few seconds.

Without a camera (there is none, or you refused access): press <kbd>Copy string</kbd> under the QR code on the PC, move the string to the phone directly (in a text file over USB, or with a shared clipboard such as KDE Connect), paste it into **Connection string** and press <kbd>Connect</kbd>. The string contains the key to your data: do not send it by messenger or e-mail.

![Sync on a phone](../../img/android-settings-sync.png)

## How to connect the phone to a PC

No server: the PC shares sync itself, and the phone connects to it on the same Wi-Fi network or through a tunnel (WireGuard, Tailscale).

1. On the PC: Settings → **Sync** → <kbd>Turn on sharing</kbd> (details: [Settings](Settings.md#how-to-sync-without-a-server--the-pc-shares)).
2. On the PC press <kbd>Add device</kbd>. A QR code appears for 5 minutes.
3. On the phone: Settings → **Sync** → <kbd>Scan QR from PC</kbd>, and point the camera at the QR code.
4. The records from the PC appear in a few seconds. The phone shows “Synced” and, below it, “PC sharing sync” with its addresses.

Good to know:

- The phone syncs only while the PC is reachable: the app on the PC is open, the profile is unlocked, and the phone is on the same network or in the tunnel. Otherwise it shows **“PC unreachable — will retry”**; what you typed on the phone waits and goes through when the PC is back.
- If the PC's address changes while the phone is in touch, the phone learns the new one by itself. If the address or port changed while the phone was away, or the PC shows “Port changed”: on the same network press <kbd>Scan the QR again</kbd> and scan the QR code from <kbd>Add device</kbd> on the PC. The phone stays the same device and nothing is lost.
- <kbd>Why is it unreachable?</kbd> checks each address of the PC and tells the reason: no answer (off, asleep, another network), the app on the PC is closed, a different certificate, or the device was removed.
- **Android 17 and newer** let the app into the local network or a VPN only with your permission. The app explains this before connecting, and Android then asks about access to nearby devices: <kbd>Next</kbd> → <kbd>Allow</kbd>. A server with a public address needs no permission.
- A phone connected to a PC does not see devices connected to a sync server, and the other way round: a profile has one sync source.
- App updates through <kbd>Download and update</kbd> can come from the PC too: choose the new APK on the PC under **Phone updates** (see [How to update](#how-to-update)).

![The PC is unreachable](../../img/settings-sync-pc-offline.png)

## How to work with the agents on the PC

Open <kbd>Flow</kbd> → <kbd>Add computer</kbd> and scan the code that the PC shows: Settings → Access to Flow → Connect a device. The phone must have a screen lock. All the steps are in the [Flow](Flow.md) guide.

![Flow on a phone](../../img/phone-flow.png)

## How to sign in with a fingerprint

This works if Android already has fingerprints for unlocking the screen. The password stays: you can always sign in with it.

1. Sign in with the password. The app asks **“Unlock with fingerprint?”** → <kbd>Yes, use fingerprint</kbd> → touch the sensor.
2. From then on the app asks for the fingerprint when it opens. To use the password, close the request and type it.

To turn it on or off later: Settings → **Profile** → **Fingerprint unlock**. If you add a new fingerprint to the phone, Android cancels fingerprint sign-in for safety: sign in with the password and the app offers to turn it on again.

## How to update

**Through the sync server** (the phone is connected to sync):

1. On the PC where the app is built, publish the new APK to the server. Give the address once; it is remembered:

   ```bash
   ./Workflowice.sh build android
   ./Workflowice.sh android publish user@sync.example.com
   ```

   Expected: `✓ Phones will get the update to …`. If the server is on the same machine, leave the address out.
2. The phone checks the server when the app opens and every 6 hours, and says that a new version is available.
3. **Samsung only:** turn off Auto Blocker, as for the installation.
4. Settings → **About** → <kbd>Download and update</kbd>. The first time, the app asks for permission: <kbd>Open Android settings</kbd> → turn on **Allow from this source** → go back. If Android closed the app when you did, open it and sign in, and the update continues.
5. Stay on the page while the app downloads and prepares the update. If Android asks, press <kbd>Update</kbd>; Android 12 and newer often do not ask.
6. The app closes: that is how Android updates it. On Android 17 it usually opens again by itself. If not, after a few seconds tap the notification “Workflowice was updated to …”, or open the app yourself. Sign in. You are back in the same place, with your unfinished chat message.
7. Turn Auto Blocker back on.

If you do not want to give the permission, press <kbd>Save the file to Downloads</kbd>: that folder opens, tap `Workflowice-update.apk` and press <kbd>Update</kbd>. The app does the same by itself if Android refuses to install the update. On Android 9 the “Share” window opens instead of the folder: save the file and open it.

The phone compares the downloaded file with the server's checksum and makes sure that it is Workflowice, signed with the same key and not older; Android checks the signature again. A replaced file cannot be installed.

**Through a PC that shares sync** (the phone is connected to the PC):

1. On the PC: Settings → <kbd>Sync</kbd> → expand **Phone updates** → <kbd>Choose APK…</kbd> and pick `Workflowice_<version>_arm64.apk`.
2. The PC shows “Sharing version …”. The app checks that this is an APK of Workflowice for phones and takes the version from the file itself.
3. On the phone, do the same as with a server: steps 2–7 above. The phone must be on the same network as the PC (or in the tunnel), and the app on the PC must be open.

<kbd>Remove</kbd> on the PC stops offering the update. Until you pick a file, the PC offers phones nothing.

**Without a server:**

1. Copy the new APK to the phone and open it, as for the installation (turn off Auto Blocker for that time).
2. Press <kbd>Update</kbd>. **Do not uninstall the old version first**: that erases the records on the phone. If sync is connected, they come back, but attachments have to be downloaded again.
3. Open the app and sign in with the password. The records are in place.

## If you build the app: the signing key

Android updates an app only with an APK signed with **the same key**. The key is created during the first build, in `secrets/android/` of the repository folder. **If the key is lost, no update can ever be installed**: people have to remove the app and install it again.

1. Save a copy of the key on another medium:

   ```bash
   ./Workflowice.sh android key-backup /media/usb/workflowice
   ```

   It asks twice for a password of at least 12 characters. Keep the password apart from the copy.

2. To restore the key on another PC:

   ```bash
   ./Workflowice.sh android key-restore /media/usb/workflowice/workflowice-android-key-<date>.tar.enc
   ```

   It shows the key's SHA-256 fingerprint; it must be the same as `./Workflowice.sh android key` shows on the old PC.

3. The key's password is sealed in the security chip (TPM) of each build PC, not stored in a file, so a copied `secrets/` folder signs nothing on another machine.

**If something went wrong:** when the build says that the password cannot be unsealed on this PC (after a change in the BIOS or Secure Boot), or that it is not sealed for this PC yet, run `key-restore` from the copy (step 2): the key stays the same and the password is sealed again. If sealing fails because there is no TPM, turn on TPM 2.0 in the BIOS.

Build: `./Workflowice.sh build android` → `builds/android/Workflowice_<version>_arm64.apk`. Test in an emulator without a window: `./Workflowice.sh android test`.

### Registration with Google

Certified Android phones are gradually starting to install only apps of registered developers. If you give your own build to other people, register it in the [Android Developer Console](https://android.google.com/developerconsole/). A free account with limited distribution is enough for up to 50 devices, but every phone has to be authorized:

1. Console → **Devices** → add a device and name it.
2. Scan the QR code with the phone and confirm. The phone shows an **authorization code**.
3. **Enter this code in the console** → **Add device**. Without the code the device stays “Pending”.
4. After a minute or two the device is authorized and the APK can be installed.

For a new signing key the console asks for its SHA-256 fingerprint: `./Workflowice.sh android key` shows it.

## If something went wrong

- **“App not installed” or “The package conflicts with an existing one”** — the installed app is signed with another key, for example a test build. Install an APK signed with the same key. If that key is lost, remove the old app and install the new one; the records come back through sync.
- **The installation is blocked without an explanation** — Auto Blocker is on (step 2 of the installation).
- **<kbd>Scan QR from PC</kbd> has no camera access** — Android Settings → Apps → Workflowice → Permissions → Camera → **Allow only while using the app**. Or paste the connection string by hand.
- **“The camera is unavailable”** — the device has no camera, or another app is using it. Close that app and try again, or paste the connection string by hand.
- **The phone does not read the QR code** — move closer so that the code fills most of the screen, and turn up the brightness on the PC. A code older than 5 minutes no longer works: press <kbd>New code</kbd>.
- **“PC unreachable — will retry”** — the PC that shares sync does not answer: the app on it is closed, it is asleep, the profile is locked, or the phone is on another network. Records are not lost; what you typed waits. Press <kbd>Why is it unreachable?</kbd> to see the reason for each address. “No answer” on every address while the PC is on and on the same network usually means a firewall (see the hint on the PC's sharing card) or a changed address: <kbd>Scan the QR again</kbd>.
- **The PC shows “Port changed”** — on the phone press <kbd>Scan the QR again</kbd> and scan the QR code from <kbd>Add device</kbd> on the PC. No new device appears.
- **The QR code belongs to another sync vault** — you scanned another PC's code. To move to it, first <kbd>Turn sync off</kbd> (without erasing), then connect.
- **“This copy was disconnected from sync”** — a backup from another device was restored on the phone. Connect the phone as a new device: <kbd>Add device</kbd> on the PC, <kbd>Scan QR from PC</kbd> on the phone. Details: [Settings](Settings.md#if-you-see-this-copy-was-disconnected-from-sync).
- **The QR code does not work** — it is valid for 5 minutes and only once. Create a new one on the PC: <kbd>Add device</kbd>.
- **A photo or file from the PC does not open** — attachments are downloaded when you open them, so the phone needs a connection to the sync source. If there is no app for this type of file, install a viewer, for example for PDF.
- **A reminder did not arrive** — check that notifications are allowed (Android Settings → Apps → Workflowice → Notifications). The schedule is updated while the app is open: the phone learns about an event created on the PC the next time you open the app. In sleep mode Android may show a reminder a few minutes late.
- **A reminder shows only the time** — this is on purpose: while the app is closed, Android shows reminders itself, and the names of events stay encrypted.
- **Fingerprint sign-in is gone** — a fingerprint was added on the phone or the profile password was changed. Sign in with the password and the app offers it again.
- **<kbd>Download and update</kbd> reports an error** — check the connection to the sync source and try again. If the checksum does not match, the file changed during the download or is damaged: publish the APK again.
- **“This page could not be shown because of an error. Your entries are safe.”** The page failed, the rest of the app works: press <kbd>Try again</kbd> or open another page. If that does not help, press <kbd>Reload the app</kbd>. If it repeats, expand <kbd>Details</kbd> and send the text to the developer: it contains only the error and its place in the app, none of your records.
- **The update is blocked** — Auto Blocker is on, or installing is not allowed: Android Settings → Apps → Workflowice (or the file manager, if you opened the file there) → Install unknown apps.
- **“The update was not installed: the file is from another app…”** — the server or the PC has an APK signed with another key, or an older version. Publish the right file.
- **No notification after the update** — notifications are not allowed for Workflowice. The update does not need them: open the app yourself.
- **“Android does not let the app into the local network”** (Android 17 and newer) — access to nearby devices was not allowed. Only sync with an address in the local network or VPN stops; your records are kept on the phone. Press <kbd>Allow access</kbd>. If Android no longer asks: Android Settings → Apps → Workflowice → Permissions → **Nearby devices** → **Allow**.
- **Google Play Protect says “Harmful app blocked”** — in December 2026 this happened to versions up to 0.60.0. Install the newest version and leave Play Protect on. If it offers to scan the file, agree. If it blocks the newest version too, tell the developer.
- **I cannot find a saved report** — in the phone's file manager: Downloads → Workflowice → your login. The folder cannot be changed; to save a report elsewhere, press <kbd>Share</kbd> in the message after saving.
