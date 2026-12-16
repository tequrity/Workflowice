#!/usr/bin/env bash
# Deploying the sync server from scratch on a clean system: Docker in Docker (docker:dind), where
# nothing is preinstalled. Checks both HTTPS scenarios (own CA and a reverse proxy), connecting
# a device with a string, exchanging changes, backup, update keeping the data, and restore.
# Changes nothing on the developer machine except a temporary container (removed at the end).
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
NAME="wfs-deploy-test-$$"
DIND="docker.io/library/docker:29.10.1-dind@sha256:788c403e819858c41171119a6fa32ac79431d3ea5b50596a9712a5a7db5a1679"

say() { printf '==> %s\n' "$*" >&2; }
cleanup() { docker rm -f "$NAME" >/dev/null 2>&1 || true; }
trap cleanup EXIT

say "Clean system: $DIND"
docker run -d --privileged --name "$NAME" -e DOCKER_TLS_CERTDIR= "$DIND" >/dev/null
for _ in $(seq 1 60); do docker exec "$NAME" docker info >/dev/null 2>&1 && break; sleep 1; done
docker exec "$NAME" apk add -q --no-cache bash coreutils iproute2 openssl curl git grep sed gawk jq >/dev/null

# A copy of the repository — as after git clone (without target/ and node_modules).
tar -C "$ROOT" --exclude=server/target --exclude=node_modules --exclude=src-tauri/target --exclude=builds --exclude=secrets \
  -cf - Workflowice.sh VERSION LICENSE THIRD-PARTY-NOTICES.txt .dockerignore scripts server .git \
  | docker exec -i "$NAME" sh -c 'mkdir -p /root/wf && tar -C /root/wf -xf -'

run() { docker exec -e HOME=/root -w /root/wf "$NAME" bash -c "$*"; }

say "1. deploy (own CA): image, certificates, start, connection string"
out="$(run './Workflowice.sh server deploy --yes 2>&1')"
link="$(grep -o 'wfsync1:[A-Za-z0-9_-]*' <<<"$out" | head -1)"
[[ -n "$link" ]] || { echo "$out"; echo "FAIL: no connection string"; exit 1; }
# shellcheck disable=SC2016  # the command runs in the container — it expands there
run '[[ $(stat -c %a ~/.runtime/Workflowice/sync) == 700 ]]' || { echo "FAIL: runtime directory is not 700"; exit 1; }
run '[[ -f /root/wf/secrets/sync-ca/root.key && ! -e ~/.runtime/Workflowice/sync/tls/root.key ]]' || { echo "FAIL: CA root is not offline"; exit 1; }
run 'openssl x509 -in /root/wf/secrets/sync-ca/root.crt -noout -ext nameConstraints | grep -q "DNS:internal"' || { echo "FAIL: CA root has no zone constraint"; exit 1; }
run './Workflowice.sh server check' >/dev/null || { echo "FAIL: check"; exit 1; }
# The image carries the license and the third-party notices; it has no shell, so copy them out.
run 'docker cp workflowice-sync:/usr/share/doc/workflowice-sync /tmp/doc && grep -q "AFFERO GENERAL PUBLIC LICENSE" /tmp/doc/LICENSE.txt && cmp THIRD-PARTY-NOTICES.txt /tmp/doc/THIRD-PARTY-NOTICES.txt' \
  || { echo "FAIL: no license or third-party notices in the image"; exit 1; }
# The intermediate CA key is outside the directory the container sees.
# shellcheck disable=SC2016
run '[[ -f ~/.runtime/Workflowice/sync/tls-ca/int.key && ! -e ~/.runtime/Workflowice/sync/tls/int.key ]]' || { echo "FAIL: int.key in the mounted tls/"; exit 1; }
grep -q int.key <<<"$(run 'docker exec workflowice-sync ls /tls')" && { echo "FAIL: the container sees int.key"; exit 1; }

