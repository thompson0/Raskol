#!/usr/bin/env bash
# Deploys a ref of the Raskol backend onto the host it runs on.
#
# Runs as root (systemd restart, binary install). Typical invocation:
#   sudo /opt/raskol/deploy.sh --ref main
#
# Steps: fetch -> checkout -> cargo build --release -> install binaries ->
# migrate -> restart -> health check, rolling the binary back on failure.
set -euo pipefail

REPO_DIR="${REPO_DIR:-/data/raskol}"
BIN_DIR="${BIN_DIR:-/opt/raskol/bin}"
ENV_FILE="${ENV_FILE:-/etc/raskol/raskol.env}"
SERVICE="${SERVICE:-raskol-server}"
HEALTH_URL="${HEALTH_URL:-http://127.0.0.1:8080/healthz}"
CARGO="${CARGO:-/home/ubuntu/.cargo/bin/cargo}"
JOBS="${CARGO_BUILD_JOBS:-2}"

# Reuse the toolchain and registry cache of the login user instead of /root.
export CARGO_HOME="${CARGO_HOME:-$(dirname "$(dirname "$CARGO")")}"
export RUSTUP_HOME="${RUSTUP_HOME:-$(dirname "$CARGO_HOME")/.rustup}"

REF="main"
MIGRATE=1
BUILD=1

usage() {
  cat <<'EOF'
usage: deploy.sh [--ref <branch|tag|sha>] [--no-migrate] [--no-build]

  --ref         ref to deploy (default: main)
  --no-migrate  skip database migrations
  --no-build    reuse the installed binaries (config-only redeploy)
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --ref) REF="${2:?--ref needs a value}"; shift 2 ;;
    --no-migrate) MIGRATE=0; shift ;;
    --no-build) BUILD=0; shift ;;
    -h | --help) usage; exit 0 ;;
    *) echo "unknown argument: $1" >&2; usage >&2; exit 2 ;;
  esac
done

if [[ $EUID -ne 0 ]]; then
  echo "deploy.sh must run as root (sudo)" >&2
  exit 1
fi

exec 9>/var/lock/raskol-deploy.lock
flock -n 9 || { echo "another deploy is already running" >&2; exit 1; }

log() { printf '\n==> %s\n' "$*"; }

cd "$REPO_DIR"

log "fetching origin"
git fetch --prune --tags origin

if git rev-parse --verify --quiet "origin/${REF}^{commit}" >/dev/null; then
  SHA="$(git rev-parse "origin/${REF}^{commit}")"
elif git rev-parse --verify --quiet "${REF}^{commit}" >/dev/null; then
  SHA="$(git rev-parse "${REF}^{commit}")"
else
  echo "ref not found: ${REF}" >&2
  exit 1
fi

log "checking out ${REF} (${SHA})"
git checkout --force --detach "$SHA"
git clean -fdq

if [[ $BUILD -eq 1 ]]; then
  log "building release (jobs=${JOBS})"
  PATH="$(dirname "$CARGO"):${PATH}"
  RASKOL_GIT_SHA="$SHA" CARGO_BUILD_JOBS="$JOBS" "$CARGO" build --release --locked \
    -p raskol-server -p raskol-migration

  log "installing binaries into ${BIN_DIR}"
  install -d -m 0755 "$BIN_DIR"
  install -m 0755 target/release/raskol-server "${BIN_DIR}/raskol-server.new"
  install -m 0755 target/release/raskol-migration "${BIN_DIR}/raskol-migration.new"
  if [[ -f "${BIN_DIR}/raskol-server" ]]; then
    cp -f "${BIN_DIR}/raskol-server" "${BIN_DIR}/raskol-server.prev"
  fi
  mv -f "${BIN_DIR}/raskol-server.new" "${BIN_DIR}/raskol-server"
  mv -f "${BIN_DIR}/raskol-migration.new" "${BIN_DIR}/raskol-migration"
fi

if [[ ! -x "${BIN_DIR}/raskol-server" ]]; then
  echo "no binary at ${BIN_DIR}/raskol-server; run without --no-build" >&2
  exit 1
fi

if [[ $MIGRATE -eq 1 ]]; then
  log "running migrations"
  set -a
  # shellcheck disable=SC1090
  . "$ENV_FILE"
  set +a
  "${BIN_DIR}/raskol-migration" up
fi

log "restarting ${SERVICE}"
systemctl restart "$SERVICE"

log "waiting for ${HEALTH_URL}"
for _ in $(seq 1 30); do
  if body="$(curl -fsS -m 2 "$HEALTH_URL" 2>/dev/null)"; then
    printf 'healthy: %s\n' "$body"
    printf 'deployed %s @ %s\n' "$REF" "$SHA"
    exit 0
  fi
  sleep 2
done

log "health check failed; rolling back"
if [[ -f "${BIN_DIR}/raskol-server.prev" ]]; then
  install -m 0755 "${BIN_DIR}/raskol-server.prev" "${BIN_DIR}/raskol-server"
  systemctl restart "$SERVICE"
fi
journalctl -u "$SERVICE" -n 60 --no-pager || true
exit 1
