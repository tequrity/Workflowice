# Sync server

## What it is

A small server in a Docker container that passes changes between your devices (PC, laptop, phone). It stores only encrypted bytes: neither the server nor anyone with access to it can read your records. It runs on any machine with Docker — a home server or a PC that is always on. Devices reach it at home and over a tunnel (VPN).

Everything the server works with is in `~/.runtime/Workflowice/sync/` on that machine. The repository folder is needed only to build it.

## What you can do here

- deploy the server with one command — with its own HTTPS or behind a reverse proxy you already have;
- create a connection string for the first device;
- update the server to a new version and keep the data;
- see its state and devices, revoke a device;
- offer a new app version to phones;
- make an encrypted backup and restore it;
- delete the server.

## How to deploy the server

You need Docker with Compose v2 and a copy of the Workflowice repository on that machine.

1. Check Docker:

   ```bash
   docker compose version
   ```

   Expected: `Docker Compose version v2…`. If the command is missing: `sudo apt install docker.io docker-compose-v2`, then `sudo usermod -aG docker $USER`, sign out and sign in again.

2. In the repository folder:

   ```bash
   ./Workflowice.sh server deploy
   ```

3. At `Sync server name [sync.internal]:` press <kbd>Enter</kbd>, or type your own name, for example `sync.example.com`. The name does not have to be in DNS: the connection string already contains the server's addresses.

4. The script creates its **own certificate authority**, valid only for your name and local networks. Its root key stays offline in `secrets/sync-ca/` of the repository folder and is encrypted with a password: `New password (12+ characters; Enter — generate)`. **Keep the password off this computer.** It is needed rarely: once every 5 years, or for `server proxy off` when there is no intermediate certificate yet.

5. The first build takes a few minutes. At the end:

   ```
   ✓ The sync server is running (own, /home/…/.runtime/Workflowice/sync)
   ✓ Connection string (one-time, valid for 24 hours):

   wfsync1:eyJoIjoic3luYy5p…
   ```

   Below it is the same string as a QR code, right in the terminal. If the window is too narrow for it, the script says so. This way you can connect a phone over SSH: on the phone <kbd>Sync</kbd> → <kbd>Scan QR from PC</kbd> → point the camera at the screen → <kbd>Connect</kbd>. The QR code works once, like the string.

6. Paste the string into Workflowice: Settings → <kbd>Sync</kbd> → <kbd>Connection string</kbd> → <kbd>Connect</kbd>. Add other devices from the app with <kbd>Add device</kbd>; you do not have to come back to the server.

If the machine has a firewall, the script tells you which port to open for your home network and tunnel. If the tunnel has an address that the machine itself does not show, add `--address 192.0.2.10`.

## How to update the server

```bash
./Workflowice.sh server update
```

The script gets the new version with git, makes a backup in `~/.runtime/Workflowice/sync/backups/`, rebuilds the image and restarts the server. Expected at the end: `✓ Server … is running, data intact`. Devices wait during the update and then continue by themselves.

## Everyday commands

