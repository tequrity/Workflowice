#!/usr/bin/env bash
# Own-agent conversation sync between two real machines on one network: two containers on an isolated Docker network
# run the ignored test `two_computers_of_one_vault_find_each_other_on_the_network_and_sync`, each as one computer.
# They must find each other by broadcast beacons alone, give nothing until each has allowed the other, then exchange
# conversations; a forgotten computer must get nothing more. Needs Docker and cargo.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
cd "$here/../../src-tauri"
name=two_computers_of_one_vault_find_each_other_on_the_network_and_sync
bin=$(cargo test --lib --no-run --message-format=json 2>/dev/null \
  | grep -o '"executable":"[^"]*"' | grep -v null | head -1 | cut -d'"' -f4)
[[ -x "$bin" ]] || { echo "✗ test binary not found" >&2; exit 1; }
image=workflowice-peers-test
docker build -q -t "$image" "$here" >/dev/null
net="wf-peers-$$"
docker network create --internal "$net" >/dev/null
trap 'docker rm -f "$net-a" "$net-b" >/dev/null 2>&1; docker network rm "$net" >/dev/null 2>&1' EXIT
for r in a b; do
  docker run -d --name "$net-$r" --network "$net" -e WF_PEER_ROLE=$r -v "$bin:/t:ro" "$image" \
    /t --ignored --exact "local::peers::tests::$name" --nocapture >/dev/null
done
rc=0
for r in a b; do
  code=$(docker wait "$net-$r")
  if [[ "$code" == 0 ]] && grep -q "PEER-OK $r" <<<"$(docker logs "$net-$r" 2>&1)"; then
    echo "✓ computer $r: asked, allowed, exchanged, forgotten as expected"
  else
    echo "✗ computer $r (exit $code)"; docker logs "$net-$r" 2>&1 | tail -60; rc=1
  fi
done
exit $rc
