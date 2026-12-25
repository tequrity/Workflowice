#!/usr/bin/env bash
# Workflowice.sh — one script for the whole Workflowice lifecycle.
# No arguments — menu; with a command — for automation; `help` — list of commands.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT"

# ── Development tool versions (pinned) ───────────────────────────────────
# Checksums are kept here rather than taken from the download server, so a replaced file cannot vouch for itself.
NODE_VERSION="26.13.1"
NODE_SHA256="5c063e46bab0fbc1c17cc445d7ff129cbdcd0471be6ed83b6ab864f8143bc864"
GITLEAKS_VERSION="8.30.1"
GITLEAKS_SHA256="551f6fc83ea457d62a0d98237cbad105af8d557003051f41f3e7ca7b3f2470eb"
# ffmpeg for the demo video — only in the dev tools directory, not system-wide. BtbN/FFmpeg-Builds live in
# daily releases that get pruned over time, so the checksum is kept here rather than taken from their sums file.
FFMPEG_BUILD="autobuild-2026-12-03-12-48/ffmpeg-n8.1.4-linux64-gpl-8.1"
FFMPEG_SHA256="e832b4561680cc0980dbeac8f02c6dcdb5a1a5f97ae8f9ea689df280603bc826"
# Linter for the module structure (cycles etc.), a crate from crates.io.
STRUCTURE_LINTER="deslop-please"
STRUCTURE_LINTER_VERSION="0.2.0"
# Tools are installed into the user's home directory, without sudo and without system changes.
TOOLS_DIR="${WORKFLOWICE_TOOLS_DIR:-${XDG_DATA_HOME:-$HOME/.local/share}/Workflowice-dev}"
# rustup installed without touching the profile (or the profile not re-read yet) — cargo is still found.
[[ -d "${CARGO_HOME:-$HOME/.cargo}/bin" ]] && PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
APT_PACKAGES=(build-essential libssl-dev libwebkit2gtk-4.1-dev librsvg2-dev libayatana-appindicator3-dev)

# ── Output: colours only in a terminal and without NO_COLOR ─────────────
if [[ -t 2 && -z "${NO_COLOR:-}" ]]; then C_OK=$'\e[32m'; C_ERR=$'\e[31m'; C_DIM=$'\e[2m'; C_0=$'\e[0m'; else C_OK=""; C_ERR=""; C_DIM=""; C_0=""; fi
say()  { printf '%s==>%s %s\n' "$C_DIM" "$C_0" "$*" >&2; }
ok()   { printf '%s✓%s %s\n' "$C_OK" "$C_0" "$*" >&2; }
die()  { printf '%s✗ %s%s\n' "$C_ERR" "$*" "$C_0" >&2; exit 1; }

# Via $ROOT: version is also called from subdirectories (zip build), not only from the root.
version() { tr -d '[:space:]' < "$ROOT/VERSION"; }

# The Rust version is set by rust-toolchain.toml in the root (rustup looks for it in the current directory and
# above, so it applies everywhere in the project, including tauri-cli, which calls rustc from the root).
rust_version() { (cd "$ROOT" && rustc --version) 2>&1 | tail -1; }

use_tools() {
  export PATH="$TOOLS_DIR/node/bin:$TOOLS_DIR/bin:$PATH"
  command -v node >/dev/null || die "Node.js not found. Run first: ./Workflowice.sh setup"
}

# ── Commands ──────────────────────────────────────────────────────────────
cmd_help() {
  cat <<EOF
Workflowice $(version) — development and build script.

Usage: ./Workflowice.sh [command]

  setup                 install development tools into $TOOLS_DIR (no sudo),
                        check system packages, enable git hooks, install dependencies
  dev                   run the app with hot reload on test data
  test                  automated tests (Rust + UI + project checks)
  build [linux|windows|android]  build the package and portable version into builds/<platform>/ (android — phone APK)
                        (windows — on Windows itself, in Git Bash)
  tidy-builds           sort builds/ into per-platform directories and keep the 3 newest versions in each
  demo-video [promo|reel|story]  record a demo video on made-up data into builds/docs/ (no argument — ~2 min
                        walkthrough; promo — Ukrainian promo ~7 min 1920×1080, reel — English Reel 1080×1920 ~1 min,
                        story — Instagram story for vibe coders 1080×1920 ~30 s, Ukrainian and English)
  package-test [package.deb] [previous.deb]
                        test the package on a clean Debian 13 (podman): install, launch, upgrade
                        from the previous version keeping data, refusal to install an older version$(winvm_help)
  server <command>      sync server (Docker): deploy, update, status, check, invite, backup…;
                        full list — ./Workflowice.sh server help
  server-test           test server deployment from scratch in a clean Docker (docker:dind)
  peers-test            conversation sync and Flow of another computer between two containers (Docker)
  android <command>     Android: setup, build, key, key-backup, key-restore, test; full list — ./Workflowice.sh android help
  desktop <command>     desktop app updates via the sync server: key, publish; full list — ./Workflowice.sh desktop help
  release [patch|minor|major]
                        bump the version, add a section to CHANGELOG.md, build Linux
  sync-version          propagate the version from VERSION to the manifests, lock files, packaging files and the README.md badge
  app-icons [logo.png]  app icons (packages, window, tray, UI, README) from the logo; no argument —
                        assets/logo.png
  screenshots           take screenshots for README.md and guides (docs/img/, from the demo on made-up data)
  check-docs            check that the documentation matches the code
  scan-secrets [--staged]
                        scan for secrets (gitleaks) in the working tree or in staged changes
  check-structure [--update]
                        module cycles and similar problems in Rust and UI; --update — accept the existing ones
  check-licenses [--update]
                        check the licenses of all third-party components and that THIRD-PARTY-NOTICES.txt
                        is current; --update — regenerate it
  help                  this list

Example: ./Workflowice.sh setup && ./Workflowice.sh dev
EOF
}

