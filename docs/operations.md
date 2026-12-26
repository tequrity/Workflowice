# Command reference and operations

`./Workflowice.sh` is the single entry point for development, packaging and the sync server. Run it without arguments
for a menu, or with `help` for the full list; `server help`, `android help` and `desktop help` list the subcommands. Set
`NO_COLOR=1` to turn colors off. No command uses sudo; `server` needs a user with access to Docker.

- [Commands](#commands)
- [Set up a development machine](#set-up-a-development-machine)
- [Packages and releases](#packages-and-releases)
- [Updates, downgrades and logs](#updates-downgrades-and-logs)
- [Sync server](#sync-server)
- [Sync sharing from a PC](#sync-sharing-from-a-pc)
- [Android builds and signing](#android-builds-and-signing)
- [App updates through the sync server](#app-updates-through-the-sync-server)
- [Fonts for some languages](#fonts-for-some-languages)

## Commands

### Development

| Command | What it does |
|---|---|
| `setup` | Installs pinned Node.js, gitleaks and a module structure linter in `~/.local/share/Workflowice-dev/`, verified against checksums, checks the system packages, enables the git hooks (unless git already uses another hooks directory) and installs npm dependencies. |
| `dev` | Runs the app with hot reload. Data goes to a separate development directory. |
| `test` | Runs all checks: versions, documentation, scripts, third-party licenses, formatting, module structure, lint, types, interface, sync server and Rust tests, and a type check of the Android code. The module structure check, the Android check and the browser and WebKitGTK layout checks are skipped when those tools are missing. |
| `check-docs` | Checks that the required documents exist, links and images in them point to real files, the changelog has the current version, every page has a guide in each language, and the script commands are described here. |
| `check-version` | Checks that the version is the same everywhere. |
| `scan-secrets [--staged]` | Scans the working tree, or only staged changes, for secrets with gitleaks. |
| `check-structure [--update]` | Reports new problems in the module structure, such as cycles; `test` runs it too. Accepted findings are listed with their reasons in `tests/structure/`. `--update` rewrites those lists with the current findings and drops the reasons, so add them back. |
| `check-licenses [--update]` | Checks that every [third-party component](licenses.md#libraries) has a license compatible with AGPL-3.0 and that `THIRD-PARTY-NOTICES.txt` is current. `--update` regenerates the file; run it after changing a dependency. |
| `screenshots` | Regenerates `docs/img/` from demo data. Needs Chrome or Chromium. |
| `demo-video [promo\|reel\|story]` | Records a demo video from demo data into `builds/docs/`: `story` is a ~30 s Instagram story for vibe coders, in Ukrainian and English. Needs Chromium and ffmpeg. |
| `app-icons [logo.png]` | Generates all app icons from a logo with a transparent background, `assets/logo.png` by default. Needs Pillow (`python3-pil`). |

### Packaging

| Command | What it does |
|---|---|
| `build [linux\|windows\|android]` | Builds packages into `builds/<platform>/`. `linux` is the default. |
| `package-test [new.deb] [old.deb]` | Tests the `.deb` in a disposable Debian 13 container (podman): install, start, upgrade with data, and refusal to downgrade. |
| `release [patch\|minor\|major]` | Raises the version and adds a section to `CHANGELOG.md`. It does not commit or publish. |
| `sync-version` | Copies the version from `VERSION` to the manifests, lock files, packaging files and README badge. |
| `tidy-builds` | Sorts `builds/` by platform and keeps the 3 newest versions. Change the number with `WORKFLOWICE_KEEP_BUILDS`. |

### Sync and devices

| Command | What it does |
|---|---|
| `server <command>` | Deploys and manages the [sync server](#sync-server). |
| `server-test` | Deploys the server from scratch in a disposable Docker-in-Docker container and checks it. |
| `peers-test` | Runs two app instances in two containers on isolated Docker networks. Conversations: they must find each other by their broadcast beacons alone, exchange nothing until each has allowed the other, then exchange own-agent conversations; a forgotten one must get nothing more. Flow of another computer: they must pair with a code, connect at once every time over two networks, work in a terminal, and a revoked one must be cut off. First, without Docker: a device moves between two networks eight times, and every time the connection must be back within 3 s. |
| `android <command>` | [Builds, signs and publishes](#android-builds-and-signing) the Android app. |
| `desktop <command>` | [Signs and publishes](#app-updates-through-the-sync-server) desktop updates. |

Exit codes: `0` — success; `1` — error, with an explanation; `2` — `setup` finished but system packages are missing;
`64` — unknown command.

## Set up a development machine

You need Linux x86_64 and [Rust](https://rustup.rs). The system package check is written for Debian and Ubuntu.

```bash
git clone https://github.com/tequrity/Workflowice.git
cd Workflowice
./Workflowice.sh setup
```

If system packages are missing, `setup` prints the command that installs them:

```bash
sudo apt-get install -y build-essential libssl-dev libwebkit2gtk-4.1-dev librsvg2-dev libayatana-appindicator3-dev
```

Run it, repeat `setup`, then start the app with `./Workflowice.sh dev`.

## Packages and releases

```bash
./Workflowice.sh release patch        # then describe the changes in CHANGELOG.md
./Workflowice.sh test
./Workflowice.sh build linux
./Workflowice.sh package-test
```

A Linux package needs at least the glibc version of the machine it was built on, so build on the oldest system you want
to support. Pushing a `v*` tag builds the Linux and Windows packages in GitHub Actions and attaches them to the workflow
run as artifacts.

| File | Type | Data |
|---|---|---|
| `Workflowice_<version>_amd64.deb` | Debian and Ubuntu package | `~/.local/share/org.workflowice.Workflowice` |
| `Workflowice-<version>-1.x86_64.rpm` | Fedora package | same |
| `Workflowice_<version>_amd64.AppImage` | no installation | same, or `data/` beside the file if `portable.txt` is there |
| `Workflowice_<version>_x64_en-US.msi` | Windows installer | `%APPDATA%\org.workflowice.Workflowice` |
| `Workflowice_<version>_x64_portable.zip` | no installation | `data\` beside the program |
| `Workflowice_<version>_arm64.apk` | Android app | the app's private storage |

Every package contains `LICENSE.txt` and `THIRD-PARTY-NOTICES.txt`, the copyright notices and license texts of all
third-party components. The notices file is committed and the builds only copy it, so they need no extra tools and stay
reproducible; `./Workflowice.sh test` fails when it no longer matches the dependencies. The sync server image has both
files in `/usr/share/doc/workflowice-sync/`.

### Windows packages

Windows packages are built on Windows, in Git Bash. You need Node.js, Rust with the MSVC toolchain, the Visual Studio C++ build tools
and Strawberry Perl (set `OPENSSL_SRC_PERL` to its `perl.exe`).

```bash
npm ci
./Workflowice.sh build windows
```

**Without Windows**, push a `v*` tag to your fork: GitHub Actions builds the packages and attaches them to the workflow run.

## Updates, downgrades and logs

Install a new version over the old one; data and settings are kept. For a portable version, replace only
`Workflowice.exe` or the `.AppImage` file and leave `data` alone.

An older version may not understand newer data, so the packages refuse to install over a newer version, and the app warns
before it opens data that a newer version has used. If you really need to go back, first make a copy with
**Settings → Storage → Export…**, then run:

```bash
# Debian and Ubuntu
sudo WORKFLOWICE_ALLOW_DOWNGRADE=1 apt install ./Workflowice_<version>_amd64.deb
# Fedora
sudo WORKFLOWICE_ALLOW_DOWNGRADE=1 dnf install ./Workflowice-<version>-1.x86_64.rpm
```

On Windows, uninstall the current version first; your data stays. A database already migrated to a newer schema cannot be
opened by an older version in any case.

**Logs** are in `~/.local/share/org.workflowice.Workflowice/logs` on Linux, `%LOCALAPPDATA%\org.workflowice.Workflowice\logs`
on Windows, and `logs/` beside a portable version. **Settings → About** has a button that opens this folder.

## Sync server

The server runs in one Docker container and passes encrypted changes between your devices. It cannot read your records.
Devices keep working offline and catch up later.

### Deploy

You need Linux, Docker with Compose v2, and a clone of this repository on the server.

```bash
docker compose version
./Workflowice.sh server deploy --domain sync.example.com
```

The first run builds the image, which takes a few minutes. The script then sets up HTTPS, starts the server and prints a
one-time connection string, `wfsync1:…`, also as a QR code. It is valid for 24 hours. In the app, open **Settings → Sync**,
paste it into <kbd>Connection string</kbd> and press <kbd>Connect</kbd>. Add other devices from the app with
<kbd>Add device</kbd>.

- **DNS is optional.** The connection string already contains the server's addresses. If devices use an address that the machine itself does not show, such as a VPN address, add it with `--address 192.0.2.10`.
- **Certificates.** By default the script creates its own certificate authority, limited to your domain and local networks. Devices trust it only for sync. Its root key stays in `secrets/sync-ca/` in the repository, encrypted with a password you choose. Keep that password and a copy of the key somewhere else.
- **Reverse proxy.** If a proxy on this machine or another one already handles HTTPS, see [Behind an existing reverse proxy](#behind-an-existing-reverse-proxy).
- **Firewall.** The script never changes the firewall, DNS or hosts file. It tells you which port to open.

Everything the running server uses is in `~/.runtime/Workflowice/sync/`, not in the repository.

### Behind an existing reverse proxy

The server can run behind nginx, Traefik, Caddy, HAProxy or any other proxy. The proxy handles TLS, and the container
publishes no port.

```bash
./Workflowice.sh server deploy --domain sync.example.com \
  --proxy on --proxy-ca /path/to/root.crt --proxy-network web
```

For a server that is already deployed, use `server proxy on` with the same options; `server proxy off` returns to the
server's own HTTPS.

| Option | In `.env` | Meaning |
|---|---|---|
| `--proxy on` | `WFS_MODE=proxy` | Work behind a proxy on this machine. |
| `--domain` | `WFS_DOMAIN` | Public name of the server. The proxy's certificate must cover it. |
| `--proxy-ca <root.crt>` | file `tls/root.crt` | Root certificate (PEM) of the authority that issued the proxy's certificate. It goes into the connection string, and devices trust only this root. |
| `--proxy-network <name>` | `WFS_PROXY_NETWORK` | Existing Docker network to join. Without it the container stays in its own network, `workflowice-sync_default`; that suits a proxy that uses the host's network or joins by itself. |
| `--label <key=value>`, repeatable | `WFS_LABEL_1`, `WFS_LABEL_2`, … | Extra container labels, for proxies that are configured with labels. |
| `--proxy-port <port>` | `WFS_PUBLIC_PORT` | HTTPS port of the proxy, `443` by default. |
| — | `WFS_TRUST_PROXY` | Whose `X-Real-IP` header to believe when attempts are limited. The default, `1`, trusts everyone who can reach the container. If other containers share the network, set the proxy's IP address. |

Everything is saved in `~/.runtime/Workflowice/sync/.env`. You can edit that file instead and run `server redeploy`. The
script checks the settings first; if something is wrong, it explains what and leaves the running container alone.

The proxy must:

- send requests for the server's name to `http://workflowice-sync:8080`;
- set `X-Real-IP` to the client's address;
- accept request bodies of up to 512 MB;
- not buffer responses, because `/v1/events` is a long-lived stream.

For nginx:

```nginx
location / {
    proxy_pass http://workflowice-sync:8080;
    proxy_set_header Host $host;
    proxy_set_header X-Real-IP $remote_addr;
    client_max_body_size 512m;
    proxy_buffering off;
}
```

For Traefik, labels in `.env` are enough:

```ini
WFS_PROXY_NETWORK=traefik
WFS_LABEL_1=traefik.enable=true
WFS_LABEL_2=traefik.http.routers.wfsync.rule=Host(`sync.example.com`)
WFS_LABEL_3=traefik.http.routers.wfsync.tls=true
WFS_LABEL_4=traefik.http.services.wfsync.loadbalancer.server.port=8080
```

**Proxy on another machine.** Use `--proxy https://proxy.example.com --proxy-ca root.crt`. The server then listens for plain
HTTP on a free port, and the script prints what to enter in the proxy. Let only the proxy reach that port.

### Limits

| Setting in `.env` | New deployments | Meaning |
|---|---|---|
| `WFS_QUOTA_MB` | `10240` (10 GB) | Space for one vault, attachments included. `0` means no limit. Deployments made before this default existed keep their value, or stay unlimited if they have none. |
| `WFS_MEMORY_LIMIT` | not set, which means `4g` | Memory limit of the container. `0` removes it. |

Run `server redeploy` after changing them. The server normally needs a few dozen megabytes, but a snapshot of the whole
vault may be up to 512 MB and passes through memory in several copies. With a snapshot of that size, 1 GB is not enough,
2 GB is enough for one device at a time, and 3 GB for three transfers at once. On a machine with less memory you can
lower the limit if your vault is small. If the kernel has no memory cgroup, as on some Raspberry Pi systems, Docker
prints a warning and ignores the limit.

### Manage

| Command | What it does |
|---|---|
| `server update` | Pulls the new version with git, makes a backup, rebuilds and restarts. Data is kept. |
| `server redeploy` | Does the same without `git pull`. |
| `server start`, `stop`, `restart` | Controls the container. |
| `server status` | Shows the state, addresses, number of devices and data size. |
| `server check` | Checks HTTPS and the certificate on every address. |
| `server logs [lines]` | Shows the server log. |
| `server invite [--hours N]` | Creates a connection string for a new vault. |
| `server invite --join` | Creates a string for returning to the existing vault; the device also needs the sync recovery key. |
| `server devices` | Lists the devices. |
| `server revoke <device>` | Blocks a device, for example a lost phone. |
| `server backup <directory>` | Makes an encrypted backup. The server stops for a few seconds. |
| `server restore <file>` | **Replaces** the server data, after backing up the current state. |
| `server proxy on\|off` | Switches between a [reverse proxy](#behind-an-existing-reverse-proxy) and the server's own HTTPS. If the certificate authority changes, devices must reconnect with the new string. |
| `server ca-protect` | Encrypts the root key with a password, if it was created without one. |
| `server publish-apk`, `publish-desktop` | Offers an app update to the devices; see [below](#app-updates-through-the-sync-server). |
| `server delete` | Removes the server and asks whether to keep the data. |

### Back up and restore

```bash
./Workflowice.sh server backup /path/to/backups
./Workflowice.sh server restore /path/to/backups/sync-<date>.wfsb
```

Backups are encrypted with `WFS_BACKUP_KEY` from `~/.runtime/Workflowice/sync/.env`. **Keep a copy of this key elsewhere:**
without it the backups cannot be opened. To restore on another machine, put the key before the command:
`WFS_BACKUP_KEY=… ./Workflowice.sh server restore <file>`. Devices resend any changes that the backup lacks.

### Troubleshooting

- **Docker does not respond.** Start it with `sudo systemctl start docker`. If access is denied, add your user to the `docker` group and sign in again.
- **`server check` reports no answer.** The firewall blocks the port shown by `server status`, the VPN does not route to that address, or the reverse proxy does not serve this name.
- **`WFS_MODE=… is not supported by this version`.** The `.env` file describes a mode this version does not have. The running server was not touched. Describe your setup as in [Behind an existing reverse proxy](#behind-an-existing-reverse-proxy) and repeat `server redeploy`.
- **A device reports a different certificate.** If you changed the server, reconnect the device with a string from `server invite --join`. If you did not, do not connect; check the network first.
- **The server is out of space.** Check the disk and `WFS_QUOTA_MB` in the server's `.env` (see [Limits](#limits)), then run `server redeploy`.
- **A device says this copy was disconnected from sync.** Its profile was copied from another installation. Add it as a new device and do not revoke the original.

### Direct connection (no VPN or tunnel)

Devices can reach the server from any network, a phone on mobile data for example, without a VPN, a tunnel or an open
HTTPS port. The server and each device have their own key. A device connects by the server's key, and the server lets
in only keys of devices linked to it. Inside the connection the app speaks the same HTTPS as always and checks the same
certificate, and records stay encrypted with your key, so the direct connection adds a layer and replaces none.

It is off until you turn it on in `~/.runtime/Workflowice/sync/.env` and redeploy:

```bash
echo 'WFS_DIRECT=public' >> ~/.runtime/Workflowice/sync/.env
./Workflowice.sh server redeploy
```

Expected: the log line `Direct path on, node key …` in `./Workflowice.sh server logs`.

| In `.env` | Meaning |
|---|---|
| `WFS_DIRECT` | `off` (default); `public` — the public relays of the iroh project help devices behind NAT find each other and carry the traffic when no direct path forms; `none` — no relay, devices use `WFS_DIRECT_ADDRS` or the local network; or the `https://` address of your own relay |
| `WFS_DIRECT_TARGET` | Where the devices' HTTPS ends, `host:port`. Not needed with the server's own HTTPS; behind a reverse proxy — the proxy's address as the container sees it |
| `WFS_DIRECT_PORT` | A fixed UDP port (published by the container); `0` — any free one |
| `WFS_DIRECT_ADDRS` | `IP:port` where devices find that port from outside (a forwarded port), comma-separated |

**What a relay sees.** It cannot read anything: the traffic is end-to-end encrypted. It does see the IP addresses and
keys of the devices and when they talk. With `public` that is a third party; to avoid it, run your own relay
(`iroh-relay`, it needs a public address and ports 443/TCP and 7842/UDP) or use `none` with a forwarded port.

**Strangers.** A device that is not linked is turned away right after the handshake, before any of the sync reaches
it. A device registers its key with a signature made by that key, so nobody can register or take over another
device's key. A device revoked in the app loses the direct connection at once, its open connection included; one
revoked with `server revoke` on the server loses it within a minute. Devices themselves accept no incoming
connections at all.

**Behind a reverse proxy** (`WFS_DIRECT_TARGET` points at the proxy), a linked device reaches the proxy from inside the
container's network, so it could also open other sites that proxy serves to that network. Only your own linked
devices can do this, but if the proxy also guards private sites by source address, prefer the server's own HTTPS
mode for the direct connection.

**First connection.** A device registers its key over the usual path, so the first time it must reach the server the
usual way (at home, for example). After that it works from anywhere. In the app: **Settings → Sync →
Direct connection**.

## Sync sharing from a PC

A PC can share sync without a server: **Settings → Sync → Turn on sharing**. It works while the app is open and the profile
is unlocked, so it helps to keep the app in the tray.

- **Port.** *Auto* picks a free port and keeps it. If another program takes that port, sharing moves to a new one and the devices must scan the QR code again. *Manual* never changes the port.
- **Firewall.** The app does not change it, but shows the commands that allow or remove access from private networks and VPNs. For `ufw` they look like this:

  ```bash
  sudo ufw allow from 192.168.0.0/16 to any port 41837 proto tcp comment 'Workflowice sync'
  sudo ufw delete allow from 192.168.0.0/16 to any port 41837 proto tcp comment 'Workflowice sync'
  ```

- **VPN.** Only connections from local networks and VPN ranges are accepted. Enter the PC's VPN address under **Network and certificate**.
- **One source per profile.** Turn sync off before you switch between a server and sharing from a PC.

## Access to Flow from other devices

**Settings → Access to Flow** lets a phone or another PC work with the agents on this one. The app has to be open and the
profile unlocked, so there is no access after a restart until somebody signs in at that PC.

- **Port.** UDP. The app picks a free one the first time and keeps it; the section shows it. If another program holds it,
  another port is used until the next start, and devices may not find the PC. The section says so and names both ports.
- **Firewall.** The app does not change it. If `ufw`, `firewalld` or the Windows firewall runs, the section shows one command
  that opens the port for private networks and VPNs, and one that undoes it; it is unfolded until the first device has got
  in. With access off, the undo command stays. For `ufw` its parts look like this:

  ```bash
  sudo ufw allow from 192.168.0.0/16 to any port <port> proto udp comment 'Workflowice Flow'
  sudo ufw delete allow from 192.168.0.0/16 to any port <port> proto udp comment 'Workflowice Flow'
  ```

  While you connect another PC with a code, TCP on the same port is needed too, so the command in that window opens both.
  A phone with the QR code needs only UDP. Undoing removes both; for a rule that was never added the firewall only prints
  a warning.
- **VPN.** Only private addresses and VPN ranges are answered. Connect a device while the VPN is on, or type the PC's VPN
  address, so that it knows it.
- **A lost or stolen device.** Press <kbd>Revoke</kbd> in this section **and** in **Sync** on any PC.

## Android builds and signing

```bash
./Workflowice.sh android setup     # once: JDK, Android SDK and NDK, emulator (several GB, no sudo)
./Workflowice.sh build android     # signed APK in builds/android/
./Workflowice.sh android key-backup /path/to/usb-drive
```

The first release build creates a signing key in `secrets/android/`. Its password is sealed in the TPM 2.0 of the build
machine, which needs systemd 256 or newer. **Back up the key right away.** Android accepts updates only when they are signed
with the same key; if it is lost, people must uninstall the app and lose the data that is not synced.

| Command | What it does |
|---|---|
| `android build [release\|debug]` | `release` is the signed ARM64 app for phones; `debug` is for the x86_64 emulator. |
| `android test` | Tests installation, upgrade, sync and QR pairing in an emulator without a window, and updates the phone screenshots in the guides (Ukrainian and English). |
| `android key` | Creates the signing key if there is none, and shows its fingerprint. |
| `android key-backup <directory>` | Saves the key and its password, encrypted with a password of at least 12 characters. Includes the desktop update key if it exists. |
| `android key-restore <file>` | Restores the key on another machine, or after the TPM stops releasing the password. |
| `android key-seal` | Seals the password in this machine's TPM. With `--forget-plain`, removes an old plain-text copy. |
| `android publish [ssh-host]` | Offers the built APK to phones through the sync server. |

### Install on a phone

Android 9 or newer on a 64-bit ARM phone is required. Copy the APK to the phone, open it, and allow installation from that
source. On Samsung phones, Auto Blocker may have to be turned off during the installation. Create a profile, save the
recovery key, then scan the QR code from **Settings → Sync → Add device** on the PC.

Never uninstall the old version before an update: that deletes the records stored on the phone.

## App updates through the sync server

Devices connected to a sync server check it for new app versions when they start and every 6 hours.

```bash
./Workflowice.sh android publish                         # server on this machine
./Workflowice.sh android publish user@sync.example.com   # server on another machine, over SSH
```

Desktop packages need a separate update key. Create it once, after the Android key, because it shares that key's password:

```bash
./Workflowice.sh desktop key
./Workflowice.sh android key-backup /path/to/usb-drive   # a new backup that includes this key
```

Then, after each build:

```bash
./Workflowice.sh build linux
./Workflowice.sh desktop publish user@sync.example.com
```

The script signs and uploads every AppImage, `.deb`, `.rpm` and `.msi` of the current version in `builds/`. The SSH host is
remembered for the next time. The portable `zip` does not update itself.

The app accepts only updates signed with the key whose public part is in `src-tauri/tauri.conf.json`
(`plugins.updater.pubkey`). If you publish your own builds, put the contents of `secrets/desktop/updater.key.pub` there
before you build. Never commit anything from `secrets/`.

A PC that shares sync can offer phone updates too: **Settings → Sync → Phone updates → Choose APK…**

## App updates from GitHub

A user can allow updates from the project's public releases in **Settings → About**. The app asks GitHub only when the sync
server has nothing newer or does not respond, and only through the proxy if one is set.

To prepare a release, put the AppImage, `.deb`, `.rpm`, `.msi`, portable `zip` and APK of one version in a directory and run:

```bash
./Workflowice.sh desktop github-release /path/to/packages
```

It signs the packages with the desktop update key and writes `latest.json`, `latest-android.json` and `SHA256SUMS.txt`.
Nothing is uploaded. Create a release with the tag `v<version>` on GitHub and attach **all** files from the directory;
without the two `latest` files the app does not see the release. Mark it as the latest release, not as a pre-release.

## Fonts for some languages

Chinese, Japanese, Hindi, Bengali and Arabic use system fonts. Windows and Android include them. If you see empty boxes on
Linux, install the Noto fonts and restart the app:

```bash
# Debian and Ubuntu
sudo apt install fonts-noto-core fonts-noto-cjk
# Fedora
sudo dnf install google-noto-sans-cjk-fonts google-noto-sans-arabic-fonts \
  google-noto-sans-devanagari-fonts google-noto-sans-bengali-fonts
```
