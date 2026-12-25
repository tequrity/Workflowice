#!/usr/bin/env bash
# Two real machines on one network: two containers on isolated Docker networks, each as one computer. Runs two ignored
# tests of the app, one after the other. Needs Docker and cargo.
# - Own-agent conversations: the computers find each other by broadcast beacons alone, give nothing until each has
#   allowed the other, then exchange conversations; a forgotten computer gets nothing more.
# - Remote Flow over two networks at once (like Wi-Fi and a VPN): pair with a code, connect again and again, work in a
#   terminal, get cut off when revoked.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
cd "$here/../../src-tauri"
bin=$(cargo test --lib --no-run --message-format=json 2>/dev/null \
  | grep -o '"executable":"[^"]*"' | grep -v null | head -1 | cut -d'"' -f4)
[[ -x "$bin" ]] || { echo "✗ test binary not found" >&2; exit 1; }
image=workflowice-peers-test
docker build -q -t "$image" "$here" >/dev/null
net="wf-peers-$$"
shared="$(mktemp -d)"
trap 'docker rm -f "$net-a" "$net-b" >/dev/null 2>&1; docker network rm "$net" "$net-2" >/dev/null 2>&1; rm -rf "$shared"' EXIT
docker network create --internal "$net" >/dev/null
docker network create --internal "$net-2" >/dev/null
rc=0
pair() { # what, test, number of networks
  local r code
  for r in a b; do
    docker create --name "$net-$r" --network "$net" --user "$(id -u):$(id -g)" -e HOME=/tmp -e WF_PEER_ROLE=$r \
      -v "$bin:/t:ro" -v "$shared:/x" "$image" /t --ignored --exact "$2" --nocapture >/dev/null
    if (($3 > 1)); then docker network connect "$net-2" "$net-$r"; fi
  done
  docker start "$net-a" "$net-b" >/dev/null
  for r in a b; do
    code=$(docker wait "$net-$r")
    if [[ "$code" == 0 ]] && grep -q "PEER-OK $r" <<<"$(docker logs "$net-$r" 2>&1)"; then echo "✓ $1, computer $r"
    else echo "✗ $1, computer $r (exit $code)"; docker logs "$net-$r" 2>&1 | tail -60; rc=1; fi
  done
  docker rm -f "$net-a" "$net-b" >/dev/null
}
pair "conversations: asked, allowed, exchanged, forgotten as expected" \
  local::peers::tests::two_computers_of_one_vault_find_each_other_on_the_network_and_sync 1
pair "Flow of another computer: paired, worked over two networks, cut off" \
  remote::host::tests::lan::a_computer_works_with_another_one_over_two_networks 2
exit $rc