say "1a. the CA root key is password-encrypted; no intermediate can be issued without the password"
pass="$(sed -n 's/.*keep it off this computer[^:]*: //p' <<<"$out" | head -1)"
[[ -n "$pass" ]] || { echo "FAIL: root key password not shown"; exit 1; }
K=/root/wf/secrets/sync-ca
run "grep -q 'BEGIN ENCRYPTED PRIVATE KEY' $K/root.key" || { echo "FAIL: root key is in the clear"; exit 1; }
run "WFS_CA_PASS='$pass' openssl pkey -in $K/root.key -passin env:WFS_CA_PASS -noout" || { echo "FAIL: the password does not open the key"; exit 1; }
grep -q "already encrypted" <<<"$(run './Workflowice.sh server ca-protect 2>&1')" || { echo "FAIL: ca-protect on an encrypted key"; exit 1; }
# No intermediate — the root is needed: refusal without a password and with a wrong one, nothing broken.
run 'mv ~/.runtime/Workflowice/sync/tls-ca ~/.runtime/Workflowice/sync/tls-ca.bak'
grep -q "Password required" <<<"$(run './Workflowice.sh server proxy off 2>&1' || true)" || { echo "FAIL: without password"; exit 1; }
grep -q "Wrong password" <<<"$(run 'WFS_CA_PASS=wrong-password-123 ./Workflowice.sh server proxy off 2>&1' || true)" || { echo "FAIL: wrong password"; exit 1; }
run "WFS_CA_PASS='$pass' ./Workflowice.sh server proxy off" >/dev/null 2>&1 || { echo "FAIL: correct password"; exit 1; }
run 'openssl verify -CAfile /root/wf/secrets/sync-ca/root.crt ~/.runtime/Workflowice/sync/tls-ca/int.crt' >/dev/null || { echo "FAIL: new intermediate"; exit 1; }
run 'rm -rf ~/.runtime/Workflowice/sync/tls-ca && mv ~/.runtime/Workflowice/sync/tls-ca.bak ~/.runtime/Workflowice/sync/tls-ca && ./Workflowice.sh server restart' >/dev/null
# A key from before 0.50.0 is in the clear: ca-protect encrypts it, the key stays the same.
run "WFS_CA_PASS='$pass' openssl pkey -in $K/root.key -passin env:WFS_CA_PASS -out $K/root.key.plain && mv $K/root.key.plain $K/root.key"
grep -q "is not encrypted" <<<"$(run './Workflowice.sh server redeploy 2>&1')" || { echo "FAIL: no warning about a plain key"; exit 1; }
run "WFS_CA_PASS=new-password-456 ./Workflowice.sh server ca-protect" >/dev/null 2>&1 || { echo "FAIL: ca-protect"; exit 1; }
run "grep -q 'BEGIN ENCRYPTED PRIVATE KEY' $K/root.key && [[ \$(stat -c %a $K/root.key) == 600 ]]" || { echo "FAIL: ca-protect did not encrypt"; exit 1; }
[[ "$(run "WFS_CA_PASS=new-password-456 openssl pkey -in $K/root.key -passin env:WFS_CA_PASS -pubout")" == "$(run "openssl x509 -in $K/root.crt -noout -pubkey")" ]] \
  || { echo "FAIL: ca-protect changed the key"; exit 1; }
run './Workflowice.sh server check' >/dev/null || { echo "FAIL: check after ca-protect"; exit 1; }

say "2. connection string: name, addresses, CA root, code"
json="$(run "printf '%s' '${link#wfsync1:}' | tr '_-' '/+' | awk '{n=length(\$0)%4; if(n) \$0=\$0 substr(\"===\",1,4-n); print}' | base64 -d")"
host="$(jq -r .h <<<"$json")"; addr="$(jq -r '.a[0]' <<<"$json")"; code="$(jq -r .c <<<"$json")"
[[ "$host" == sync.internal && -n "$addr" && -n "$code" ]] || { echo "$json"; echo "FAIL: connection string"; exit 1; }
jq -r .ca <<<"$json" | tr '_-' '/+' | awk '{n=length($0)%4; if(n) $0=$0 substr("===",1,4-n); print}' | base64 -d \
  | docker exec -i "$NAME" sh -c 'openssl x509 -inform DER -out /tmp/root.pem'
api() { # METHOD PATH [DATA] [TOKEN]
  # shellcheck disable=SC2016  # quotes inside the double ones are for the container shell; $3 and $4 expand here
  run "curl -fsS --cacert /tmp/root.pem --resolve '$host:${addr##*:}:${addr%:*}' -X $1 ${4:+-H 'Authorization: Bearer $4'} ${3:+-H 'content-type: application/json' --data '$3'} 'https://$host:${addr##*:}$2'"
}