cmd_setup() {
  local arch; arch="$(uname -m)"
  [[ "$arch" == "x86_64" ]] || die "Only x86_64 is supported, you have: $arch"
  mkdir -p "$TOOLS_DIR/bin"
  # A RETURN trap in bash persists after the function returns — so it removes itself (otherwise it would fire again
  # without the tmp variable and, with set -u, exit with code 1).
  local tmp; tmp="$(mktemp -d)"; trap 'rm -rf "${tmp:-}"; trap - RETURN' RETURN

  if [[ -x "$TOOLS_DIR/node/bin/node" && "$("$TOOLS_DIR/node/bin/node" --version)" == "v$NODE_VERSION" ]]; then
    ok "Node.js $NODE_VERSION already installed"
  else
    say "Downloading Node.js $NODE_VERSION…"
    local f="node-v$NODE_VERSION-linux-x64.tar.xz" base="https://nodejs.org/dist/v$NODE_VERSION"
    curl -fsSL -o "$tmp/$f" "$base/$f"
    echo "$NODE_SHA256  $tmp/$f" | sha256sum -c --quiet || die "Node.js checksum mismatch — the file is corrupted"
    rm -rf "$TOOLS_DIR/node" && mkdir -p "$TOOLS_DIR/node"
    tar -xJf "$tmp/$f" -C "$TOOLS_DIR/node" --strip-components=1
    ok "Node.js $NODE_VERSION → $TOOLS_DIR/node"
  fi

  if [[ -x "$TOOLS_DIR/bin/gitleaks" ]] && grep -q "$GITLEAKS_VERSION" < <("$TOOLS_DIR/bin/gitleaks" version 2>/dev/null); then
    ok "gitleaks $GITLEAKS_VERSION already installed"
  else
    say "Downloading gitleaks $GITLEAKS_VERSION…"
    local g="gitleaks_${GITLEAKS_VERSION}_linux_x64.tar.gz" gb="https://github.com/gitleaks/gitleaks/releases/download/v$GITLEAKS_VERSION"
    curl -fsSL -o "$tmp/$g" "$gb/$g"
    echo "$GITLEAKS_SHA256  $tmp/$g" | sha256sum -c --quiet || die "gitleaks checksum mismatch"
    tar -xzf "$tmp/$g" -C "$TOOLS_DIR/bin" gitleaks
    ok "gitleaks $GITLEAKS_VERSION → $TOOLS_DIR/bin"
  fi

  command -v cargo >/dev/null || die "Rust not found. Install it from https://rustup.rs and re-run setup"
  ok "Rust: $(rust_version)"

  local linter="$STRUCTURE_LINTER $STRUCTURE_LINTER_VERSION"
  if structure_linter_ready; then
    ok "$linter already installed"
  else
    say "Building $linter (a few minutes)…"
    cargo install "$STRUCTURE_LINTER" --version "$STRUCTURE_LINTER_VERSION" --locked --quiet --root "$TOOLS_DIR/$STRUCTURE_LINTER"
    ok "$linter → $TOOLS_DIR/$STRUCTURE_LINTER"
  fi

  local missing=()
  for p in "${APT_PACKAGES[@]}"; do dpkg -s "$p" >/dev/null 2>&1 || missing+=("$p"); done
  if ((${#missing[@]})); then
    printf '%s! Missing system packages: %s%s\n' "$C_ERR" "${missing[*]}" "$C_0" >&2
    printf '  Install them (requires the sudo password) and re-run setup:\n\n    sudo apt-get install -y %s\n\n' "${missing[*]}" >&2
  else
    ok "System packages for Tauri are present"
  fi

  # A hooks directory the user has set is kept.
  local hooks; hooks="$(git config core.hooksPath 2>/dev/null || true)"
  if [[ -n "$hooks" && "$hooks" != *.githooks ]]; then
    say "Git uses your own hooks directory, $hooks; call the hooks in .githooks from there"
  elif [[ -d .git ]]; then git config core.hooksPath .githooks && ok "Git hooks enabled (.githooks)"; fi

  use_tools
  if [[ -f package.json ]]; then
    say "Installing UI dependencies…"
    if [[ -f package-lock.json ]]; then npm ci --no-audit --no-fund; else npm install --no-audit --no-fund; fi
  fi
  ok "Done. Run: ./Workflowice.sh dev"
  ((${#missing[@]} == 0)) || exit 2
}

cmd_dev() {
  use_tools
  # The dev run uses a separate data directory, never real profiles.
  export WORKFLOWICE_DATA_DIR="${WORKFLOWICE_DATA_DIR:-$TOOLS_DIR/dev-data}"
  mkdir -p "$WORKFLOWICE_DATA_DIR"
  say "Dev data: $WORKFLOWICE_DATA_DIR"
  npx tauri dev
}

cmd_test() {
  use_tools
  say "Checking versions and documentation…"
  cmd_check_version
  cmd_check_docs
  say "Script tests…"
  bash tests/script/run.sh
  say "Third-party licenses…"
  cmd_check_licenses
  say "Formatting…"
  (cd src-tauri && cargo fmt --check)
  (cd server && cargo fmt --check)
  npm run format:check
  say "UI lint and tests…"
  npm run lint
  npm run typecheck
  npm test
  say "Module structure…"
  if structure_linter_ready; then cmd_check_structure
  else say "Module structure check skipped: $STRUCTURE_LINTER $STRUCTURE_LINTER_VERSION is not installed (./Workflowice.sh setup)"; fi
  say "Direct connection tests…"
  (cd direct && cargo fmt --check && cargo clippy --quiet --all-targets -- -D warnings && cargo test --quiet)
  say "Sync server tests…"
  (cd server && cargo clippy --quiet --all-targets -- -D warnings && cargo test --quiet && cargo build --quiet)
  say "Rust lint and tests…"
  (cd src-tauri && cargo clippy --quiet --all-targets -- -D warnings)
  android_type_check
  # The app's sync tests talk to a real server — the one just built.
  (cd src-tauri && WFS_BIN="$ROOT/server/target/debug/workflowice-sync" cargo test --quiet)
  say "Chat layout in the browser…"
  bash e2e/layout-check.sh
  ok "All tests passed"
}

# Finished builds: one directory per platform and architecture, each keeping only the BUILDS_KEEP newest versions.
BUILDS_LINUX="builds/linux-x86_64"
BUILDS_WINDOWS="builds/windows-x86_64"
BUILDS_DOCS="builds/docs"
BUILDS_KEEP="${WORKFLOWICE_KEEP_BUILDS:-3}"

# Optional local tooling, not part of the repository: without it Windows packages are built on Windows or by CI.
if [[ -f "$ROOT/scripts/winvm.sh" ]]; then
  # shellcheck source=/dev/null
  source "$ROOT/scripts/winvm.sh"
else
  cmd_winvm() {
    die "Windows packages are built on Windows (in Git Bash: ./Workflowice.sh build windows) or by CI for a v* tag. The Windows VM tooling (scripts/winvm.sh) is not part of this repository."
  }
  winvm_build() { cmd_winvm; }
  winvm_package_test() { cmd_winvm; }
fi
winvm_help() {
  [[ -f "$ROOT/scripts/winvm.sh" ]] || return 0
  echo
  cat <<'EOF'
  package-test windows [package.msi] [previous.msi]
                        the same for .msi and the portable zip on a clean Windows (disposable VM copy)
  winvm [create <image.iso>|provision|status|start|stop|ssh|delete]
                        Windows VM for building and testing Windows packages on Linux; no action — status
EOF
}
# shellcheck source=scripts/sync-server.sh
source "$ROOT/scripts/sync-server.sh"
# shellcheck source=scripts/android.sh
source "$ROOT/scripts/android.sh"
# shellcheck source=scripts/desktop.sh
source "$ROOT/scripts/desktop.sh"

# Moves files lying directly in builds/ into per-platform directories.
builds_sort() {
  local f dir
  mkdir -p "$ROOT/$BUILDS_LINUX" "$ROOT/$BUILDS_WINDOWS" "$ROOT/$BUILDS_DOCS"
  for f in "$ROOT"/builds/*; do
    [[ -f "$f" ]] || continue
    case "$f" in
      *.deb|*.rpm|*.AppImage) dir="$BUILDS_LINUX";;
      *.msi|*_portable.zip|*.exe) dir="$BUILDS_WINDOWS";;
      *.pdf|*.mp4) dir="$BUILDS_DOCS";;
      *) continue;;
    esac
    mv -f "$f" "$ROOT/$dir/"
  done
}

# Keep only files of the BUILDS_KEEP newest versions in the directory (version = first "X.Y.Z" in the file name).
builds_prune() {
  local dir="$ROOT/$1" keep f v
  [[ -d "$dir" ]] || return 0
  keep="$(find "$dir" -maxdepth 1 -type f -printf '%f\n' | grep -oE '[0-9]+\.[0-9]+\.[0-9]+' | sort -uV | tail -n "$BUILDS_KEEP" || true)"
  for f in "$dir"/*; do
    [[ -f "$f" ]] || continue
    # Files without a version in the name (signing certificate etc.) are left alone; a grep miss must not abort the script.
    v="$(basename "$f" | grep -oE '[0-9]+\.[0-9]+\.[0-9]+' | head -1 || true)"
    [[ -z "$v" ]] && continue
    grep -qxF "$v" <<<"$keep" || rm -f "$f"
  done
}

# Demo video (~2 min) on made-up data: e2e/demo-video.mjs clicks through the demo, ffmpeg joins the frames.
# Output: builds/docs/, not part of the repository.
# ffmpeg: the system one if present; otherwise a pinned build in the dev tools directory (system unchanged).
ensure_ffmpeg() {
  command -v ffmpeg >/dev/null && return
  local f="${FFMPEG_BUILD#*/}.tar.xz" tmp; tmp="$(mktemp -d)"; trap 'rm -rf "${tmp:-}"; trap - RETURN' RETURN
  say "Downloading ffmpeg (${f%.tar.xz}) into $TOOLS_DIR/bin…"
  mkdir -p "$TOOLS_DIR/bin"
  curl -fsSL -o "$tmp/$f" "https://github.com/BtbN/FFmpeg-Builds/releases/download/${FFMPEG_BUILD%%/*}/$f" \
    || die "The ffmpeg build has been removed from GitHub — install the system one: sudo apt install ffmpeg"
  echo "$FFMPEG_SHA256  $tmp/$f" | sha256sum -c --quiet || die "ffmpeg checksum mismatch — the file is corrupted"
  tar -xJf "$tmp/$f" -C "$TOOLS_DIR/bin" --strip-components=2 "${f%.tar.xz}/bin/ffmpeg"
  ok "ffmpeg → $TOOLS_DIR/bin"
}

cmd_demo_video() {
  case "${1:-}" in
    promo|reel) cmd_promo_video "$1"; return;;
    story) cmd_promo_video story uk && cmd_promo_video story en; return;;
    "") ;;
    *) die "Unknown video kind: $1 (promo, reel or story)";;
  esac
  use_tools
  ensure_ffmpeg
  # shellcheck source=e2e/demo-server.sh
  source "$ROOT/e2e/demo-server.sh"
  [[ -n "$chrome" ]] || die "Chrome or Chromium is required"
  demo_start || die "The demo failed to start"
  say "Recording the scenario (~2 min)…"
  node e2e/demo-video.mjs "http://127.0.0.1:$port/e2e/demo.html" "$chrome" "$tmp/rec" || die "A scenario step failed — see $tmp/rec/log.txt and $tmp/rec/shots/"
  mkdir -p "$BUILDS_DOCS"
  local out; out="$BUILDS_DOCS/Workflowice-demo-$(version).mp4"
  (cd "$tmp/rec/frames" && ffmpeg -loglevel error -y -f concat -safe 0 -i list.txt -fps_mode cfr -r 30 -vf "scale=1280:-2" \
    -pix_fmt yuv420p -c:v libx264 -preset slow -crf 26 -movflags +faststart "$ROOT/$out")
  builds_prune "$BUILDS_DOCS"
  ok "Done: $out ($(du -h "$out" | cut -f1))"
}

# Promo videos: e2e/video/promo.mjs — Ukrainian, 1920×1080, ~7 min; e2e/video/reel.mjs — Instagram Reel
# in English, 1080×1920, ~1 min; e2e/video/story.mjs <lang> — Instagram story for vibe coders, 1080×1920, ~30 s.
# Output only in builds/docs/. Frames go to
# builds/.rec-<kind>/ (on the project disk, not /tmp: 8 min of 1080p frames is several GB); removed after encoding.
cmd_promo_video() {
  local kind="$1" lang="${2:-}" rec out size
  use_tools
  ensure_ffmpeg
  # shellcheck source=e2e/demo-server.sh
  source "$ROOT/e2e/demo-server.sh"
  [[ -n "$chrome" ]] || die "Chrome or Chromium is required"
  demo_start || die "The demo failed to start"
  rec="$ROOT/builds/.rec-$kind${lang:+-$lang}"
  rm -rf "$rec"
  say "Recording video \"$kind\"…"
  node "e2e/video/$kind.mjs" "http://127.0.0.1:$port/e2e/demo.html" "$chrome" "$rec" ${lang:+"$lang"} || die "A scenario step failed — see $rec/log.txt and $rec/shots/"
  if [[ "$kind" == promo ]]; then size="1920:1080"; out="$BUILDS_DOCS/Workflowice-promo-uk-$(version).mp4"
  elif [[ "$kind" == story ]]; then size="1080:1920"; out="$BUILDS_DOCS/Workflowice-story-$lang-$(version).mp4"
  else size="1080:1920"; out="$BUILDS_DOCS/Workflowice-reel-en-$(version).mp4"; fi
  mkdir -p "$BUILDS_DOCS"
  # No audio (no track), H.264 yuv420p, 30 fps, moov at the start — accepted by both Instagram and players.
  (cd "$rec/frames" && ffmpeg -loglevel error -y -f concat -safe 0 -i list.txt -fps_mode cfr -r 30 \
    -vf "scale=$size:flags=lanczos:in_range=pc:out_range=tv,setsar=1,format=yuv420p" -an -pix_fmt yuv420p -color_range tv -c:v libx264 -preset slow -crf 20 -profile:v high \
    -movflags +faststart "$ROOT/$out")
  [[ -n "${KEEP_FRAMES:-}" ]] || rm -rf "$rec/frames"
  ok "Done: $out ($(du -h "$out" | cut -f1)); check frames — $rec/shots/"
}

cmd_tidy_builds() {
  builds_sort
  local d; for d in "$BUILDS_LINUX" "$BUILDS_WINDOWS" "$BUILDS_DOCS"; do builds_prune "$d"; done
  ok "Builds sorted: each builds/ directory keeps the $BUILDS_KEEP newest versions"
}

# The AppImage carries system libraries of the build machine. linuxdeploy adds the copyright files of the ones the app
# links to, but not of the GTK, GIO and image modules, nor the license texts those files refer to: add them and pack the
# AppImage again with the tool that Tauri has just used.
appimage_add_copyrights() {
  local appdir="$1" out="$2" pkg n=0 plugin="${XDG_CACHE_HOME:-$HOME/.cache}/tauri/linuxdeploy-plugin-appimage.AppImage"
  if ! command -v dpkg >/dev/null || [[ ! -d /usr/share/common-licenses ]]; then
    say "Not a Debian system: the AppImage has only the copyright files that linuxdeploy found"; return 0
  fi
  [[ -x "$plugin" ]] || die "$plugin is missing: the AppImage cannot be packed again with the copyright files"
  while read -r pkg; do
    [[ -f "/usr/share/doc/$pkg/copyright" && ! -e "$appdir/usr/share/doc/$pkg/copyright" ]] || continue
    mkdir -p "$appdir/usr/share/doc/$pkg"
    cp -L "/usr/share/doc/$pkg/copyright" "$appdir/usr/share/doc/$pkg/copyright"
    n=$((n + 1))
  done < <(appimage_packages "$appdir")
  mkdir -p "$appdir/usr/share/common-licenses" && cp -L /usr/share/common-licenses/* "$appdir/usr/share/common-licenses/"
  ARCH=x86_64 OUTPUT="$out" "$plugin" --appimage-extract-and-run --appdir "$appdir" >/dev/null 2>&1 || die "The AppImage could not be packed again"
  ok "AppImage: license texts and $n more copyright files of system libraries added"
}

# Debian packages that the libraries in the AppImage come from, by dpkg's file lists (dpkg -S takes minutes for this many).
appimage_packages() {
  awk 'FNR == NR { lib[$0]; next }
    /^(\/usr)?\/lib\/x86_64-linux-gnu\// { n = $0; sub(/.*\//, "", n); if (n in lib) { p = FILENAME; sub(/.*\//, "", p); sub(/(:amd64)?\.list$/, "", p); print p } }
  ' <(find "$1/usr/lib" -name '*.so*' -printf '%f\n') /var/lib/dpkg/info/*.list | sort -u
}

cmd_build() {
  local target="${1:-linux}"
  use_tools
  cmd_check_version
  builds_sort
  case "$target" in
    linux)
      npx tauri build --bundles deb,rpm,appimage
      local out; out="$ROOT/src-tauri/target/release/bundle"
      appimage_add_copyrights "$out/appimage/Workflowice.AppDir" "$out/appimage/Workflowice_$(version)_amd64.AppImage"
      cp "$out"/deb/*.deb "$out"/rpm/*.rpm "$out"/appimage/*.AppImage "$BUILDS_LINUX/"
      builds_prune "$BUILDS_LINUX"
      # shellcheck disable=SC2012  # only shows names to a human; package names are ours, no spaces
      ok "Done, $BUILDS_LINUX/: $(ls "$BUILDS_LINUX" | tr '\n' ' ')"
      ;;
    windows)
      # On Linux — only with the optional Windows VM tooling; there the script itself runs this branch on Windows.
      [[ "${OS:-}" == "Windows_NT" ]] || { winvm_build; return; }
      npx tauri build --bundles msi
      cp src-tauri/target/release/bundle/msi/*.msi "$BUILDS_WINDOWS/"
      # Portable version: app + data/ directory + portable.txt marker — data lives next to it and survives upgrades.
      local stage="src-tauri/target/release/portable/Workflowice"
      rm -rf "src-tauri/target/release/portable" && mkdir -p "$stage/data"
      local exe=src-tauri/target/release/Workflowice.exe
      [[ -f "$exe" ]] || exe="src-tauri/target/release/workflowice.exe"
      cp "$exe" "$stage/Workflowice.exe"
      printf '%s\r\n' "Workflowice portable version: data is stored in the data folder next to the program." \
        "To upgrade, replace only Workflowice.exe — leave the data folder alone." > "$stage/portable.txt"
      cp LICENSE "$stage/LICENSE.txt"
      cp THIRD-PARTY-NOTICES.txt "$stage/THIRD-PARTY-NOTICES.txt"
      # zip — via tar.exe (bsdtar) built into Windows 10/11: paths with "/". Compress-Archive from Windows PowerShell 5.1
      # (the only one in the Windows VM) writes "\\", and archivers outside Windows see files with "\\" in the name.
      local zip; zip="$ROOT/$BUILDS_WINDOWS/Workflowice_$(version)_x64_portable.zip"
      rm -f "$zip"
      (cd src-tauri/target/release/portable && "$(cygpath -u "${SYSTEMROOT:-C:\\Windows}")/System32/tar.exe" -a -c -f "$(cygpath -w "$zip")" Workflowice)
      builds_prune "$BUILDS_WINDOWS"
      # shellcheck disable=SC2012  # only shows names to a human; package names are ours, no spaces
      ok "Done, $BUILDS_WINDOWS/: $(ls "$BUILDS_WINDOWS" | tr '\n' ' ')"
      ;;
    android) cmd_android_build release;;
    *) die "Unknown platform: $target (linux, windows or android)";;
  esac
}

# Tests the .deb on a clean system in a disposable container. Changes nothing on the machine:
# the container is removed afterwards. Without arguments — the current version's package from builds/ and the
# newest older package from there too (upgrade test).
# debian:trixie, pinned by digest like every other image.
PACKAGE_TEST_IMAGE="docker.io/library/debian@sha256:3cda3ca472ce45507a5109c6a3907093e24d9ae67d55954c9a07a45665dafba2"
cmd_package_test() {
  [[ "${1:-}" == windows ]] && { shift; winvm_package_test "$@"; return; }
  command -v podman >/dev/null || die "podman is required (sudo apt install podman) — it runs a clean system in a container"
  builds_sort
  local new="${1:-$ROOT/$BUILDS_LINUX/Workflowice_$(version)_amd64.deb}" prev="${2:-}"
  [[ -f "$new" ]] || die "No package $new — first run: ./Workflowice.sh build linux"
  if [[ -z "$prev" ]]; then
    local nv; nv="$(basename "$new" | sed -n 's/^Workflowice_\(.*\)_amd64\.deb$/\1/p')"
    prev="$(find "$ROOT/$BUILDS_LINUX" -maxdepth 1 -name 'Workflowice_*_amd64.deb' -printf '%f\n' \
      | sed -n 's/^Workflowice_\(.*\)_amd64\.deb$/\1/p' | sort -V | awk -v nv="$nv" '$0 == nv { exit } { last = $0 } END { print last }')"
    [[ -n "$prev" ]] && prev="$ROOT/$BUILDS_LINUX/Workflowice_${prev}_amd64.deb"
  fi
  local args=("/pkg/$(basename "$new")") mounts=(-v "$(dirname "$new"):/pkg:ro")
  if [[ -n "$prev" ]]; then
    args+=("/prev/$(basename "$prev")"); mounts+=(-v "$(dirname "$prev"):/prev:ro")
    say "Testing $(basename "$new") with upgrade from $(basename "$prev")…"
  else
    say "No previous package in builds/ — testing a fresh install only…"
  fi
  podman run --rm "${mounts[@]}" -v "$ROOT/tests/package:/t:ro" "$PACKAGE_TEST_IMAGE" bash /t/check.sh "${args[@]}"
}

cmd_release() {
  local part="${1:-patch}" v; v="$(version)"
  local IFS=.; read -r ma mi pa <<<"$v"; unset IFS
  case "$part" in
    major) ma=$((ma+1)); mi=0; pa=0;; minor) mi=$((mi+1)); pa=0;; patch) pa=$((pa+1));;
    *) die "Specify patch, minor or major";;
  esac
  local nv="$ma.$mi.$pa"
  echo "$nv" > VERSION
  cmd_sync_version
  if ! grep -q "^## \[$nv\]" CHANGELOG.md; then
    python3 - "$nv" <<'PY'
import sys, datetime, re
v = sys.argv[1]; p = "CHANGELOG.md"; s = open(p, encoding="utf-8").read()
entry = f"## [{v}] — {datetime.date.today()}\n\n### Changed\n\n- Describe what changed and what people should do differently now.\n\n"
m = re.search(r"^## \[", s, re.M)
s = s[:m.start()] + entry + s[m.start():] if m else s + "\n" + entry
open(p, "w", encoding="utf-8").write(s)
PY
  fi
  ok "Version $v → $nv. Fill in the $nv section of CHANGELOG.md, then: ./Workflowice.sh build linux"
}

cmd_sync_version() {
  local v; v="$(version)"
  [[ "$v" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "The VERSION file must contain a semver version, not: $v"
  python3 - "$v" <<'PY'
import sys, json, re
v = sys.argv[1]
p = "package.json"; d = json.load(open(p, encoding="utf-8")); d["version"] = v
open(p, "w", encoding="utf-8").write(json.dumps(d, ensure_ascii=False, indent=2) + "\n")
for p in ("src-tauri/Cargo.toml", "server/Cargo.toml"):
    s = open(p, encoding="utf-8").read()
    s = re.sub(r'(?m)^(version\s*=\s*)"[^"]*"', rf'\g<1>"{v}"', s, count=1)
    open(p, "w", encoding="utf-8").write(s)
# Cargo.lock: otherwise cargo changes it during the build and a "foreign" change appears in the working tree.
import os
# The app depends on the server crate, so src-tauri/Cargo.lock has both packages.
for p, names in (("src-tauri/Cargo.lock", ("workflowice", "workflowice-sync")), ("server/Cargo.lock", ("workflowice-sync",))):
    if os.path.exists(p):
        s = open(p, encoding="utf-8").read()
        for name in names:
            s = re.sub(rf'(?m)^(name = "{name}"\nversion = )"[^"]*"', rf'\g<1>"{v}"', s, count=1)
        open(p, "w", encoding="utf-8").write(s)
# Version in the rpm script that refuses to install an older version over a newer one: rpm does not pass it to scripts.
p = "src-tauri/packaging/rpm/pre"
if os.path.exists(p):
    s = open(p, encoding="utf-8").read()
    s = re.sub(r'(?m)^THIS="[^"]*"', f'THIS="{v}"', s, count=1)
    open(p, "w", encoding="utf-8").write(s)
# App icon name includes the version: KDE caches icons by name for the whole session, so a new logo
# under the old name would not show until logout.
for p in ("src-tauri/tauri.conf.json", "src-tauri/packaging/linux/Workflowice.desktop"):
    if os.path.exists(p):
        s = open(p, encoding="utf-8").read()
        s = re.sub(r'Workflowice-\d+\.\d+\.\d+', f'Workflowice-{v}', s)
        open(p, "w", encoding="utf-8").write(s)
# Version badge in README.md — so the repository page does not show a stale version.
p = "README.md"
if os.path.exists(p):
    s = open(p, encoding="utf-8").read()
    s = re.sub(r'(img\.shields\.io/badge/version-)[^-)]+(-)', rf'\g<1>{v}\g<2>', s)
    open(p, "w", encoding="utf-8").write(s)
PY
  [[ -f package-lock.json ]] && python3 - "$v" <<'PY'
import sys, json
v = sys.argv[1]; p = "package-lock.json"; d = json.load(open(p, encoding="utf-8"))
d["version"] = v; d.get("packages", {}).get("", {})["version"] = v
open(p, "w", encoding="utf-8").write(json.dumps(d, ensure_ascii=False, indent=2) + "\n")
PY
  ok "Version $v propagated"
}

cmd_check_version() {
  local v pj ct rp; v="$(version)"
  # No python: it may be missing on Windows (Git Bash in CI).
  pj="$(sed -n 's/^  "version": *"\([^"]*\)".*/\1/p' package.json | head -1)"
  ct="$(sed -n 's/^version *= *"\(.*\)"/\1/p' src-tauri/Cargo.toml | head -1)"
  rp="$v"; [[ -f src-tauri/packaging/rpm/pre ]] && rp="$(sed -n 's/^THIS="\(.*\)"/\1/p' src-tauri/packaging/rpm/pre | head -1)"
  [[ "$pj" == "$v" && "$ct" == "$v" && "$rp" == "$v" ]] || die "Versions differ: VERSION=$v, package.json=$pj, Cargo.toml=$ct, packaging/rpm/pre=$rp. Run: ./Workflowice.sh sync-version"
  # Lock files and the README badge: a stale one means that sync-version was not run.
  local f n got
  while read -r f n; do
    got="$(grep -A1 "^name = \"$n\"\$" "$f" 2>/dev/null | sed -n 's/^version = "\(.*\)"/\1/p' | head -1)"
    [[ "$got" == "$v" ]] || die "$f: $n is $got, but VERSION is $v. Run: ./Workflowice.sh sync-version"
  done < <(printf '%s\n' "src-tauri/Cargo.lock workflowice" "src-tauri/Cargo.lock workflowice-sync" "server/Cargo.lock workflowice-sync")
  grep -q "img.shields.io/badge/version-$v-" README.md || die "The version badge in README.md is not $v. Run: ./Workflowice.sh sync-version"
  ok "Version $v is consistent everywhere"
}

