#!/usr/bin/env bash
# Screenshots for README.md and the guides, taken automatically from the demo with made-up data. English interface:
# docs/img/*.png for the guides and docs/img/readme/*.png for the README; Ukrainian interface: docs/img/uk/*.png for the
# Ukrainian guides. The list of pictures is in e2e/screenshots.mjs. Two guide pictures, the first start and sync on a
# phone (android-*.png in both folders), come from the emulator instead: ./Workflowice.sh android test.
# After changing a page, run this again and review the images.
set -euo pipefail
cd "$(dirname "$0")/.."
source e2e/demo-server.sh
[[ -n "$chrome" ]] || { echo "✗ Chrome or Chromium is required" >&2; exit 1; }
demo_start
node e2e/screenshots.mjs "http://127.0.0.1:$port/e2e/demo.html" "$chrome"
