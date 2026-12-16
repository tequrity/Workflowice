# Shared by the browser checks (layout-check.sh, screenshots.sh): find Chrome/Chromium and start the demo
# (e2e/demo.html with made-up data) on a free port. Meant to be `source`d; sets $chrome, $port, $tmp.
# vite is started directly (not via npx) so that $! is the server itself and the EXIT trap stops it; --bypass-lock
# so that a concurrently running `./Workflowice.sh dev` does not interfere.
# shellcheck shell=bash
# shellcheck disable=SC2034  # $chrome is read by the scripts that source this file
chrome="$(command -v google-chrome || command -v chromium || command -v chromium-browser || true)"
demo_start() {
  port="${DEMO_PORT:-5198}"
  tmp="$(mktemp -d)"
  WORKFLOWICE_DEV_PORT="$port" node_modules/.bin/vite --port "$port" --strictPort --bypass-lock >"$tmp/vite.log" 2>&1 &
  demo_pid=$!
  # Wait for vite to exit: otherwise the next check right after this one cannot get the port (EADDRINUSE).
  trap 'kill $demo_pid 2>/dev/null || true; wait $demo_pid 2>/dev/null || true; rm -rf "$tmp"' EXIT
  for _ in $(seq 150); do curl -sf "http://127.0.0.1:$port/e2e/demo.html" >/dev/null && return 0; sleep 0.2; done
  echo "✗ demo failed to start:" >&2; tail -5 "$tmp/vite.log" >&2; return 1
}