| Command | What it does |
|---|---|
| `./Workflowice.sh server status` | state of the container, mode, addresses, number of devices and amount of data |
| `./Workflowice.sh server check` | whether the server answers on every address with the right certificate |
| `./Workflowice.sh server devices` | devices and when each was last seen |
| `./Workflowice.sh server revoke <device>` | revoke a device, for example a lost phone |
| `./Workflowice.sh server invite` | new string for the first device of a new vault |
| `./Workflowice.sh server invite --join` | string for a device that returns to your vault (the sync recovery key is needed) |
| `./Workflowice.sh server publish-apk <file.apk>` | offer a new version to phones (on the server's machine; from the build PC use `./Workflowice.sh android publish <ssh-host>`, see the [phone guide](phone.md#how-to-update)) |
| `./Workflowice.sh server logs` | server log |
| `./Workflowice.sh server stop` / `start` / `restart` | stop, start, restart |

## How to back up and restore

```bash
./Workflowice.sh server backup /media/backup/workflowice
```

Expected: `✓ Backup: /media/backup/workflowice/sync-<date>.wfsb`. The file is encrypted with `WFS_BACKUP_KEY` from `~/.runtime/Workflowice/sync/.env`. Keep a copy of this key elsewhere. The server stops for a few seconds.

To restore (the current state is backed up first):

```bash
./Workflowice.sh server restore /media/backup/workflowice/sync-<date>.wfsb
```

For a backup from another machine, give its key: `WFS_BACKUP_KEY=… ./Workflowice.sh server restore <file>`. Devices resend what the restored server lacks. App updates for phones are not part of the backup: publish them again after restoring (`./Workflowice.sh android publish …`).

## How to run it behind a reverse proxy

If nginx, Traefik, Caddy or another proxy already serves HTTPS on this machine, the sync server can stay behind it. The container then publishes no port, and the certificate is the proxy's job.

1. Find the **root** certificate (PEM) of the authority that issued the proxy's certificate. Devices trust only this root for sync.
2. Deploy, or switch a server that is already running:

   ```bash
   ./Workflowice.sh server deploy --domain sync.example.com --proxy on \
     --proxy-ca /path/to/root.crt --proxy-network web
   # already deployed:
   ./Workflowice.sh server proxy on --proxy-ca /path/to/root.crt --proxy-network web
   ```

   `--proxy-network` is an existing Docker network that the proxy is in. If the proxy is configured with container labels, add them with `--label key=value`.
3. In the proxy, send `sync.example.com` to `http://workflowice-sync:8080`, allow request bodies of 512 MB and turn response buffering off.
4. Check: `./Workflowice.sh server check`.

To return to the server's own HTTPS: `./Workflowice.sh server proxy off`. When the certificate authority changes, the script prints a new string. On each device: Settings → <kbd>Sync</kbd> → <kbd>Turn sync off</kbd> (without erasing) → paste the new string → <kbd>Connect</kbd>. The device remembers the vault key, and no data is lost.

All settings, with an example for labels and for a proxy on another machine, are in the [command reference](https://github.com/tequrity/Workflowice/blob/main/docs/operations.md#behind-an-existing-reverse-proxy).

## How to encrypt the root key

The root key in `secrets/sync-ca/root.key` is normally encrypted already. If `server redeploy` or `update` prints `Warning: the CA root key … is not encrypted`, run:

```bash
./Workflowice.sh server ca-protect
```

Expected: a new password is asked twice (<kbd>Enter</kbd> generates one), then `✓ CA root key encrypted`. The root itself does not change, so devices stay connected. If there is no root (the server is behind a proxy), the script says there is nothing to encrypt.

## How to delete the server

```bash
./Workflowice.sh server delete
```

The script asks whether to keep the data (`~/.runtime/Workflowice/sync`) for a later deployment. The data on your devices stays in any case.

## If something went wrong

- **“Docker is required” or “Docker is not responding”.** Install Docker (step 1 above) or start it: `sudo systemctl start docker`. If `docker info` complains about permissions, you are not in the `docker` group yet: sign out and sign in again.
- **“The server is already deployed and running”.** For a new version use `server update`, for a new string `server invite`.
- **“WFS_MODE=… is not supported by this version”.** The server's `.env` describes a mode that this version does not have. The running server was not touched. Follow the [reverse proxy section](#how-to-run-it-behind-a-reverse-proxy), then repeat `server redeploy`.
- **`server check` says “not responding”.** The firewall blocks the port (`server status` shows it), the tunnel does not route to that address, or the proxy does not serve this name.
- **A device says “the server showed a different certificate”.** The server was reconfigured: create a string with `server invite --join` and connect the device again. If you changed nothing, do not connect and check the network.
- **“The server is out of space”.** Check the disk (`df -h ~`) and the limit `WFS_QUOTA_MB` in `~/.runtime/Workflowice/sync/.env` (per vault, in MB; `0` means no limit), then run `server redeploy`.
- **The backup key is lost.** Old backups cannot be opened. Make a new backup right away: it uses the current key.
- **A device says “This copy was disconnected from sync”.** Its profile was copied from another device. The server has nothing to do with it: the copy disconnected on purpose, so that two devices never share one identity. Connect it as a new device — <kbd>Add device</kbd> on a connected PC (or `./Workflowice.sh server invite --join`). The old entry in `server devices` belongs to the original: do not revoke it.