say "3. the first device connects with the code; an encrypted batch is exchanged"
tok="$(api POST /v1/claim "{\"code\":\"$code\",\"name\":\"PC\"}" | jq -r .token)"
[[ -n "$tok" && "$tok" != null ]] || { echo "FAIL: claim"; exit 1; }
run "printf 'ENCRYPTED-BATCH' | curl -fsS --cacert /tmp/root.pem --resolve '$host:${addr##*:}:${addr%:*}' -H 'Authorization: Bearer $tok' --data-binary @- 'https://$host:${addr##*:}/v1/push'" >/dev/null
grep -q ENCRYPTED-BATCH < <(api GET "/v1/pull?after=0" "" "$tok") || { echo "FAIL: pull"; exit 1; }
if run "curl -fsS --resolve '$host:${addr##*:}:${addr%:*}' 'https://$host:${addr##*:}/v1/health'" >/dev/null 2>&1; then
  echo "FAIL: server accepted without its CA root"; exit 1
fi

say "4. backup and update (redeploy) keep the data; a pre-0.48.0 deployment (int.key in tls/) is migrated"
run './Workflowice.sh server backup /root/bk' >/dev/null
bk="$(run 'ls /root/bk/*.wfsb')"
# shellcheck disable=SC2016
run 'cd ~/.runtime/Workflowice/sync && mv tls-ca/int.key tls-ca/int.crt tls/ && rmdir tls-ca 2>/dev/null; rm -rf tls-ca'
run './Workflowice.sh server redeploy' >/dev/null
# shellcheck disable=SC2016
run '[[ -f ~/.runtime/Workflowice/sync/tls-ca/int.key && ! -e ~/.runtime/Workflowice/sync/tls/int.key ]]' || { echo "FAIL: old int.key not migrated"; exit 1; }
run './Workflowice.sh server check' >/dev/null || { echo "FAIL: check after CA migration"; exit 1; }
grep -q ENCRYPTED-BATCH < <(api GET "/v1/pull?after=0" "" "$tok") || { echo "FAIL: data after update"; exit 1; }

say "4b. a failed backup (disk full) leaves the server running and no partial file behind"
run 'mkdir -p /root/full && mount -t tmpfs -o size=8k tmpfs /root/full && { dd if=/dev/zero of=/root/full/fill bs=1k count=64 2>/dev/null || true; }'
if run './Workflowice.sh server backup /root/full' >/dev/null 2>&1; then echo "FAIL: backup to a full disk \"succeeded\""; exit 1; fi
# shellcheck disable=SC2016  # $(…) expands in the container shell, not here
run '[[ $(docker inspect -f "{{.State.Running}}" workflowice-sync) == true ]]' || { echo "FAIL: server stopped after a failed backup"; exit 1; }
run '! ls /root/full/*.wfsb' >/dev/null 2>&1 || { echo "FAIL: partial backup left behind"; exit 1; }

say "5. restore from backup (published packages stay)"
# shellcheck disable=SC2016
run 'mkdir -p ~/.runtime/Workflowice/sync/data/app && echo "{}" > ~/.runtime/Workflowice/sync/data/app/android.json'
epoch() {
  # shellcheck disable=SC2016
  run "curl -fsS -o /dev/null -D - --cacert /tmp/root.pem --resolve '$host:${addr##*:}:${addr%:*}' -H 'Authorization: Bearer $tok' 'https://$host:${addr##*:}/v1/pull?after=0'" | tr -d '\r' | sed -n 's/^x-epoch: //Ip'
}
e1="$(epoch)"; [[ -n "$e1" ]] || { echo "FAIL: server does not report the log epoch"; exit 1; }
api DELETE /v1/vault "" "$tok" >/dev/null
run "./Workflowice.sh server restore $bk" >/dev/null
grep -q ENCRYPTED-BATCH < <(api GET "/v1/pull?after=0" "" "$tok") || { echo "FAIL: restore"; exit 1; }
[[ "$(epoch)" != "$e1" ]] || { echo "FAIL: log epoch unchanged after restore — devices will not learn about the rollback"; exit 1; }
# shellcheck disable=SC2016
run '[[ -f ~/.runtime/Workflowice/sync/data/app/android.json ]]' || { echo "FAIL: restore deleted published packages"; exit 1; }
run '! ls /tmp/tmp.* 2>/dev/null | grep -q .' || { echo "FAIL: decrypted backup left in /tmp"; exit 1; }

say "6. a repeated deploy on a running server refuses without breaking anything"
if run './Workflowice.sh server deploy --yes' >/dev/null 2>&1; then echo "FAIL: repeated deploy"; exit 1; fi

