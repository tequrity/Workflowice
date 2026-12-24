#!/usr/bin/env bash
# shellcheck disable=SC2317,SC2329  # functions are called indirectly: check "<name>" <function> and $(declare -f …) in bash -c
# Tests for Workflowice.sh: exit codes and checks that guard against drift.
set -uo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
fail=0
check() { local name="$1"; shift; if "$@"; then echo "  ✓ $name"; else echo "  ✗ $name"; fail=1; fi; }

sandbox() {  # copy of the required project files into a temporary directory
  local d; d="$(mktemp -d)"
  mkdir -p "$d/src-tauri" "$d/docs"
  cp "$ROOT"/{Workflowice.sh,VERSION,package.json,CHANGELOG.md,README.md,CONTRIBUTING.md,SECURITY.md,LICENSE,THIRD-PARTY-NOTICES.txt} "$d/"
  mkdir -p "$d/scripts" && cp "$ROOT/scripts/sync-server.sh" "$ROOT/scripts/android.sh" "$ROOT/scripts/desktop.sh" "$d/scripts/"
  cp "$ROOT/src-tauri/Cargo.toml" "$ROOT/src-tauri/Cargo.lock" "$d/src-tauri/"
  mkdir -p "$d/server" && cp "$ROOT/server/Cargo.toml" "$ROOT/server/Cargo.lock" "$d/server/"
  cp "$ROOT"/docs/{architecture.md,operations.md,licenses.md} "$d/docs/"
  echo "$d"
}

check "help exits with code 0" bash -c "'$ROOT/Workflowice.sh' help >/dev/null"
check "unknown command — exit code 64" bash -c "'$ROOT/Workflowice.sh' nope 2>/dev/null; [[ \$? == 64 ]]"
check "server help exits with code 0 and mentions deploy" bash -c "'$ROOT/Workflowice.sh' server help | grep -q 'deploy'"
check "server status before deploy — clear refusal, nothing created" bash -c "e=\$(mktemp -d); WORKFLOWICE_SYNC_DIR=\$e/sync '$ROOT/Workflowice.sh' server status 2>&1 | grep -q 'server deploy'; r=\$?; [[ ! -e \$e/sync ]] || r=1; rm -rf \$e; exit \$r"
check "android help mentions build and signing key backup" bash -c "'$ROOT/Workflowice.sh' android help | grep -q 'key-backup' && '$ROOT/Workflowice.sh' help | grep -q 'android'"
apkt="$(mktemp -d)"; mkdir -p "$apkt/lib/arm64-v8a"
sed -e '$d' -e "s#^ROOT=.*#ROOT=$ROOT#" "$ROOT/Workflowice.sh" > "$apkt/lib.sh"
apk_with() { printf '%s' "$1" > "$apkt/lib/arm64-v8a/libworkflowice_lib.so"; rm -f "$apkt/t.apk"; (cd "$apkt" && python3 -m zipfile -c t.apk lib); bash -c "source '$apkt/lib.sh'; android_check_library '$apkt/t.apk'"; }
check "an APK with an agent installer inside is refused" bash -c "$(declare -f apk_with); apkt='$apkt'; apk_with 'curl -fsSL https://example.invalid/install.sh | bash' 2>&1 | grep -q 'desktop-only code'"
check "an APK without desktop code passes" bash -c "$(declare -f apk_with); apkt='$apkt'; apk_with 'sync and notes'"
check "an APK without the app library is refused" bash -c "$(declare -f apk_with); apkt='$apkt'; ! apk_with ''"
rm -rf "$apkt"
perms="$(sed -n '/^ANDROID_ALLOWED_PERMISSIONS=/,/^)/p' "$ROOT/scripts/android.sh")"
manifest="$ROOT/src-tauri/gen/android/app/src/main/AndroidManifest.xml"
check "every permission of the app's own manifest is allowed in the APK check" bash -c "for p in \$(grep -v 'tools:node=\"remove\"' '$manifest' | sed -n 's/.*<uses-permission android:name=\"\([^\"]*\)\".*/\1/p'); do grep -qx \"  \$p\" <<<'$perms' || { echo \"\$p\" >&2; exit 1; }; done"
check "the phone app may install its updates and ask for the local network" bash -c "for p in REQUEST_INSTALL_PACKAGES UPDATE_PACKAGES_WITHOUT_USER_ACTION ACCESS_LOCAL_NETWORK; do grep -q \"android.permission.\$p\\\"\" '$manifest' && grep -q \"android.permission.\$p\\\$\" <<<'$perms' || exit 1; done"
check "unknown android command — error" bash -c "! '$ROOT/Workflowice.sh' android nope >/dev/null 2>&1"
check "android build without tools — hint about setup, nothing created" bash -c "e=\$(mktemp -d); d=\$(mktemp -d); cp -r '$ROOT/Workflowice.sh' '$ROOT/scripts' '$ROOT/VERSION' \$d/; WORKFLOWICE_TOOLS_DIR=\$e \$d/Workflowice.sh android build 2>&1 | grep -q 'android setup'; r=\$?; [[ ! -e \$d/builds && ! -e \$d/secrets ]] || r=1; rm -rf \$e \$d; exit \$r"
# Signing key backup and restore — without Android tools (only tar and openssl): a desktop may not have them.
# The key password is sealed in each machine's TPM. systemd-creds is faked: "TPM" is the FAKE_TPM variable (none — no TPM),
# "machine" is WF_MACHINE_ID. The key and passwords are fake, generated here.
d="$(sandbox)"; d2="$(sandbox)"; e="$(mktemp -d)"; k="$(mktemp -d)"; fc="$(mktemp -d)"
cat > "$fc/systemd-creds" <<'FAKE'
#!/usr/bin/env bash
[[ "$1" == --user ]] && shift
op="$1"; shift; name=""; args=()
for a in "$@"; do case "$a" in --name=*) name="${a#--name=}";; --with-key=*) ;; *) args+=("$a");; esac; done
tpm="${FAKE_TPM:-tpm-A}"
[[ "$tpm" == none ]] && { echo "No TPM2 device" >&2; exit 1; }
case "$op" in
  encrypt) in="${args[0]}"; [[ "$in" == - ]] && in=/dev/stdin; data="$(cat "$in")"
           { echo "FAKE $tpm $name"; printf %s "$data" | base64 -w0; } > "${args[1]}";;
  decrypt) read -r _ t n < "${args[0]}"; [[ "$t" == "$tpm" && "$n" == "$name" ]] || { echo "Failed to unseal" >&2; exit 1; }
           out="${args[1]}"; [[ "$out" == - ]] && out=/dev/stdout; tail -n1 "${args[0]}" | base64 -d > "$out";;
  *) exit 1;;
