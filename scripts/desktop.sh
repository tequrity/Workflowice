# shellcheck shell=bash
# Desktop app updates (Linux, Windows) via the sync server — the same way as the APK for phones.
# Sourced from Workflowice.sh after android.sh and sync-server.sh; uses say/ok/die, $ROOT,
# $TOOLS_DIR, $BUILDS_LINUX, $BUILDS_WINDOWS, android_key_pass, desktop_kind, sync_desktop_publish.
#
# Packages are signed with the Tauri updater key (minisign format) — secrets/desktop/updater.key. There is no separate
# password or TPM sealing: the key password is the same as the Android signing key's and comes from this machine's TPM
# (android_key_pass). So the desktop key lives and moves together with the Android key: `android key-backup` puts it
# into the same emergency backup, `android key-restore` brings it back. Signing happens only on the build machine; the server never sees the key.

DESKTOP_KEY_DIR="$ROOT/secrets/desktop"
DESKTOP_KEY="$DESKTOP_KEY_DIR/updater.key"

# Tauri signer from the project's @tauri-apps/cli. The password is passed only via TAURI_SIGNING_PRIVATE_KEY_PASSWORD:
# `signer generate` reads the password only from -p, so that argument is added inside node rather than on the command
# line (visible in the process list). WF_TAURI_SIGNER is a fake signer for tests.
desktop_signer() { # signer generate|sign …
  if [[ -n "${WF_TAURI_SIGNER:-}" ]]; then "$WF_TAURI_SIGNER" "$@"; return; fi
  local cli="$ROOT/node_modules/@tauri-apps/cli/main.js"
  [[ -f "$cli" ]] || die "@tauri-apps/cli is missing from node_modules. First run: ./Workflowice.sh setup"
  use_tools
  # shellcheck disable=SC2016  # JavaScript code, not shell
  env -u TAURI_SIGNING_PRIVATE_KEY -u TAURI_SIGNING_PRIVATE_KEY_PATH WF_TAURI_CLI="$cli" node -e '
    const a = process.argv.slice(1);
    if (a[1] === "generate" && process.env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD) a.push("-p", process.env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD);
    require(process.env.WF_TAURI_CLI).run(a, "tauri").catch((e) => { console.error(e.message); process.exit(1); });
  ' -- "$@"
}

# Sign FILE into DIR (temporary): <dir>/<name>.sig. The key signs a symlink to the file, so no .sig appears
# next to the package in builds/. The version is embedded in the signature (--app-version), as `tauri build` does.
desktop_sign() { # FILE DIR VERSION PASSWORD
  local file="$1" dir="$2" ver="$3" link; link="$dir/$(basename "$file")"
  ln -sf "$(realpath "$file")" "$link"
  TAURI_SIGNING_PRIVATE_KEY_PASSWORD="$4" desktop_signer signer sign -f "$DESKTOP_KEY" --app-version "$ver" "$link" >/dev/null 2>"$dir/.err" \
    || die "Failed to sign $(basename "$file"): $(tail -1 "$dir/.err")"
  [[ -s "$link.sig" ]] || die "The signer did not create $(basename "$file").sig"
  rm -f "$link" "$dir/.err"
}

cmd_desktop_key() {
  [[ -e "$DESKTOP_KEY" || -e "$DESKTOP_KEY.pub" ]] \
    && die "The desktop update key already exists ($DESKTOP_KEY) — a new one will not replace it (desktops running an app signed with the old key would reject updates). Public key: $DESKTOP_KEY.pub"
  [[ -f "$ANDROID_KEY_FILE" ]] || die "The desktop update key uses the same password as the Android signing key, which is not in $ANDROID_KEY_DIR yet.
  First run: ./Workflowice.sh android key (or android key-restore <backup> on another build machine)"
  local pass; pass="$(android_key_pass)" || exit 1
  mkdir -p "$DESKTOP_KEY_DIR" && chmod 700 "$ROOT/secrets" "$DESKTOP_KEY_DIR"
  local new="$DESKTOP_KEY_DIR/.updater.key.new" probe
  rm -f "$new" "$new.pub"
  say "Creating the desktop update key (once for the whole lifetime of the app)…"
  (umask 077; TAURI_SIGNING_PRIVATE_KEY_PASSWORD="$pass" desktop_signer signer generate --ci -w "$new" >/dev/null 2>&1) \
    || { rm -f "$new" "$new.pub"; die "The Tauri signer did not create the key"; }
  [[ -s "$new" && -s "$new.pub" ]] || { rm -f "$new" "$new.pub"; die "The Tauri signer did not create the key"; }
  # Before treating the key as created, check that the TPM password really opens it.
  probe="$(umask 077; mktemp -d "${XDG_RUNTIME_DIR:-${TMPDIR:-/tmp}}/wf-desktop-key.XXXXXX")" || die "Failed to create a temporary directory"
  printf 'workflowice\n' > "$probe/probe"
  if ! TAURI_SIGNING_PRIVATE_KEY_PASSWORD="$pass" desktop_signer signer sign -f "$new" "$probe/probe" >/dev/null 2>&1 || [[ ! -s "$probe/probe.sig" ]]; then
    rm -rf "$probe"; rm -f "$new" "$new.pub"; die "The new key does not open with the password — key not created"
  fi
  rm -rf "$probe"
  mv -f "$new.pub" "$DESKTOP_KEY.pub" && mv -f "$new" "$DESKTOP_KEY"
  chmod 600 "$DESKTOP_KEY" "$DESKTOP_KEY.pub"
  ok "Desktop update key: $DESKTOP_KEY"
  ok "Public key (embedded into the app): $DESKTOP_KEY.pub"
  printf '%s\n' "  IMPORTANT: make a new emergency key backup — the old one does not contain the desktop key:" \
    "    ./Workflowice.sh android key-backup <dir>" >&2
}

