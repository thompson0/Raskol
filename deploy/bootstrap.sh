#!/usr/bin/env bash
# One-time host bootstrap for the Raskol backend (idempotent).
#
# Run once on the deploy host, from a checkout of this repository:
#   sudo deploy/bootstrap.sh
#
# Creates the service user, directory layout, systemd unit, installs
# deploy.sh and prepares /etc/raskol (env file + JWT keys).
set -euo pipefail

REPO_DIR="${REPO_DIR:-/data/raskol}"
SERVICE="raskol-server"
DEPLOY_DIR="/opt/raskol"
BIN_DIR="${DEPLOY_DIR}/bin"
CONF_DIR="/etc/raskol"
ENV_FILE="${CONF_DIR}/raskol.env"
STATE_DIR="/var/lib/raskol"

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

log() { printf '\n==> %s\n' "$*"; }

if [[ $EUID -ne 0 ]]; then
  echo "bootstrap.sh must run as root (sudo)" >&2
  exit 1
fi

log "service user and directories"
id -u raskol >/dev/null 2>&1 ||
  useradd --system --home-dir "$STATE_DIR" --shell /usr/sbin/nologin --user-group raskol
install -d -o root -g root -m 0755 "$DEPLOY_DIR" "$BIN_DIR"
install -d -o raskol -g raskol -m 0755 "$STATE_DIR"
install -d -o root -g raskol -m 0750 "$CONF_DIR"

log "deploy script and systemd unit"
install -m 0755 "${SCRIPT_DIR}/deploy.sh" "${DEPLOY_DIR}/deploy.sh"
install -m 0644 "${SCRIPT_DIR}/systemd/${SERVICE}.service" "/etc/systemd/system/${SERVICE}.service"

if [[ ! -e "$ENV_FILE" ]]; then
  if [[ -f "${REPO_DIR}/.env" ]]; then
    log "linking ${ENV_FILE} -> ${REPO_DIR}/.env (single source of truth for dev)"
    ln -s "${REPO_DIR}/.env" "$ENV_FILE"
  else
    log "creating ${ENV_FILE} from deploy/raskol.env.example"
    install -o root -g raskol -m 0640 "${SCRIPT_DIR}/raskol.env.example" "$ENV_FILE"
    sed -i "s|^POSTGRES_PASSWORD=.*|POSTGRES_PASSWORD=$(openssl rand -hex 24)|" "$ENV_FILE"
    sed -i "s|^TURN_SECRET=.*|TURN_SECRET=$(openssl rand -hex 24)|" "$ENV_FILE"
    echo "edit ${ENV_FILE} and set RASKOL_PUBLIC_IP / DATABASE_URL before the first deploy" >&2
  fi
fi
chown -h root:raskol "$ENV_FILE"
chmod 0640 "$ENV_FILE"

log "JWT key material"
if [[ ! -f "${CONF_DIR}/jwt_private.pem" ]]; then
  openssl genpkey -algorithm ed25519 -out "${CONF_DIR}/jwt_private.pem"
  openssl pkey -in "${CONF_DIR}/jwt_private.pem" \
    -pubout -out "${CONF_DIR}/jwt_public.pem"
fi
chown root:raskol "${CONF_DIR}"/jwt_*.pem
chmod 0640 "${CONF_DIR}"/jwt_*.pem

log "enabling ${SERVICE}"
systemctl daemon-reload
systemctl enable "$SERVICE"

log "done"
cat <<EOF

Next steps:
  1. Review ${ENV_FILE}
  2. Deploy: sudo ${DEPLOY_DIR}/deploy.sh --ref main
  3. Logs:   journalctl -u ${SERVICE} -f
EOF
