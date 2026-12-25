# shellcheck shell=bash
# Android: build tools in the developer tools directory, no sudo; APK build; headless emulator.
# Sourced from Workflowice.sh; uses say/ok/die, $ROOT, $TOOLS_DIR.
#
# Versions are pinned, archives are verified by checksums. System packages are not changed.

ANDROID_JDK_VERSION="21.0.13.1+2"
ANDROID_JDK_SHA256="bb8a93f9ae6e7a693b2b721e85dbeff26ae1a77447985a8d7afcdd9c7cf6222e"
ANDROID_CMDLINE="17093898"
ANDROID_CMDLINE_SHA256="c71a5ad028f8cd0ed744b0876beb0007f93d082a7ba3e215685bb2b6420da9d3"
ANDROID_PLATFORM="android-36"
ANDROID_BUILD_TOOLS="36.1.0"
ANDROID_NDK="28.2.13676358"
# Emulator image, only for automated tests (x86_64 with KVM); phones get aarch64.
ANDROID_IMAGE="system-images;android-36;google_apis;x86_64"
ANDROID_RUST_TARGETS=(aarch64-linux-android x86_64-linux-android)

ANDROID_DIR="$TOOLS_DIR/android"
ANDROID_SDK="$ANDROID_DIR/sdk"
ANDROID_AVD_DIR="$ANDROID_DIR/avd"
# WF_ANDROID_AVD runs the check on another Android version (an AVD created by hand in $ANDROID_AVD_DIR).
ANDROID_AVD="${WF_ANDROID_AVD:-workflowice-test}"

android_env() {
  export JAVA_HOME="$ANDROID_DIR/jdk"
  export ANDROID_HOME="$ANDROID_SDK" ANDROID_SDK_ROOT="$ANDROID_SDK"
  export NDK_HOME="$ANDROID_SDK/ndk/$ANDROID_NDK"
  export ANDROID_AVD_HOME="$ANDROID_AVD_DIR" ANDROID_USER_HOME="$ANDROID_DIR/user"
  local llvm="$NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin" t
  export PATH="$JAVA_HOME/bin:$ANDROID_SDK/cmdline-tools/latest/bin:$ANDROID_SDK/platform-tools:$ANDROID_SDK/emulator:$llvm:$PATH"
  # OpenSSL inside SQLCipher is built from source and looks for `<target>-ranlib`, which the NDK calls llvm-ranlib.
  for t in aarch64_linux_android x86_64_linux_android; do
    export "RANLIB_$t=$llvm/llvm-ranlib" "AR_$t=$llvm/llvm-ar"
  done
}

android_need() {
  [[ -x "$ANDROID_DIR/jdk/bin/java" && -d "$ANDROID_SDK/ndk/$ANDROID_NDK" ]] || die "Android tools are missing. First run: ./Workflowice.sh android setup"
  android_env
}

android_fetch() { # URL FILE SHA256
  local url="$1" out="$2" sum="$3"
  if [[ ! -f "$out" ]] || ! echo "$sum  $out" | sha256sum -c --quiet 2>/dev/null; then
    say "Downloading $(basename "$out")…"
    curl -fSL --retry 3 -o "$out.part" "$url" || die "Failed to download $url"
    mv "$out.part" "$out"
  fi
  echo "$sum  $out" | sha256sum -c --quiet || { rm -f "$out"; die "Checksum mismatch for $(basename "$out") — the file is corrupted"; }
}

cmd_android_setup() {
  local dl="$TOOLS_DIR/dl"
  mkdir -p "$dl" "$ANDROID_DIR" "$ANDROID_SDK" "$ANDROID_AVD_DIR"
  # JDK (Temurin)
  if [[ "$("$ANDROID_DIR/jdk/bin/java" -version 2>&1 | head -1)" != *"${ANDROID_JDK_VERSION%%+*}"* ]]; then
    local v="${ANDROID_JDK_VERSION/+/_}"
    android_fetch "https://github.com/adoptium/temurin21-binaries/releases/download/jdk-${ANDROID_JDK_VERSION/+/%2B}/OpenJDK21U-jdk_x64_linux_hotspot_${v}.tar.gz" "$dl/jdk-$v.tar.gz" "$ANDROID_JDK_SHA256"
    rm -rf "$ANDROID_DIR/jdk" && mkdir -p "$ANDROID_DIR/jdk"
    tar -xzf "$dl/jdk-$v.tar.gz" -C "$ANDROID_DIR/jdk" --strip-components=1
  fi
  ok "JDK $ANDROID_JDK_VERSION"
  # SDK command-line tools
  if [[ ! -x "$ANDROID_SDK/cmdline-tools/latest/bin/sdkmanager" ]]; then
    android_fetch "https://dl.google.com/android/repository/commandlinetools-linux-${ANDROID_CMDLINE}_latest.zip" "$dl/commandlinetools-linux-${ANDROID_CMDLINE}_latest.zip" "$ANDROID_CMDLINE_SHA256"
    local t; t="$(mktemp -d)"
    unzip -q "$dl/commandlinetools-linux-${ANDROID_CMDLINE}_latest.zip" -d "$t"
    mkdir -p "$ANDROID_SDK/cmdline-tools" && rm -rf "$ANDROID_SDK/cmdline-tools/latest"
    mv "$t/cmdline-tools" "$ANDROID_SDK/cmdline-tools/latest" && rm -rf "$t"
  fi
  android_env
  # Accepts the SDK licenses on behalf of whoever runs setup, as Android Studio does on first launch.
  yes | sdkmanager --licenses >/dev/null 2>&1 || true
  say "Installing SDK packages (first time — several GB)…"
  sdkmanager --install "platform-tools" "platforms;$ANDROID_PLATFORM" "build-tools;$ANDROID_BUILD_TOOLS" "ndk;$ANDROID_NDK" \
    "emulator" "$ANDROID_IMAGE" >/dev/null || die "sdkmanager failed to install packages (see output above)"
  ok "Android SDK: $ANDROID_PLATFORM, build-tools $ANDROID_BUILD_TOOLS, NDK $ANDROID_NDK"
  rustup target add "${ANDROID_RUST_TARGETS[@]}" >/dev/null || die "rustup failed to add Android targets"
  ok "Rust targets: ${ANDROID_RUST_TARGETS[*]}"
  if [[ ! -d "$ANDROID_AVD_DIR/$ANDROID_AVD.avd" ]]; then
    echo no | avdmanager create avd -n "$ANDROID_AVD" -k "$ANDROID_IMAGE" -d pixel_7 >/dev/null || die "Failed to create the emulator"
  fi
  ok "Test emulator: $ANDROID_AVD (opens no window)"
}