say "7. behind a reverse proxy: external network and labels from .env, no published port, TLS by the proxy"
# A real nginx with a certificate from a made-up CA — what an existing proxy on the machine would look like.
NGINX="docker.io/library/nginx:1.30.0-alpine@sha256:0272e4604ed93c1792f03695a033a6e8546840f86e0de20a884bb17d2c924883"
run 'mkdir -p ~/proxy && cd ~/proxy && docker network create web >/dev/null \
  && openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -subj "/CN=Test Proxy Root" -days 30 -keyout ca.key -out ca.crt 2>/dev/null \
  && openssl req -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -subj "/CN=sync.internal" -keyout site.key -out site.csr 2>/dev/null \
  && openssl x509 -req -in site.csr -CA ca.crt -CAkey ca.key -CAcreateserial -days 30 -extfile <(echo "subjectAltName=DNS:sync.internal") -out site.crt 2>/dev/null'
docker exec -i "$NAME" sh -c 'cat > /root/proxy/site.conf' <<'CONF'
server {
  listen 443 ssl;
  server_name sync.internal;
  ssl_certificate /p/site.crt;
  ssl_certificate_key /p/site.key;
  client_max_body_size 600m;
  resolver 127.0.0.11;
  location / {
    set $up http://workflowice-sync:8080;
    proxy_pass $up;
    proxy_buffering off;
    proxy_set_header Host $host;
    proxy_set_header X-Real-IP $remote_addr;
  }
}
CONF
run "docker run -d --name test-proxy --network web -p 4443:443 -v /root/proxy:/p:ro -v /root/proxy/site.conf:/etc/nginx/conf.d/default.conf:ro $NGINX >/dev/null"
# shellcheck disable=SC2016  # ${…} and $(…) expand in the container
run './Workflowice.sh server proxy on --proxy-ca ~/proxy/ca.crt --proxy-network web --proxy-port 4443 --label "test.rule=Host(\`sync.internal\`) || a&b" --label test.port=8080' >/dev/null 2>&1 \
  || { echo "FAIL: proxy on"; exit 1; }
run '! grep -q "ports:" ~/.runtime/Workflowice/sync/compose.yaml' || { echo "FAIL: a port is published behind the proxy"; exit 1; }
run './Workflowice.sh server check' >/dev/null || { echo "FAIL: server does not answer through the proxy"; exit 1; }
# shellcheck disable=SC2016
[[ "$(run 'docker inspect -f "{{index .Config.Labels \"test.rule\"}}/{{index .Config.Labels \"test.port\"}}" workflowice-sync')" == 'Host(`sync.internal`) || a&b/8080' ]] \
  || { echo "FAIL: labels from .env"; exit 1; }
[[ "$(run 'docker inspect -f "{{.HostConfig.Memory}}" workflowice-sync')" -gt 0 ]] || { echo "FAIL: no memory limit"; exit 1; }

say "7b. redeploy: an unsupported mode is refused and the container keeps running; a valid one keeps the data"
id() { run 'docker inspect -f "{{.Id}} {{.State.StartedAt}}" workflowice-sync'; }
was="$(id)"
run 'cp ~/.runtime/Workflowice/sync/.env /root/env.ok && sed -i "s/^WFS_MODE=.*/WFS_MODE=retired-mode/" ~/.runtime/Workflowice/sync/.env'
grep -q "WFS_MODE=retired-mode" <<<"$(run './Workflowice.sh server redeploy 2>&1' || true)" || { echo "FAIL: unsupported mode not refused"; exit 1; }
[[ "$(id)" == "$was" ]] || { echo "FAIL: the refusal touched the running container"; exit 1; }
run 'cp /root/env.ok ~/.runtime/Workflowice/sync/.env && ./Workflowice.sh server redeploy' >/dev/null 2>&1 || { echo "FAIL: redeploy behind the proxy"; exit 1; }
run 'cmp -s /root/env.ok ~/.runtime/Workflowice/sync/.env' || { echo "FAIL: redeploy changed .env"; exit 1; }
run './Workflowice.sh server check' >/dev/null || { echo "FAIL: check after redeploy behind the proxy"; exit 1; }
grep -q ENCRYPTED-BATCH < <(run "curl -fsS --cacert ~/proxy/ca.crt --resolve 'sync.internal:4443:${addr%:*}' -H 'Authorization: Bearer $tok' 'https://sync.internal:4443/v1/pull?after=0'") \
  || { echo "FAIL: data behind the proxy"; exit 1; }

say "8. delete without a terminal: server stopped and removed, data kept for a redeploy"
run './Workflowice.sh server delete' >/dev/null 2>&1
run '! docker ps -a --format "{{.Names}}" | grep -qx workflowice-sync' || { echo "FAIL: container left behind"; exit 1; }
run '[[ -f ~/.runtime/Workflowice/sync/data/sync.db ]]' || { echo "FAIL: data is gone"; exit 1; }

echo "✓ Sync server deployment — all good"