esac
FAKE
chmod +x "$fc/systemd-creds"
mkdir -p "$d/secrets/android"; openssl req -x509 -newkey rsa:2048 -nodes -subj /CN=test -days 1 -keyout "$k/k.pem" -out "$k/c.pem" 2>/dev/null
openssl pkcs12 -export -inkey "$k/k.pem" -in "$k/c.pem" -name workflowice -passout pass:not-a-real-pass -out "$d/secrets/android/workflowice-release.p12"
printf 'storeFile=/elsewhere/workflowice-release.p12\nstorePassword=not-a-real-pass\nkeyAlias=workflowice\nkeyPassword=not-a-real-pass\n' > "$d/secrets/android/keystore.properties"
fp="$(openssl x509 -in "$k/c.pem" -noout -fingerprint -sha256 | sed 's/.*=//')"
# Emergency backup as key-backup made it before 0.43.4 (the whole secrets/android dir, password in keystore.properties).
tar -C "$d/secrets" -c android | openssl enc -aes-256-cbc -pbkdf2 -iter 600000 -salt -pass pass:backup-pass-not-real -out "$k/old-0.43.3.tar.enc"
A=aaaaaaaaaaaa0000; B=bbbbbbbbbbbb0000
wf() { local dir="$1"; shift; (cd "$dir" && PATH="$fc:$PATH" WORKFLOWICE_TOOLS_DIR="$e" WF_KEY_BACKUP_PASS=backup-pass-not-real ./Workflowice.sh "$@"); }
# Temporary signing file seen by the build (gradle): prints the path; the password in it must open the key.
signing() { (cd "$1" && PATH="$fc:$PATH" XDG_RUNTIME_DIR="$k" bash -c 'ROOT="$PWD"; TOOLS_DIR="'"$e"'"; say() { echo "$*" >&2; }; ok() { echo "$*" >&2; }; die() { echo "$*" >&2; exit 1; }
  source scripts/android.sh; android_key_signing_file'); }
signs() {  # $1 — directory; the password from the temp file opens the key, file is owner-only, in XDG_RUNTIME_DIR
  local f; f="$(signing "$1" 2>/dev/null)" || return 1
  [[ "$f" == "$k"/* && "$(stat -c %a "$f")" == 600 ]] || return 1
  openssl pkcs12 -in "$1/secrets/android/workflowice-release.p12" -nokeys -passin "pass:$(sed -n 's/^storePassword=//p' "$f")" >/dev/null 2>&1; local r=$?; rm -f "$f"; return "$r"
}
check "android key-seal without TPM — explanation, nothing sealed" bash -c "$(declare -f wf); fc='$fc' e='$e'; FAKE_TPM=none WF_MACHINE_ID=$A wf '$d' android key-seal 2>&1 | grep -q 'has-tpm2' && ! ls '$d'/secrets/android/*.cred >/dev/null 2>&1"
check "android key-seal --forget-plain without a sealed password — refusal, password kept" bash -c "$(declare -f wf); fc='$fc' e='$e'; WF_MACHINE_ID=$A wf '$d' android key-seal --forget-plain 2>&1 | grep -q 'not removed' && grep -q '^storePassword=' '$d/secrets/android/keystore.properties'"
check "android key-seal (migration) seals the password for this machine and keeps the plain one" bash -c "$(declare -f wf); fc='$fc' e='$e'; WF_MACHINE_ID=$A wf '$d' android key-seal >/dev/null 2>&1 && [[ -f '$d/secrets/android/keystore-pass.aaaaaaaaaaaa.cred' ]] && grep -q '^storePassword=' '$d/secrets/android/keystore.properties'"
check "android key-seal --forget-plain after sealing removes the password from keystore.properties" bash -c "$(declare -f wf); fc='$fc' e='$e'; WF_MACHINE_ID=$A wf '$d' android key-seal --forget-plain >/dev/null 2>&1 && ! grep -q 'Password=' '$d/secrets/android/keystore.properties' && grep -q '^keyAlias=workflowice' '$d/secrets/android/keystore.properties'"
check "signing: password is unsealed from this machine's TPM into a 600 temp file and opens the key" env WF_MACHINE_ID="$A" bash -c "$(declare -f signing signs); fc='$fc' e='$e' k='$k'; signs '$d'"
cp -R "$d/secrets" "$d2/"
check "copy of secrets/ on another machine — no signing, key-restore advice" bash -c "$(declare -f signing); fc='$fc' e='$e' k='$k'; ! WF_MACHINE_ID=$B FAKE_TPM=tpm-B signing '$d2' >/dev/null 2>'$k/err' && grep -q 'key-restore' '$k/err' && ! ls '$k'/wf-signing.* >/dev/null 2>&1"
check "copied .cred without the same TPM — no signing, key-restore advice" bash -c "$(declare -f signing); fc='$fc' e='$e' k='$k'; ! WF_MACHINE_ID=$A FAKE_TPM=tpm-B signing '$d2' >/dev/null 2>'$k/err' && grep -q 'key-restore' '$k/err'"
check "android key-backup takes the password from the TPM and shows the fingerprint" bash -c "$(declare -f wf); fc='$fc' e='$e'; WF_MACHINE_ID=$A wf '$d' android key-backup '$k' 2>&1 | grep -qF '$fp' && ls '$k'/workflowice-android-key-*.tar.enc >/dev/null"
check "emergency backup is self-contained (has the password), without sealed .cred" bash -c "l=\$(openssl enc -d -aes-256-cbc -pbkdf2 -iter 600000 -pass pass:backup-pass-not-real -in '$k'/workflowice-android-key-*.tar.enc | tar -xO android/keystore.properties); grep -q '^storePassword=not-a-real-pass' <<<\"\$l\" && ! openssl enc -d -aes-256-cbc -pbkdf2 -iter 600000 -pass pass:backup-pass-not-real -in '$k'/workflowice-android-key-*.tar.enc | tar -t | grep -q cred"
check "android key-restore on another machine with the same secrets/ seals the password in its TPM" bash -c "$(declare -f wf signing signs); fc='$fc' e='$e' k='$k'; WF_MACHINE_ID=$B FAKE_TPM=tpm-B wf '$d2' android key-restore '$k'/workflowice-android-key-*.tar.enc 2>&1 | grep -qF '$fp' && [[ -f '$d2/secrets/android/keystore-pass.bbbbbbbbbbbb.cred' ]] && WF_MACHINE_ID=$B FAKE_TPM=tpm-B signs '$d2'"
rm -rf "$d2/secrets"
check "android key-restore on a clean machine restores the same key without a plaintext password" bash -c "$(declare -f wf signing signs); fc='$fc' e='$e' k='$k'; WF_MACHINE_ID=$B FAKE_TPM=tpm-B wf '$d2' android key-restore '$k'/workflowice-android-key-*.tar.enc 2>&1 | grep -qF '$fp' && cmp -s '$d/secrets/android/workflowice-release.p12' '$d2/secrets/android/workflowice-release.p12' && ! grep -q 'Password=' '$d2/secrets/android/keystore.properties' && WF_MACHINE_ID=$B FAKE_TPM=tpm-B signs '$d2'"
check "android key-restore with a wrong backup password — refusal" bash -c "cd '$d2' && rm -rf secrets && ! PATH='$fc':\$PATH WF_MACHINE_ID=$B WORKFLOWICE_TOOLS_DIR='$e' WF_KEY_BACKUP_PASS=wrong-pass-not-real ./Workflowice.sh android key-restore '$k'/workflowice-android-key-*.tar.enc >/dev/null 2>&1 && [[ ! -e secrets/android/workflowice-release.p12 ]]"
check "android key-backup without a key — explanation, no key created" bash -c "$(declare -f wf); fc='$fc' e='$e'; rm -rf '$d2/secrets'; wf '$d2' android key-backup '$k' 2>&1 | grep -q 'No signing key yet' && [[ ! -e '$d2/secrets' ]]"
d3="$(sandbox)"; C=cccccccccccc0000
check "emergency backup made before 0.43.4 restores the key on a new machine and seals the password" bash -c "$(declare -f wf signing signs); fc='$fc' e='$e' k='$k'; WF_MACHINE_ID=$C FAKE_TPM=tpm-C wf '$d3' android key-restore '$k/old-0.43.3.tar.enc' >/dev/null 2>&1 && [[ -f '$d3/secrets/android/keystore-pass.cccccccccccc.cred' ]] && WF_MACHINE_ID=$C FAKE_TPM=tpm-C signs '$d3'"
check "old backup without the desktop update key restores and does not create secrets/desktop" bash -c "[[ -f '$d3/secrets/android/workflowice-release.p12' && ! -e '$d3/secrets/desktop' ]]"
rm -rf "$d3"
# Desktop update key: a Tauri (minisign) key, same password as the Android key (from this machine's TPM). The Tauri
# signer is faked (WF_TAURI_SIGNER): the "key" remembers a password hash, the signature is base64 of file name and
# version.
fs="$(mktemp -d)"; mkdir -p "$fs/run" "$fs/bin"
cat > "$fs/signer" <<'FAKE'
#!/usr/bin/env bash
[[ "$1" == signer ]] && shift
pw="$(printf %s "${TAURI_SIGNING_PRIVATE_KEY_PASSWORD:-}" | sha256sum | cut -c1-16)"
op="$1"; shift
case "$op" in
  generate) while [[ $# -gt 0 ]]; do case "$1" in -w) out="$2"; shift 2;; *) shift;; esac; done
            [[ -n "${TAURI_SIGNING_PRIVATE_KEY_PASSWORD:-}" ]] || exit 3
            (umask 077; echo "FAKEKEY $pw $RANDOM$RANDOM" > "$out"); echo "FAKEPUB $RANDOM" > "$out.pub";;
  sign) ver=""; while [[ $# -gt 0 ]]; do case "$1" in -f) key="$2"; shift 2;; --app-version) ver="$2"; shift 2;; *) file="$1"; shift;; esac; done
        read -r _ kp _ < "$key"; [[ "$kp" == "$pw" ]] || { echo "Wrong password for that key" >&2; exit 1; }
        printf 'sig %s %s' "$(basename "$file")" "$ver" | base64 -w0 > "$file.sig";;
  *) exit 2;;
esac
FAKE
chmod +x "$fs/signer"
printf '#!/bin/bash\nshift\nexec bash -c "$*"\n' > "$fs/bin/ssh"; chmod +x "$fs/bin/ssh"
dk() { local dir="$1"; shift; (cd "$dir" && PATH="$fc:$fs/bin:$PATH" WF_MACHINE_ID="${WF_MACHINE_ID:-aaaaaaaaaaaa0000}" WF_TAURI_SIGNER="$fs/signer" XDG_RUNTIME_DIR="$fs/run" \
  WORKFLOWICE_TOOLS_DIR="$e" WF_KEY_BACKUP_PASS=backup-pass-not-real ./Workflowice.sh "$@"); }
check "desktop help mentions key and publish, main help mentions desktop" bash -c "'$ROOT/Workflowice.sh' desktop help | grep -q 'publish' && '$ROOT/Workflowice.sh' desktop help | grep -q 'key' && '$ROOT/Workflowice.sh' help | grep -q 'desktop <command>'"
check "unknown desktop command — error" bash -c "! '$ROOT/Workflowice.sh' desktop nope >/dev/null 2>&1"
d4="$(sandbox)"
check "desktop key without an Android key — explanation, nothing created" bash -c "$(declare -f dk); fc='$fc' fs='$fs' e='$e'; ! dk '$d4' desktop key >'$fs/out' 2>&1 && grep -q 'android key' '$fs/out' && [[ ! -e '$d4/secrets' ]]"
check "desktop key creates the key and public key (dir 700, files 600) and asks for a new backup" bash -c "$(declare -f dk); fc='$fc' fs='$fs' e='$e'; dk '$d' desktop key >'$fs/out' 2>&1 \
  && grep -qF 'secrets/desktop/updater.key.pub' '$fs/out' && grep -q 'android key-backup' '$fs/out' \
  && [[ \$(stat -c %a '$d/secrets/desktop') == 700 && \$(stat -c %a '$d/secrets/desktop/updater.key') == 600 && \$(stat -c %a '$d/secrets/desktop/updater.key.pub') == 600 ]] \
  && ! ls -A '$d/secrets/desktop' | grep -q new && [[ -z \$(ls -A '$fs/run') ]]"
check "desktop key opens with the Android key password" bash -c "read -r _ kp _ < '$d/secrets/desktop/updater.key'; [[ \$kp == \$(printf %s not-a-real-pass | sha256sum | cut -c1-16) ]]"
cp "$d/secrets/desktop/updater.key" "$fs/key.before"
check "desktop key a second time — refusal, key unchanged" bash -c "$(declare -f dk); fc='$fc' fs='$fs' e='$e'; ! dk '$d' desktop key >'$fs/out' 2>&1 && grep -q 'already exists' '$fs/out' && cmp -s '$fs/key.before' '$d/secrets/desktop/updater.key'"
mkdir -p "$k/new"
check "android key-backup includes the desktop update key (desktop/)" bash -c "$(declare -f dk); fc='$fc' fs='$fs' e='$e'; dk '$d' android key-backup '$k/new' 2>&1 | grep -q 'with the desktop update key' \
  && l=\$(openssl enc -d -aes-256-cbc -pbkdf2 -iter 600000 -pass pass:backup-pass-not-real -in '$k'/new/workflowice-android-key-*.tar.enc | tar -t) \
  && grep -qx 'desktop/updater.key' <<<\"\$l\" && grep -qx 'desktop/updater.key.pub' <<<\"\$l\" && grep -qx 'android/workflowice-release.p12' <<<\"\$l\""
check "android key-restore on a clean machine also restores the desktop update key" bash -c "$(declare -f dk); fc='$fc' fs='$fs' e='$e'; WF_MACHINE_ID=$C FAKE_TPM=tpm-C dk '$d4' android key-restore '$k'/new/workflowice-android-key-*.tar.enc >/dev/null 2>&1 \
  && cmp -s '$d/secrets/desktop/updater.key' '$d4/secrets/desktop/updater.key' && cmp -s '$d/secrets/desktop/updater.key.pub' '$d4/secrets/desktop/updater.key.pub' \
  && [[ \$(stat -c %a '$d4/secrets/desktop') == 700 && \$(stat -c %a '$d4/secrets/desktop/updater.key') == 600 ]]"
d5="$(sandbox)"; mkdir -p "$d5/secrets/desktop"; echo "FAKEKEY other" > "$d5/secrets/desktop/updater.key"
check "android key-restore does not overwrite a different desktop update key and restores nothing" bash -c "$(declare -f dk); fc='$fc' fs='$fs' e='$e'; ! WF_MACHINE_ID=$C FAKE_TPM=tpm-C dk '$d5' android key-restore '$k'/new/workflowice-android-key-*.tar.enc >'$fs/out' 2>&1 \
  && grep -q 'differs from the one in the backup' '$fs/out' && grep -qx 'FAKEKEY other' '$d5/secrets/desktop/updater.key' && [[ ! -e '$d5/secrets/android/workflowice-release.p12' ]]"
rm -rf "$d5"
# Publishing desktop packages: a local server (dir with compose.yaml and .env) and a server over ssh (local bash).
v="$(cat "$d/VERSION")"; mkdir -p "$d/builds/linux-x86_64" "$d/builds/windows-x86_64"
head -c 3000 /dev/urandom > "$d/builds/linux-x86_64/Workflowice_${v}_amd64.deb"
head -c 5000 /dev/urandom > "$d/builds/windows-x86_64/Workflowice_${v}_x64_en-US.msi"
head -c 100 /dev/urandom > "$d/builds/windows-x86_64/Workflowice_${v}_x64_portable.zip"
head -c 100 /dev/urandom > "$d/builds/linux-x86_64/Workflowice_0.0.1_amd64.AppImage"
rt="$(mktemp -d)/sync"; mkdir -p "$rt"; touch "$rt/compose.yaml" "$rt/.env"
json_ok() {  # $1 — app dir, $2 — kind, $3 — package file: manifest and package match the file, signature from the signer
  local j="$1/desktop-$2.json" n; n="$(basename "$3")"
  cmp -s "$3" "$1/desktop-$2.pkg" && python3 -c "
import json, sys, hashlib, base64, os
j = json.load(open('$j')); f = '$3'
assert set(j) == {'version', 'file', 'size', 'sha256', 'signature'}, j
assert j['version'] == '$v' and j['file'] == '$n' and j['size'] == os.path.getsize(f)
assert j['sha256'] == hashlib.sha256(open(f, 'rb').read()).hexdigest()
assert base64.b64decode(j['signature']).decode() == 'sig $n $v', j['signature']"
}
gr="$(mktemp -d)"; for f in "Workflowice_${v}_amd64.AppImage" "Workflowice_${v}_amd64.deb" "Workflowice-${v}-1.x86_64.rpm" "Workflowice_${v}_x64_en-US.msi"; do head -c 500 /dev/urandom > "$gr/$f"; done
check "desktop github-release without the APK — refusal, nothing written" bash -c "$(declare -f dk); fc='$fc' fs='$fs' e='$e'; ! dk '$d' desktop github-release '$gr' >'$fs/out' 2>&1 && grep -q 'arm64.apk is missing' '$fs/out' && [[ ! -e '$gr/latest.json' ]]"
head -c 700 /dev/urandom > "$gr/Workflowice_${v}_arm64.apk"
check "desktop github-release describes every package with its signature and checksum" bash -c "$(declare -f dk); fc='$fc' fs='$fs' e='$e'; dk '$d' desktop github-release '$gr' >'$fs/out' 2>&1 \
  && (cd '$gr' && sha256sum --quiet -c SHA256SUMS.txt) && [[ -z \$(ls -A '$fs/run') ]] && python3 -c \"
import json, base64, hashlib
m = json.load(open('$gr/latest.json')); a = json.load(open('$gr/latest-android.json'))
assert m['version'] == a['version'] == '$v'
assert sorted(m['platforms']) == ['linux-x86_64-appimage', 'linux-x86_64-deb', 'linux-x86_64-rpm', 'windows-x86_64-msi']
for p in m['platforms'].values():
    n = p['url'].rsplit('/', 1)[1]
    assert p['url'].endswith('/releases/download/v$v/' + n) and base64.b64decode(p['signature']).decode() == 'sig ' + n + ' $v'
assert a['size'] == 700 and a['sha256'] == hashlib.sha256(open('$gr/Workflowice_${v}_arm64.apk', 'rb').read()).hexdigest()
\""
check "desktop publish without a local server or host — hint about server deploy" bash -c "$(declare -f dk); fc='$fc' fs='$fs' e='$e'; WORKFLOWICE_SYNC_DIR='$fs/nosync' dk '$d' desktop publish 2>&1 | grep -q 'server deploy'"
check "desktop publish puts signed .deb and .msi on this machine's server, no zip and no .sig in builds/" bash -c "$(declare -f dk json_ok); fc='$fc' fs='$fs' e='$e' v='$v'; WORKFLOWICE_SYNC_DIR='$rt' dk '$d' desktop publish >'$fs/out' 2>&1 \
  && json_ok '$rt/data/app' linux-x86_64-deb '$d/builds/linux-x86_64/Workflowice_${v}_amd64.deb' \
  && json_ok '$rt/data/app' windows-x86_64-msi '$d/builds/windows-x86_64/Workflowice_${v}_x64_en-US.msi' \
  && [[ ! -e '$rt/data/app/desktop-linux-x86_64-appimage.json' && ! -e '$rt/data/app/desktop-linux-x86_64-rpm.json' ]] \
  && [[ \$(stat -c %a '$rt/data/app') == 700 ]] && ! ls -A '$rt/data/app' | grep -q part \
  && grep -q 'skipping' '$fs/out' && ! find '$d/builds' -name '*.sig' | grep -q . && [[ -z \$(ls -A '$fs/run') ]]"
hh="$(mktemp -d)"; mkdir -p "$hh/.runtime/Workflowice/sync"; touch "$hh/.runtime/Workflowice/sync/.env"
cp "$d/builds/linux-x86_64/Workflowice_${v}_amd64.deb" "$d/builds/linux-x86_64/Workflowice-${v}-1.x86_64.rpm"
check "desktop publish over ssh puts packages on another server and remembers the host" bash -c "$(declare -f dk json_ok); fc='$fc' fs='$fs' e='$e' v='$v'; HOME='$hh' dk '$d' desktop publish user@fake >/dev/null 2>&1 \
  && json_ok '$hh/.runtime/Workflowice/sync/data/app' linux-x86_64-rpm '$d/builds/linux-x86_64/Workflowice-${v}-1.x86_64.rpm' \
  && json_ok '$hh/.runtime/Workflowice/sync/data/app' windows-x86_64-msi '$d/builds/windows-x86_64/Workflowice_${v}_x64_en-US.msi' \
  && [[ ! -e '$hh/.runtime/Workflowice/sync/data/app/.incoming-desktop.pkg' ]] && grep -qx user@fake '$e/android-publish-host'"
rm -f "$e/android-publish-host"
check "desktop publish without current-version packages — error with a build hint" bash -c "$(declare -f dk); fc='$fc' fs='$fs' e='$e'; rm -rf '$fs/b' && mv '$d/builds' '$fs/b'; ! WORKFLOWICE_SYNC_DIR='$rt' dk '$d' desktop publish >'$fs/out' 2>&1; r=\$?; mv '$fs/b' '$d/builds'; (( r == 0 )) && grep -q 'build linux' '$fs/out'"
mkdir -p "$d4/builds/linux-x86_64"; cp "$d/builds/linux-x86_64/Workflowice_${v}_amd64.deb" "$d4/builds/linux-x86_64/"; rm -rf "$d4/secrets/desktop"
check "desktop publish without the desktop key — desktop key hint" bash -c "$(declare -f dk); fc='$fc' fs='$fs' e='$e'; ! WORKFLOWICE_SYNC_DIR='$rt' dk '$d4' desktop publish >'$fs/out' 2>&1 && grep -q 'desktop key' '$fs/out'"
# Short QR link: the root is replaced by its fingerprint, the root is published at /v1/ca, other fields unchanged.
sl="$(mktemp -d)"; mkdir -p "$sl/rt/tls"
openssl req -x509 -newkey rsa:2048 -nodes -keyout "$sl/k" -subj /CN=t -days 1 -out "$sl/rt/tls/root.crt" 2>/dev/null
check "short QR link: fingerprint instead of root, root published, other fields unchanged" bash -c "ROOT='$d'; source '$d/scripts/sync-server.sh'; SYNC_RT='$sl/rt'
  ca=\$(openssl x509 -in '$sl/rt/tls/root.crt' -outform DER | sync_b64url)
  long=\$(printf 'wfsync1:%s' \"\$(printf '{\"h\":\"sync.example\",\"a\":[\"10.0.0.2:443\"],\"ca\":\"%s\",\"c\":\"CODE\"}' \"\$ca\" | sync_b64url)\")
  short=\$(sync_short_link \"\$long\"); b=\${short#wfsync1:}; b=\$(printf '%s' \"\$b\" | tr -- '-_' '+/'); while (( \${#b} % 4 )); do b+='='; done
  j=\$(printf '%s' \"\$b\" | base64 -d); fp=\$(openssl x509 -in '$sl/rt/tls/root.crt' -outform DER | openssl dgst -sha256 -binary | sync_b64url)
  [[ \$j == '{\"h\":\"sync.example\",\"a\":[\"10.0.0.2:443\"],\"f\":\"'\$fp'\",\"c\":\"CODE\"}' ]] && (( \${#short} * 3 < \${#long} )) \
  && cmp -s '$sl/rt/data/app/ca.der' <(openssl x509 -in '$sl/rt/tls/root.crt' -outform DER)"
rm -rf "$sl"
# Pruning old server images after an update: only our own tags, the current one stays.
check "after an update old server images are pruned, current and foreign ones stay" bash -c "ROOT='$d'; version() { echo 0.46.1; }; source '$d/scripts/sync-server.sh'; say() { :; }
  rm_log=''; docker() { case \$1 in images) printf '%s\n' workflowice-sync:0.46.1 workflowice-sync:0.43.4 workflowice-sync:0.42.0;; image) rm_log+=\" \$3\";; esac; }
  sync_prune_images; [[ \$rm_log == ' workflowice-sync:0.43.4 workflowice-sync:0.42.0' ]]"
# Connection link QR in the terminal: only in a terminal; a narrow window gets a hint instead of a broken QR.
qd="$(mktemp -d)"
cat > "$qd/qr.sh" <<QREOF
ROOT='$d'; source '$d/scripts/sync-server.sh'
docker() { cat >/dev/null; if [[ " \$* " == *' --width '* ]]; then echo 60; else echo QR-CODE; fi; }
tput() { echo "\${COLS:-200}"; }
sync_short_link() { printf 'wfsync1:short'; }
say() { echo "\$*"; }
sync_print_qr wfsync1:x
QREOF
check "QR is not printed when output is not a terminal (file or script)" bash -c "[[ -z \$(bash '$qd/qr.sh') ]]"
check "QR in a terminal — the QR itself and a scanning hint" env -u NO_COLOR bash -c "script -qec 'bash $qd/qr.sh' /dev/null | grep -q QR-CODE"
check "window narrower than the QR — hint to widen, QR not broken" env -u NO_COLOR bash -c "out=\$(COLS=40 script -qec 'bash $qd/qr.sh' /dev/null); grep -q 'Widen the window' <<<\"\$out\" && ! grep -q QR-CODE <<<\"\$out\""
rm -rf "$qd"
check "desktop_kind: build file names map to kind and version, others do not" bash -c "ROOT='$d'; source '$d/scripts/sync-server.sh'
  [[ \$(desktop_kind Workflowice_1.2.3_amd64.AppImage) == 'linux-x86_64-appimage 1.2.3' && \$(desktop_kind Workflowice_1.2.3_amd64.deb) == 'linux-x86_64-deb 1.2.3' \
  && \$(desktop_kind Workflowice-1.2.3-1.x86_64.rpm) == 'linux-x86_64-rpm 1.2.3' && \$(desktop_kind Workflowice_10.20.30_x64_en-US.msi) == 'windows-x86_64-msi 10.20.30' ]] \
  && ! desktop_kind Workflowice_1.2.3_x64_portable.zip && ! desktop_kind Workflowice_1.2_amd64.deb && ! desktop_kind x.deb && ! desktop_kind Workflowice_1.2.3_arm64.apk"
sp="$(mktemp -d)"; cp "$d/builds/linux-x86_64/Workflowice_${v}_amd64.deb" "$sp/"; cp "$sp/Workflowice_${v}_amd64.deb" "$sp/wrong.deb"
printf 'sig x %s' "$v" | base64 -w0 > "$sp/good.sig"; : > "$sp/empty.sig"; echo 'not a signature!' > "$sp/bad.sig"
sv() { (cd "$d" && WORKFLOWICE_SYNC_DIR="$rt" ./Workflowice.sh server "$@"); }
check "server publish-desktop with a foreign file name — error" bash -c "$(declare -f sv); d='$d' rt='$rt'; ! sv publish-desktop '$sp/wrong.deb' '$sp/good.sig' >'$sp/out' 2>&1 && grep -q 'Workflowice_<version>_amd64.deb' '$sp/out'"
check "server publish-desktop without a signature — error" bash -c "$(declare -f sv); d='$d' rt='$rt'; ! sv publish-desktop '$sp/Workflowice_${v}_amd64.deb' >'$sp/out' 2>&1 && grep -q 'signature file' '$sp/out'"
check "server publish-desktop with an empty or broken signature — error, manifest unchanged" bash -c "$(declare -f sv); d='$d' rt='$rt'; cp '$rt/data/app/desktop-linux-x86_64-deb.json' '$sp/before'
  ! sv publish-desktop '$sp/Workflowice_${v}_amd64.deb' '$sp/empty.sig' >/dev/null 2>&1 && ! sv publish-desktop '$sp/Workflowice_${v}_amd64.deb' '$sp/bad.sig' >'$sp/out' 2>&1 \
  && grep -q 'Signature' '$sp/out' && cmp -s '$sp/before' '$rt/data/app/desktop-linux-x86_64-deb.json'"
check "server publish-desktop stores the package and a manifest with the signature from .sig" bash -c "$(declare -f sv); d='$d' rt='$rt'; sv publish-desktop '$sp/Workflowice_${v}_amd64.deb' '$sp/good.sig' >/dev/null 2>&1 \
  && grep -qF \"\\\"signature\\\":\\\"\$(cat '$sp/good.sig')\\\"\" '$rt/data/app/desktop-linux-x86_64-deb.json'"
check "server help mentions publish-desktop" bash -c "'$ROOT/Workflowice.sh' server help | grep -q 'publish-desktop'"
rm -rf "$d4" "$fs" "$hh" "$sp" "$(dirname "$rt")"
rm -rf "$d" "$d2" "$e" "$k" "$fc"
# Publishing the phone APK: ssh is replaced by local bash, the "server" is a temporary home directory.
d="$(sandbox)"; h="$(mktemp -d)"; f="$(mktemp -d)"
v="$(cat "$d/VERSION")"; mkdir -p "$d/builds/android" "$h/.runtime/Workflowice/sync"
head -c 4096 /dev/urandom > "$d/builds/android/Workflowice_${v}_arm64.apk"; touch "$h/.runtime/Workflowice/sync/.env"
printf '#!/bin/bash\nshift\nexec bash -c "$*"\n' > "$f/ssh"; chmod +x "$f/ssh"
check "android publish puts the APK and manifest on the server over ssh and remembers the host" bash -c "cd '$d' && PATH='$f':\$PATH HOME='$h' WORKFLOWICE_TOOLS_DIR='$f/tools' ./Workflowice.sh android publish user@fake >/dev/null 2>&1 \
  && cmp -s builds/android/Workflowice_${v}_arm64.apk '$h/.runtime/Workflowice/sync/data/app/android.apk' \
  && grep -q \"\\\"version\\\":\\\"$v\\\"\" '$h/.runtime/Workflowice/sync/data/app/android.json' \
  && grep -q \"\$(sha256sum builds/android/Workflowice_${v}_arm64.apk | cut -d' ' -f1)\" '$h/.runtime/Workflowice/sync/data/app/android.json' \
  && [[ ! -e '$h/.runtime/Workflowice/sync/data/app/.incoming.apk' ]] && grep -qx user@fake '$f/tools/android-publish-host'"
check "android publish without a built APK — build hint" bash -c "cd '$d' && rm -f builds/android/*.apk && WORKFLOWICE_TOOLS_DIR='$f/tools2' ./Workflowice.sh android publish user@fake 2>&1 | grep -q 'build android'"
check "server publish-apk with a foreign file name — error" bash -c "cd '$d' && touch x.apk && WORKFLOWICE_SYNC_DIR='$h/.runtime/Workflowice/sync' ./Workflowice.sh server publish-apk x.apk 2>&1 | grep -q 'Workflowice_<version>_arm64.apk'"
# The server backup skips the published APK (tens of MB in every backup; it can be published again).
r="$h/.runtime/Workflowice/sync"; touch "$r/compose.yaml"; echo "WFS_BACKUP_KEY=test-key-not-real" > "$r/.env"; echo db > "$r/data/sync.db"; mkdir -p "$r/tls"
printf '#!/bin/bash\necho false\n' > "$f/docker"; chmod +x "$f/docker"
check "server backup keeps the database but not the phone APK" bash -c "cd '$d' && PATH='$f':\$PATH WORKFLOWICE_SYNC_DIR='$r' ./Workflowice.sh server backup '$h/bk' >/dev/null 2>&1 \
  && l=\$(openssl enc -d -aes-256-cbc -pbkdf2 -iter 600000 -pass pass:test-key-not-real -in '$h'/bk/*.wfsb | tar -tzf -) \
  && grep -q 'data/sync.db' <<<\"\$l\" && ! grep -q 'data/app' <<<\"\$l\""
# Client address for rate limiting: the server trusts X-Real-IP only behind a reverse proxy (WFS_TRUST_PROXY).
compose_for() {  # $1 — .env contents; prints the generated compose.yaml
  local rt rc=0; rt="$(mktemp -d)"; printf '%s\n' "$1" > "$rt/.env"
  bash -c "ROOT='$d'; version() { echo 9.9.9; }; say() { :; }; die() { exit 1; }; WORKFLOWICE_SYNC_DIR='$rt'; source '$d/scripts/sync-server.sh'; sync_write_compose" && cat "$rt/compose.yaml" || rc=1
  rm -rf "$rt"; return "$rc"
}
check "server: behind a reverse proxy its address header is trusted, no port is published, WFS_TRUST_PROXY narrows it" bash -c "$(declare -f compose_for); d='$d'; c=\$(compose_for WFS_MODE=proxy) && grep -qxF '      WFS_TRUST_PROXY: \${WFS_TRUST_PROXY:-1}' <<<\"\$c\" && ! grep -q 'ports:' <<<\"\$c\""
check "server: with its own CA (open port) address headers are not trusted" bash -c "$(declare -f compose_for); d='$d'; c=\$(compose_for WFS_MODE=own) && ! grep -q WFS_TRUST_PROXY <<<\"\$c\""
check "server: proxy on another machine — trust only the proxy IP from .env, none without it" bash -c "$(declare -f compose_for); d='$d'; c=\$(compose_for WFS_MODE=external) && grep -qF 'WFS_TRUST_PROXY: \${WFS_TRUST_PROXY:-}' <<<\"\$c\""
check "server: the direct path is off unless .env turns it on, and no UDP port is published then" bash -c "$(declare -f compose_for); d='$d'; c=\$(compose_for WFS_MODE=own) && grep -qxF '      WFS_DIRECT: \${WFS_DIRECT:-off}' <<<\"\$c\" && ! grep -q '/udp' <<<\"\$c\""
check "server: a fixed direct-path port is published as UDP in every mode" bash -c "$(declare -f compose_for); d='$d'; for m in own external proxy; do c=\$(compose_for \"WFS_MODE=\$m
WFS_DIRECT_PORT=7843\") && grep -qxF '      - \"7843:7843/udp\"' <<<\"\$c\" || exit 1; done"
check "server: a direct-path port that is not a number is not published" bash -c "$(declare -f compose_for); d='$d'; c=\$(compose_for 'WFS_MODE=own
WFS_DIRECT_PORT=7843:1/tcp') && ! grep -q '/udp' <<<\"\$c\" && c=\$(compose_for 'WFS_MODE=own
WFS_DIRECT_PORT=99999') && ! grep -q '/udp' <<<\"\$c\""
check "server: an unknown mode never becomes another one" bash -c "$(declare -f compose_for); d='$d'; ! compose_for WFS_MODE=something-else && ! compose_for WFS_MODE="
check "server: without labels and a network in .env the compose file has neither" bash -c "$(declare -f compose_for); d='$d'; c=\$(compose_for WFS_MODE=proxy) && ! grep -qE 'labels:|networks:' <<<\"\$c\""
# shellcheck disable=SC2016  # literal text: a label with every character that YAML or compose would change
printf '%s\n' WFS_MODE=proxy WFS_DOMAIN=sync.example.com WFS_PROXY_NETWORK=web \
  'WFS_LABEL_1=proxy.rule=Host(`sync.example.com`) || Path("/a&b|c")' "WFS_LABEL_2='proxy.price=\$5 = ok'" WFS_LABEL_3=proxy.port=8080 > "$h/proxy.env"
check "server: labels and the external network from .env reach the compose file unchanged" bash -c "$(declare -f compose_for); d='$d'; compose_for \"\$(cat '$h/proxy.env')\" > '$h/proxy.yaml' && python3 - '$h/proxy.yaml' <<'PY'
import sys
try: import yaml
except ImportError: sys.exit(0)
c = yaml.safe_load(open(sys.argv[1], encoding='utf-8')); sv = c['services']['sync']
assert c['networks'] == {'proxy': {'external': True, 'name': 'web'}} and sv['networks'] == ['proxy'], c
want = ['proxy.rule=Host(\x60sync.example.com\x60) || Path(\x22/a&b|c\x22)', 'proxy.price=\x245 = ok', 'proxy.port=8080']
assert [l.replace('\x24\x24', '\x24') for l in sv['labels']] == want, sv['labels']
PY"
check "server: sync_set_env keeps special characters of a value" bash -c "ROOT='$d'; mkdir -p '$h/se'; WORKFLOWICE_SYNC_DIR='$h/se'; source '$d/scripts/sync-server.sh'; printf 'A=1\nB=2\n' > '$h/se/.env'
  sync_set_env A 'x=\`y\` || a&b\\\\n'; [[ \$(sync_env A) == 'x=\`y\` || a&b\\\\n' && \$(sync_env B) == 2 && \$(stat -c %a '$h/se/.env') == 600 ]]"
# redeploy against a fake docker that records its calls: what the running container would see.
# shellcheck disable=SC2016  # variables of the fake docker, not of this script
printf '#!/bin/bash\necho "$*" >> "$DOCKER_LOG"\ncase "$1 $2" in "network inspect") [[ "$3" == web ]]; exit;; esac\ncase "$1" in inspect) echo healthy;; esac\nexit 0\n' > "$f/docker"
srv() { (cd "$d" && DOCKER_LOG="$h/docker.log" PATH="$f:$PATH" WORKFLOWICE_SYNC_DIR="$r" ./Workflowice.sh server "$@"); }
srv_env() { printf '%s\n' "$@" WFS_DOMAIN=sync.example.com WFS_BACKUP_KEY=test-key-not-real > "$r/.env"; printf 'services: {}\n' > "$r/compose.yaml"; rm -f "$h/docker.log" "$r"/backups/*; cp "$r/.env" "$h/env.before"; }
untouched() { cmp -s "$r/.env" "$h/env.before" && [[ "$(cat "$r/compose.yaml")" == 'services: {}' ]] && ! ls "$r"/backups/*.wfsb >/dev/null 2>&1 && ! grep -qE '^(build|compose --progress|rm|stop)' "$h/docker.log"; }
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -keyout "$h/ca.key" -subj /CN=t -days 1 -out "$h/ca.crt" 2>/dev/null; cp "$h/ca.crt" "$r/tls/root.crt"
refuses() { local out; out="$(srv redeploy 2>&1)" && return 1; grep -q "$1" <<<"$out" && grep -q 'Nothing was changed' <<<"$out" && untouched; }
srv_env WFS_MODE=retired-mode
check "server redeploy with a mode this version does not know — refusal with instructions, nothing touched" refuses 'WFS_MODE=retired-mode.*WFS_LABEL_1'
check "server update with such a mode refuses before git pull" bash -c "$(declare -f srv); d='$d' h='$h' f='$f' r='$r'; ! srv update > '$h/out' 2>&1 && grep -q 'WFS_MODE=retired-mode' '$h/out' && ! grep -q 'git pull' '$h/out'"
check "server deploy over such a deployment also refuses" bash -c "$(declare -f srv); d='$d' h='$h' f='$f' r='$r'; ! srv deploy --yes > '$h/out' 2>&1 && grep -q 'WFS_MODE=retired-mode' '$h/out' && cmp -s '$r/.env' '$h/env.before'"
srv_env WFS_MODE=proxy WFS_PROXY_NETWORK=missing
check "server redeploy with a missing proxy network — refusal, nothing touched" refuses '"missing"'
srv_env WFS_MODE=proxy WFS_LABEL_1=no-equals-sign
check "server redeploy with a malformed label — refusal, nothing touched" refuses 'Bad label'
srv_env WFS_MODE=proxy; rm -f "$r/tls/root.crt"
check "server redeploy behind a proxy without its CA root — refusal, nothing touched" refuses 'root.crt'
cp "$h/ca.crt" "$r/tls/root.crt"
srv_env WFS_MODE=proxy WFS_PROXY_NETWORK=web WFS_LABEL_1=proxy.host=sync.example.com
check "server redeploy behind a proxy works and leaves .env unchanged (no quota is added to an existing server)" bash -c "$(declare -f srv); d='$d' h='$h' f='$f' r='$r'; srv redeploy >/dev/null 2>&1 \
  && grep -q 'proxy.host=sync.example.com' '$r/compose.yaml' && grep -qF 'WFS_QUOTA_MB:-0' '$r/compose.yaml' && cmp -s '$r/.env' '$h/env.before'"
srv_env WFS_MODE=own; rm -f "$r/tls/root.crt"
check "server proxy on without the proxy's CA root — refusal, .env unchanged" bash -c "$(declare -f srv); d='$d' h='$h' f='$f' r='$r'; ! srv proxy on > '$h/out' 2>&1 && grep -q -- '--proxy-ca' '$h/out' && cmp -s '$r/.env' '$h/env.before'"
check "server proxy on saves the proxy's settings to .env and joins its network" bash -c "$(declare -f srv); d='$d' h='$h' f='$f' r='$r'; srv proxy on --proxy-ca '$h/ca.crt' --proxy-network web --label a.b=1 --label a.c=2 >/dev/null 2>&1; \
  grep -qx WFS_MODE=proxy '$r/.env' && grep -qx WFS_PROXY_NETWORK=web '$r/.env' && grep -qx WFS_LABEL_2=a.c=2 '$r/.env' && grep -qx WFS_PUBLIC_PORT=443 '$r/.env' && grep -q 'name: \"web\"' '$r/compose.yaml' && cmp -s '$r/tls/root.crt' '$h/ca.crt'"
# A new deployment gets a storage quota; deploying again over kept data does not change what was there.
rm -rf "$h/new"
check "a new server deployment gets the default quota" bash -c "$(declare -f srv); d='$d' h='$h' f='$f' r='$h/new'; srv deploy --yes --domain sync.example.com --address 192.0.2.10 --proxy on --proxy-ca '$h/ca.crt' >/dev/null 2>&1; grep -qx WFS_QUOTA_MB=10240 '$h/new/.env' && grep -q 'mem_limit:' '$h/new/compose.yaml'"
sed -i '/^WFS_QUOTA_MB=/d' "$h/new/.env"
# shellcheck disable=SC2016
sed -i 's/^case "$1" in inspect) echo healthy/case "$1" in inspect) [[ "$*" == *Running* ]] \&\& echo false || echo healthy/' "$f/docker"
check "deploying again over an unlimited deployment keeps it unlimited, in the same mode" bash -c "$(declare -f srv); d='$d' h='$h' f='$f' r='$h/new'; srv deploy --yes --address 192.0.2.10 >/dev/null 2>&1; ! grep -q WFS_QUOTA_MB= '$h/new/.env' && grep -qx WFS_MODE=proxy '$h/new/.env' && grep -qx WFS_DOMAIN=sync.example.com '$h/new/.env'"
rm -rf "$d" "$h" "$f"
check "android build of an unknown kind — error" bash -c "'$ROOT/Workflowice.sh' android build nope 2>&1 | grep -q 'release or debug'"
check "android type check without tools — skipped with a hint, not an error" bash -c "o=\$(ROOT='$ROOT'; TOOLS_DIR=/nonexistent; say() { echo \"\$*\"; }; source '$ROOT/scripts/android.sh'; android_type_check) && grep -q 'skipped.*android setup' <<<\"\$o\""
check "unknown server command — error" bash -c "! '$ROOT/Workflowice.sh' server nope >/dev/null 2>&1"
check "check-structure without the tool — clear message and error" bash -c "e=\$(mktemp -d); WORKFLOWICE_TOOLS_DIR=\$e '$ROOT/Workflowice.sh' check-structure 2>&1 | grep -q 'Run: ./Workflowice.sh setup'; r=\$?; rm -rf \$e; exit \$r"

d="$(sandbox)"
check "check-version passes when versions match" bash -c "cd '$d' && ./Workflowice.sh check-version 2>/dev/null"
echo "9.9.9" > "$d/VERSION"
check "check-version fails when versions differ" bash -c "cd '$d' && ! ./Workflowice.sh check-version 2>/dev/null"
check "sync-version propagates the version to package.json and Cargo.toml" bash -c "cd '$d' && ./Workflowice.sh sync-version 2>/dev/null && ./Workflowice.sh check-version 2>/dev/null"
check "sync-version updates the sync server version (Cargo.toml and Cargo.lock)" bash -c "cd '$d' && grep -q '^version = \"9.9.9\"' server/Cargo.toml && grep -A1 '^name = \"workflowice-sync\"' server/Cargo.lock | grep -q '\"9.9.9\"'"
check "sync-version updates the version badge in README" bash -c "cd '$d' && grep -q 'badge/version-9\.9\.9-' README.md"
check "sync-version also updates the app version in Cargo.lock" bash -c "cd '$d' && grep -A1 '^name = \"workflowice\"' src-tauri/Cargo.lock | grep -q '\"9.9.9\"' && grep -A1 '^name = \"workflowice-sync\"' src-tauri/Cargo.lock | grep -q '\"9.9.9\"'"
check "check-version notices a stale lock file and a stale README badge" bash -c "cd '$d' && cp README.md r && cp src-tauri/Cargo.lock l \
  && sed -i 's/badge\/version-9\.9\.9-/badge\/version-9.9.8-/' README.md && ./Workflowice.sh check-version 2>&1 | grep -q 'README.md' && cp r README.md \
  && sed -i '/^name = \"workflowice-sync\"/{n;s/9\.9\.9/9.9.8/}' src-tauri/Cargo.lock && ./Workflowice.sh check-version 2>&1 | grep -q 'workflowice-sync' && cp l src-tauri/Cargo.lock"
check "check-docs fails without a CHANGELOG section for the current version" bash -c "cd '$d' && ! ./Workflowice.sh check-docs 2>/dev/null"
echo "bad" > "$d/VERSION"
check "sync-version rejects non-semver" bash -c "cd '$d' && ! ./Workflowice.sh sync-version 2>/dev/null"
check "sync-version updates the embedded server's entry in the app's Cargo.lock" bash -c "cd '$d' && grep -A1 '^name = \"workflowice-sync\"' src-tauri/Cargo.lock | grep -q '\"9.9.9\"'"
rm -rf "$d"

d="$(sandbox)"
IFS=. read -r _ma _mi _pa < "$d/VERSION"; next="$_ma.$_mi.$((_pa + 1))"
check "release patch bumps the version and adds a CHANGELOG section" bash -c "cd '$d' && ./Workflowice.sh release patch 2>/dev/null && [[ \$(cat VERSION) == $next ]] && grep -q '^## \[$next\]' CHANGELOG.md && ./Workflowice.sh check-version 2>/dev/null"
check "the new CHANGELOG section is in English" bash -c "cd '$d' && s=\$(sed -n '/^## \[$next\]/,/^## \[0*$_ma\.$_mi\.$_pa\]/p' CHANGELOG.md) && grep -q '^### Changed' <<<\"\$s\" && ! LC_ALL=C.UTF-8 grep -q '[а-яїієґ]' <<<\"\$s\""
mkdir -p "$d/src/pages" && touch "$d/src/pages/Chat.tsx"
check "check-docs fails if a page has no guide" bash -c "cd '$d' && ! ./Workflowice.sh check-docs 2>/dev/null"
rm -rf "$d"

d="$(sandbox)"; mkdir -p "$d/docs/img"; touch "$d/docs/img/there.png"; rm "$d"/{CONTRIBUTING,SECURITY}.md
# shellcheck disable=SC2016  # Markdown code marks
printf '%s\n' '![x](docs/img/missing-md.png) ![x](docs/img/there.png) [y](docs/missing-page.md#part) [z](https://example.com/a.png)' \
  '<td><img src="docs/img/missing-html.png" alt="x"></td> <img alt="x" src="docs/img/there.png">' '`![code](docs/img/in-code.png)`' '```' '![code](docs/img/in-code.png)' '```' > "$d/README.md"
check "check-docs reports missing files from Markdown images and links and from <img src>, and only them" bash -c "cd '$d' && o=\$(./Workflowice.sh check-docs 2>&1); \
  grep -q 'missing-md.png' <<<\"\$o\" && grep -q 'missing-page.md' <<<\"\$o\" && grep -q 'missing-html.png' <<<\"\$o\" && ! grep -qE 'there.png|example.com|in-code' <<<\"\$o\""
rm -rf "$d"

# setup on a machine that already has everything (as in CI): must exit with 0. Tools and system commands are fakes.
d="$(sandbox)"; rm -f "$d/package.json"; t="$(mktemp -d)"; fb="$(mktemp -d)"
mkdir -p "$t/node/bin" "$t/bin"
printf '#!/bin/sh\necho v%s\n' "$(sed -n 's/^NODE_VERSION="\(.*\)"/\1/p' "$ROOT/Workflowice.sh")" > "$t/node/bin/node"
printf '#!/bin/sh\necho %s\n' "$(sed -n 's/^GITLEAKS_VERSION="\(.*\)"/\1/p' "$ROOT/Workflowice.sh")" > "$t/bin/gitleaks"
for c in cargo rustc dpkg; do printf '#!/bin/sh\necho fake\n' > "$fb/$c"; done
linter="$(sed -n 's/^STRUCTURE_LINTER="\(.*\)"/\1/p' "$ROOT/Workflowice.sh")"
mkdir -p "$t/$linter/bin"
printf '#!/bin/sh\necho %s\n' "$(sed -n 's/^STRUCTURE_LINTER_VERSION="\(.*\)"/\1/p' "$ROOT/Workflowice.sh")" > "$t/$linter/bin/$linter"
chmod +x "$t/node/bin/node" "$t/bin/gitleaks" "$t/$linter/bin/$linter" "$fb"/*
check "setup exits with 0 when everything is already installed" bash -c "cd '$d' && PATH='$fb':\$PATH WORKFLOWICE_TOOLS_DIR='$t' ./Workflowice.sh setup >/dev/null 2>&1"
rm -rf "$d" "$t" "$fb"

# CI workflows are valid YAML (e.g. a colon in a step name breaks the file, and GitHub then silently doesn't run it).
if python3 -c "import yaml" 2>/dev/null; then
  for wf in "$ROOT"/.github/workflows/*.yml; do
    check "$(basename "$wf") — valid YAML" python3 -c "import yaml,sys; yaml.safe_load(open(sys.argv[1], encoding='utf-8'))" "$wf"
  done
else
  echo "  - skipped workflow YAML check: python3-yaml is missing"
fi

# Third-party notices go into the packages, so every bundled font must have one.
# shellcheck disable=SC2013  # package names have no spaces
fonts_noticed() { local f; for f in $(grep -o '@fontsource/[a-z0-9-]*' "$ROOT/package.json"); do grep -qF "| \`$f\` |" "$ROOT/docs/licenses.md" || return 1; done; }
check "docs/licenses.md covers every bundled font" fonts_noticed
check "the packages include the license and the third-party notices" bash -c "python3 -c 'import json,sys; r = json.load(open(sys.argv[1]))[\"bundle\"][\"resources\"]; sys.exit(not {\"../LICENSE\", \"../THIRD-PARTY-NOTICES.txt\"} <= set(r))' '$ROOT/src-tauri/tauri.conf.json' && grep -q 'cp THIRD-PARTY-NOTICES.txt' '$ROOT/Workflowice.sh' && grep -q 'COPY THIRD-PARTY-NOTICES.txt' '$ROOT/server/Dockerfile'"
check "GitHub Actions are pinned to full commits" bash -c "! grep -hE 'uses: ' '$ROOT'/.github/workflows/*.yml | grep -vE '@[0-9a-f]{40} # v[0-9]'"
# The images come from public registries: a tag can be moved to other contents, a digest cannot.
check "container images are pinned by digest" bash -c "cd '$ROOT' && grep -q '^PACKAGE_TEST_IMAGE=.*@sha256:[0-9a-f]\{64\}\"' Workflowice.sh \
  && ! grep -h '^FROM ' server/Dockerfile | grep -v '@sha256:[0-9a-f]\{64\}' && ! grep -h 'image: \"' .github/workflows/*.yml | grep -v '@sha256:[0-9a-f]\{64\}\"' \
  && ! grep -hE '^[A-Z]+=\"docker.io/' tests/*.sh | grep -v '@sha256:[0-9a-f]\{64\}\"'"
check "the Gradle distribution is pinned by checksum" grep -qE '^distributionSha256Sum=[0-9a-f]{64}$' "$ROOT/src-tauri/gen/android/gradle/wrapper/gradle-wrapper.properties"
license_ok() { node --input-type=module -e 'const { licenseProblem } = await import(process.argv[1]); process.exit(licenseProblem(process.argv[2]) ? 1 : 0)' "$ROOT/scripts/notices/policy.mjs" "$1"; }
for l in "MIT" "MIT OR GPL-2.0-only" "(MIT OR Apache-2.0) AND Unicode-3.0" "Apache-2.0 WITH LLVM-exception"; do
  check "license check accepts $l" license_ok "$l"
done
for l in "GPL-2.0-only" "MIT AND GPL-2.0-only" "MIT AND (GPL-2.0-only OR EPL-2.0)" "Apache-2.0 WITH Unknown-exception" "LicenseRef-x" "MIT AND" ""; do
  check "license check rejects \"$l\"" bash -c "$(declare -f license_ok); ROOT='$ROOT'; ! license_ok '$l'"
done
# The AppImage needs the copyright files of the system libraries in it.
if [[ -f /var/lib/dpkg/info/libc6:amd64.list ]]; then
  check "the packages of the AppImage's system libraries are found by file name" bash -c "$(sed -n '/^appimage_packages() {/,/^}/p' "$ROOT/Workflowice.sh"); e=\$(mktemp -d); mkdir -p \$e/usr/lib/sub; touch \$e/usr/lib/sub/libc.so.6 \$e/usr/lib/libnot-a-real-one.so.1; [[ \$(appimage_packages \$e) == libc6 ]]; r=\$?; rm -rf \$e; exit \$r"
fi
# tidy-builds: old builds lying directly in builds/ are sorted into per-platform dirs, each keeping the 3 newest versions.
d="$(sandbox)"
mkdir -p "$d/builds"
for v in 0.9.0 0.10.0 0.10.1 0.11.0; do
  touch "$d/builds/Workflowice_${v}_amd64.deb" "$d/builds/Workflowice-${v}-1.x86_64.rpm" "$d/builds/Workflowice_${v}_x64_portable.zip"
done
touch "$d/builds/Workflowice-README-0.11.0.pdf" "$d/builds/notes.txt"
check "tidy-builds sorts builds into per-platform directories" bash -c "cd '$d' && ./Workflowice.sh tidy-builds >/dev/null 2>&1 && [[ -f builds/linux-x86_64/Workflowice_0.11.0_amd64.deb && -f builds/windows-x86_64/Workflowice_0.11.0_x64_portable.zip && -f builds/docs/Workflowice-README-0.11.0.pdf ]]"
check "tidy-builds keeps the 3 newest versions (0.10.0 < 0.10.1 < 0.11.0, not alphabetical)" bash -c "cd '$d' && [[ ! -e builds/linux-x86_64/Workflowice_0.9.0_amd64.deb && ! -e builds/linux-x86_64/Workflowice-0.9.0-1.x86_64.rpm && -f builds/linux-x86_64/Workflowice_0.10.0_amd64.deb && \$(ls builds/linux-x86_64 | wc -l) == 6 && \$(ls builds/windows-x86_64 | wc -l) == 3 ]]"
mkdir -p "$d/builds/linux-x86_64" && echo x > "$d/builds/linux-x86_64/workflowice-signing-cert.pem"
check "tidy-builds does not fail on a file without a version in its name and leaves it alone" bash -c "cd '$d' && ./Workflowice.sh tidy-builds >/dev/null 2>&1 && [[ -f builds/linux-x86_64/workflowice-signing-cert.pem ]]"
check "tidy-builds leaves foreign files in builds/ alone" bash -c "[[ -f '$d/builds/notes.txt' ]]"
rm -rf "$d"

check "version reads VERSION from a subdirectory too" bash -c "ROOT='$ROOT'; $(sed -n '/^version()/p' "$ROOT/Workflowice.sh"); cd /; [[ \$(version) == \$(tr -d '[:space:]' < '$ROOT/VERSION') ]]"

f="$(mktemp -d)"
printf '#!/bin/sh\n[ -f rust-toolchain.toml ] && echo "rustc 1.99.0" || { echo "error: no default toolchain" >&2; exit 1; }\n' > "$f/rustc"; chmod +x "$f/rustc"
check "rust_version takes the version from rust-toolchain.toml in the root" bash -c "PATH='$f':\$PATH; ROOT='$ROOT'; $(sed -n '/^rust_version()/p' "$ROOT/Workflowice.sh"); [[ \$(rust_version) == 'rustc 1.99.0' ]]"
rm -rf "$f"
# tauri-cli calls "rustc -vV" from the root and fails if no version is set there (on a machine without "rustup default").
check "rust-toolchain.toml is in the project root, not in src-tauri" bash -c "[[ -f '$ROOT/rust-toolchain.toml' && ! -e '$ROOT/src-tauri/rust-toolchain.toml' ]]"

# .deb package script: an older version is not installed over a newer one, other dpkg scenarios pass.
if command -v dpkg >/dev/null; then
  pre="$ROOT/src-tauri/packaging/deb/preinst"
  check "preinst: fresh install passes" "$pre" install
  check "preinst: upgrade to a newer version passes" "$pre" upgrade 0.18.1 0.19.0
  check "preinst: reinstalling the same version passes" "$pre" upgrade 0.19.0 0.19.0
  check "preinst: 0.10.0 is newer than 0.9.9 (not a string comparison)" "$pre" upgrade 0.9.9 0.10.0
  check "preinst: older over newer — refusal with explanation" bash -c "'$pre' upgrade 0.20.0 0.19.0 2>&1 | grep -q 'refusing to downgrade'"
  check "preinst: refusal has an error exit code" bash -c "! '$pre' upgrade 0.20.0 0.19.0 2>/dev/null"
  check "preinst: deliberate downgrade via WORKFLOWICE_ALLOW_DOWNGRADE=1" env WORKFLOWICE_ALLOW_DOWNGRADE=1 "$pre" upgrade 0.20.0 0.19.0
  check "preinst: rollback of a failed upgrade passes" "$pre" abort-upgrade 0.20.0
fi

# .rpm package script: dnf5 itself installs an older version over a newer one, so %pre checks it.
# rpm is faked: it "reports" the installed version (FAKE_INSTALLED; empty — not installed).
rpre="$(mktemp -d)"
sed 's/^THIS=".*"/THIS="0.19.0"/' "$ROOT/src-tauri/packaging/rpm/pre" > "$rpre/pre"
cat > "$rpre/rpm" <<'SH'
#!/bin/sh
if [ -n "$FAKE_INSTALLED" ]; then echo "$FAKE_INSTALLED"; else echo "package workflowice is not installed"; exit 1; fi
SH
chmod +x "$rpre/pre" "$rpre/rpm"
run_pre() { env PATH="$rpre:$PATH" FAKE_INSTALLED="$1" sh "$rpre/pre"; }
check "rpm pre: fresh install passes" run_pre ""
check "rpm pre: upgrade to a newer version passes" run_pre 0.18.1
check "rpm pre: reinstalling the same version passes" run_pre 0.19.0
check "rpm pre: 0.19.0 is newer than 0.9.9 (not a string comparison)" run_pre 0.9.9
check "rpm pre: older over newer — refusal with explanation" bash -c "env PATH='$rpre:$PATH' FAKE_INSTALLED=0.20.0 sh '$rpre/pre' 2>&1 | grep -q 'refusing to downgrade'"
check "rpm pre: refusal has an error exit code" bash -c "! env PATH='$rpre:$PATH' FAKE_INSTALLED=0.20.0 sh '$rpre/pre' 2>/dev/null"
check "rpm pre: deliberate downgrade via WORKFLOWICE_ALLOW_DOWNGRADE=1" env WORKFLOWICE_ALLOW_DOWNGRADE=1 PATH="$rpre:$PATH" FAKE_INSTALLED=0.20.0 sh "$rpre/pre"
check "rpm pre: the package version is set by sync-version" grep -q "^THIS=\"$(cat "$ROOT/VERSION")\"" "$ROOT/src-tauri/packaging/rpm/pre"
rm -rf "$rpre"

# Windows VM tooling is optional: without scripts/winvm.sh everything else works and its commands say what to do instead.
d="$(sandbox)"
for c in "winvm" "build windows" "package-test windows"; do
  check "without the Windows VM tooling \"$c\" explains where Windows packages come from" bash -c "cd '$d' && mkdir -p node_modules && ! PATH=\"\$PATH:/usr/bin\" ./Workflowice.sh $c >out.log 2>&1 && grep -q 'Git Bash' out.log"
done
check "without the Windows VM tooling help does not list winvm" bash -c "cd '$d' && ! ./Workflowice.sh help | grep -q winvm"
rm -rf "$d"
# shellcheck disable=SC1091  # a local file, not in the repository
if [[ -f "$ROOT/scripts/winvm/tests.sh" ]]; then source "$ROOT/scripts/winvm/tests.sh"; fi

# Icons from the logo: any logo yields the full set of correct sizes, nothing outside their own directories.
# The test logo mimics the real one: black under transparent pixels, noise with alpha 1/255 across the canvas.
if python3 -c "import PIL" 2>/dev/null; then
ic="$(mktemp -d)"; mkdir -p "$ic/scripts" "$ic/src-tauri/icons" "$ic/assets"
cp "$ROOT/scripts/app-icons.py" "$ic/scripts/"
python3 -c "from PIL import Image, ImageDraw; im=Image.new('RGBA',(600,300),(0,0,0,0)); ImageDraw.Draw(im).rectangle((100,120,500,180),fill=(80,90,250,254)); [im.putpixel(p,(0,0,0,1)) for p in ((3,3),(596,296))]; im.save('$ic/assets/logo.png')"
check "app-icons makes all icons from the logo" bash -c "python3 '$ic/scripts/app-icons.py' >/dev/null && ls '$ic/src-tauri/icons' | wc -l | grep -qx 18 && test -f '$ic/docs/img/logo.png' && test -f '$ic/src/assets/logo.png'"
check "app-icons: sizes are square, .ico from 16 to 256" python3 -c "
from PIL import Image; d='$ic/src-tauri/icons/'
assert Image.open(d+'32x32.png').size == (32, 32) and Image.open(d+'icon.png').size == (512, 512) and Image.open(d+'tray.png').size == (64, 64)
assert {16, 32, 48, 256} <= {s[0] for s in Image.open(d+'icon.ico').info['sizes']}
assert Image.open(d+'icon.png').getpixel((0, 0))[3] == 0, 'corners are transparent'"
check "app-icons: logo without backing, full width, noise does not widen the crop" python3 -c "
from PIL import Image; d='$ic/src-tauri/icons/'
for name in ('icon.png', 'tray.png', '32x32.png'):
    im = Image.open(d+name); w, h = im.size; a = im.getchannel('A')
    assert a.getpixel((w // 2, 1)) == 0 and a.getpixel((w // 2, h - 2)) == 0, f'{name}: transparent above and below the logo'
    vis = a.point(lambda v: 255 if v > 128 else 0).getbbox()
    assert vis[2] - vis[0] >= w * 0.9, f'{name}: logo takes {vis[2] - vis[0]} of {w} px'
ui = Image.open('$ic/src/assets/logo.png'); assert ui.width > ui.height * 5, 'UI logo is wide, cropped to the visible area'"
check "app-icons without a logo — error with explanation" bash -c "! python3 '$ic/scripts/app-icons.py' '$ic/missing.png' 2>/dev/null"
else
  echo "  - skipped app-icons checks: python3-pil is missing"
fi
check "tauri.conf.json lists only icons present in the repository" python3 -c "
import json, os; c=json.load(open('$ROOT/src-tauri/tauri.conf.json'))
assert all(os.path.isfile('$ROOT/src-tauri/' + p) for p in c['bundle']['icon'])"
[[ -z "${ic:-}" ]] || rm -rf "$ic"  # unset when the app-icons checks were skipped

# Git hooks: pre-push runs the secret scan and stops the push when it finds something. gitleaks is faked: it fails if
# the repository has a file named "leak".
hk="$(mktemp -d)"; mkdir -p "$hk/tools/bin" "$hk/repo"
printf '#!/bin/sh\n[ ! -e leak ]\n' > "$hk/tools/bin/gitleaks"; chmod +x "$hk/tools/bin/gitleaks"
( cd "$hk/repo" && git init -q && git config user.name t && git config user.email t@example.invalid && git commit -q --allow-empty -m "feat: change" ) >/dev/null 2>&1
push_hook() { (cd "$hk/repo" && printf 'refs/heads/m %s refs/heads/m %s\n' "$(git rev-parse HEAD)" 0000000000000000000000000000000000000000 \
  | WORKFLOWICE_TOOLS_DIR="$hk/tools" bash "$ROOT/.githooks/pre-push" >/dev/null 2>&1); }
check "pre-push lets a clean history through" push_hook
touch "$hk/repo/leak"
check "pre-push stops a push when the secret scan finds something" bash -c "$(declare -f push_hook); hk='$hk' ROOT='$ROOT'; ! push_hook"
rm -rf "$hk"
# Passwords and keys only via environment variables or files: process arguments are visible to everyone in ps.
check "no openssl/keytool call in the scripts gets a password as an argument" bash -c "cd '$ROOT' && ! grep -nE -- '-pass[ \"]+\"?pass:|-pass[a-z]* \"?pass:|-(store|key)pass \"\\\$' Workflowice.sh scripts/*.sh"
# Under sudo the server commands refuse without creating anything (unshare -r is an unprivileged "root", for the test only).
if unshare -r true 2>/dev/null; then
  check "server under sudo — refusal with advice, runtime dir not created" bash -c "e=\$(mktemp -d); out=\$(unshare -r env SUDO_USER=someone WORKFLOWICE_SYNC_DIR=\$e/sync '$ROOT/Workflowice.sh' server status 2>&1); grep -q 'without sudo' <<<\"\$out\"; r=\$?; [[ ! -e \$e/sync ]] || r=1; rm -rf \$e; exit \$r"
else
  echo "  – unshare -r is unavailable — skipped the sudo refusal check"
fi
check "CA root zone: .lan and nested names give the zone, a public two-label name gives only itself" bash -c "ROOT='$ROOT'; die() { exit 1; }; source '$ROOT/scripts/sync-server.sh'; [[ \$(sync_zone nas.lan) == lan && \$(sync_zone sync.internal) == internal && \$(sync_zone wf.home.lan) == home.lan && \$(sync_zone myhost.com) == myhost.com && \$(sync_zone a.b.example.org) == b.example.org && \$(sync_zone single) == single ]]"

# Shell scripts have no shellcheck findings. If it is missing — skip with a message, tests do not fail.
sc="$(command -v shellcheck || true)"
[[ -z "$sc" && -x "$HOME/.local/bin/shellcheck" ]] && sc="$HOME/.local/bin/shellcheck"
if [[ -n "$sc" ]]; then
  check "shellcheck: no findings in *.sh scripts" bash -c "cd '$ROOT' && git ls-files -z --cached --others --exclude-standard '*.sh' | xargs -0 -r '$sc' -f gcc"
else
  echo "  – shellcheck is not installed — skipped the script check (https://www.shellcheck.net)"

fi

exit $fail
