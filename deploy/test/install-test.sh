#!/usr/bin/env bash
# End-to-end test of deploy/install.sh and pantrium-update in a Debian 13 container running
# systemd (like the LXC): fresh install, plain HTTP on port 80, login, MCP token, backup, then
# upgrades: same version, forced reinstall, --rollback, and a broken release rolled back.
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

step "fresh install (pantrium-update --file, non-interactive like the Proxmox script)"
docker cp "$tarball" "$cid:/root/release.tar.gz"
if [ -f "$tarball.sha256" ]; then
  # The checksum names the archive: copy it under the same name.
  docker cp "$tarball" "$cid:/root/$(basename "$tarball")"
  docker cp "$tarball.sha256" "$cid:/root/$(basename "$tarball").sha256"
  x "cmp /root/release.tar.gz /root/$(basename "$tarball")"
  first=/root/$(basename "$tarball")
else
  first=/root/release.tar.gz
fi
x 'mkdir -p /root/rel && tar xzf /root/release.tar.gz -C /root/rel --strip-components=1'
x 'apt-get update -qq && apt-get install -y -qq jq >/dev/null'
x "PANTRIUM_DOMAIN=$domain bash /root/rel/deploy/update.sh --file $first" </dev/null
x 'test -x /usr/local/bin/pantrium-update' || fail "pantrium-update not installed"
version=$(x 'cat /opt/pantrium/VERSION'); version=${version#v}

step "services"
for s in postgresql pantrium pantrium-backup.timer; do
  x "systemctl is-enabled --quiet $s" || fail "$s not enabled (would not survive a reboot)"
  x "systemctl is-active --quiet $s" || { x "systemctl status $s --no-pager | tail -20"; fail "$s not active"; }
done
[ "$(x 'stat -c "%a %U:%G" /etc/pantrium.env')" = "640 root:pantrium" ] || fail "env file permissions"
x 'systemctl list-unit-files caddy.service' | grep -q caddy && fail "Caddy installed"
[ "$(x 'stat -c %U /proc/$(systemctl show -p MainPID --value pantrium)')" = pantrium ] || fail "server not running as pantrium"

step "plain HTTP on port 80"
# The domain resolves to the container: Host header and MCP allowed hosts as in real use.
curl_in="curl -s --resolve $domain:80:127.0.0.1"
for _ in $(seq 30); do x "$curl_in http://$domain/api/health" | grep -q '"ok":true' && break; sleep 1; done
x "$curl_in http://$domain/api/health" | grep -q '"ok":true' || fail "health on port 80"
[ "$(x "$curl_in http://$domain/api/health" | jq -r .version)" = "$version" ] || fail "health does not report version $version"
[ "$(x "$curl_in -o /dev/null -w '%{http_code}' http://$domain/api/goals")" = 401 ] || fail "anonymous access not refused"
x "$curl_in http://$domain/" | grep -q '<div id="app">' || fail "frontend not served"

step "user, login, token"
run_app="runuser -u pantrium -- bash -c 'set -a; . /etc/pantrium.env; /opt/pantrium/bin/pantrium-server"
echo 'mot de passe de test' | x "$run_app set-password moi@exemple.fr'"
x "$run_app set-admin moi@exemple.fr'" >/dev/null || fail "set-admin failed"
code=$(x "$curl_in -o /dev/null -w '%{http_code}' -H 'content-type: application/json' -d '{\"email\":\"moi@exemple.fr\",\"password\":\"mot de passe de test\"}' http://$domain/api/auth/login")
[ "$code" = 200 ] || fail "login returned $code"
token=$(x "$run_app create-token moi@exemple.fr test'")
[[ "$token" == pnt_* ]] || fail "create-token printed: $token"
init='{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"0"}}}'
mcp="$curl_in -o /dev/null -w '%{http_code}' -H 'content-type: application/json' -H 'accept: application/json, text/event-stream' -d '$init' http://$domain/mcp"
[ "$(x "$mcp -H 'authorization: Bearer $token'")" = 200 ] || fail "MCP with token"
[ "$(x "$mcp")" = 401 ] || fail "MCP without token not refused"
# Through the container's IP too (allowed hosts list it).
ip=$(x "hostname -I | cut -d' ' -f1")
[ "$(x "curl -s -o /dev/null -w '%{http_code}' -H 'content-type: application/json' -H 'accept: application/json, text/event-stream' -H 'authorization: Bearer $token' -d '$init' http://$ip/mcp")" = 200 ] || fail "MCP through the IP"

step "backup"
x 'systemctl start pantrium-backup.service'
dump=$(x 'ls /var/backups/pantrium/*.dump' | head -n 1)
[ "$(x "stat -c %a $dump")" = 600 ] || fail "dump permissions"
[[ "$(x "pg_restore -l $dump")" == *"TABLE DATA public meals"* ]] || fail "dump content"

# Same version re-installed: checks idempotence (a real version bump with a new migration is
# exercised by the migrations running at each start).
step "upgrade re-run (idempotence)"
# A local edit of the env file must survive upgrades.
x 'echo "# local edit" >> /etc/pantrium.env'
before=$(x 'sha256sum /etc/pantrium.env')
x 'cd /root/rel && ./deploy/install.sh' </dev/null
[ "$(x 'sha256sum /etc/pantrium.env')" = "$before" ] || fail "upgrade touched the env file"
x 'systemctl is-active --quiet pantrium' || fail "pantrium not active after upgrade"
for _ in $(seq 30); do x "$curl_in http://$domain/api/health" | grep -q '"ok":true' && break; sleep 1; done
[ "$(x "$curl_in -o /dev/null -w '%{http_code}' -H 'content-type: application/json' -d '{\"email\":\"moi@exemple.fr\",\"password\":\"mot de passe de test\"}' http://$domain/api/auth/login")" = 200 ] \
  || fail "login after upgrade"

login_code() { x "$curl_in -o /dev/null -w '%{http_code}' -H 'content-type: application/json' -d '{\"email\":\"moi@exemple.fr\",\"password\":\"mot de passe de test\"}' http://$domain/api/auth/login"; }
psql_app() { docker exec "$cid" runuser -u postgres -- psql -d pantrium -tAc "$1"; }
meals() { psql_app 'SELECT count(*) FROM meals'; }

step "pantrium-update: same version does nothing"
out=$(x 'pantrium-update --file /root/release.tar.gz' </dev/null)
[[ "$out" == *"Déjà à jour"* ]] || fail "same version: $out"

step "pantrium-update: a failed dump cancels the upgrade"
x 'chmod 000 /var/backups/pantrium'
if x 'pantrium-update --force --file /root/release.tar.gz' </dev/null; then fail "upgrade went on without a dump"; fi
x 'chmod 700 /var/backups/pantrium'
x 'test ! -d /opt/pantrium.prev' || fail "failed dump left a previous version behind"
x 'systemctl is-active --quiet pantrium' || fail "failed dump stopped pantrium"

step "pantrium-update: upgrade to another version (no VERSION file yet = install before 0.9.0)"
# Same binaries labelled as an older install: the previous version must come back on rollback.
x 'rm /opt/pantrium/VERSION'
x 'pantrium-update --force --file /root/release.tar.gz' </dev/null
x 'test ! -f /opt/pantrium.prev/VERSION' || fail "previous version is not the VERSION-less install"
x 'ls /var/backups/pantrium/pre-update-*.dump' >/dev/null || fail "no pre-update dump"
x 'test -f /opt/pantrium.prev/DUMP' || fail "previous version not kept"
[ "$(login_code)" = 200 ] || fail "login after forced upgrade"

step "pantrium-update --rollback restores the database and the configuration"
x 'echo "# changed by the new version" >> /etc/pantrium.env'

psql_app "INSERT INTO meals (user_id, day, slot, name, kcal, protein, carbs, fat) SELECT id, CURRENT_DATE, 'lunch', 'after upgrade', 100, 1, 1, 1 FROM users" >/dev/null
[ "$(meals)" = 1 ] || fail "test meal not inserted"
x 'pantrium-update --rollback --yes' </dev/null
[ "$(meals)" = 0 ] || fail "rollback did not restore the pre-update dump"
x 'grep -q "changed by the new version" /etc/pantrium.env' && fail "rollback did not restore the env file"
x 'test ! -d /opt/pantrium.prev' || fail "previous version still there after rollback"
[ "$(login_code)" = 200 ] || fail "login after rollback"
x 'test ! -f /opt/pantrium/VERSION' || fail "rollback did not restore the previous installation"
x 'test ! -d /opt/pantrium/units' || fail "saved units left in /opt/pantrium"
x 'test ! -f /opt/pantrium/pantrium.env' || fail "saved env file left in /opt/pantrium"
[ "$(x 'stat -c "%a %U:%G" /etc/pantrium.env')" = "640 root:pantrium" ] || fail "env file permissions after rollback"
x 'cp /root/rel/VERSION /opt/pantrium/VERSION'   # back to a labelled install for the next step

step "broken release: automatic rollback"
psql_app "INSERT INTO meals (user_id, day, slot, name, kcal, protein, carbs, fat) SELECT id, CURRENT_DATE, 'lunch', 'kept', 100, 1, 1, 1 FROM users" >/dev/null
x 'rm -rf /root/broken && cp -r /root/rel /root/broken && echo v99.0.0 > /root/broken/VERSION
   printf "#!/bin/sh\nexit 1\n" > /root/broken/bin/pantrium-server
   tar czf /root/broken.tar.gz -C /root broken'
if x 'pantrium-update --file /root/broken.tar.gz' </dev/null; then fail "broken release reported as installed"; fi
[ "$(x 'cat /opt/pantrium/VERSION')" = "$(x 'cat /root/rel/VERSION')" ] || fail "version not restored after a failed upgrade"
x 'systemctl is-active --quiet pantrium' || fail "pantrium not running after automatic rollback"
[ "$(meals)" = 1 ] || fail "data lost by the automatic rollback"
[ "$(login_code)" = 200 ] || fail "login after automatic rollback"

# Last: it blocks logins from this address for a while.
step "forged X-Forwarded-For does not bypass login throttling"
for i in 1 2 3 4 5 6; do
  x "$curl_in -o /dev/null -H 'content-type: application/json' -H 'x-forwarded-for: 10.0.0.$i' -d '{\"email\":\"moi@exemple.fr\",\"password\":\"faux\"}' http://$domain/api/auth/login"
done
[ "$(x "$curl_in -o /dev/null -w '%{http_code}' -H 'content-type: application/json' -H 'x-forwarded-for: 10.0.0.99' -d '{\"email\":\"moi@exemple.fr\",\"password\":\"mot de passe de test\"}' http://$domain/api/auth/login")" = 429 ] \
  || fail "throttling bypassed with X-Forwarded-For"

printf '\nALL CHECKS PASSED\n'
