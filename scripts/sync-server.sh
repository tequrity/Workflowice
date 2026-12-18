# shellcheck shell=bash
# Workflowice sync server: `./Workflowice.sh server <command>`.
#
# The server is a Docker container. Everything it works with lives in the runtime directory ~/.runtime/Workflowice/sync:
# compose.yaml, .env, data/ (data encrypted by the devices — the server cannot read it), tls/, backups/.
# The project directory is needed only to build the image; the offline root of the own CA is in the project's secrets/sync-ca/.
#
# Who handles HTTPS (WFS_MODE in .env):
#   * own (default) — own CA (offline root, constrained to the zone and local networks → intermediate → server
#     certificate), the server itself listens for HTTPS on a free port;
#   * proxy — a reverse proxy on this machine terminates TLS. The container publishes no port: the proxy reaches it over
#     Docker. Everything specific to the proxy is in .env: WFS_PROXY_NETWORK (an existing Docker network to join) and
#     WFS_LABEL_<n>=key=value (extra container labels, for proxies configured by labels);
#   * external — a reverse proxy on another machine: the server listens for HTTP on a free port, and the script prints
#     what to enter in the proxy.

SYNC_NAME="workflowice-sync"
SYNC_RT="${WORKFLOWICE_SYNC_DIR:-$(
  if [[ $EUID -eq 0 && -n ${SUDO_USER:-} ]]; then getent passwd "$SUDO_USER" | cut -d: -f6; else printf '%s' "$HOME"; fi
)/.runtime/Workflowice/sync}"
SYNC_CA="$ROOT/secrets/sync-ca"
# Defaults for a new deployment: 10 GB per vault. A deployment whose .env says otherwise (or says nothing) keeps its value.
SYNC_QUOTA_MB=10240
# The largest snapshot (512 MB) passes through memory in several copies — see "Limits" in docs/operations.md before lowering.
SYNC_MEMORY_LIMIT=4g

sync_env() { grep -E "^$1=" "$SYNC_RT/.env" 2>/dev/null | tail -1 | cut -d= -f2- || true; }

sync_set_env() { # KEY VALUE — add or replace a line in .env
  local k="$1" v="$2"
  touch "$SYNC_RT/.env"; chmod 600 "$SYNC_RT/.env"
  if grep -qE "^$k=" "$SYNC_RT/.env"; then
    # Not sed, because label values may contain any characters (|, &, backticks).
    ( umask 077; K="$k" V="$v" awk 'index($0, ENVIRON["K"] "=") == 1 { print ENVIRON["K"] "=" ENVIRON["V"]; next } { print }' \
        "$SYNC_RT/.env" > "$SYNC_RT/.env.new" ) && mv "$SYNC_RT/.env.new" "$SYNC_RT/.env"
  else
    printf '%s=%s\n' "$k" "$v" >> "$SYNC_RT/.env"
  fi
}

sync_need_docker() {
  command -v docker >/dev/null || die "Docker is required. Debian/Ubuntu: sudo apt install docker.io docker-compose-v2 (or the official docker-ce), then: sudo usermod -aG docker \$USER and log out/in"
  docker info >/dev/null 2>&1 || die "Docker is not responding. Check: sudo systemctl start docker; and that you are in the docker group (groups)"
  docker compose version >/dev/null 2>&1 || die "Docker Compose v2 is required: sudo apt install docker-compose-v2"
  command -v openssl >/dev/null || die "openssl is required: sudo apt install openssl"
}

sync_compose() { docker compose --progress quiet -p "$SYNC_NAME" -f "$SYNC_RT/compose.yaml" --env-file "$SYNC_RT/.env" "$@"; }

sync_deployed() { [[ -f "$SYNC_RT/compose.yaml" && -f "$SYNC_RT/.env" ]]; }

sync_require() { sync_deployed || die "The sync server is not deployed yet. First: ./Workflowice.sh server deploy"; }

# A free TCP port, starting from $1.
sync_free_port() {
  local p="$1"
  while (( p < 65000 )); do
    if ! (exec 3<>"/dev/tcp/127.0.0.1/$p") 2>/dev/null; then printf '%s' "$p"; return; fi
    p=$((p + 1))
  done
  die "No free port found"
}

# The machine's IP addresses, except loopback and Docker bridges (devices do not go through them).
sync_host_addrs() {
  ip -o -4 addr show 2>/dev/null | awk '$2 !~ /^(lo|docker|br-|veth|virbr|cni|podman)/ {split($4, a, "/"); print a[1]}'
}

# Extra container labels from .env, one "key=value" per line, in the order of the file. A value may be quoted.
sync_labels() {
  grep -E '^WFS_LABEL_[A-Za-z0-9_]+=' "$SYNC_RT/.env" 2>/dev/null | sed -E "s/^[^=]*=//; s/^'(.*)'\$/\1/; s/^\"(.*)\"\$/\1/" || true
}

sync_label_ok() { [[ "$1" =~ ^[^[:space:]=\"\\]+=.*$ ]]; }

sync_check_labels() {
  local l
  while IFS= read -r l; do
    sync_label_ok "$l" || die "Bad label in $SYNC_RT/.env: \"$l\". Expected WFS_LABEL_<n>=key=value. Nothing was changed."
  done < <(sync_labels)
}

sync_check_network() { # NAME (empty — the container stays in its own network)
  [[ -z "$1" ]] || docker network inspect "$1" >/dev/null 2>&1 \
    || die "Docker network \"$1\" (WFS_PROXY_NETWORK) does not exist. Nothing was changed. List: docker network ls"
}

# Refuses before anything is touched if .env describes something this version cannot run: the container that is
# running now must keep running.
sync_check_mode() {
  local mode; mode="$(sync_env WFS_MODE)"
  case "$mode" in
    own|external) return;;
    proxy) ;;
    *) die "WFS_MODE=$mode in $SYNC_RT/.env is not supported by this version (own, proxy or external). Nothing was changed, the running server was left as it is. If a reverse proxy serves it, set WFS_MODE=proxy and describe the proxy with WFS_LABEL_1=key=value, WFS_LABEL_2=… and, if needed, WFS_PROXY_NETWORK — see \"Behind an existing reverse proxy\" in docs/operations.md";;
  esac
  [[ -f "$SYNC_RT/tls/root.crt" ]] || die "No $SYNC_RT/tls/root.crt — the CA root of the reverse proxy's certificate. Nothing was changed. Put the PEM file there or run: ./Workflowice.sh server proxy on --proxy-ca <root.crt>"
  sync_check_labels
  sync_check_network "$(sync_env WFS_PROXY_NETWORK)"
}

# Options that describe the reverse proxy — the same for `deploy` and `proxy on`. Collected first, saved only after all checks.
SYNC_P_CA=""; SYNC_P_NET=""; SYNC_P_PORT=""; SYNC_P_LABELS=()
sync_proxy_opt() { # OPTION VALUE → 0 if it was one of ours
  case "$1" in
    --proxy-ca) SYNC_P_CA="$2";;
    --proxy-network) SYNC_P_NET="$2";;
    --proxy-port) SYNC_P_PORT="$2";;
    --label) SYNC_P_LABELS+=("$2");;
    *) return 1;;
  esac
}

