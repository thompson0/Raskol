#!/usr/bin/env bash
# Applies the public edge of this host: Caddy (TLS + reverse proxy) and the
# DuckDNS updater. Idempotent; safe to re-run after changing the domain.
#
#   sudo deploy/edge.sh --domain raskol-dev.duckdns.org
#   sudo deploy/edge.sh --domain api.example.com --start
#
# Caddy is installed separately (see docs/deploy.md); --start enables it.
set -euo pipefail

DOMAIN="raskol-dev.duckdns.org"
START=0

usage() {
  cat <<'EOF'
usage: edge.sh [--domain <host>] [--start]

  --domain  public hostname served by Caddy
  --start   enable and start Caddy (needs DNS already pointing here)
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --domain) DOMAIN="${2:?--domain needs a value}"; shift 2 ;;
    --start) START=1; shift ;;
    -h | --help) usage; exit 0 ;;
    *) echo "unknown argument: $1" >&2; usage >&2; exit 2 ;;
  esac
done

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

if [[ $EUID -ne 0 ]]; then
  echo "edge.sh must run as root (sudo)" >&2
  exit 1
fi

if ! command -v caddy >/dev/null; then
  echo "caddy not installed; see docs/deploy.md (Caddy 2 from the official repo)" >&2
  exit 1
fi

echo "==> caddy: RASKOL_DOMAIN=${DOMAIN}"
install -d -m 0755 /etc/systemd/system/caddy.service.d
printf '[Service]\nEnvironment=RASKOL_DOMAIN=%s\n' "$DOMAIN" \
  > /etc/systemd/system/caddy.service.d/raskol.conf
install -m 0644 "${SCRIPT_DIR}/edge/Caddyfile" /etc/caddy/Caddyfile
caddy validate --config /etc/caddy/Caddyfile --adapter caddyfile

echo "==> duckdns updater"
install -m 0755 "${SCRIPT_DIR}/edge/duckdns-update.sh" /usr/local/bin/duckdns-update.sh
install -m 0644 "${SCRIPT_DIR}/edge/duckdns-update.service" /etc/systemd/system/
install -m 0644 "${SCRIPT_DIR}/edge/duckdns-update.timer" /etc/systemd/system/
if [[ ! -e /etc/duckdns.conf ]]; then
  install -m 0600 "${SCRIPT_DIR}/edge/duckdns.conf.example" /etc/duckdns.conf
  echo "    created /etc/duckdns.conf from the example; set the token in it" >&2
fi

systemctl daemon-reload
systemctl enable duckdns-update.timer

if [[ $START -eq 1 ]]; then
  echo "==> enabling caddy"
  systemctl enable --now caddy
  systemctl restart caddy
else
  echo "caddy left disabled; run with --start once DNS points at this host"
fi
