#!/usr/bin/env bash
# shellcheck disable=SC2317,SC2329  # checks are invoked indirectly: check "<name>" <function>
# Package test on a CLEAN system. Runs as root inside a throwaway container:
# locally — `./Workflowice.sh package-test` (podman, Debian 13), in CI — on Debian 12, Ubuntu 24.04, Fedora 42.
#
#   check.sh <new package .deb|.rpm> [previous version in the same format]
#
# 1. With a previous version: it installs and starts, and user markers are placed next to its data.
# 2. The new package installs (over the previous one — as an upgrade) and starts; data and settings are preserved,
#    the data directory is stamped with the new version.
# 3. An older version does not install over a newer one; the installed one stays and still starts.
set -euo pipefail

NEW="$1"; PREV="${2:-}"
DATA="$HOME/.local/share/org.workflowice.Workflowice"
CONF="$HOME/.config/org.workflowice.Workflowice"
STAMP="$DATA/.workflowice-version.json"
fail=0
step() { echo; echo "── $*"; }
ok() { echo "  ✓ $*"; }
bad() { echo "  ✗ $*"; fail=1; }
check() { local name="$1"; shift; if "$@"; then ok "$name"; else bad "$name"; fi; }

case "$NEW" in
  *.deb) KIND=deb ;;
  *.rpm) KIND=rpm ;;
  *) echo "Unknown package format: $NEW" >&2; exit 64 ;;
esac
version_of() {  # version from the package file
  if [[ $KIND == deb ]]; then dpkg-deb -f "$1" Version; else rpm -qp --qf '%{VERSION}' "$1" 2>/dev/null; fi
}
installed() {  # installed version, or empty
  if [[ $KIND == deb ]]; then dpkg-query -W -f '${Status} ${Version}' workflowice 2>/dev/null | sed -n 's/^install ok installed //p'
  else rpm -q --qf '%{VERSION}' workflowice 2>/dev/null || true; fi
}
install_pkg() {  # package path; environment variables are passed through
  if [[ $KIND == deb ]]; then apt-get install -y -q --allow-downgrades "$1"; else dnf install -y -q "$1"; fi
}

step "Tools for headless runs"
if [[ $KIND == deb ]]; then
  export DEBIAN_FRONTEND=noninteractive
  apt-get update -q >/dev/null
  apt-get install -y -q xvfb xauth dbus >/dev/null
else
  dnf install -y -q xorg-x11-server-Xvfb xauth dbus-daemon rpm-build >/dev/null
fi
ok "done"

# The app starts and keeps running: no crash within 20 s, the data directory is created and marked as open.
starts() {
  rm -f "$DATA/.workflowice.lock"
  local code=0
  dbus-run-session -- xvfb-run -a timeout 20 Workflowice > /tmp/app.log 2>&1 || code=$?
  if [[ $code != 124 ]]; then echo "    the app exited with code $code:"; tail -20 /tmp/app.log | sed 's/^/    /'; return 1; fi
  if grep -q 'panicked' /tmp/app.log; then grep -A3 'panicked' /tmp/app.log | sed 's/^/    /'; return 1; fi
  [[ -f "$DATA/.workflowice.lock" ]] || { echo "    the data directory was not opened"; return 1; }
}
stamped() { grep -q "\"newest\":\"$1\"" "$STAMP"; }

NEW_V="$(version_of "$NEW")"

if [[ -n $PREV ]]; then
  PREV_V="$(version_of "$PREV")"
  step "Previous version $PREV_V"
  install_pkg "$PREV" >/dev/null
  check "$PREV_V installed" test "$(installed)" = "$PREV_V"
  check "starts" starts
  mkdir -p "$DATA" "$CONF"
  echo "user data" > "$DATA/marker-data"
  echo "user settings" > "$CONF/marker-config"
fi