sync_proxy_check() {
  local l
  if [[ -n "$SYNC_P_CA" ]]; then
    openssl x509 -in "$SYNC_P_CA" -noout >/dev/null 2>&1 || die "--proxy-ca: $SYNC_P_CA is not a PEM certificate"
  else
    [[ -f "$SYNC_RT/tls/root.crt" && "$(sync_env WFS_MODE)" != own ]] \
      || die "Specify the root certificate (PEM) of the CA that issued the proxy's certificate: --proxy-ca <root.crt>. Devices will trust only this root."
  fi
  [[ -z "$SYNC_P_PORT" || "$SYNC_P_PORT" =~ ^[0-9]{1,5}$ ]] || die "--proxy-port: a port number is expected"
  for l in "${SYNC_P_LABELS[@]}"; do sync_label_ok "$l" || die "--label: key=value is expected, not \"$l\""; done
  if (( ! ${#SYNC_P_LABELS[@]} )); then sync_check_labels; fi
  sync_check_network "${SYNC_P_NET:-$(sync_env WFS_PROXY_NETWORK)}"
}

sync_proxy_save() {
  local i=0 l
  if [[ -n "$SYNC_P_CA" ]]; then openssl x509 -in "$SYNC_P_CA" -out "$SYNC_RT/tls/root.crt"; fi
  if [[ -n "$SYNC_P_NET" ]]; then sync_set_env WFS_PROXY_NETWORK "$SYNC_P_NET"; fi
  if (( ${#SYNC_P_LABELS[@]} )); then
    sed -i -E '/^WFS_LABEL_[A-Za-z0-9_]+=/d' "$SYNC_RT/.env"
    for l in "${SYNC_P_LABELS[@]}"; do i=$((i + 1)); sync_set_env "WFS_LABEL_$i" "$l"; done
  fi
  if [[ -n "$SYNC_P_PORT" ]]; then sync_set_env WFS_PUBLIC_PORT "$SYNC_P_PORT"
  elif [[ "$(sync_env WFS_MODE)" == own || -z "$(sync_env WFS_PUBLIC_PORT)" ]]; then sync_set_env WFS_PUBLIC_PORT 443; fi
}

# Root zone: the name without its first label (sync.internal → internal, sync.home.internal → home.internal). If that yields a public top-level
# zone (myhost.com → com), the root is constrained to the name itself — otherwise it could sign anything in .com.
sync_zone() {
  local domain="$1" zone; zone="${domain#*.}"
  [[ "$zone" == "$domain" ]] && { printf '%s' "$domain"; return; }
  if [[ "$zone" != *.* ]] && ! [[ "$zone" =~ ^(lan|home|internal|local|localdomain|corp|intranet|private|test)$ ]]; then
    printf '%s' "$domain"; return
  fi
  printf '%s' "$zone"
}

# The intermediate CA lives in tls-ca/, outside the directory the container sees (/tls): a compromised server must not get the key
# that signs certificates for the whole zone. Deployments before 0.48.0 kept it in tls/ — we move it.
sync_ca_dir() {
  local tls="$SYNC_RT/tls" ca="$SYNC_RT/tls-ca" f
  mkdir -p "$ca"; chmod 700 "$ca"
  for f in int.key int.crt int.srl; do
    [[ -e "$tls/$f" && ! -e "$ca/$f" ]] && mv "$tls/$f" "$ca/$f"
  done
  rm -f "$tls/int.key" "$tls/int.srl"
}

# The CA root key is encrypted with a password (AES-256, key derived via scrypt): it is never on disk
# in the clear. The password is needed only when the root signs the intermediate CA (creation and once every 5 years) — the server
# certificate is renewed by the intermediate without a password. Password: the WFS_CA_PASS variable (automation) or a terminal prompt.
sync_root_encrypted() { grep -q "BEGIN ENCRYPTED PRIVATE KEY" "$SYNC_CA/root.key" 2>/dev/null; }

sync_ca_pass() { # NEW (1 — creating the root, 0 — the existing one is needed) → exports WFS_CA_PASS
  local new="$1" a b
  [[ -n "${WFS_CA_PASS:-}" ]] && { export WFS_CA_PASS; return; }
  if [[ ! -t 0 ]]; then
    (( new )) || die "Password required for the CA root key ($SYNC_CA/root.key). Run in a terminal or pass: WFS_CA_PASS=… ./Workflowice.sh server …"
    WFS_CA_PASS="$(openssl rand -base64 24)"; export WFS_CA_PASS
    say "CA root key password (shown once — keep it off this computer, e.g. on the USB stick with your keys): $WFS_CA_PASS"
    return
  fi
  if (( ! new )); then
    read -rsp "CA root key password ($SYNC_CA/root.key): " a; echo >&2
    WFS_CA_PASS="$a"; export WFS_CA_PASS; return
  fi
  say "The CA root key is encrypted with a password. It is rarely needed: once every 5 years and on \"server proxy off\"."
  while :; do
    read -rsp "New password (12+ characters; Enter — generate): " a; echo >&2
    if [[ -z "$a" ]]; then
      a="$(openssl rand -base64 24)"
      say "Generated password (shown once — keep it off this computer): $a"
      break
    fi
    (( ${#a} >= 12 )) || { say "Too short — at least 12 characters are required."; continue; }
    read -rsp "Once more: " b; echo >&2
    [[ "$a" == "$b" ]] && break
    say "Passwords do not match — try again."
  done
  WFS_CA_PASS="$a"; export WFS_CA_PASS
}

# An existing plain root key (before 0.50.0) → encrypted. Without a terminal and WFS_CA_PASS it only warns.
cmd_server_ca_protect() {
  [[ -f "$SYNC_CA/root.key" ]] || { ok "No CA root ($SYNC_CA) — nothing to encrypt (behind a reverse proxy)."; return; }
  if sync_root_encrypted; then ok "The CA root key is already encrypted."; return; fi
  sync_ca_pass 1
  local tmp="$SYNC_CA/root.key.enc"
  ( umask 077; openssl pkcs8 -topk8 -scrypt -in "$SYNC_CA/root.key" -passout env:WFS_CA_PASS -out "$tmp" ) \
    || { rm -f "$tmp"; die "Failed to encrypt the root key — it was not changed."; }
  # Check before replacing: the encrypted key opens with the password and is the same key as in root.crt.
  [[ "$(openssl pkey -in "$tmp" -passin env:WFS_CA_PASS -pubout 2>/dev/null)" == "$(openssl x509 -in "$SYNC_CA/root.crt" -noout -pubkey)" ]] \
    || { rm -f "$tmp"; die "Verification of the encrypted key failed — the key was not changed."; }
  if command -v shred >/dev/null; then shred -u "$SYNC_CA/root.key"; else rm -f "$SYNC_CA/root.key"; fi
  mv "$tmp" "$SYNC_CA/root.key"; chmod 600 "$SYNC_CA/root.key"
  ok "CA root key encrypted. Nothing can be signed with it without the password."
}

sync_warn_plain_root() {
  [[ -f "$SYNC_CA/root.key" ]] && ! sync_root_encrypted || return 0
  say "Warning: the CA root key ($SYNC_CA/root.key) is not encrypted. To encrypt: ./Workflowice.sh server ca-protect"
}

# Own CA: root (offline, in the project's secrets/, constrained to the zone) → intermediate → server.
sync_make_ca() {
  local domain="$1" zone tls="$SYNC_RT/tls" ica="$SYNC_RT/tls-ca"
  zone="$(sync_zone "$domain")"
  mkdir -p "$SYNC_CA" "$tls"; chmod 700 "$SYNC_CA" "$tls"
  sync_ca_dir
  local pass=()
  if [[ ! -f "$SYNC_CA/root.key" ]]; then
    say "Creating the CA root (valid only for *.$zone and local networks) — in $SYNC_CA, offline"
    sync_ca_pass 1
    # The key goes from the generator straight into encrypted PKCS#8 — it never reaches the disk in the clear.
    ( umask 077; openssl ecparam -name prime256v1 -genkey -noout \
        | openssl pkcs8 -topk8 -scrypt -passout env:WFS_CA_PASS -out "$SYNC_CA/root.key" ) || die "Failed to create the CA root key"
    chmod 600 "$SYNC_CA/root.key"
    pass=(-passin env:WFS_CA_PASS)
    openssl req -x509 -new -key "$SYNC_CA/root.key" "${pass[@]}" -sha256 -days 3650 -subj "/CN=Workflowice Sync Root ($zone)" \
      -addext "basicConstraints=critical,CA:TRUE" -addext "keyUsage=critical,keyCertSign,cRLSign" \
      -addext "nameConstraints=critical,permitted;DNS:$zone,permitted;IP:10.0.0.0/255.0.0.0,permitted;IP:172.16.0.0/255.240.0.0,permitted;IP:192.168.0.0/255.255.0.0,permitted;IP:100.64.0.0/255.192.0.0,permitted;IP:127.0.0.0/255.0.0.0" \
      -out "$SYNC_CA/root.crt" 2>/dev/null
  fi
  if [[ ! -f "$ica/int.key" ]]; then
    if sync_root_encrypted && (( ${#pass[@]} == 0 )); then
      sync_ca_pass 0; pass=(-passin env:WFS_CA_PASS)
      openssl pkey -in "$SYNC_CA/root.key" "${pass[@]}" -noout 2>/dev/null || die "Wrong password for the CA root key"
    fi
    openssl ecparam -name prime256v1 -genkey -noout -out "$ica/int.key"; chmod 600 "$ica/int.key"
    openssl req -new -key "$ica/int.key" -subj "/CN=Workflowice Sync Intermediate" -out "$ica/int.csr" 2>/dev/null
    openssl x509 -req -in "$ica/int.csr" -CA "$SYNC_CA/root.crt" -CAkey "$SYNC_CA/root.key" "${pass[@]}" -CAcreateserial -days 1825 -sha256 \
      -extfile <(printf 'basicConstraints=critical,CA:TRUE,pathlen:0\nkeyUsage=critical,keyCertSign,cRLSign\n') -out "$ica/int.crt" 2>/dev/null
    rm -f "$ica/int.csr"
  fi
  cp "$SYNC_CA/root.crt" "$tls/root.crt"
  sync_warn_plain_root
  sync_leaf "$domain"
}

# Server certificate from the intermediate (renews itself when < 60 days are left).
sync_leaf() {
  local domain="$1" tls="$SYNC_RT/tls" ica="$SYNC_RT/tls-ca"
  sync_ca_dir
  if [[ -f "$tls/server.crt" ]] && openssl x509 -in "$tls/server.crt" -noout -checkend $((60 * 86400)) >/dev/null 2>&1 \
     && openssl x509 -in "$tls/server.crt" -noout -ext subjectAltName 2>/dev/null | grep -q "DNS:$domain"; then
    return
  fi
  say "Issuing the server certificate for $domain"
  openssl ecparam -name prime256v1 -genkey -noout -out "$tls/server.key.new"
  openssl req -new -key "$tls/server.key.new" -subj "/CN=$domain" -out "$tls/server.csr" 2>/dev/null
  openssl x509 -req -in "$tls/server.csr" -CA "$ica/int.crt" -CAkey "$ica/int.key" -CAcreateserial -days 397 -sha256 \
    -extfile <(printf 'basicConstraints=critical,CA:FALSE\nkeyUsage=critical,digitalSignature\nextendedKeyUsage=serverAuth\nsubjectAltName=DNS:%s\n' "$domain") \
    -out "$tls/server.leaf" 2>/dev/null
  cat "$tls/server.leaf" "$ica/int.crt" > "$tls/server.crt.new"
  mv "$tls/server.key.new" "$tls/server.key"; mv "$tls/server.crt.new" "$tls/server.crt"
  rm -f "$tls/server.csr" "$tls/server.leaf"
  chmod 600 "$tls/server.key"; chmod 644 "$tls/server.crt"
}

sync_write_compose() {
  local mode image uid gid; image="$SYNC_NAME:$(version)"
  mode="$(sync_env WFS_MODE)"; uid="$(id -u)"; gid="$(id -g)"
  # The container name and the image are ours; an unknown mode must never silently become another one.
  case "$mode" in own|proxy|external) ;; *) die "WFS_MODE=$mode is not supported (own, proxy or external)";; esac
  local net="" l; [[ "$mode" == proxy ]] && net="$(sync_env WFS_PROXY_NETWORK)"
  # A fixed UDP port of the direct path (iroh) is published only when set: it can then be forwarded on the router.
  local dport; dport="$(sync_env WFS_DIRECT_PORT)"
  [[ "$dport" =~ ^[1-9][0-9]{0,4}$ ]] && (( dport <= 65535 )) || dport=""
  {
    cat <<EOF
# Generated by ./Workflowice.sh server — do not edit by hand (overwritten on update).
services:
  sync:
    image: $image
    container_name: $SYNC_NAME
    restart: unless-stopped
    user: "$uid:$gid"
    read_only: true
    cap_drop: [ALL]
    security_opt: ["no-new-privileges:true"]
    mem_limit: \${WFS_MEMORY_LIMIT:-$SYNC_MEMORY_LIMIT}
    environment:
      WFS_DATA: /data
      WFS_QUOTA_MB: \${WFS_QUOTA_MB:-0}
      WFS_DOMAIN: \${WFS_DOMAIN}
      WFS_DIRECT: \${WFS_DIRECT:-off}
      WFS_DIRECT_TARGET: \${WFS_DIRECT_TARGET:-}
      WFS_DIRECT_ADDRS: \${WFS_DIRECT_ADDRS:-}
      WFS_DIRECT_PORT: \${WFS_DIRECT_PORT:-0}
EOF
    case "$mode" in
      proxy)
        # No ports exposed — only the proxy reaches the server, so its X-Real-IP is the real client address. If other
        # containers share the proxy's network, WFS_TRUST_PROXY can be narrowed to the proxy's own IP.
        cat <<EOF
      WFS_LISTEN: 0.0.0.0:8080
      WFS_TRUST_PROXY: \${WFS_TRUST_PROXY:-1}
EOF
        if [[ -n "$(sync_labels)" ]]; then
          echo "    labels:"
          # $ is doubled so that compose does not expand it; \ and " are escaped for YAML.
          while IFS= read -r l; do
            l="${l//\\/\\\\}"; l="${l//\"/\\\"}"; printf '      - "%s"\n' "${l//\$/\$\$}"
          done < <(sync_labels)
        fi
        [[ -z "$net" ]] || printf '    networks: [proxy]\n'
        [[ -z "$dport" ]] || printf '    ports:\n      - "%s:%s/udp"\n' "$dport" "$dport"
        ;;
      external)
        # The port is open to the network, so headers are trusted only from the proxy's IP, if the user entered it in .env.
        cat <<EOF
      WFS_LISTEN: 0.0.0.0:8080
      WFS_TRUST_PROXY: \${WFS_TRUST_PROXY:-}
    ports:
      - "\${WFS_PORT}:8080"
EOF
        [[ -z "$dport" ]] || printf '      - "%s:%s/udp"\n' "$dport" "$dport"
        ;;
      *)
        cat <<EOF
      WFS_LISTEN: 0.0.0.0:8443
      WFS_TLS_CERT: /tls/server.crt
      WFS_TLS_KEY: /tls/server.key
    ports:
      - "\${WFS_PORT}:8443"
EOF
        [[ -z "$dport" ]] || printf '      - "%s:%s/udp"\n' "$dport" "$dport"
        ;;
    esac
    cat <<EOF
    volumes:
      - type: bind
        source: $SYNC_RT/data
        target: /data
        bind:
          create_host_path: false
EOF
    if [[ "$mode" == own ]]; then
      cat <<EOF
      - type: bind
        source: $SYNC_RT/tls
        target: /tls
        read_only: true
        bind:
          create_host_path: false
EOF
    fi
    [[ -z "$net" ]] || printf 'networks:\n  proxy:\n    external: true\n    name: "%s"\n' "$net"
  } > "$SYNC_RT/compose.yaml"
}

sync_build_image() {
  say "Building the server image $SYNC_NAME:$(version) (first time — a few minutes)"
  docker build -q -t "$SYNC_NAME:$(version)" -f "$ROOT/server/Dockerfile" "$ROOT" >/dev/null || die "The image failed to build (see output above)"
}

sync_wait_healthy() {
  local st
  for _ in $(seq 1 30); do
    st="$(docker inspect -f '{{.State.Health.Status}}' "$SYNC_NAME" 2>/dev/null || true)"
    [[ "$st" == healthy ]] && return 0
    sleep 2
  done
  docker logs --tail 30 "$SYNC_NAME" >&2 || true
  die "The server did not become ready within a minute (log above)"
}

# base64url without padding.
sync_b64url() { base64 -w0 | tr '+/' '-_' | tr -d '='; }

# Connection string for the app: server name, addresses (no DNS), CA root, invite code.
sync_link() {
  local code="$1" domain port addrs="" a ca
  domain="$(sync_env WFS_DOMAIN)"; port="$(sync_env WFS_PUBLIC_PORT)"
  for a in $(sync_env WFS_ADDRS | tr ',' ' '); do
    addrs+="${addrs:+,}\"$a:$port\""
  done
  ca="$(openssl x509 -in "$SYNC_RT/tls/root.crt" -outform DER | sync_b64url)"
  printf 'wfsync1:%s' "$(printf '{"h":"%s","a":[%s],"ca":"%s","c":"%s"}' "$domain" "$addrs" "$ca" "$code" | sync_b64url)"
}

# Short string for the QR: instead of the CA root (an RSA root is hundreds of bytes and makes the QR taller than the
# screen) it carries the root's SHA-256 ("f"). The server serves the root itself (/v1/ca from data/app/ca.der), and the
# phone accepts only a matching one.
sync_short_link() {
  local body json f app="$SYNC_RT/data/app"
  body="${1#wfsync1:}"; body="$(printf '%s' "$body" | tr -- '-_' '+/')"
  while (( ${#body} % 4 )); do body+="="; done
  json="$(printf '%s' "$body" | base64 -d 2>/dev/null)" || return 1
  f="$(openssl x509 -in "$SYNC_RT/tls/root.crt" -outform DER | openssl dgst -sha256 -binary | sync_b64url)"
  mkdir -p "$app" && chmod 700 "$app"
  openssl x509 -in "$SYNC_RT/tls/root.crt" -outform DER > "$app/.ca.der.part" && mv -f "$app/.ca.der.part" "$app/ca.der"
  printf 'wfsync1:%s' "$(printf '%s' "$json" | sed -E "s/\"ca\":\"[^\"]*\"/\"f\":\"$f\"/" | sync_b64url)"
}

# The same string as a QR code in the terminal: SSH into the server and scan it from the screen with the phone. The QR is drawn by
# the server in the container (nothing is installed on the machine). Not a terminal (output to a file, a script) or NO_COLOR — no QR.
sync_print_qr() {
  [[ -t 1 && -z "${NO_COLOR:-}" ]] || return 0
  local w cols qr; qr="$(sync_short_link "$1")" || return 0
  w="$(printf '%s' "$qr" | docker exec -i "$SYNC_NAME" /usr/local/bin/workflowice-sync qr --width 2>/dev/null)" || return 0
  cols="$(tput cols 2>/dev/null || echo 80)"
  if (( cols < w )); then
    say "The QR for this string is $w characters wide and the window is $cols. Widen the window or decrease the font (Ctrl −) and repeat: ./Workflowice.sh server invite"
    return 0
  fi
  say "Or scan it with the phone (Workflowice 0.46.1+): Sync → \"Scan QR from PC\" → \"Connect\"."
  printf '%s' "$qr" | docker exec -i "$SYNC_NAME" /usr/local/bin/workflowice-sync qr
  echo
}

sync_print_link() {
  local link="$1"
  ok "Connection string (one-time, valid for 24 hours):"
  printf '\n%s\n\n' "$link"
  say "Workflowice on the PC: Settings → Sync → \"Connect\" → paste this string."
  say "Further devices can be connected with a QR code from the app (\"Add device\") — no need to come back here."
  sync_print_qr "$link"
}

sync_invite() {
  local hours="${1:-24}" join="${2:-}" code
  local args=(invite --hours "$hours")
  [[ -n "$join" ]] && args+=(--join "$join")
  code="$(docker exec "$SYNC_NAME" /usr/local/bin/workflowice-sync "${args[@]}")" || die "Failed to create a code (is the server running? ./Workflowice.sh server status)"
  sync_link "$code"
}

cmd_server_deploy() {
  local domain="" proxy="" extra_addrs=() yes=0 a
  while [[ $# -gt 0 ]]; do
    case "$1" in
      --domain) domain="$2"; shift 2;;
      --address) extra_addrs+=("$2"); shift 2;;
      --proxy) proxy="$2"; shift 2;;
      --proxy-ca|--proxy-network|--proxy-port|--label) sync_proxy_opt "$1" "${2:-}"; shift 2;;
      --yes|-y) yes=1; shift;;
      *) die "Unknown option: $1 (see ./Workflowice.sh server help)";;
    esac
  done
  sync_need_docker
  if sync_deployed && [[ "$(docker inspect -f '{{.State.Running}}' "$SYNC_NAME" 2>/dev/null)" == true ]]; then
    die "The server is already deployed and running ($SYNC_RT). New version: ./Workflowice.sh server update; new connection code: ./Workflowice.sh server invite"
  fi
  local mode old; old="$(sync_env WFS_MODE)"
  case "$proxy" in
    # Deploying again over kept data: the same mode as before, with everything .env already says about it.
    "") mode="${old:-own}"; [[ -z "$old" || "$old" == own ]] || sync_check_mode;;
    on) mode=proxy;;
    off) mode=own;;
    https://*) mode=external;;
    *) die "--proxy: on (a reverse proxy on this machine), off, or the address of a proxy on another machine (https://…)";;
  esac
  if [[ "$mode" != own ]]; then sync_proxy_check
  elif [[ -n "$SYNC_P_CA$SYNC_P_NET$SYNC_P_PORT" || ${#SYNC_P_LABELS[@]} -gt 0 ]]; then
    die "--proxy-ca, --proxy-network, --proxy-port and --label need --proxy on or --proxy https://…"
  fi
  # The name does not have to be in DNS unless a reverse proxy serves it by name.
  if [[ -z "$domain" ]]; then
    domain="$(sync_env WFS_DOMAIN)"; domain="${domain:-sync.internal}"
    if (( ! yes )) && [[ -t 0 ]]; then
      read -rp "Sync server name [$domain]: " a; domain="${a:-$domain}"
    fi
  fi
  [[ "$domain" =~ ^[a-z0-9]([a-z0-9-]*[a-z0-9])?(\.[a-z0-9]([a-z0-9-]*[a-z0-9])?)+$ ]] || die "Invalid name: $domain (example: sync.example.com)"
  mkdir -p "$SYNC_RT/data" "$SYNC_RT/tls" "$SYNC_RT/backups"; chmod 700 "$SYNC_RT" "$SYNC_RT/data" "$SYNC_RT/tls" "$SYNC_RT/backups"
  # Only a new deployment gets the default quota; one that has no quota in .env has always been unlimited and stays so.
  [[ -n "$(sync_env WFS_QUOTA_MB)" || -n "$(sync_env WFS_DOMAIN)" ]] || sync_set_env WFS_QUOTA_MB "$SYNC_QUOTA_MB"
  sync_set_env WFS_DOMAIN "$domain"
  [[ "$mode" == own ]] || sync_proxy_save
  sync_set_env WFS_MODE "$mode"
  [[ -n "$(sync_env WFS_BACKUP_KEY)" ]] || sync_set_env WFS_BACKUP_KEY "$(openssl rand -hex 32)"
  local addrs; addrs="$( { sync_host_addrs; printf '%s\n' "${extra_addrs[@]}"; } | awk 'NF && !s[$0]++' | paste -sd, -)"
  [[ -n "$addrs" ]] || die "No IP address of this machine found; specify one: --address 192.168.1.10"
  sync_set_env WFS_ADDRS "$addrs"
  case "$mode" in
    proxy)
      ok "The reverse proxy handles HTTPS and the certificate for $domain"
      ;;
    external)
      [[ -n "$(sync_env WFS_PORT)" ]] || sync_set_env WFS_PORT "$(sync_free_port 18080)"
      # The client address header is accepted only from the proxy itself; an existing value is left alone.
      if [[ -z "$(sync_env WFS_TRUST_PROXY)" ]]; then
        a="$(sed -E 's#^https://##; s#[/:].*$##' <<<"$proxy")"
        a="$(getent ahosts "$a" 2>/dev/null | awk '!s[$1]++ {print $1}' | paste -sd, - || true)"
        if [[ -n "$a" ]]; then
          sync_set_env WFS_TRUST_PROXY "$a"
        else
          say "Could not determine the proxy's IP — rate limiting will count all its clients together. You can set WFS_TRUST_PROXY=<proxy IP> in $SYNC_RT/.env and run ./Workflowice.sh server redeploy"
        fi
      fi
      ;;
    own)
      sync_set_env WFS_PORT "$(sync_free_port 8443)"
      sync_set_env WFS_PUBLIC_PORT "$(sync_env WFS_PORT)"
      sync_make_ca "$domain"
      ;;
  esac
  say "CA root fingerprint (SHA-256): $(openssl x509 -in "$SYNC_RT/tls/root.crt" -noout -fingerprint -sha256 | cut -d= -f2)"
  sync_build_image
  sync_write_compose
  sync_compose up -d >/dev/null
  sync_wait_healthy
  ok "The sync server is running ($mode, $SYNC_RT)"
  if [[ "$mode" == external ]]; then
    say "In the proxy${proxy:+ $proxy} add a site: name $domain → http://$(cut -d, -f1 <<<"$addrs"):$(sync_env WFS_PORT)"
  fi
  if [[ "$mode" != proxy ]]; then
    say "The name $domain does not have to be added to DNS: the app itself uses the addresses $(sync_env WFS_ADDRS) (port $(sync_env WFS_PUBLIC_PORT))."
    say "If a firewall is enabled on the machine — open port $(sync_env WFS_PORT)/tcp for your network and tunnel."
  else
    say "The proxy must send $domain to http://$SYNC_NAME:8080; addresses for the app: $(sync_env WFS_ADDRS) (port $(sync_env WFS_PUBLIC_PORT)). Check: ./Workflowice.sh server check"
  fi
  sync_print_link "$(sync_invite 24)"
  say "The server backup key is in $SYNC_RT/.env (WFS_BACKUP_KEY). Keep a separate copy if you back up to another disk."
}

cmd_server_update() {
  sync_require; sync_need_docker; sync_check_mode
  say "Updating the code (git pull)"
  git -C "$ROOT" pull --ff-only || die "git pull failed (local changes?) — nothing was changed"
  # The script may have changed — the new version runs from here on.
  exec "$ROOT/Workflowice.sh" server redeploy --after-update
}

# Images of previous server versions (~40 MB each) — remove once the new one is running. Only our own tags; an image
# still used by something running is not removed by Docker (then it stays, without an error).
sync_prune_images() {
  local cur img n=0; cur="$SYNC_NAME:$(version)"
  while read -r img; do
    [[ -z "$img" || "$img" == "$cur" ]] && continue
    docker image rm "$img" >/dev/null 2>&1 && n=$((n + 1))
  done < <(docker images --format '{{.Repository}}:{{.Tag}}' "$SYNC_NAME" 2>/dev/null)
  (( n == 0 )) || say "Old server images removed: $n"
}

cmd_server_redeploy() {
  # The check comes before the backup: the backup stops the container for a few seconds.
  sync_require; sync_need_docker; sync_check_mode
  [[ "${1:-}" == --after-update ]] || true
  cmd_server_backup "$SYNC_RT/backups" quiet
  if [[ "$(sync_env WFS_MODE)" == own ]]; then sync_warn_plain_root; sync_leaf "$(sync_env WFS_DOMAIN)"; fi
  sync_build_image
  sync_write_compose
  sync_compose up -d >/dev/null
  sync_wait_healthy
  # Keep the 5 most recent automatic backups.
  # shellcheck disable=SC2012  # sorting by time is needed; backup names are ours, without spaces
  ls -1t "$SYNC_RT/backups"/sync-*.wfsb 2>/dev/null | tail -n +6 | xargs -r rm -f
  sync_prune_images
  ok "Server $(version) is running, data intact"
}

cmd_server_status() {
  sync_require
  local st; st="$(docker inspect -f '{{.State.Status}} · {{.State.Health.Status}}' "$SYNC_NAME" 2>/dev/null || echo "no container")"
  say "State: $st"
  say "Mode: $(sync_env WFS_MODE) · name: $(sync_env WFS_DOMAIN) · addresses: $(sync_env WFS_ADDRS) · port: $(sync_env WFS_PUBLIC_PORT)"
  say "Runtime directory: $SYNC_RT"
  docker exec "$SYNC_NAME" /usr/local/bin/workflowice-sync stats 2>/dev/null || true
}

cmd_server_check() {
  sync_require
  local domain port a okc=0
  domain="$(sync_env WFS_DOMAIN)"; port="$(sync_env WFS_PUBLIC_PORT)"
  for a in $(sync_env WFS_ADDRS | tr ',' ' '); do
    if curl -fsS --max-time 5 --cacert "$SYNC_RT/tls/root.crt" --resolve "$domain:$port:$a" "https://$domain:$port/v1/health" >/dev/null 2>&1; then
      ok "$a:$port — responds, certificate is valid"; okc=1
    else
      printf '%s✗%s %s:%s — not responding (firewall? the reverse proxy does not serve this name or network?)\n' "$C_ERR" "$C_0" "$a" "$port" >&2
    fi
  done
  (( okc )) || die "No address responds"
}

# Encrypted backup (AES-256, key — WFS_BACKUP_KEY from .env). The data inside is already encrypted by the devices anyway.
cmd_server_backup() {
  sync_require
  local dir="${1:-}" quiet="${2:-}" out stamp
  [[ -n "$dir" ]] || die "Specify a backup directory: ./Workflowice.sh server backup /path/to/dir"
  mkdir -p "$dir"
  stamp="$(date +%Y%m%d-%H%M%S)"; out="$dir/sync-$stamp.wfsb"
  # A consistent database copy without stopping: SQLite can do it itself via VACUUM INTO, but the image has no sqlite3 —
  # so the container is stopped briefly (seconds), copied, started.
  local was rc=0; was="$(docker inspect -f '{{.State.Running}}' "$SYNC_NAME" 2>/dev/null || echo false)"
  [[ "$was" == true ]] && sync_compose stop >/dev/null
  # The phone APK (data/app) is not backed up: tens of MB in each backup, and it can be published again.
  # The key goes via an environment variable, not arguments (visible to everyone in ps while PBKDF2 runs). tls-ca/ (the
  # intermediate CA key) is in the backup: without it the server certificate cannot be renewed.
  local parts=() p
  for p in data .env tls tls-ca; do [[ -e "$SYNC_RT/$p" ]] && parts+=("$p"); done
  (umask 077; tar -C "$SYNC_RT" --exclude=data/app -czf - "${parts[@]}" \
    | WF_PASS="$(sync_env WFS_BACKUP_KEY)" openssl enc -aes-256-cbc -pbkdf2 -iter 600000 -salt -pass env:WF_PASS -out "$out") || rc=$?
  # The server starts again whatever the result: a failed backup must not leave sync stopped.
  [[ "$was" == true ]] && sync_compose start >/dev/null
  (( rc == 0 )) || { rm -f "$out"; die "Backup failed (code $rc) — the server is running as before. Check disk space and the directory $dir"; }
  chmod 600 "$out"
  [[ -n "$quiet" ]] || ok "Backup: $out"
}

cmd_server_restore() {
  sync_require
  local f="${1:-}" key tmp
  [[ -f "$f" ]] || die "Specify the backup file: ./Workflowice.sh server restore /path/sync-….wfsb"
  key="${WFS_BACKUP_KEY:-$(sync_env WFS_BACKUP_KEY)}"
  tmp="$(umask 077; mktemp -d)"
  # Decrypted data (database, .env with the backup key) does not stay in /tmp, wherever the command stops.
  # shellcheck disable=SC2064  # the path is needed right now
  trap "rm -rf '$tmp'" EXIT
  if ! WF_PASS="$key" openssl enc -d -aes-256-cbc -pbkdf2 -iter 600000 -pass env:WF_PASS -in "$f" 2>/dev/null | tar -C "$tmp" -xzf - 2>/dev/null \
     || [[ ! -f "$tmp/data/sync.db" ]]; then
    die "Failed to decrypt the backup or it has no server database (different key? set WFS_BACKUP_KEY=… before the command)"
  fi
  say "First — a backup of the current state"
  cmd_server_backup "$SYNC_RT/backups" quiet
  sync_compose stop >/dev/null
  rm -rf "$SYNC_RT/data.old"; mv "$SYNC_RT/data" "$SYNC_RT/data.old"
  mv "$tmp/data" "$SYNC_RT/data"; chmod 700 "$SYNC_RT/data"
  # Published packages (APK, desktop app, root for the QR) are not in the backup — keep the current ones, otherwise devices
  # would lose updates until the next publication.
  if [[ -d "$SYNC_RT/data.old/app" && ! -e "$SYNC_RT/data/app" ]]; then mv "$SYNC_RT/data.old/app" "$SYNC_RT/data/app"; fi
  # A new log "epoch", set before starting: devices will see that the log was rolled back, re-read it and resend what
  # the server lost with the rollback. Without this their new changes could silently get lost.
  sync_compose run --rm --no-deps -T sync new-epoch >/dev/null || die "Failed to mark the restored database — the server was not started. Repeat restore"
  sync_compose up -d >/dev/null
  sync_wait_healthy
  rm -rf "$SYNC_RT/data.old"
  ok "Restored from $f. Devices will fetch whatever the server is missing on their own."
}

cmd_server_delete() {
  sync_require
  local keep=1 a
  if [[ -t 0 ]]; then
    read -rp "Stop and delete the sync server? Data on the devices stays. [y/N] " a
    [[ "$a" =~ ^[yY] ]] || die "Cancelled"
    read -rp "Keep the server data (directory $SYNC_RT) for a later redeploy? [Y/n] " a
    [[ "$a" =~ ^[nN] ]] && keep=0
  fi
  sync_compose down >/dev/null 2>&1 || true
  docker image rm "$SYNC_NAME:$(version)" >/dev/null 2>&1 || true
  if (( keep )); then
    ok "Server deleted, data kept in $SYNC_RT (to bring it back: ./Workflowice.sh server deploy)"
  else
    rm -rf "$SYNC_RT"
    ok "Server and its data deleted. The CA root stays in $SYNC_CA."
  fi
}

cmd_server_proxy() {
  sync_require; sync_need_docker
  local to="${1:-}" domain before; shift || true
  while [[ $# -gt 0 ]]; do
    sync_proxy_opt "$1" "${2:-}" || die "Unknown option: $1 (see ./Workflowice.sh server help)"
    shift 2 || die "$1: a value is expected"
  done
  domain="$(sync_env WFS_DOMAIN)"; before="$(sha256sum < "$SYNC_RT/tls/root.crt" 2>/dev/null || true)"
  case "$to" in
    on) sync_proxy_check; sync_proxy_save; sync_set_env WFS_MODE proxy;;
    off) [[ -n "$(sync_env WFS_PORT)" ]] || sync_set_env WFS_PORT "$(sync_free_port 8443)"
         sync_make_ca "$domain"
         sync_set_env WFS_PUBLIC_PORT "$(sync_env WFS_PORT)"
         sync_set_env WFS_MODE own;;
    *) die "Specify: ./Workflowice.sh server proxy on|off";;
  esac
  sync_write_compose
  sync_compose up -d >/dev/null
  sync_wait_healthy
  ok "Mode: $(sync_env WFS_MODE)."
  if [[ "$before" == "$(sha256sum < "$SYNC_RT/tls/root.crt")" ]]; then
    say "The CA root is the same. If the addresses or the port changed, reconnect the devices: ./Workflowice.sh server invite --join"
    return
  fi
  say "The server certificate has changed. Previously connected devices will show \"the server changed its certificate\" — in the app"
  say "press \"Reconnect\" and paste the new string:"
  sync_print_link "$(sync_invite 24 "$(docker exec "$SYNC_NAME" /usr/local/bin/workflowice-sync stats | head -1 | cut -f1)")"
}