# "document<TAB>path" for every link to a local file, without anchors; code blocks are skipped.
doc_links() {
  local f files=()
  for f in *.md docs/*.md docs/guides/*.md docs/guides/*/*.md; do
    # Ignored files (local notes) are not documentation of the project.
    [[ -f "$f" ]] && ! git check-ignore -q "$f" 2>/dev/null && files+=("$f")
  done
  (( ${#files[@]} )) || return 0
  awk '
    FNR == 1 { code = 0 }
    /^ *```/ { code = !code; next }
    code { next }
    {
      line = $0; gsub(/`[^`]*`/, "", line)
      while (match(line, /\]\([^) ]+|(src|href)="[^"]+/)) {
        t = substr(line, RSTART, RLENGTH); line = substr(line, RSTART + RLENGTH)
        sub(/^\]\(/, "", t); sub(/^(src|href)="/, "", t); sub(/#.*/, "", t)
        if (t != "" && t !~ /^[a-z]+:/) print FILENAME "\t" t
      }
    }' "${files[@]}" | sort -u
}

cmd_check_docs() {
  local v err=0; v="$(version)"
  for f in README.md LICENSE THIRD-PARTY-NOTICES.txt CHANGELOG.md CONTRIBUTING.md SECURITY.md docs/architecture.md docs/operations.md docs/licenses.md; do
    [[ -f "$f" ]] || { printf '%s✗ missing %s%s\n' "$C_ERR" "$f" "$C_0" >&2; err=1; }
  done
  grep -q "^## \[$v\]" CHANGELOG.md || { printf '%s✗ CHANGELOG.md has no [%s] section%s\n' "$C_ERR" "$v" "$C_0" >&2; err=1; }
  # Every UI page has a guide for the "?" help panel.
  shopt -s nullglob
  for page in src/pages/*.tsx; do
    [[ "$page" == *.test.tsx ]] && continue  # page tests are not pages
    local name; name="$(basename "$page" .tsx)"
    [[ -f "docs/guides/$name.md" ]] || { printf '%s✗ page %s has no guide docs/guides/%s.md%s\n' "$C_ERR" "$name" "$name" "$C_0" >&2; err=1; }
    # … and in every UI language: docs/guides/<lang>/ is a translation of the English guide with the same number
    # of headings (fewer or more means the translation lags behind the English one).
    local lang heads
    heads="$(grep -c '^#' "docs/guides/en/$name.md" 2>/dev/null || true)"
    for lang in $(grep -o '^export const LANGS = \[[^]]*\]' src/i18n/index.tsx | grep -o '"[^"]*"' | tr -d '"'); do
      [[ "$lang" == uk ]] && continue
      local gf="docs/guides/$lang/$name.md"
      if [[ ! -f "$gf" ]]; then
        printf '%s✗ page %s has no guide in language %s: %s%s\n' "$C_ERR" "$name" "$lang" "$gf" "$C_0" >&2; err=1
      elif [[ "$(grep -c "^#" "$gf")" != "$heads" ]]; then
        printf '%s✗ %s: heading count differs from docs/guides/en/%s.md — the translation lags behind%s\n' "$C_ERR" "$gf" "$name" "$C_0" >&2; err=1
      fi
    done
  done
  # Local files that the documents point to exist: ![…](path), [text](path), <img src="path">, <a href="path">.
  local doc target
  while IFS=$'\t' read -r doc target; do
    [[ -e "$(dirname "$doc")/$target" ]] || { printf '%s✗ %s references missing %s%s\n' "$C_ERR" "$doc" "$target" "$C_0" >&2; err=1; }
  done < <(doc_links)
  # Every script command is documented in docs/operations.md.
  for c in setup dev test build tidy-builds demo-video package-test server server-test peers-test android desktop release sync-version app-icons screenshots check-version check-docs scan-secrets check-structure check-licenses; do
    grep -q "\`$c" docs/operations.md || { printf '%s✗ command %s is not documented in docs/operations.md%s\n' "$C_ERR" "$c" "$C_0" >&2; err=1; }
  done
  ((err == 0)) || die "Documentation is out of sync with the code"
  ok "Documentation is in order"
}

structure_linter_ready() {
  local bin="$TOOLS_DIR/$STRUCTURE_LINTER/bin/$STRUCTURE_LINTER"
  [[ -x "$bin" ]] && grep -q "$STRUCTURE_LINTER_VERSION" < <("$bin" --version 2>/dev/null)
}

# Module structure: new cycles and the like are errors; existing deliberate ones are in tests/structure/*.allow.
# Part of `test`. --update rewrites the accepted lists (and drops the reasons written there).
cmd_check_structure() {
  local bin="$TOOLS_DIR/$STRUCTURE_LINTER/bin/$STRUCTURE_LINTER" mode=--allow err=0
  structure_linter_ready || die "$STRUCTURE_LINTER $STRUCTURE_LINTER_VERSION not found. Run: ./Workflowice.sh setup"
  [[ "${1:-}" == "--update" ]] && mode=--update-allow
  use_tools
  (cd src-tauri && "$bin" --lang rust "$mode" ../tests/structure/rust.allow) || err=1
  "$bin" --lang ts "$mode" tests/structure/ts.allow || err=1
  ((err == 0)) || die "New structural problems — fix them (or, if deliberate, ./Workflowice.sh check-structure --update)"
  ok "No new structural problems"
}

# Every package ships THIRD-PARTY-NOTICES.txt. It is committed, so a build needs no extra tools to include it.
cmd_check_licenses() {
  [[ -z "${1:-}" || "$1" == --update ]] || die "Unknown option: $1 (only --update exists)"
  use_tools
  node scripts/notices.mjs "$@" || die "Third-party licenses or notices need attention"
}

cmd_scan_secrets() {
  export PATH="$TOOLS_DIR/bin:$PATH"
  command -v gitleaks >/dev/null || die "gitleaks not found. Run: ./Workflowice.sh setup"
  if [[ "${1:-}" == "--staged" ]]; then
    gitleaks git --staged --no-banner --redact --config .gitleaks.toml
  else
    gitleaks dir . --no-banner --redact --config .gitleaks.toml
  fi
  ok "No secrets found"
}

menu() {
  local items=(setup dev test "build linux" release check-docs scan-secrets help) i
  echo "Workflowice $(version) — choose an action:" >&2
  for i in "${!items[@]}"; do printf '  %d) %s\n' $((i+1)) "${items[$i]}" >&2; done
  read -rp "Number: " i
  [[ "$i" =~ ^[0-9]+$ && i -ge 1 && i -le ${#items[@]} ]] || die "No such item"
  # shellcheck disable=SC2086
  main ${items[$((i-1))]}
}

main() {
  local c="${1:-}"; shift || true
  case "$c" in
    "") menu;;
    help|-h|--help) cmd_help;;
    setup) cmd_setup;;
    dev) cmd_dev;;
    test) cmd_test;;
    build) cmd_build "$@";;
    tidy-builds) cmd_tidy_builds "$@";;
    demo-video) cmd_demo_video "$@";;
    package-test) cmd_package_test "$@";;
    winvm) cmd_winvm "$@";;
    server) cmd_server "$@";;
    android) cmd_android "$@";;
    desktop) cmd_desktop "$@";;
    server-test) bash "$ROOT/tests/sync-server-deploy.sh";;
    peers-test) use_tools; bash "$ROOT/tests/peers/roam.sh"; bash "$ROOT/tests/peers/lan.sh";;
    release) cmd_release "$@";;
    sync-version) cmd_sync_version;;
    screenshots) use_tools; bash e2e/screenshots.sh;;
    app-icons) python3 scripts/app-icons.py "$@";;
    check-version) cmd_check_version;;
    check-docs) cmd_check_docs;;
    scan-secrets) cmd_scan_secrets "$@";;
    check-structure) cmd_check_structure "$@";;
    check-licenses) cmd_check_licenses "$@";;
    *) printf '%s✗ Unknown command: %s%s\n\n' "$C_ERR" "$c" "$C_0" >&2; cmd_help >&2; exit 64;;

  esac
}

main "$@"
