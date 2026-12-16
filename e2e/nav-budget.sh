#!/usr/bin/env bash
# Section-switch speed guard: production demo build in WebKitGTK (the app's engine on Linux) off-screen, all sections in
# a loop, in the base style and in "Winter Forest". Fails if the median "until a settled frame" exceeds NAV_BUDGET ms or
# the median of any single section exceeds NAV_PAGE_BUDGET ms. Typical values are ~50–70 ms in the base style, ~60–90 ms
# in "Winter Forest" and ~70–130 ms for the slowest section; the budgets have a wide margin so unrelated CPU load does
# not fail the check, while regressions of 300 ms and more are caught. Without WebKitGTK for Python (gir1.2-webkit2-4.1)
# or without a graphical session the check is skipped with a warning (exit 0).
set -euo pipefail
cd "$(dirname "$0")/.."
budget="${NAV_BUDGET:-150}"
page_budget="${NAV_PAGE_BUDGET:-260}"
if ! python3 -c 'import gi; gi.require_version("WebKit2", "4.1"); from gi.repository import WebKit2' 2>/dev/null; then
  echo "⚠ WebKitGTK for Python not found — section-switch measurement skipped"; exit 0
fi
if [[ -z "${DISPLAY:-}" ]]; then echo "⚠ No graphical session (DISPLAY) — section-switch measurement skipped"; exit 0; fi
tmp="$(mktemp -d)"
srv=""
trap '[[ -n "$srv" ]] && kill "$srv" 2>/dev/null; rm -rf "$tmp"' EXIT
DEMO_OUT="$tmp/demo" node_modules/.bin/vite build -c e2e/vite.demo.config.mjs >"$tmp/build.log" 2>&1 \
  || { echo "✗ demo build failed:" >&2; tail -5 "$tmp/build.log" >&2; exit 1; }
port="$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')"
python3 -m http.server "$port" --bind 127.0.0.1 --directory "$tmp/demo" >"$tmp/http.log" 2>&1 &
srv=$!
for _ in $(seq 50); do curl -sf "http://127.0.0.1:$port/e2e/demo.html" >/dev/null && break; sleep 0.2; done
u="http://127.0.0.1:$port/e2e/demo.html"
# Window is off-screen; without GDK_BACKEND=x11 a Wayland session has no GL.
if GDK_BACKEND=x11 python3 e2e/wk-nav-switch.py --rounds 3 --budget "$budget" --page-budget "$page_budget" \
    "$u?theme=dark" "$u?style=winter&mood=fog&theme=dark" >"$tmp/nav.log" 2>&1; then
  python3 - "$tmp/nav.log" <<'EOF'
import json, sys
for l in open(sys.argv[1], encoding="utf-8"):
    if l.startswith("{"):
        d = json.loads(l)
        print("  ✓ section switching %s: median %s ms, worst section %s ms" % (d["url"], d["settled"], max(v["settled"] for v in d["pages"].values())))
EOF
else
  echo "  ✗ section switching slower than budget:"; cat "$tmp/nav.log"; exit 1
fi
