#!/usr/bin/env bash
# Runs deploy/install/pantrium-install.sh the way the community-scripts engine does inside a new
# LXC (their real lxc/install.func in FUNCTIONS_FILE_PATH, answers on stdin), in the Debian 13
# systemd container of install-test.sh. It installs the latest GitHub release.
# Usage: deploy/test/ct-install-test.sh
set -euo pipefail
cd "$(dirname "$0")/../.."

core=${COMMUNITY_SCRIPTS_CORE_URL:-https://raw.githubusercontent.com/community-scripts/core/main}
img=pantrium-install-test
docker build -q -t "$img" deploy/test >/dev/null
cid=$(docker run -d --privileged --cgroupns=private --tmpfs /run --tmpfs /run/lock --hostname pantrium "$img")
trap 'docker rm -f "$cid" >/dev/null' EXIT
x() { docker exec -i "$cid" bash -c "$1"; }
fail() { echo "FAIL: $*" >&2; exit 1; }
state() { x 'systemctl is-system-running' 2>/dev/null || true; }
for _ in $(seq 60); do [[ "$(state)" =~ running|degraded ]] && break; sleep 1; done

docker cp deploy "$cid:/repo-deploy"
funcs=$(curl -fsSL "$core/lxc/install.func")
# Answers: domain, app user, password, confirmation.
printf 'pantrium.test\nmoi\nmot de passe de test\nmot de passe de test\n' |
  docker exec -i \
    -e FUNCTIONS_FILE_PATH="$funcs" -e COMMUNITY_SCRIPTS_URL=file:///repo-deploy \
    -e COMMUNITY_SCRIPTS_CORE_URL="$core" -e DIAGNOSTICS=no -e VERBOSE=no \
    -e APPLICATION=Pantrium -e app=pantrium -e tz=Europe/Paris -e PASSWORD= -e SSH_ROOT=no \
    -e CTTYPE=1 -e PCT_OSTYPE=debian -e PCT_OSVERSION=13 -e CACHER=no -e DISABLEIPV6=no \
    "$cid" bash /repo-deploy/install/pantrium-install.sh || fail "install script"

x 'curl -fsS http://localhost/api/health' | grep -q '"ok":true' || fail "health"
code=$(x "curl -s -o /dev/null -w '%{http_code}' -H 'content-type: application/json' -d '{\"name\":\"moi\",\"password\":\"mot de passe de test\"}' -H \"Host: pantrium.test\" http://localhost/api/auth/login")
[ "$code" = 200 ] || fail "login returned $code"
x 'grep -q pantrium-update /usr/bin/update' || fail "/usr/bin/update does not run pantrium-update"
x 'update --check' || fail "update --check"
echo "ct install test OK"
