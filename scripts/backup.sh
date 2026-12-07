#!/usr/bin/env bash
set -euo pipefail

# Territorio — Copia de seguridad atómica (PostgreSQL + archivos privados)
BACKUP_ROOT="${1:-./backups}"
STAMP="$(date -u +%Y%m%d-%H%M%S)"
TARGET_DIR="${BACKUP_ROOT}/territorio-${STAMP}"

if [ -f ".env" ]; then
  set -a
  # shellcheck disable=SC1091
  . ./.env
  set +a
fi

POSTGRES_USER="${POSTGRES_USER:-territorio}"
POSTGRES_DB="${POSTGRES_DB:-territorio}"

mkdir -p "${TARGET_DIR}"

echo "[1/3] Exportando base de datos PostgreSQL/PostGIS..."
docker compose exec -T db pg_dump -U "${POSTGRES_USER}" -d "${POSTGRES_DB}" --format=custom --no-owner > "${TARGET_DIR}/db.dump"

echo "[2/3] Empaquetando archivos privados (/data/uploads)..."
docker compose exec -T api tar -czf - -C /data/uploads . > "${TARGET_DIR}/uploads.tar.gz"

echo "[3/3] Calculando sumas SHA-256..."
(
  cd "${TARGET_DIR}"
  sha256sum db.dump uploads.tar.gz > SHA256SUMS
)

echo "Backup completado en: ${TARGET_DIR}"