# The phone app on the server: the APK and its description live in data/app/ next to the database, phones
# take updates from there. File first, then description — a phone that read the old description sees a SHA-256
# mismatch and retries later instead of installing the wrong thing.
sync_apk_publish() { # FILE NAME APP_DIR (name — Workflowice_<version>_arm64.apk; the file may be temporary)
  local apk="$1" name="$2" dir="$3" v code sum size
  v="$(printf '%s' "$name" | sed -n 's/^Workflowice_\([0-9]*\.[0-9]*\.[0-9]*\)_arm64\.apk$/\1/p')"
  [[ -n "$v" ]] || die "The file name must be Workflowice_<version>_arm64.apk (as ./Workflowice.sh build android produces it)"
  code="$(IFS=.; read -r a b c <<<"$v"; echo $(( a * 1000000 + b * 1000 + c )))"
  sum="$(sha256sum "$apk" | cut -d' ' -f1)"; size="$(stat -c %s "$apk")"
  mkdir -p "$dir" && chmod 700 "$dir"
  cp "$apk" "$dir/.android.apk.part" && mv -f "$dir/.android.apk.part" "$dir/android.apk"
  printf '{"version":"%s","code":%s,"size":%s,"sha256":"%s"}\n' "$v" "$code" "$size" "$sum" > "$dir/.android.json.part"
  mv -f "$dir/.android.json.part" "$dir/android.json"
  ok "Phones will get the update to $v (they check every few hours and when the app is opened)"
}

