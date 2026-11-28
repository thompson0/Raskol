#!/usr/bin/env bash
# Development bootstrap: env file, local keys, infrastructure, migrations, server.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

if ! command -v openssl >/dev/null 2>&1; then
  echo "openssl is required" >&2
  exit 1
fi

if [ ! -f .env ]; then
  echo "==> creating .env from .env.example"
  cp .env.example .env
  chmod 600 .env
fi

# Ensure key paths are active even in an existing .env.
sed -i 's/^# RASKOL_JWT_PRIVATE_KEY_PATH=/RASKOL_JWT_PRIVATE_KEY_PATH=/' .env
sed -i 's/^# RASKOL_JWT_PUBLIC_KEY_PATH=/RASKOL_JWT_PUBLIC_KEY_PATH=/' .env
sed -i 's/^# RASKOL_JWT_KID=/RASKOL_JWT_KID=/' .env

mkdir -p config
if [ ! -f config/jwt_private.pem ] || [ ! -f config/jwt_public.pem ]; then
  echo "==> generating local Ed25519 keys"
  openssl genpkey -algorithm ed25519 -out config/jwt_private.pem
  openssl pkey -in config/jwt_private.pem -pubout -out config/jwt_public.pem
fi

if ! grep -Eq '^RASKOL_MFA_ENCRYPTION_KEY=.+' .env; then
  echo "==> generating local MFA encryption key"
  MFA_KEY="$(openssl rand -base64 32)"
  sed -i '/^# RASKOL_MFA_ENCRYPTION_KEY=/d' .env
  printf '\nRASKOL_MFA_ENCRYPTION_KEY=%s\n' "$MFA_KEY" >> .env
fi

# Migrate an .env created before the SeaweedFS switch.
sed -i 's|^S3_ENDPOINT=http://127.0.0.1:9000$|S3_ENDPOINT=http://127.0.0.1:8333|' .env
sed -i 's/^S3_ACCESS_KEY=minioadmin$/S3_ACCESS_KEY=raskol/' .env
sed -i 's/^S3_SECRET_KEY=minioadmin_dev_change_me$/S3_SECRET_KEY=raskol_dev_secret_change_me/' .env

set -a
# shellcheck disable=SC1091
. ./.env
set +a

echo "==> starting infrastructure"
docker compose up -d --wait --remove-orphans postgres redis seaweedfs coturn
docker compose run --rm seaweedfs-init

echo "==> applying migrations"
cargo run -q -p raskol-migration -- up

echo "==> starting raskol-server on ${RASKOL_SERVER_HOST:-0.0.0.0}:${RASKOL_SERVER_PORT:-8080}"
exec cargo run -q -p raskol-server