# ── Signing key ──────────────────────────────────────────────────────────────────────────────────────────────
# One key for the whole lifetime of the app: Android only updates an app signed with the same key, so losing it means
# reinstalling and losing the phone's data. The key is in secrets/android/ (outside git, owner only). Its password is
# sealed in the TPM 2.0 of each build PC: keystore-pass.<machine-id>.cred (`systemd-creds --user`, a host+tpm2 key,
# without root or the tss group), so a copied secrets/ directory doesn't unlock the key on another device.
# keystore.properties holds only the path and alias; an old file with a plain-text password stays until `android
# key-seal --forget-plain` is run. The emergency backup made by `android key-backup <dir>` also contains the password,
# encrypted with the user's own, and restores the key anywhere.
ANDROID_KEY_DIR="$ROOT/secrets/android"
ANDROID_KEY_FILE="$ANDROID_KEY_DIR/workflowice-release.p12"
ANDROID_KEY_PROPS="$ANDROID_KEY_DIR/keystore.properties"
ANDROID_KEY_ALIAS="workflowice"
ANDROID_KEY_CRED_NAME="workflowice-android-key"

# The sealed password file of this PC: the first 12 characters of machine-id (WF_MACHINE_ID in tests).
android_key_cred() {
  local mid="${WF_MACHINE_ID:-$(cat /etc/machine-id 2>/dev/null)}"
  [[ -n "$mid" ]] || die "Could not determine this PC's identifier (/etc/machine-id)"
  printf '%s/keystore-pass.%s.cred\n' "$ANDROID_KEY_DIR" "${mid:0:12}"
}

android_key_plain() { sed -n 's/^storePassword=//p' "$ANDROID_KEY_PROPS" 2>/dev/null || true; }

# Whether the password opens the .p12. Uses openssl, so Android tools aren't needed.
android_key_pass_ok() {
  WF_PASS="$1" openssl pkcs12 -in "$ANDROID_KEY_FILE" -nokeys -passin env:WF_PASS >/dev/null 2>&1
}