cmd_server_publish_apk() {
  [[ -f "${1:-}" ]] || die "Specify the APK: ./Workflowice.sh server publish-apk builds/android/Workflowice_<version>_arm64.apk"
  [[ "$(basename "$1")" =~ ^Workflowice_[0-9]+\.[0-9]+\.[0-9]+_arm64\.apk$ ]] \
    || die "The file name must be Workflowice_<version>_arm64.apk (as ./Workflowice.sh build android produces it)"
  sync_require
  sync_apk_publish "$1" "$(basename "$1")" "$SYNC_RT/data/app"
}

# The desktop app on the server: next to android.*, desktop-<kind>.pkg and desktop-<kind>.json for each package kind.
# The kind comes from the file name as `build linux` / `build windows` produce it; prints "kind version". The portable
# zip is not a kind: it is updated by replacing the directory, not by an installer.
desktop_kind() { # NAME
  local v='([0-9]+\.[0-9]+\.[0-9]+)'
  if [[ "$1" =~ ^Workflowice_${v}_amd64\.AppImage$ ]]; then echo "linux-x86_64-appimage ${BASH_REMATCH[1]}"
  elif [[ "$1" =~ ^Workflowice_${v}_amd64\.deb$ ]]; then echo "linux-x86_64-deb ${BASH_REMATCH[1]}"
  elif [[ "$1" =~ ^Workflowice-${v}-1\.x86_64\.rpm$ ]]; then echo "linux-x86_64-rpm ${BASH_REMATCH[1]}"
  elif [[ "$1" =~ ^Workflowice_${v}_x64_en-US\.msi$ ]]; then echo "windows-x86_64-msi ${BASH_REMATCH[1]}"
  else return 1
  fi
}