step "New version $NEW_V${PREV:+ (upgrade from $PREV_V)}"
check "package installs" install_pkg "$NEW"
check "$NEW_V installed" test "$(installed)" = "$NEW_V"
check "all libraries found" bash -c '! ldd /usr/bin/Workflowice | grep -q "not found"'
check "license and third-party notices are installed" bash -c 'grep -q "AFFERO GENERAL PUBLIC LICENSE" /usr/lib/Workflowice/LICENSE.txt && grep -q "^License texts and copyright notices" /usr/lib/Workflowice/THIRD-PARTY-NOTICES.txt'
check "menu shortcut exists" test -f /usr/share/applications/Workflowice.desktop
# Versioned icon name: KDE does not reload an icon with the same name until the session ends.
check "shortcut icon is Workflowice-$NEW_V, files present" bash -c "grep -qx 'Icon=Workflowice-$NEW_V' /usr/share/applications/Workflowice.desktop \
  && for s in 32x32 128x128 256x256 512x512; do test -s /usr/share/icons/hicolor/\$s/apps/Workflowice-$NEW_V.png || exit 1; done"
check "starts" starts
check "data directory stamped with version $NEW_V" stamped "$NEW_V"
if [[ -n $PREV ]]; then
  check "user data preserved" grep -q "user data" "$DATA/marker-data"
  check "user settings preserved" grep -q "user settings" "$CONF/marker-config"
fi

step "Older version over $NEW_V"
OLD="/tmp/older.$KIND"
if [[ $KIND == deb ]]; then
  # The same package with a lower version — this exercises the downgrade guard shipped in packages since 0.19.0.
  rm -rf /tmp/older && dpkg-deb -R "$NEW" /tmp/older
  sed -i 's/^Version: .*/Version: 0.0.1/' /tmp/older/DEBIAN/control
  dpkg-deb -b /tmp/older "$OLD" >/dev/null
else
  # dnf5 happily installs an older version over a newer one — the package's %pre script guards against it. Test with
  # an empty package with the same name and the same %pre script (from the new package), but version 0.0.1.
  mkdir -p /tmp/rpmb
  # rpmbuild would treat "%" in the script as its own macros (%{VERSION} → 0.0.1) — double them.
  rpm -qp --qf '%{PREIN}' "$NEW" | sed -e 's/^THIS=".*"/THIS="0.0.1"/' -e 's/%/%%/g' > /tmp/rpmb/pre
  { printf 'Name: workflowice\nVersion: 0.0.1\nRelease: 1\nSummary: test\nLicense: none\nBuildArch: x86_64\n%%description\ntest\n%%pre\n'
    cat /tmp/rpmb/pre; printf '\n%%files\n'; } > /tmp/rpmb/old.spec
  rpmbuild -bb --define "_topdir /tmp/rpmb" /tmp/rpmb/old.spec >/dev/null 2>&1
  cp /tmp/rpmb/RPMS/x86_64/workflowice-0.0.1-1.x86_64.rpm "$OLD"
fi
if [[ $KIND == deb ]]; then
  check "refused: older version does not install" bash -c "! apt-get install -y -q --allow-downgrades '$OLD' > /tmp/down.log 2>&1"
  check "explanation shown in the output" grep -q 'refusing to downgrade' /tmp/down.log
else
  check "refused: older version does not install" bash -c "dnf install -y '$OLD' > /tmp/down.log 2>&1; [[ \$(rpm -q --qf '%{VERSION}' workflowice) == '$NEW_V' ]]"
  # dnf5 strips Cyrillic without a UTF-8 locale — the English line is visible in any locale.
  check "explanation shown in the output" grep -q 'refusing to downgrade' /tmp/down.log
fi
check "$NEW_V still installed" test "$(installed)" = "$NEW_V"
check "still starts" starts
[[ -n $PREV ]] && check "user data preserved" grep -q "user data" "$DATA/marker-data"
if [[ $KIND == deb ]]; then
  check "deliberate downgrade: WORKFLOWICE_ALLOW_DOWNGRADE=1" bash -c "WORKFLOWICE_ALLOW_DOWNGRADE=1 apt-get install -y -q --allow-downgrades '$OLD' >/dev/null 2>&1"
else
  check "deliberate downgrade: WORKFLOWICE_ALLOW_DOWNGRADE=1" bash -c "WORKFLOWICE_ALLOW_DOWNGRADE=1 dnf install -y -q '$OLD' >/dev/null 2>&1"
fi
check "0.0.1 installed" test "$(installed)" = "0.0.1"

echo
if [[ $fail == 0 ]]; then echo "✓ Package $NEW_V verified"; else echo "✗ Package $NEW_V check failed"; fi
exit $fail
