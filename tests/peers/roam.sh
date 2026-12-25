#!/usr/bin/env bash
# Remote Flow on a device that moves between two networks (home Wi-Fi, then a VPN, and back) many times in a row: every
# time the connection has to be back within 3 s. Everything happens in network namespaces of its own, without root and
# without touching this computer's network. Needs cargo and `unshare`.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
if [[ "${1:-}" != inside ]]; then
  cd "$here/../../direct"
  cargo build --quiet --example roam
  bin="${CARGO_TARGET_DIR:-$PWD/target}/debug/examples/roam"
  exec timeout 60 unshare -Urnm bash "$here/roam.sh" inside "$bin"
fi
bin="$2"
mount -t tmpfs none /run
ip link set lo up
ip netns add home
network() { # name, first three numbers of its addresses
  ip link add "$1" type veth peer name "h$1"
  ip link set "h$1" netns home
  ip addr add "$2.2/24" dev "$1"
  ip -n home addr add "$2.1/24" dev "h$1"
  ip -n home link set "h$1" up
}
network lan 192.168.50
network vpn 172.30.9
ip link set lan up
ip netns exec home "$bin" host >/run/host &
until grep -q up /run/host; do sleep 0.1; done
coproc device { "$bin" device 192.168.50.1:40000 172.30.9.1:40000; }
read -r -t 10 line <&"${device[0]}"
[[ "$line" == ready ]]
for n in 1 2 3 4 5 6 7 8; do
  if ((n % 2)); then to=vpn from=lan; else to=lan from=vpn; fi
  ip link set "$to" up
  ip link set "$from" down
  echo go >&"${device[1]}"
  read -r -t 10 line <&"${device[0]}" || { echo "✗ move $n, $from to $to: no connection"; exit 1; }
  ms="${line//[!0-9]/}"
  ((ms < 3000)) || { echo "✗ move $n, $from to $to: $ms ms"; exit 1; }
  echo "✓ move $n, $from to $to: $ms ms"
done
kill %1