ANDROID_TPM_HELP="The signing key password is sealed in this PC's TPM 2.0 via systemd-creds (systemd 256+, no root).
  Check: systemd-analyze has-tpm2 (must say \"yes\"). If the TPM is disabled in the BIOS, enable it there."

# Seals the password in this PC's TPM and verifies that it unseals back.
android_key_seal_pass() {
  local pass="$1" cred tmp; cred="$(android_key_cred)"
  command -v systemd-creds >/dev/null || die "systemd-creds is missing. $ANDROID_TPM_HELP"
  tmp="$cred.new"
  printf '%s' "$pass" | (umask 077; systemd-creds --user encrypt --with-key=host+tpm2 --name="$ANDROID_KEY_CRED_NAME" - "$tmp") >/dev/null 2>&1 \
    || { rm -f "$tmp"; die "Failed to seal the key password in this PC's TPM. $ANDROID_TPM_HELP"; }
  [[ "$(systemd-creds --user decrypt --name="$ANDROID_KEY_CRED_NAME" "$tmp" - 2>/dev/null)" == "$pass" ]] \
    || { rm -f "$tmp"; die "The sealed password does not unseal back — the TPM behaves oddly. $ANDROID_TPM_HELP"; }
  chmod 600 "$tmp" && mv -f "$tmp" "$cred"
  ok "Signing key password sealed in this PC's TPM: $(basename "$cred")"
}

# The key password for this PC: from the TPM, otherwise plain text from an old keystore.properties. In the second case
# it is sealed for this PC right away, and the plain one is left alone (see key-seal --forget-plain).
android_key_pass() {
  local cred plain pass; cred="$(android_key_cred)"; plain="$(android_key_plain)"
  if [[ -f "$cred" ]]; then
    if pass="$(systemd-creds --user decrypt --name="$ANDROID_KEY_CRED_NAME" "$cred" - 2>/dev/null)" && android_key_pass_ok "$pass"; then
      printf '%s' "$pass"; return 0
    fi
    [[ -n "$plain" ]] || die "This PC's TPM cannot unseal the signing key password (BIOS settings, Secure Boot or firmware changed, or $(basename "$cred") was copied from another device).
  Restore the password from the emergency backup — it will be sealed again right away:
    ./Workflowice.sh android key-restore <file workflowice-android-key-….tar.enc>"
    say "The sealed password does not unseal — using the plain one from the old keystore.properties"
  fi
  if [[ -n "$plain" ]]; then
    android_key_pass_ok "$plain" || die "The password in keystore.properties does not open the signing key. Restore the key: ./Workflowice.sh android key-restore <backup>"
    # Sealing failed (no TPM): the build still goes on with the old password, and the user gets an explanation.
    [[ -f "$cred" ]] || ( android_key_seal_pass "$plain" ) >&2 || say "The password stays in plain text in keystore.properties"
    printf '%s' "$plain"; return 0
  fi
  die "The signing key password is not sealed for this PC yet (secrets have no $(basename "$cred")).
  If you have an emergency key backup: ./Workflowice.sh android key-restore <file workflowice-android-key-….tar.enc>
  If you know the key password:     ./Workflowice.sh android key-seal"
}

# A temporary keystore.properties with the password, only for the duration of the build, in $XDG_RUNTIME_DIR (memory,
# owner only). Prints the path; the caller deletes the file.
android_key_signing_file() {
  local pass f; pass="$(android_key_pass)" || exit 1
  f="$(umask 077; mktemp "${XDG_RUNTIME_DIR:-${TMPDIR:-/tmp}}/wf-signing.XXXXXX")" || die "Failed to create a temporary signing file"
  printf 'storeFile=%s\nstorePassword=%s\nkeyAlias=%s\nkeyPassword=%s\n' "$ANDROID_KEY_FILE" "$pass" "$ANDROID_KEY_ALIAS" "$pass" > "$f"
  printf '%s\n' "$f"
}

android_key_ensure() {
  [[ -f "$ANDROID_KEY_FILE" && -f "$ANDROID_KEY_PROPS" ]] && return 0
  [[ -e "$ANDROID_KEY_FILE" || -e "$ANDROID_KEY_PROPS" ]] && die "$ANDROID_KEY_DIR holds only half of the signing key. Restore it from a backup: ./Workflowice.sh android key-restore <file>"
  say "Creating the Android signing key (once for the whole lifetime of the app)…"
  mkdir -p "$ANDROID_KEY_DIR" && chmod 700 "$ANDROID_KEY_DIR"
  local pass; pass="$(openssl rand -base64 33 | tr -d '/+=\n')"
  # The certificate name is just the app name, no personal data. RSA 4096 for 100 years: Google Play requires a key
  # valid at least until 2033, so the app can later move to the store with the same key. The password goes through an
  # environment variable, because process arguments are visible to everyone in ps.
  WF_PASS="$pass" keytool -genkeypair -keystore "$ANDROID_KEY_FILE" -storetype PKCS12 -alias "$ANDROID_KEY_ALIAS" -keyalg RSA -keysize 4096 \
    -validity 36500 -dname "CN=Workflowice" -storepass:env WF_PASS -keypass:env WF_PASS >/dev/null 2>&1 || die "keytool failed to create the key"
  # Without a TPM, a key whose password is stored nowhere would be lost: seal first, and only then consider it created.
  ( android_key_seal_pass "$pass" ) || { rm -f "$ANDROID_KEY_FILE"; die "Signing key not created: there is nowhere safe to keep its password."; }
  printf 'storeFile=%s\nkeyAlias=%s\n' "$ANDROID_KEY_FILE" "$ANDROID_KEY_ALIAS" > "$ANDROID_KEY_PROPS"
  chmod 600 "$ANDROID_KEY_FILE" "$ANDROID_KEY_PROPS"
  ok "Signing key: $ANDROID_KEY_FILE"
  printf '%s\n' "  IMPORTANT: back up the key to another medium — ./Workflowice.sh android key-backup <dir>." \
    "  Without this key a new version cannot be installed over the old one on the phone." \
    "  On a second build PC: ./Workflowice.sh android key-restore <backup> (seals the password in its TPM)." >&2
}

# SHA-256 fingerprint of the signing certificate. Uses openssl, because backups are also made where there are no Android
# tools.
android_key_fingerprint() {
  local pass; pass="${1:-$(android_key_pass)}" || return 1
  WF_PASS="$pass" openssl pkcs12 -in "$ANDROID_KEY_FILE" -nokeys -passin env:WF_PASS 2>/dev/null \
    | openssl x509 -noout -fingerprint -sha256 2>/dev/null | sed 's/^[^=]*=//'
}

# key-seal: seals the password in this PC's TPM. The password comes from an old keystore.properties or
# WF_ANDROID_KEY_PASS, or the user enters it. --forget-plain removes the plain password from keystore.properties (once
# sealed on all PCs).
cmd_android_key_seal() {
  [[ -f "$ANDROID_KEY_FILE" ]] || die "No signing key in $ANDROID_KEY_DIR. Restore it: ./Workflowice.sh android key-restore <backup>"
  local cred pass; cred="$(android_key_cred)"
  if [[ "${1:-}" == --forget-plain ]]; then
    [[ -n "$(android_key_plain)" ]] || { ok "There is no plain password in keystore.properties anymore"; return 0; }
    [[ -f "$cred" ]] || die "The password is not sealed for this PC yet — the plain password was not removed (otherwise the key would become inaccessible).
  First: ./Workflowice.sh android key-seal (on every build PC), then --forget-plain again."
    { pass="$(systemd-creds --user decrypt --name="$ANDROID_KEY_CRED_NAME" "$cred" - 2>/dev/null)" && android_key_pass_ok "$pass"; } \
      || die "This PC's sealed password does not open the key — the plain password was not removed. Seal again: ./Workflowice.sh android key-seal"
    [[ "$(sed -n 's/^keyPassword=//p' "$ANDROID_KEY_PROPS")" == "$(android_key_plain)" ]] \
      || die "The key password differs from the keystore password — the script does not seal such a key; the plain password was not removed"
    local n; n="$(find "$ANDROID_KEY_DIR" -maxdepth 1 -name 'keystore-pass.*.cred' | wc -l)"
    local tmp="$ANDROID_KEY_PROPS.new"
    (umask 077; grep -v '^\(storePassword\|keyPassword\)=' "$ANDROID_KEY_PROPS" > "$tmp") && mv -f "$tmp" "$ANDROID_KEY_PROPS"
    ok "Plain password removed from keystore.properties. Sealed for PCs: $n."
    printf '%s\n' "  A new build PC — only via the emergency backup: ./Workflowice.sh android key-restore <backup>." \
      "  Refresh the emergency backup if you have not yet: ./Workflowice.sh android key-backup <dir>." >&2
    return 0
  fi
  [[ -z "${1:-}" ]] || die "Unknown option: $1 (only --forget-plain exists)"
  pass="$(android_key_plain)"
  [[ -n "$pass" ]] || pass="${WF_ANDROID_KEY_PASS:-}"
  [[ -n "$pass" ]] || { read -r -s -p "Signing key password: " pass; echo >&2; }
  android_key_pass_ok "$pass" || die "This password does not open the signing key. If you have no password — ./Workflowice.sh android key-restore <emergency backup>"
  android_key_seal_pass "$pass"
  [[ -z "$(android_key_plain)" ]] || printf '%s\n' \
    "  keystore.properties still holds the password in plain text. Once key-seal has been run on EVERY build PC:" \
    "    ./Workflowice.sh android key-seal --forget-plain" >&2
}

# Encrypted key backup: the key and keystore.properties with the password, so it restores on any PC. tar → openssl
# AES-256 with the user's password (PBKDF2, 600,000 iterations). Sealed .cred files aren't included, as they are useless
# outside their own TPM.
cmd_android_key_backup() {
  local dest="${1:-}"
  [[ -n "$dest" ]] || die "Specify a directory for the backup, e.g.: ./Workflowice.sh android key-backup /media/usb-stick"
  [[ -d "$dest" ]] || die "Directory $dest does not exist"
  [[ -f "$ANDROID_KEY_FILE" && -f "$ANDROID_KEY_PROPS" ]] \
    || die "No signing key yet in $ANDROID_KEY_DIR (the first ./Workflowice.sh build android creates it). On another PC — ./Workflowice.sh android key-restore <backup>"
  local key; key="$(android_key_pass)" || exit 1
  local pass="${WF_KEY_BACKUP_PASS:-}" again
  if [[ -z "$pass" ]]; then
    read -r -s -p "Password for the key backup (remember it): " pass; echo >&2
    read -r -s -p "Once more: " again; echo >&2
    [[ "$pass" == "$again" ]] || die "Passwords do not match"
  fi
  (( ${#pass} >= 12 )) || die "The backup password must be at least 12 characters"
  local out stage; out="$dest/workflowice-android-key-$(date +%Y-%m-%d).tar.enc"
  stage="$(umask 077; mktemp -d "${XDG_RUNTIME_DIR:-${TMPDIR:-/tmp}}/wf-keybak.XXXXXX")" || die "Failed to create a temporary directory"
  # The directory with the plain password and an unfinished backup disappear on any exit.
  # shellcheck disable=SC2064  # the paths are needed right now
  trap "rm -rf '$stage' '$out.part'" EXIT; trap 'exit 130' INT TERM
  mkdir -m 700 "$stage/android" && cp -p "$ANDROID_KEY_FILE" "$stage/android/"
  (umask 077; printf 'storeFile=%s\nstorePassword=%s\nkeyAlias=%s\nkeyPassword=%s\n' "$ANDROID_KEY_FILE" "$key" "$ANDROID_KEY_ALIAS" "$key" > "$stage/android/keystore.properties")
  # The desktop update key goes into the same backup: it has the same password, so it couldn't be restored separately.
  local parts=(android) desk="" f
  if [[ -f "$ROOT/secrets/desktop/updater.key" ]]; then
    mkdir -m 700 "$stage/desktop"
    for f in updater.key updater.key.pub; do [[ -f "$ROOT/secrets/desktop/$f" ]] && cp -p "$ROOT/secrets/desktop/$f" "$stage/desktop/"; done
    parts+=(desktop); desk=", with the desktop update key"
  fi
  # .part first, then rename: a failed repeat backup on the same day doesn't overwrite a good one.
  local rc=0; (umask 077; tar -C "$stage" -c "${parts[@]}" | WF_PASS="$pass" openssl enc -aes-256-cbc -pbkdf2 -iter 600000 -salt -pass env:WF_PASS -out "$out.part") || rc=$?
  rm -rf "$stage"; (( rc == 0 )) || die "Backup not created"
  mv "$out.part" "$out"; trap - EXIT INT TERM
  ok "Key backup: $out (fingerprint $(android_key_fingerprint "$key")$desk)"
}

# key-restore: from the emergency backup. Without a key here, puts it in place and seals the password in this PC's TPM.
# If there is one (e.g. secrets/ on a shared drive and a new PC), checks that the backup holds the same key and only
# seals.
cmd_android_key_restore() {
  local file="${1:-}"
  [[ -f "$file" ]] || die "Specify the backup file: ./Workflowice.sh android key-restore <file.tar.enc>"
  local pass="${WF_KEY_BACKUP_PASS:-}"
  [[ -n "$pass" ]] || { read -r -s -p "Key backup password: " pass; echo >&2; }
  local stage; stage="$(umask 077; mktemp -d "${XDG_RUNTIME_DIR:-${TMPDIR:-/tmp}}/wf-keyres.XXXXXX")" || die "Failed to create a temporary directory"
  if ! WF_PASS="$pass" openssl enc -d -aes-256-cbc -pbkdf2 -iter 600000 -pass env:WF_PASS -in "$file" 2>/dev/null | tar -C "$stage" -x 2>/dev/null \
    || [[ ! -f "$stage/android/workflowice-release.p12" ]]; then
    rm -rf "$stage"; die "Failed to decrypt — wrong password or the file is corrupted"
  fi
  local key; key="$(sed -n 's/^storePassword=//p' "$stage/android/keystore.properties" 2>/dev/null)"
  # The desktop update key (older backups may lack it): an existing different one isn't overwritten. Checked before any
  # change.
  local f ddir="$ROOT/secrets/desktop"
  for f in updater.key updater.key.pub; do
    [[ -f "$stage/desktop/$f" && -e "$ddir/$f" ]] && ! cmp -s "$ddir/$f" "$stage/desktop/$f" \
      && { rm -rf "$stage"; die "The desktop update key already exists ($ddir/$f) and differs from the one in the backup — restore will not overwrite it"; }
  done
  if [[ -e "$ANDROID_KEY_FILE" ]]; then
    cmp -s "$ANDROID_KEY_FILE" "$stage/android/workflowice-release.p12" \
      || { rm -rf "$stage"; die "The key already exists ($ANDROID_KEY_FILE) and differs from the one in the backup — restore will not overwrite it"; }
  else
    mkdir -p "$ANDROID_KEY_DIR" && chmod 700 "$ROOT/secrets" "$ANDROID_KEY_DIR"
    cp "$stage/android/workflowice-release.p12" "$ANDROID_KEY_FILE" && chmod 600 "$ANDROID_KEY_FILE"
  fi
  if [[ -f "$stage/desktop/updater.key" ]]; then
    mkdir -p "$ddir" && chmod 700 "$ROOT/secrets" "$ddir"
    for f in updater.key updater.key.pub; do
      [[ -f "$stage/desktop/$f" && ! -e "$ddir/$f" ]] && cp "$stage/desktop/$f" "$ddir/$f" && chmod 600 "$ddir/$f"
    done
  fi
  rm -rf "$stage"
  { [[ -n "$key" ]] && android_key_pass_ok "$key"; } || die "The backup has no password that opens the key"
  ( android_key_seal_pass "$key" ) || die "Key restored, but the password was not sealed. $ANDROID_TPM_HELP"
  # The key path is this machine's, and the file holds no passwords (they are in the TPM). An existing file is left
  # alone.
  [[ -f "$ANDROID_KEY_PROPS" ]] || (umask 077; printf 'storeFile=%s\nkeyAlias=%s\n' "$ANDROID_KEY_FILE" "$ANDROID_KEY_ALIAS" > "$ANDROID_KEY_PROPS")
  sed -i "s#^storeFile=.*#storeFile=$ANDROID_KEY_FILE#" "$ANDROID_KEY_PROPS"
  ok "Key restored (fingerprint $(android_key_fingerprint "$key"))"
  [[ -f "$ddir/updater.key" ]] && ok "Desktop update key: $ddir/updater.key"
  return 0
}

# ── Build ──────────────────────────────────────────────────────────────────────────────────────────────────
BUILDS_ANDROID="builds/android"

# release is the APK for phones (arm64), signed with the key from secrets/; debug is for the test emulator (x86_64).
#
# The phone APK may request only these permissions. A new permission from a plugin or library stops the build: either
# add it here deliberately or remove it from the manifest (tools:node="remove").
#
# REQUEST_INSTALL_PACKAGES and UPDATE_PACKAGES_WITHOUT_USER_ACTION let the app install its own updates (decision 232).
# Play Protect blocked builds with the first one on 2026-12-18 and accepted them on 2026-12-25, so its verdict can change
# again: before a release, install the APK in an emulator with Google Play and look at what Play Protect says. If it
# blocks the app, take both permissions out of the manifest and of this list: the app then saves updates to Downloads.
ANDROID_ALLOWED_PERMISSIONS=(
  android.permission.INTERNET
  android.permission.ACCESS_NETWORK_STATE
  android.permission.POST_NOTIFICATIONS
  android.permission.CAMERA
  android.permission.USE_BIOMETRIC
  android.permission.USE_FINGERPRINT
  android.permission.RECEIVE_BOOT_COMPLETED
  android.permission.REQUEST_INSTALL_PACKAGES
  android.permission.UPDATE_PACKAGES_WITHOUT_USER_ACTION
  android.permission.ACCESS_LOCAL_NETWORK
  android.permission.HIDE_OVERLAY_WINDOWS
  org.workflowice.Workflowice.DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION
)

android_check_manifest() {
  local apk="$1" aapt2 badge p
  aapt2="$(ls "$ANDROID_SDK/build-tools/$ANDROID_BUILD_TOOLS/aapt2")"
  badge="$("$aapt2" dump badging "$apk")" || die "Failed to read the APK manifest"
  grep -q "versionCode='$(android_version_code)'" <<<"$badge" || die "The build number in the APK does not match VERSION"
  while read -r p; do
    [[ " ${ANDROID_ALLOWED_PERMISSIONS[*]} " == *" $p "* ]] || die "Unexpected permission in the APK: $p"
  done < <(sed -n "s/^uses-permission: name='\([^']*\)'.*/\1/p" <<<"$badge")
  grep -q "^uses-feature: name='android.hardware.camera" <<<"$badge" && die "The camera is required in the APK — phones without one could not install it"
  # Into a variable first: grep -q closes the pipe early, and with pipefail that would look like a failure.
  local tree; tree="$("$aapt2" dump xmltree --file AndroidManifest.xml "$apk")" || die "Failed to read the APK manifest"
  grep -q 'allowBackup(0x01010280)=false' <<<"$tree" || die "Backup is enabled in the APK"
  grep -q 'debuggable(0x0101000f)=true' <<<"$tree" && die "The APK is debuggable (built for testing) — not fit for users"
  ok "Manifest: only allowed permissions, build number $(android_version_code), no backup"
}

# Flow and the agent installers are desktop only. A "download a script and run it" command inside a phone app is what a
# malware loader looks like to Play Protect, so a release library that contains one does not leave this PC.
android_check_library() { # APK
  local tmp found; tmp="$(mktemp)"
  unzip -p "$1" lib/arm64-v8a/libworkflowice_lib.so > "$tmp" || true
  [[ -s "$tmp" ]] || { rm -f "$tmp"; die "The APK has no app library"; }
  found="$(grep -aoE 'install\.(sh|ps1)|\| (ba)?sh|\| iex|dangerously-skip-permissions|/dev/ptmx|\.credentials\.json' "$tmp" | sort -u | tr '\n' ' ')" || true
  rm -f "$tmp"
  [[ -z "$found" ]] || die "The APK contains desktop-only code (Flow): $found"
  ok "Library: no desktop-only code"
}

android_version_code() { local IFS=.; read -r a b c <<<"$(version)"; echo $(( a * 1000000 + b * 1000 + c )); }

# Puts a fresh APK on the sync server, and phones will offer to update. A server on this machine is updated directly,
# another one via ssh, and its address is remembered.
cmd_android_publish() {
  local host="${1:-}" apk name saved="$TOOLS_DIR/android-publish-host"
  name="Workflowice_$(version)_arm64.apk"; apk="$ROOT/$BUILDS_ANDROID/$name"
  [[ -f "$apk" ]] || die "No $BUILDS_ANDROID/$name. First: ./Workflowice.sh build android"
  [[ -n "$host" ]] || host="$(cat "$saved" 2>/dev/null || true)"
  if [[ -z "$host" || "$host" == local ]]; then
    cmd_server_publish_apk "$apk"
    return
  fi
  say "Sending $name to $host…"
  # shellcheck disable=SC2016  # $HOME is on the remote side
  ssh "$host" 'test -f "$HOME/.runtime/Workflowice/sync/.env"' \
    || die "$host has no sync server (~/.runtime/Workflowice/sync) or ssh refuses. Check: ssh $host"
  # shellcheck disable=SC2016
  ssh "$host" 'umask 077; d="$HOME/.runtime/Workflowice/sync/data/app"; mkdir -p "$d" && cat > "$d/.incoming.apk"' < "$apk" \
    || die "Failed to send the APK to $host"
  # The description is produced by the same function as locally, on the remote side, for the transferred file.
  # shellcheck disable=SC2016  # $d and $HOME are remote shell variables, they must expand there
  { printf 'set -euo pipefail\n'
    printf 'ok() { printf "✓ %%s\\n" "$*"; }\n'
    printf 'die() { printf "✗ %%s\\n" "$*" >&2; exit 1; }\n'
    declare -f sync_apk_publish
    printf 'd="$HOME/.runtime/Workflowice/sync/data/app"\n'
    printf 'sync_apk_publish "$d/.incoming.apk" %q "$d"\n' "$name"
    printf 'rm -f "$d/.incoming.apk"\n'
  } | ssh "$host" bash -s || die "Failed to publish the APK on $host"
  mkdir -p "$TOOLS_DIR" && printf '%s\n' "$host" > "$saved"
}

# Type check of the Android-only code, which neither the desktop build nor the desktop tests compile. Skipped without the
# Android tools, so `test` doesn't require them.
android_type_check() {
  local target=aarch64-linux-android cc sysroot
  sysroot="$(cd "$ROOT/src-tauri" && rustc --print sysroot)"
  if [[ ! -d "$ANDROID_SDK/ndk/$ANDROID_NDK" || ! -d "$sysroot/lib/rustlib/$target/lib" ]]; then
    say "Android type check skipped: the Android tools are missing (./Workflowice.sh android setup)"
    return 0
  fi
  say "Android type check…"
  (
    android_env
    cc="$(android_clang "$target")"
    # SQLCipher and OpenSSL are C code, built even for a type check.
    export "CC_${target//-/_}=$cc"
    cd "$ROOT/src-tauri" && cargo check --quiet --lib --target "$target"
  )
}

# The NDK compiler for the oldest Android version the app supports (minSdk in build.gradle.kts).
android_clang() { # TARGET
  local sdk; sdk="$(sed -n 's/^ *minSdk = \([0-9]*\).*/\1/p' "$ROOT/src-tauri/gen/android/app/build.gradle.kts")"
  [[ -n "$sdk" ]] || die "minSdk not found in build.gradle.kts"
  printf '%s\n' "$NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin/$1$sdk-clang"
}

cmd_android_build() {
  local kind="${1:-release}" target apk out
  [[ "$kind" == release || "$kind" == debug ]] || die "Unknown build kind: $kind (release or debug)"
  android_need; use_tools; cmd_check_version
  mkdir -p "$ROOT/$BUILDS_ANDROID"
  case "$kind" in
    release)
      android_key_ensure
      # The password goes from this PC's TPM into a temporary file (owner only, in memory), which is deleted after the
      # build.
      local signing; signing="$(android_key_signing_file)" || exit 1
      # The password file also disappears when a long build is interrupted (Ctrl+C) or fails.
      # shellcheck disable=SC2064  # the path is needed right now
      trap "rm -f '$signing'" EXIT; trap 'exit 130' INT TERM
      target=aarch64
      local rc=0; WF_ANDROID_SIGNING="$signing" npx tauri android build --apk --target "$target" || rc=$?
      rm -f "$signing"; trap - EXIT INT TERM; (( rc == 0 )) || die "APK build failed"
      apk="src-tauri/gen/android/app/build/outputs/apk/universal/release/app-universal-release.apk"
      out="$BUILDS_ANDROID/Workflowice_$(version)_arm64.apk"
      apksigner_bin verify --min-sdk-version 28 "$apk" || die "APK signature verification failed"
      # The phone APK gets only arm64 and only the release library, not the x86_64 test one with debug info.
      local libs; libs="$(unzip -Z1 "$apk" | grep '^lib/' || true)"  # not piped into grep -q: SIGPIPE under pipefail
      [[ -n "$libs" ]] && grep -qv '^lib/arm64-v8a/' <<<"$libs" && die "The APK contains non-arm64 libraries"
      android_check_manifest "$apk"
      android_check_library "$apk"
      unzip -p "$apk" assets/THIRD-PARTY-NOTICES.txt | cmp -s - "$ROOT/THIRD-PARTY-NOTICES.txt" || die "The APK does not contain the third-party notices"
      ;;
    debug)
      target=x86_64
      npx tauri android build --debug --apk --target "$target" || die "APK build failed"
      apk="src-tauri/gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk"
      out="$BUILDS_ANDROID/Workflowice_$(version)_x86_64-test.apk"
      ;;
    *) die "Unknown build kind: $kind (release or debug)";;
  esac
  cp "$apk" "$ROOT/$out"
  # Test builds are large (hundreds of MB with debug info): keep the current one and the previous one, for the update
  # check.
  find "$ROOT/$BUILDS_ANDROID" -maxdepth 1 -name '*_x86_64-test.apk' -printf '%f\n' | sort -V | head -n -2 \
    | while read -r f; do rm -f "$ROOT/$BUILDS_ANDROID/$f"; done
  builds_prune "$BUILDS_ANDROID"
  ok "Done: $out ($(du -h "$ROOT/$out" | cut -f1))"
  [[ "$kind" == release ]] && ok "Signing key fingerprint: $(android_key_fingerprint)"
  return 0
}

# ── Emulator check ─────────────────────────────────────────────────────────────────────────────────────────
# A headless emulator (-no-window) with clean data: fresh install → profile and entry → update on top (from the previous
# test build in builds/android if there is one, otherwise the same build again) → data intact → connection to the PC's
# built-in hub → release build.
ANDROID_PKG="org.workflowice.Workflowice"

android_emulator_up() {
  adb start-server >/dev/null 2>&1
  if ! adb get-state >/dev/null 2>&1; then
    say "Starting a headless emulator (clean phone)…"
    # virtualscene: a camera in a virtual room, where the check hangs a QR code to scan.
    emulator -avd "$ANDROID_AVD" -no-window -no-audio -no-boot-anim -no-snapshot -wipe-data -gpu swiftshader_indirect -camera-back virtualscene \
      >"$ANDROID_DIR/emulator.log" 2>&1 &
    adb wait-for-device
  fi
  for _ in $(seq 1 120); do
    [[ "$(adb shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" == 1 ]] && return 0
    sleep 3
  done
  die "The emulator did not boot within 6 min (log: $ANDROID_DIR/emulator.log)"
}

# Restarts the app. Playwright attaches to its WebView via adb by itself.
android_launch() {
  adb shell am force-stop "$ANDROID_PKG"
  adb shell am start -W -n "$ANDROID_PKG/.MainActivity" >/dev/null || die "The app did not start on the emulator"
}

# Phone ↔ the PC's built-in hub, with the real core and TLS. The hub is an ignored core test (src-tauri/src/hub/live.rs)
# with a temporary profile on the host; the emulator sees the host at 10.0.2.2. PHASE is a phase of android-smoke.mjs
# that needs the hub: hub or selfupdate (APK is the file the app installs over itself).
android_hub_test() { # PHASE [APK]
  local phase="$1" apk="${2:-}"
  (cd "$ROOT/src-tauri" && cargo test --quiet --lib --no-run) || die "The core for the hub failed to build"
  local dir pid rc=0
  dir="$(umask 077; mktemp -d "${XDG_RUNTIME_DIR:-${TMPDIR:-/tmp}}/wf-hub.XXXXXX")" || die "Failed to create a temporary directory"
  (cd "$ROOT/src-tauri" && WF_HUB_LIVE="$dir" exec cargo test --quiet --lib hub::live -- --ignored --exact \
    hub::live::live_hub_for_the_android_emulator) >"$ANDROID_DIR/hub.log" 2>&1 &
  pid=$!
  for _ in $(seq 1 120); do [[ -s "$dir/port" ]] && break; kill -0 "$pid" 2>/dev/null || break; sleep 1; done
  if [[ ! -s "$dir/port" ]]; then
    kill "$pid" 2>/dev/null || true; rm -rf "$dir"; die "The hub on the PC did not start (log: $ANDROID_DIR/hub.log)"
  fi
  android_launch
  HUB="$dir" PHASE="$phase" APK="$apk" timeout 900 node "$ROOT/e2e/android-smoke.mjs" || rc=$?
  # The check itself tells the hub to quit; if it failed earlier, that is done here (kill would stop only cargo, not the
  # test).
  printf 'end quit' >"$dir/cmd"
  for _ in $(seq 1 10); do kill -0 "$pid" 2>/dev/null || break; sleep 1; done
  kill "$pid" 2>/dev/null || true; wait "$pid" 2>/dev/null || true
  rm -rf "$dir"
  (( rc == 0 )) || die "The \"phone ↔ PC\" check failed (hub: $ANDROID_DIR/hub.log)"
}

android_test_signer() {
  apksigner_bin verify --print-certs "$ROOT/$BUILDS_ANDROID/$1" 2>/dev/null | sed -n 's/.*SHA-256 digest: //p' | head -1
}

cmd_android_test() {
  android_need; use_tools
  local cur prev
  mkdir -p "$ROOT/$BUILDS_ANDROID" # missing in a fresh clone: the search below would stop the script without a word
  cur="Workflowice_$(version)_x86_64-test.apk"
  prev="$(find "$ROOT/$BUILDS_ANDROID" -maxdepth 1 -name 'Workflowice_*_x86_64-test.apk' ! -name "$cur" -printf '%f\n' 2>/dev/null | sort -V | tail -1)"
  cmd_android_build debug
  # Kotlin unit tests run on this machine; only after a build, which generates the Gradle files they need.
  (cd "$ROOT/src-tauri/gen/android" && ./gradlew --quiet :app:testUniversalDebugUnitTest) || die "Kotlin tests failed"
  # Test builds are signed with this PC's debug key, so a build from another PC (or with a lost key) won't update in
  # place. The update is then checked by reinstalling the current one, with an explanation.
  if [[ -n "$prev" ]] && [[ "$(android_test_signer "$prev")" != "$(android_test_signer "$cur")" ]]; then
    say "$prev is signed with a different debug key — checking the update on top of the same version"
    prev=""
  fi
  android_emulator_up
  adb uninstall "$ANDROID_PKG" >/dev/null 2>&1 || true
  local first="${prev:-$cur}"
  say "Fresh install: $first"
  adb install "$ROOT/$BUILDS_ANDROID/$first" >/dev/null || die "The APK did not install"
  android_launch
  PHASE=fresh SHOTS="$ROOT/docs/img" timeout 600 node "$ROOT/e2e/android-smoke.mjs" || die "The post-install check failed"
  say "Update on top: $cur"
  adb install -r "$ROOT/$BUILDS_ANDROID/$cur" >/dev/null || die "The new version does not install over the old one"
  [[ "$(adb shell dumpsys package "$ANDROID_PKG" | sed -n 's/.*versionName=//p' | head -1 | tr -d '\r')" == "$(version)" ]] \
    || die "After the update the phone does not have $(version)"
  android_launch
  PHASE=update timeout 600 node "$ROOT/e2e/android-smoke.mjs" || die "The post-update check failed"
  say "Phone ↔ PC: connect via pairing string, sync both ways, \"PC unavailable\" and recovery"
  android_hub_test hub
  # The release build is optimised by R8 and the debug one isn't, so what R8 breaks shows up only in release. Hence one
  # more: a release x86_64 build with a test key that the check can attach to.
  say "Release build (optimised, as users get it): QR scanning and background work"
  local rel="$ANDROID_DIR/release-test.apk"
  env -u WF_ANDROID_SIGNING WF_ANDROID_RELEASE_TEST=1 npx tauri android build --apk --target x86_64 \
    || die "The release test build failed"
  cp src-tauri/gen/android/app/build/outputs/apk/universal/release/app-universal-release.apk "$rel"
  adb uninstall "$ANDROID_PKG" >/dev/null 2>&1 || true
  adb install "$rel" >/dev/null || die "The release test build did not install"
  android_launch
  PHASE=release timeout 600 node "$ROOT/e2e/android-smoke.mjs" || die "The release build check failed"
  say "Self-update: permissions, installing over itself, the way back into the app"
  adb uninstall "$ANDROID_PKG" >/dev/null 2>&1 || true
  adb install "$rel" >/dev/null || die "The release test build did not install"
  android_hub_test selfupdate "$rel"
  adb uninstall "$ANDROID_PKG" >/dev/null 2>&1 || true
  rm -f "$rel"
  adb emu kill >/dev/null 2>&1 || true
  ok "Android $(version): install, operation and update on top${prev:+ from ${prev%%_x86_64-test.apk}} verified on the emulator"
}

apksigner_bin() { "$ANDROID_SDK/build-tools/$ANDROID_BUILD_TOOLS/apksigner" "$@"; }

cmd_android() {
  local c="${1:-help}"; shift || true
  case "$c" in
    setup) cmd_android_setup;;
    build) cmd_android_build "$@";;
    key) android_need; android_key_ensure; ok "Signing key fingerprint: $(android_key_fingerprint)";;
    key-backup) cmd_android_key_backup "$@";;
    key-restore) cmd_android_key_restore "$@";;
    key-seal) cmd_android_key_seal "$@";;
    test) cmd_android_test;;
    publish) cmd_android_publish "$@";;
    env) android_need; local v; for v in JAVA_HOME ANDROID_HOME ANDROID_SDK_ROOT NDK_HOME ANDROID_AVD_HOME ANDROID_USER_HOME PATH \
           RANLIB_aarch64_linux_android AR_aarch64_linux_android RANLIB_x86_64_linux_android AR_x86_64_linux_android; do printf 'export %s=%q\n' "$v" "${!v}"; done;;
    *) cat <<EOF
Android — ./Workflowice.sh android <command>
  setup               install JDK, Android SDK and NDK, Rust targets and the test emulator into $ANDROID_DIR (no sudo)
  build [release|debug] APK into $BUILDS_ANDROID/: release — for phones (arm64, signed), debug — for the emulator
  key                 create the signing key (if missing) and show its fingerprint
  key-backup <dir>    encrypted backup of the signing key (and the desktop update key, if any) to another medium (asks for a password)
  key-restore <file>  restore the signing key (and the desktop update key, if the backup has it) from a backup (e.g. on another PC)
                      and seal the password in this PC's TPM
  key-seal            seal the signing key password in this PC's TPM (once on every build PC)
  key-seal --forget-plain  remove the plain-text password from keystore.properties (after key-seal on all PCs)
  test                check on a headless emulator: install, profile, chat, sections, update on top,
                      connection to the PC hub, self-update
  publish [ssh-host]  put the built APK on the sync server — phones will offer to update
                      (a server on another machine — via ssh, e.g. user@host; the address is remembered)
EOF
       [[ "$c" == help ]] || die "Unknown command: $c";;
  esac
}