# Packages of the current version that desktops can take as an update (not the portable zip: it is updated by replacing the directory).
desktop_artifacts() {
  local v; v="$(version)"
  printf '%s\n' "$ROOT/$BUILDS_LINUX/Workflowice_${v}_amd64.AppImage" "$ROOT/$BUILDS_LINUX/Workflowice_${v}_amd64.deb" \
    "$ROOT/$BUILDS_LINUX/Workflowice-${v}-1.x86_64.rpm" "$ROOT/$BUILDS_WINDOWS/Workflowice_${v}_x64_en-US.msi"
}

# Sign all built packages of the current version and put them on the sync server. A server on this machine — directly;
# on another one — over ssh (the same remembered host as for `android publish`: there is one server).
cmd_desktop_publish() {
  local host="${1:-}" saved="$TOOLS_DIR/android-publish-host" v f files=() kind
  v="$(version)"
  [[ -f "$DESKTOP_KEY" ]] || die "There is no desktop update key yet. First run: ./Workflowice.sh desktop key"
  while read -r f; do
    if [[ -f "$f" ]]; then files+=("$f"); else say "${f#"$ROOT"/} not found — skipping"; fi
  done < <(desktop_artifacts)
  (( ${#files[@]} > 0 )) || die "No packages of version $v in builds/. First run: ./Workflowice.sh build linux (and/or build windows)"
  [[ -n "$host" ]] || host="$(cat "$saved" 2>/dev/null || true)"
  local remote=""; [[ -n "$host" && "$host" != local ]] && remote="$host"
  if [[ -z "$remote" ]]; then
    sync_require
  else
    # shellcheck disable=SC2016  # $HOME is expanded on the remote side
    ssh "$remote" 'test -f "$HOME/.runtime/Workflowice/sync/.env"' \
      || die "No sync server on $remote (~/.runtime/Workflowice/sync) or ssh access denied. Check: ssh $remote"
  fi
  local pass; pass="$(android_key_pass)" || exit 1
  local tmp; tmp="$(umask 077; mktemp -d "${XDG_RUNTIME_DIR:-${TMPDIR:-/tmp}}/wf-desktop-sig.XXXXXX")" || die "Failed to create a temporary directory"
  # shellcheck disable=SC2064  # the path is known now
  trap "rm -rf '$tmp'" EXIT
  # Sign everything first: a broken key or password must not leave half of the new version's packages on the server.
  for f in "${files[@]}"; do
    desktop_sign "$f" "$tmp" "$v" "$pass"
  done
  local name sig
  for f in "${files[@]}"; do
    name="$(basename "$f")"; sig="$(tr -d '[:space:]' < "$tmp/$name.sig")"
    if [[ -z "$remote" ]]; then
      sync_desktop_publish "$f" "$name" "$sig" "$SYNC_RT/data/app"
      continue
    fi
    kind="$(desktop_kind "$name")"; kind="${kind% *}"
    say "Uploading $name to $remote…"
    # shellcheck disable=SC2016
    ssh "$remote" 'umask 077; d="$HOME/.runtime/Workflowice/sync/data/app"; mkdir -p "$d" && cat > "$d/.incoming-desktop.pkg"' < "$f" \
      || die "Failed to upload $name to $remote"
    # shellcheck disable=SC2016  # $d and $HOME are remote shell variables
    { printf 'set -euo pipefail\n'
      printf 'ok() { printf "✓ %%s\\n" "$*"; }\n'
      printf 'die() { printf "✗ %%s\\n" "$*" >&2; exit 1; }\n'
      declare -f desktop_kind sync_desktop_publish
      printf 'd="$HOME/.runtime/Workflowice/sync/data/app"\n'
      printf 'sync_desktop_publish "$d/.incoming-desktop.pkg" %q %q "$d"\n' "$name" "$sig"
      printf 'rm -f "$d/.incoming-desktop.pkg"\n'
    } | ssh "$remote" bash -s || die "Failed to publish $name ($kind) on $remote"
  done
  rm -rf "$tmp"; trap - EXIT
  [[ -n "$remote" ]] && { mkdir -p "$TOOLS_DIR" && printf '%s\n' "$remote" > "$saved"; }
  ok "Packages published: ${#files[@]} (version $v)"
}

# Files for a GitHub release, next to the packages in DIR: latest.json (Tauri updater format, signed packages),
# latest-android.json (what the phone checks) and SHA256SUMS.txt. Nothing is uploaded.
cmd_desktop_github_release() {
  local dir="${1:-}" v f name kv tmp pass rows=()
  [[ -d "$dir" ]] || die "Specify the directory with the release packages: ./Workflowice.sh desktop github-release <dir>"
  v="$(version)"
  [[ -f "$DESKTOP_KEY" ]] || die "There is no desktop update key yet. First run: ./Workflowice.sh desktop key"
  local apk="$dir/Workflowice_${v}_arm64.apk"
  for name in "Workflowice_${v}_amd64.AppImage" "Workflowice_${v}_amd64.deb" "Workflowice-${v}-1.x86_64.rpm" "Workflowice_${v}_x64_en-US.msi" "$(basename "$apk")"; do
    [[ -f "$dir/$name" ]] || die "$name is missing in $dir — a release without it would leave its users without the update"
  done
  pass="$(android_key_pass)" || exit 1
  tmp="$(umask 077; mktemp -d "${XDG_RUNTIME_DIR:-${TMPDIR:-/tmp}}/wf-desktop-sig.XXXXXX")" || die "Failed to create a temporary directory"
  # shellcheck disable=SC2064  # the path is known now
  trap "rm -rf '$tmp'" EXIT
  for f in "$dir"/Workflowice*; do
    name="$(basename "$f")"
    kv="$(desktop_kind "$name")" || continue
    [[ "${kv#* }" == "$v" ]] || die "$name is not version $v — leave only the packages of one release in $dir"
    desktop_sign "$f" "$tmp" "$v" "$pass"
    rows+=("${kv% *}" "$name" "$(tr -d '[:space:]' < "$tmp/$name.sig")")
  done
  python3 - "$dir" "$v" "$apk" "${rows[@]}" <<'PY' || die "Could not write the release descriptions"
import hashlib, json, os, sys
out, v, apk, rows = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4:]
base = f"https://github.com/tequrity/Workflowice/releases/download/v{v}/"
platforms = {k: {"url": base + n, "signature": s} for k, n, s in zip(rows[0::3], rows[1::3], rows[2::3])}
a, b, c = map(int, v.split("."))
def write(name, data):
    with open(os.path.join(out, name), "w", encoding="utf-8") as f:
        json.dump(data, f, indent=2); f.write("\n")
write("latest.json", {"version": v, "platforms": platforms})
write("latest-android.json", {"version": v, "code": a * 1000000 + b * 1000 + c, "size": os.path.getsize(apk),
                              "sha256": hashlib.sha256(open(apk, "rb").read()).hexdigest()})
PY
  (cd "$dir" && sha256sum Workflowice* > SHA256SUMS.txt) || die "Could not write SHA256SUMS.txt"
  rm -rf "$tmp"; trap - EXIT
  ok "Release files for v$v are ready in $dir. Upload the packages, latest.json, latest-android.json and SHA256SUMS.txt"
}

cmd_desktop() {
  local c="${1:-help}"; shift || true
  case "$c" in
    key) cmd_desktop_key "$@";;
    publish) cmd_desktop_publish "$@";;
    github-release) cmd_desktop_github_release "$@";;
    *) cat <<EOF
Desktop app updates — ./Workflowice.sh desktop <command>
  key                 create the desktop update key in secrets/desktop/ (once; same password as the Android
                      key, from this machine's TPM); afterwards make a new emergency backup: android key-backup <dir>
  publish [ssh-host]  sign the current version's packages from builds/ (AppImage, .deb, .rpm, .msi) and put them on the
                      sync server — desktops will offer to update (server on another machine — over ssh, e.g.
                      user@server; same host as remembered by android publish)
  github-release <dir>  sign the release packages in <dir> and write latest.json, latest-android.json and SHA256SUMS.txt
                      next to them, for the app's updates from GitHub (nothing is uploaded)
EOF
       [[ "$c" == help ]] || die "Unknown command: $c";;
  esac
}