# Signature with the desktop update key — the content of the .sig from `tauri signer sign` (base64, one line). Package first, then description —
# as with the APK: a PC that read the old description sees a SHA-256 mismatch and retries later.
sync_desktop_publish() { # FILE NAME SIGNATURE APP_DIR (the file may be temporary)
  local pkg="$1" name="$2" sig="$3" dir="$4" kv kind v sum size
  kv="$(desktop_kind "$name")" || die "The file name must be as the build produces it: Workflowice_<version>_amd64.AppImage, Workflowice_<version>_amd64.deb, Workflowice-<version>-1.x86_64.rpm or Workflowice_<version>_x64_en-US.msi"
  kind="${kv% *}"; v="${kv#* }"
  [[ -n "$sig" && "$sig" =~ ^[A-Za-z0-9+/]+=*$ ]] || die "Signature is empty or does not look like the content of a .sig from tauri signer sign"
  sum="$(sha256sum "$pkg" | cut -d' ' -f1)"; size="$(stat -c %s "$pkg")"
  mkdir -p "$dir" && chmod 700 "$dir"
  cp "$pkg" "$dir/.desktop-$kind.pkg.part" && mv -f "$dir/.desktop-$kind.pkg.part" "$dir/desktop-$kind.pkg"
  printf '{"version":"%s","file":"%s","size":%s,"sha256":"%s","signature":"%s"}\n' "$v" "$name" "$size" "$sum" "$sig" > "$dir/.desktop-$kind.json.part"
  mv -f "$dir/.desktop-$kind.json.part" "$dir/desktop-$kind.json"
  ok "PCs ($kind) will get the update to $v"
}

