#!/usr/bin/env bash
# Runs deploy/install/pantrium-install.sh the way the community-scripts engine does inside a new
# LXC (their real lxc/install.func in FUNCTIONS_FILE_PATH), in the Debian 13 systemd container of
# install-test.sh, twice: answers typed (stdin standing in for the terminal), then unattended
# (no terminal: defaults and a generated password). It installs the latest GitHub release.
# Not covered: the host side (deploy/ct/pantrium.sh, the wizard, pct), which needs Proxmox.
# Usage: deploy/test/ct-install-test.sh
set -euo pipefail
cd "$(dirname "$0")/../.."

core=${COMMUNITY_SCRIPTS_CORE_URL:-https://raw.githubusercontent.com/community-scripts/core/main}
img=pantrium-install-test
docker build -q -t "$img" deploy/test >/dev/null
funcs=$(curl -fsSL "$core/lxc/install.func")
cid=""
trap '[ -z "$cid" ] || docker rm -f "$cid" >/dev/null' EXIT
# run_case runs in a subshell (no EXIT trap there): fail removes its container itself.
fail() { echo "FAIL: $*" >&2; [ -z "$cid" ] || docker rm -f "$cid" >/dev/null; exit 1; }

# run_case <name> <user> <password or empty when generated> <stdin ok: 1|0> [answers...]
run_case() {
  local name=$1 user=$2 pw=$3 stdin_ok=$4
  shift 4
  printf '\n== %s\n' "$name" >&2
  cid=$(docker run -d --privileged --cgroupns=private --tmpfs /run --tmpfs /run/lock --hostname pantrium "$img")
  x() { docker exec -i "$cid" bash -c "$1"; }
  state() { x 'systemctl is-system-running' 2>/dev/null || true; }
  for _ in $(seq 60); do [[ "$(state)" =~ running|degraded ]] && break; sleep 1; done
  docker cp deploy "$cid:/repo-deploy"

  local out
  out=$(printf '%s\n' "$@" | docker exec -i \
    -e FUNCTIONS_FILE_PATH="$funcs" -e COMMUNITY_SCRIPTS_URL=file:///repo-deploy \
    -e COMMUNITY_SCRIPTS_CORE_URL="$core" -e CS_STDIN_OK="$stdin_ok" -e DIAGNOSTICS=no -e VERBOSE=no \
    -e APPLICATION=Pantrium -e app=pantrium -e tz=Europe/Paris -e PASSWORD= -e SSH_ROOT=no \
    -e CTTYPE=1 -e PCT_OSTYPE=debian -e PCT_OSVERSION=13 -e CACHER=no -e DISABLEIPV6=no \
    "$cid" bash /repo-deploy/install/pantrium-install.sh 2>&1) || { echo "$out" >&2; fail "$name: install script"; }
  echo "$out" | tail -n 8 >&2
  if [ -z "$pw" ]; then
    pw=$(echo "$out" | sed -n "s/.*Mot de passe généré pour $user : \([A-Za-z0-9]*\).*/\1/p")
    [ ${#pw} = 16 ] || fail "$name: no generated password printed"
  fi
  local domain
  domain=$(x 'sed -n "s/^PANTRIUM_ALLOWED_HOSTS=\([^,]*\),.*/\1/p" /etc/pantrium.env')
  x 'curl -fsS http://localhost/api/health' | grep -q '"ok":true' || fail "$name: health"
  local code
  # Logs in with the release this test installs (the latest published one): `email` since 0.10,
  # `name` before (422 on the unknown field).
  local field
  for field in email name; do
    code=$(x "curl -s -o /dev/null -w '%{http_code}' -H 'content-type: application/json' -H 'Host: $domain' -d '{\"$field\":\"$user\",\"password\":\"$pw\"}' http://localhost/api/auth/login")
    [ "$code" = 422 ] || break
  done
  [ "$code" = 200 ] || fail "$name: login as $user returned $code"
  x 'grep -q pantrium-update /usr/bin/update' || fail "$name: /usr/bin/update does not run pantrium-update"
  x 'update --check' >/dev/null || fail "$name: update --check"
  echo "$domain"
  docker rm -f "$cid" >/dev/null
  cid=""
}

d=$(run_case "answers typed" alice@exemple.fr 'mot de passe de test' 1 pantrium.test alice@exemple.fr 'mot de passe de test' 'mot de passe de test' | tail -n 1)
[ "$d" = pantrium.test ] || fail "typed domain not used: $d"
d=$(run_case "unattended" moi@pantrium.local '' 0 </dev/null | tail -n 1)
[ "$d" = pantrium.lan ] || fail "default domain not used: $d"
echo "ct install test OK"
