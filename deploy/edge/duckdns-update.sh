#!/usr/bin/env bash
# Keeps DuckDNS A records pointed at this host.
#
# DuckDNS deletes records that are not updated for 30 days, so this runs from a
# daily systemd timer. DUCKDNS_DOMAIN accepts a comma-separated list.
set -euo pipefail

CONF="${CONF:-/etc/duckdns.conf}"
[[ -r "$CONF" ]] || { echo "missing $CONF" >&2; exit 1; }
# shellcheck disable=SC1090
. "$CONF"
: "${DUCKDNS_DOMAIN:?DUCKDNS_DOMAIN is required}" "${DUCKDNS_TOKEN:?DUCKDNS_TOKEN is required}"
IP="${DUCKDNS_IP:-}"

reply="$(curl -fsS --max-time 15 \
  "https://www.duckdns.org/update?domains=${DUCKDNS_DOMAIN}&token=${DUCKDNS_TOKEN}&ip=${IP}")"
[[ "$reply" == "OK" ]] || { echo "duckdns returned: $reply" >&2; exit 1; }
echo "duckdns OK: ${DUCKDNS_DOMAIN} -> ${IP:-auto}"
