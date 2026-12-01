#!/usr/bin/env bash
# Builds the image from this checkout, starts deploy/docker/compose.yaml on a throwaway project,
# then checks health, frontend, login, an MCP token and a restart. Usage: [PANTRIUM_VERSION=v1.2.3] deploy/docker/test.sh
# The tested image stays tagged pantrium:test (the release workflow pushes that very image).
set -euo pipefail
cd "$(dirname "$0")"

port=${PANTRIUM_TEST_PORT:-8099}
export COMPOSE_PROJECT_NAME=pantrium-test PANTRIUM_IMAGE=pantrium:test PANTRIUM_PORT=$port
export POSTGRES_PASSWORD=test-password PANTRIUM_ALLOWED_HOSTS=localhost,127.0.0.1
# Shown without its leading v (pantrium_server::version), like the release tag v1.2.3 → 1.2.3.
export PANTRIUM_VERSION=${PANTRIUM_VERSION:-docker-test}
dc() { docker compose --env-file /dev/null "$@"; }
fail() { echo "FAIL: $*" >&2; dc logs app >&2 || true; exit 1; }
trap 'dc down -v >/dev/null 2>&1 || true' EXIT

dc build app
dc up -d
base=http://localhost:$port
wait_health() {
  for _ in $(seq 60); do curl -fsS "$base/api/health" 2>/dev/null | grep -q '"ok":true' && return; sleep 1; done
  fail "health"
}
wait_health
[ "$(curl -fsS "$base/api/health" | jq -r .version)" = "${PANTRIUM_VERSION#v}" ] || fail "version not embedded"
curl -fsS "$base/" | grep -q '<div id="app">' || fail "frontend not served"
[ "$(curl -s -o /dev/null -w '%{http_code}' "$base/api/goals")" = 401 ] || fail "anonymous access not refused"

echo 'mot de passe de test' | dc exec -T app pantrium-server set-password moi@exemple.fr
login() { curl -s -o /dev/null -w '%{http_code}' -H 'content-type: application/json' \
  -d '{"email":"moi@exemple.fr","password":"mot de passe de test"}' "$base/api/auth/login"; }
[ "$(login)" = 200 ] || fail "login"
token=$(dc exec -T app pantrium-server create-token moi@exemple.fr test)
[[ "$token" == pnt_* ]] || fail "create-token printed: $token"
init='{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"0"}}}'
mcp() { curl -s -o /dev/null -w '%{http_code}' -H 'content-type: application/json' \
  -H 'accept: application/json, text/event-stream' "$@" -d "$init" "$base/mcp"; }
[ "$(mcp -H "authorization: Bearer $token")" = 200 ] || fail "MCP with token"
[ "$(mcp)" = 401 ] || fail "MCP without token not refused"

# Data survives recreating the containers (named volume).
dc down
dc up -d
wait_health
[ "$(login)" = 200 ] || fail "login after restart"
echo "docker test OK"
