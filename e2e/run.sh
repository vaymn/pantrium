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
echo 'mot de passe e2e' | "$server" set-password e2e@exemple.fr 2>/dev/null
# Administration (#144): an admin, and one account per project for it to reset.
echo 'mot de passe admin e2e' | "$server" set-password admin-e2e@exemple.fr 2>/dev/null
"$server" set-admin admin-e2e@exemple.fr 2>/dev/null
for p in desktop mobile-dark; do echo 'mot de passe cible e2e' | "$server" set-password "cible-$p@exemple.fr" 2>/dev/null; done
# A server left over on :8090 would answer instead of this build: refuse to test it.
if curl -sf localhost:8090/api/health >/dev/null; then echo "port 8090 already in use" >&2; exit 1; fi
"$server" 2>e2e/server.log & pid=$!
trap 'kill $pid 2>/dev/null' EXIT
for _ in $(seq 30); do curl -sf localhost:8090/api/health >/dev/null && break; sleep 0.5; done
kill -0 "$pid" 2>/dev/null && curl -sf localhost:8090/api/health >/dev/null \
  || { echo "server did not start:" >&2; cat e2e/server.log >&2; exit 1; }
# Reference foods for the tests, once the server has loaded the embedded file.
docker exec -i "$db_container" psql -U pantrium -d "$db" -q < e2e/foods.sql

(cd e2e && npm ci --silent)
# Run as the current user so results/ and report/ are not owned by root.
docker run --rm --network host --user "$(id -u):$(id -g)" -e HOME=/tmp -e PANTRIUM_URL=http://localhost:8090 -e CI \
  -v "$PWD/e2e:/e2e" -w /e2e mcr.microsoft.com/playwright:v1.49.1-noble npx playwright test "$@"
