#!/usr/bin/env bash
set -euo pipefail

# Territorio — Restauración verificada desde copia de seguridad
if [ $# -lt 1 ]; then
  echo "Uso: $0 <ruta-directorio-backup>"
  exit 1
fi

BACKUP_DIR="$1"
if [ -f ".env" ]; then
  set -a
  # shellcheck disable=SC1091
  . ./.env
  set +a
fi

POSTGRES_USER="${POSTGRES_USER:-territorio}"
POSTGRES_DB="${POSTGRES_DB:-territorio}"

if [ ! -f "${BACKUP_DIR}/db.dump" ] || [ ! -f "${BACKUP_DIR}/uploads.tar.gz" ] || [ ! -f "${BACKUP_DIR}/SHA256SUMS" ]; then
  echo "Error: el directorio '${BACKUP_DIR}' no contiene db.dump, uploads.tar.gz y SHA256SUMS."
  exit 1
fi

echo "[1/5] Verificando integridad SHA-256..."
(
  cd "${BACKUP_DIR}"
  sha256sum -c SHA256SUMS
)

echo "[2/5] Deteniendo servicio api durante la restauración..."
docker compose stop api

echo "[3/5] Restaurando PostgreSQL/PostGIS..."
docker compose exec -T db pg_restore -U "${POSTGRES_USER}" -d "${POSTGRES_DB}" --clean --if-exists --no-owner < "${BACKUP_DIR}/db.dump"

echo "[4/5] Restaurando archivos privados (/data/uploads)..."
docker compose run --rm -T --no-deps --entrypoint sh api -c "rm -rf /data/uploads/* && tar -xzf - -C /data/uploads" < "${BACKUP_DIR}/uploads.tar.gz"

echo "[5/5] Reiniciando api y verificando disponibilidad..."
docker compose start api
for _ in $(seq 1 20); do
  if docker compose exec -T api curl -fsS http://127.0.0.1:3000/api/v1/ready >/dev/null 2>&1; then
    echo "Restauración completada y servicio listo."
    exit 0
  fi
  sleep 2
done

echo "Advertencia: api tardó en responder /ready; revisa 'docker compose logs api'."
exit 1