cmd_server_publish_desktop() {
  local pkg="${1:-}" sigf="${2:-}"
  [[ -f "$pkg" ]] || die "Specify the package and signature: ./Workflowice.sh server publish-desktop <package> <package.sig> (from the build PC — desktop publish)"
  desktop_kind "$(basename "$pkg")" >/dev/null \
    || die "The file name must be as the build produces it: Workflowice_<version>_amd64.AppImage, Workflowice_<version>_amd64.deb, Workflowice-<version>-1.x86_64.rpm or Workflowice_<version>_x64_en-US.msi"
  [[ -n "$sigf" && -f "$sigf" ]] || die "Specify the signature file: ./Workflowice.sh server publish-desktop $pkg $pkg.sig"
  sync_require
  sync_desktop_publish "$pkg" "$(basename "$pkg")" "$(tr -d '[:space:]' < "$sigf")" "$SYNC_RT/data/app"
}

cmd_server_help() {
  cat <<EOF
Workflowice sync server — ./Workflowice.sh server <command>

  deploy [--domain sync.example.com] [--address IP] [--proxy on|https://proxy.example.com] [--yes]
                       deploy from scratch: Docker image, certificates, start; prints the connection string.
                       By default the server has its own CA and HTTPS; --proxy — a reverse proxy handles HTTPS
  update               new version from git: backup → build → restart; data is kept
  redeploy             rebuild and restart the current version (with a backup)
  start | stop | restart
  status               state, addresses, how many devices and how much data
  check                whether the server responds on each address with the correct certificate
  logs                 server log
  invite [--hours N]   new connection string for the first device (new vault)
  invite --join        string for a device returning to an existing vault (with the recovery key)
  devices              devices and their state;  revoke <device> — revoke
  backup <dir>         encrypted backup;  restore <file> — restore (backs up the current state first)
  proxy on|off         work behind a reverse proxy on this machine or with own HTTPS
                       options for deploy --proxy and proxy on (saved in .env):
                         --proxy-ca <root.crt>   CA root of the proxy's certificate (PEM)
                         --proxy-network <name>  existing Docker network to join
                         --label <key=value>     extra container label; can be repeated
                         --proxy-port <port>     HTTPS port of the proxy (443)
  ca-protect           encrypt a CA root key created before 0.50.0 with a password (password — WFS_CA_PASS or prompt)
  delete               stop and delete (with a choice whether to keep the data)
  publish-apk <file>   put the APK for phones: they will offer to update (from another PC — android publish)
  publish-desktop <package> <package.sig>
                       put a desktop package (AppImage, .deb, .rpm, .msi) with its signature: PCs will offer
                       to update (from the build PC — desktop publish, which also signs)

Runtime directory: $SYNC_RT
EOF
}

cmd_server() {
  local c="${1:-help}"; shift || true
  # Under sudo the files in the user's runtime directory would become root-owned (the next run without sudo could not read .env), the container
  # would run as root. Docker without sudo means the docker group.
  if [[ $EUID -eq 0 && -n ${SUDO_USER:-} && "$c" != help ]]; then
    die "Run without sudo: ./Workflowice.sh server $c. If Docker does not respond without sudo — add yourself to the docker group: sudo usermod -aG docker $SUDO_USER, then log out and back in"
  fi
  case "$c" in
    deploy) cmd_server_deploy "$@";;
    update|upgrade) cmd_server_update;;
    redeploy) cmd_server_redeploy "$@";;
    start) sync_require; sync_compose up -d >/dev/null; sync_wait_healthy; ok "Started";;
    stop) sync_require; sync_compose stop >/dev/null; ok "Stopped";;
    restart) sync_require; sync_compose restart >/dev/null; sync_wait_healthy; ok "Restarted";;
    status) cmd_server_status;;
    check) cmd_server_check;;
    logs) sync_require; docker logs --tail "${1:-200}" "$SYNC_NAME";;
    invite)
      sync_require
      local hours=24 join=""
      while [[ $# -gt 0 ]]; do
        case "$1" in
          --hours) hours="$2"; shift 2;;
          --join) join="$(docker exec "$SYNC_NAME" /usr/local/bin/workflowice-sync stats | head -1 | cut -f1)"
                  [[ -n "$join" ]] || die "No vault yet — connect the first device first"; shift;;
          *) die "Unknown option: $1";;
        esac
      done
      sync_print_link "$(sync_invite "$hours" "$join")";;
    devices)
      sync_require
      local v; for v in $(docker exec "$SYNC_NAME" /usr/local/bin/workflowice-sync stats | cut -f1); do
        docker exec "$SYNC_NAME" /usr/local/bin/workflowice-sync devices "$v"
      done;;
    publish-apk) cmd_server_publish_apk "$@";;
    publish-desktop) cmd_server_publish_desktop "$@";;
    revoke) sync_require; [[ -n "${1:-}" ]] || die "Specify a device (see server devices)"; docker exec "$SYNC_NAME" /usr/local/bin/workflowice-sync revoke "$1";;
    backup) cmd_server_backup "$@";;
    restore) cmd_server_restore "$@";;
    proxy) cmd_server_proxy "$@";;
    ca-protect) cmd_server_ca_protect;;
    delete) cmd_server_delete;;
    help|-h|--help) cmd_server_help;;
    *) cmd_server_help >&2; die "Unknown sync server command: $c";;
  esac
}
