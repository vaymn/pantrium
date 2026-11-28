#!/usr/bin/env bash
# End-to-end test of deploy/install.sh in a Debian 13 container running systemd (like the LXC):
# fresh install, HTTPS through Caddy, login, MCP token, backup, then an upgrade re-run.
# Usage: deploy/test/install-test.sh [release.tar.gz]   (builds a release when omitted)
set -euo pipefail
cd "$(dirname "$0")/../.."

tarball=${1:-$(./deploy/build-release.sh | tail -n 1)}
[ -f "$tarball" ] || { echo "no release archive: $tarball" >&2; exit 1; }
domain=pantrium.test
img=pantrium-install-test

docker build -q -t "$img" deploy/test >/dev/null
# Private cgroup namespace: the recommended setup for systemd >= 248 on cgroup v2.
cid=$(docker run -d --privileged --cgroupns=private --tmpfs /run --tmpfs /run/lock "$img")
trap 'docker rm -f "$cid" >/dev/null' EXIT
x() { docker exec -i "$cid" bash -c "$1"; }
step() { printf '\n== %s\n' "$*"; }
fail() { echo "FAIL: $*" >&2; exit 1; }

state() { x 'systemctl is-system-running' 2>/dev/null || true; }
for _ in $(seq 60); do [[ "$(state)" =~ running|degraded ]] && break; sleep 1; done
[[ "$(state)" =~ running|degraded ]] || fail "systemd did not come up: $(state)"

step "fresh install"
docker cp "$tarball" "$cid:/root/release.tar.gz"
x 'mkdir -p /root/rel && tar xzf /root/release.tar.gz -C /root/rel --strip-components=1'
# Answers: domain, then TLS mode (empty = default, tls internal).
printf '%s\n\n' "$domain" | x 'cd /root/rel && ./deploy/install.sh'

step "services"
for s in postgresql pantrium caddy pantrium-backup.timer; do
  x "systemctl is-enabled --quiet $s" || fail "$s not enabled (would not survive a reboot)"
  x "systemctl is-active --quiet $s" || { x "systemctl status $s --no-pager | tail -20"; fail "$s not active"; }
done
[ "$(x 'stat -c "%a %U:%G" /etc/pantrium.env')" = "640 root:pantrium" ] || fail "env file permissions"
[[ "$(x 'cat /etc/caddy/Caddyfile')" == *"tls internal"* ]] || fail "tls internal missing from Caddyfile"
caddy_pid=$(x 'systemctl show -p MainPID --value caddy')
[ "${caddy_pid:-0}" -gt 0 ] || fail "no Caddy process"
[[ "$(x "tr '\\0' '\\n' </proc/$caddy_pid/environ")" == *DATABASE_URL=* ]] && fail "Caddy sees the database URL"

step "HTTPS through Caddy"
curl_in="curl -sk --resolve $domain:443:127.0.0.1"
for _ in $(seq 30); do x "$curl_in https://$domain/api/health" | grep -q '"ok":true' && break; sleep 1; done
x "$curl_in https://$domain/api/health" | grep -q '"ok":true' || fail "health through Caddy"
[ "$(x "$curl_in -o /dev/null -w '%{http_code}' https://$domain/api/goals")" = 401 ] || fail "anonymous access not refused"
x "$curl_in https://$domain/" | grep -q '<div id="app">' || fail "frontend not served"

step "user, login, token"
run_app="runuser -u pantrium -- bash -c 'set -a; . /etc/pantrium.env; /opt/pantrium/bin/pantrium-server"
echo 'mot de passe de test' | x "$run_app set-password moi'"
code=$(x "$curl_in -o /dev/null -w '%{http_code}' -H 'content-type: application/json' -d '{\"name\":\"moi\",\"password\":\"mot de passe de test\"}' https://$domain/api/auth/login")
[ "$code" = 200 ] || fail "login returned $code"
token=$(x "$run_app create-token moi test'")
[[ "$token" == pnt_* ]] || fail "create-token printed: $token"
init='{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"0"}}}'
mcp="$curl_in -o /dev/null -w '%{http_code}' -H 'content-type: application/json' -H 'accept: application/json, text/event-stream' -d '$init' https://$domain/mcp"
[ "$(x "$mcp -H 'authorization: Bearer $token'")" = 200 ] || fail "MCP with token"
[ "$(x "$mcp")" = 401 ] || fail "MCP without token not refused"

step "backup"
x 'systemctl start pantrium-backup.service'
dump=$(x 'ls /var/backups/pantrium/*.dump' | head -n 1)
[ "$(x "stat -c %a $dump")" = 600 ] || fail "dump permissions"
[[ "$(x "pg_restore -l $dump")" == *"TABLE DATA public meals"* ]] || fail "dump content"

# Same version re-installed: checks idempotence (a real version bump with a new migration is
# exercised by the migrations running at each start).
step "upgrade re-run (idempotence)"
# A local edit of the Caddyfile (e.g. switching TLS mode) must survive upgrades.
x 'echo "# local edit" >> /etc/caddy/Caddyfile'
before=$(x 'sha256sum /etc/pantrium.env /etc/caddy/Caddyfile')
x 'cd /root/rel && ./deploy/install.sh' </dev/null
[ "$(x 'sha256sum /etc/pantrium.env /etc/caddy/Caddyfile')" = "$before" ] || fail "upgrade touched env file or Caddyfile"
x 'systemctl is-active --quiet pantrium' || fail "pantrium not active after upgrade"
x 'systemctl is-active --quiet caddy' || fail "caddy not active after upgrade"
for _ in $(seq 30); do x "$curl_in https://$domain/api/health" | grep -q '"ok":true' && break; sleep 1; done
[ "$(x "$curl_in -o /dev/null -w '%{http_code}' -H 'content-type: application/json' -d '{\"name\":\"moi\",\"password\":\"mot de passe de test\"}' https://$domain/api/auth/login")" = 200 ] \
  || fail "login after upgrade"

printf '\nALL CHECKS PASSED\n'
