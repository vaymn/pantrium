#!/usr/bin/env bash
# Runs the browser tests locally: a throwaway database on the dev PostgreSQL (docker compose),
# a server on :8090, and Playwright in its official Docker image (no browser deps on the host).
set -euo pipefail
cd "$(dirname "$0")/.."
db=pantrium_e2e
export DATABASE_URL="postgres://pantrium:pantrium@localhost:5432/$db"
export PANTRIUM_BIND=127.0.0.1:8090 PANTRIUM_STATIC_DIR=frontend/dist PANTRIUM_SECURE_COOKIE=false \
       PANTRIUM_ALLOWED_HOSTS=localhost PANTRIUM_TZ=Europe/Paris RUST_LOG=warn

# The dev database container (docker compose, any worktree): the one publishing port 5432.
db_container=${DB_CONTAINER:-$(docker ps --filter publish=5432 --format '{{.Names}}' | head -n 1)}
[ -n "$db_container" ] || { echo "no PostgreSQL container on :5432 (run: docker compose up -d)" >&2; exit 1; }
psql_admin() { docker exec "$db_container" psql -U pantrium -d postgres -qc "$1"; }
psql_admin "DROP DATABASE IF EXISTS $db" && psql_admin "CREATE DATABASE $db"

[ -d frontend/node_modules ] || (cd frontend && npm ci --silent)
(cd frontend && npm run build >/dev/null)
cargo build -q -p pantrium-server
server="${CARGO_TARGET_DIR:-target}/debug/pantrium-server"
echo 'mot de passe e2e' | "$server" set-password e2e 2>/dev/null
"$server" & pid=$!
trap 'kill $pid 2>/dev/null' EXIT
for _ in $(seq 30); do curl -sf localhost:8090/api/health >/dev/null && break; sleep 0.5; done

(cd e2e && npm ci --silent)
docker run --rm --network host -e PANTRIUM_URL=http://localhost:8090 -e CI \
  -v "$PWD/e2e:/e2e" -w /e2e mcr.microsoft.com/playwright:v1.49.1-noble npx playwright test "$@"
