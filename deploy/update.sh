#!/usr/bin/env bash
# pantrium-update: installs or upgrades Pantrium from a GitHub release (or a local archive),
# with a database dump before any change, a health check after, and an automatic rollback when
# the new version does not come up. Installed as /usr/local/bin/pantrium-update by install.sh.
#
#   pantrium-update                 latest release (first install when nothing is installed)
#   pantrium-update v0.9.0          a given release
#   pantrium-update --file X.tar.gz a local archive (copied with scp); checks X.tar.gz.sha256 if present
#   pantrium-update --check         installed vs latest version, changes nothing
#   pantrium-update --rollback      back to the previous version and its pre-update dump
#   --force                         reinstall even when the version is the same
#   --yes                           no confirmation for --rollback
#
# Configuration: /etc/pantrium-update.env (root only), PANTRIUM_REPO=owner/name and
# GITHUB_TOKEN=<fine-grained token, contents:read> while the repository is private.
# A first install takes PANTRIUM_DOMAIN from the environment (else install.sh asks).
set -euo pipefail
# Errors inside $( ) must stop the script too (a failed pg_dump would otherwise go unnoticed).
shopt -s inherit_errexit

prefix=/opt/pantrium
prev=/opt/pantrium.prev
backups=/var/backups/pantrium
conf=/etc/pantrium-update.env
env_file=/etc/pantrium.env
keep_dumps=5

die() { echo "pantrium-update: $*" >&2; exit 1; }
say() { printf '== %s\n' "$*"; }
# v0.9.0 and 0.9.0 are the same version.
norm() { local v=${1#v}; echo "$v"; }

installed() { if [ -f "$prefix/VERSION" ]; then norm "$(cat "$prefix/VERSION")"; fi; }

github() { # github <path> [curl args...]: GitHub API call with the token when there is one
  local path=$1; shift
  # The token goes to curl through stdin, never on the command line (visible in ps).
  local cfg=""
  [ -n "${GITHUB_TOKEN:-}" ] && cfg="header = \"Authorization: Bearer $GITHUB_TOKEN\""
  printf '%s\n' "$cfg" | curl -fsSL --retry 2 --config - -H "X-GitHub-Api-Version: 2022-11-28" "$@" "https://api.github.com/repos/$PANTRIUM_REPO$path"
}

release_json() { # release_json [tag]
  if [ -n "${1:-}" ]; then github "/releases/tags/v$(norm "$1")"; else github /releases/latest; fi \
    || die "release introuvable sur $PANTRIUM_REPO (token GitHub absent, expiré ou sans accès ?)"
}

download_asset() { # download_asset <release json> <asset name> <dest>
  local id
  id=$(jq -r --arg n "$2" '.assets[]? | select(.name == $n) | .id' <<<"$1")
  [ -n "$id" ] || die "fichier $2 absent de la release"
  github "/releases/assets/$id" -H "Accept: application/octet-stream" -o "$3"
}

# The server answers on PANTRIUM_BIND (0.0.0.0:80 once installed) with its compiled version.
wait_healthy() { # wait_healthy <expected version> [any]: "any" also accepts a build without a version
  local bind url body
  bind=$(sed -n 's/^PANTRIUM_BIND=//p' "$env_file" 2>/dev/null | tail -n 1)
  bind=${bind:-127.0.0.1:8080}
  url="http://${bind/0.0.0.0/127.0.0.1}/api/health"
  for _ in $(seq 30); do
    body=$(curl -fsS --max-time 2 "$url" 2>/dev/null || true)
    if [ -n "$body" ]; then
      local got
      got=$(jq -r '.version // "null"' <<<"$body" 2>/dev/null || echo "")
      [ "$got" = "$1" ] && return 0
      # Rolling back to an install from before 0.9.0 (no VERSION file, or a build reporting no
      # version): ok is enough.
      if [ "${2:-}" = any ] && { [ -z "$1" ] || [ "$got" = null ]; } && [ "$(jq -r .ok <<<"$body")" = true ]; then return 0; fi
    fi
    sleep 1
  done
  echo "réponse de $url : ${body:-aucune}" >&2
  return 1
}

db_name() { sed -n 's|^DATABASE_URL=.*/\([^/?]*\).*$|\1|p' "$env_file" | tail -n 1; }

dump_db() { # dump_db <label> -> prints the dump path
  local f
  f="$backups/pre-update-$1-$(date +%F-%H%M%S).dump"
  runuser -u pantrium -- bash -c "umask 077; set -a; . $env_file; pg_dump -Fc --dbname=\"\$DATABASE_URL\" -f '$f'" >&2 \
    || die "pg_dump a échoué : mise à jour annulée, rien n'a été modifié"
  [ -s "$f" ] || die "dump vide ($f) : mise à jour annulée, rien n'a été modifié"
  # Kept apart from the nightly rotation (pantrium-*.dump): the last $keep_dumps only.
  ls -1t "$backups"/pre-update-*.dump | tail -n +$((keep_dumps + 1)) | xargs -r rm --
  echo "$f"
}

restore_db() { # restore_db <dump>: recreates the database, so tables added by a migration go too
  local db
  db=$(db_name)
  [ -n "$db" ] || die "nom de base introuvable dans $env_file"
  # --force: the nightly backup or a psql session may still be connected.
  runuser -u postgres -- dropdb --if-exists --force "$db" \
    && runuser -u postgres -- createdb -O pantrium "$db" \
    && runuser -u pantrium -- bash -c "set -a; . $env_file; pg_restore --no-owner --exit-on-error --dbname=\"\$DATABASE_URL\" '$1'" \
    || die "restauration de la base impossible ; service arrêté. À la main : recréer la base $db (dropdb --force, createdb -O pantrium) puis pg_restore --no-owner $1 en tant que pantrium, remettre $prev à la place de $prefix et systemctl start pantrium"
}

# Puts the previous version back: binaries and static files, then the database as dumped just
# before the upgrade (migrations of the new version may already have run).
rollback() {
  [ -d "$prev" ] || die "aucune version précédente dans $prev"
  local dump=""
  [ -f "$prev/DUMP" ] && dump=$(cat "$prev/DUMP")
  # Check before stopping anything.
  if [ -n "$dump" ] && [ ! -s "$dump" ]; then die "dump $dump introuvable : rien n'a été modifié"; fi
  systemctl stop pantrium
  if [ -n "$dump" ]; then
    say "restauration de la base ($dump)"
    restore_db "$dump"
  fi
  say "retour à $(cat "$prev/VERSION" 2>/dev/null || echo 'version inconnue')"
  rm -rf "$prefix.failed" && mv "$prefix" "$prefix.failed"
  mv "$prev" "$prefix"
  rm -f "$prefix/DUMP"
  # The previous version's systemd units, configuration and Caddy state, saved with it
  # (pantrium-update itself stays the newest).
  if [ -d "$prefix/units" ]; then
    install -m 0644 "$prefix"/units/* /etc/systemd/system/
    rm -rf "$prefix/units"
    systemctl daemon-reload
  fi
  if [ -f "$prefix/pantrium.env" ]; then
    install -m 0640 -o root -g pantrium "$prefix/pantrium.env" "$env_file"
    rm -f "$prefix/pantrium.env"
  fi
  if [ -f "$prefix/CADDY" ]; then
    rm -f "$prefix/CADDY"
    systemctl enable --now caddy.service >/dev/null
  fi
  systemctl reset-failed pantrium 2>/dev/null || true
  systemctl start pantrium
  local v
  v=$(installed)
  if wait_healthy "$v" any; then
    rm -rf "$prefix.failed"
    say "version ${v:-précédente} rétablie"
  else
    die "la version précédente ne répond pas non plus : journalctl -u pantrium -n 50"
  fi
}

main() {
  local mode=install want="" file="" force=false yes=false
  while [ $# -gt 0 ]; do
    case $1 in
      --check) mode=check ;;
      --rollback) mode=rollback ;;
      --file) [ $# -ge 2 ] || die "--file attend une archive"; file=$2; shift ;;
      --force) force=true ;;
      --yes|-y) yes=true ;;
      -h|--help) sed -n '2,17p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
      v[0-9]*|[0-9]*) want=$1 ;;
      *) die "argument inconnu : $1 (--help)" ;;
    esac
    shift
  done
  [ "$(id -u)" = 0 ] || die "à lancer en root"
  { command -v jq && command -v curl; } >/dev/null || die "jq et curl sont nécessaires (apt install jq curl)"
  # shellcheck disable=SC1090
  if [ -f "$conf" ]; then set -a; . "$conf"; set +a; fi
  PANTRIUM_REPO=${PANTRIUM_REPO:-vaymn/pantrium}

  local current
  current=$(installed)

  if [ "$mode" = rollback ]; then
    [ -d "$prev" ] || die "aucune version précédente à rétablir"
    echo "Retour de ${current:-?} à $(cat "$prev/VERSION" 2>/dev/null || echo '?')."
    [ -f "$prev/DUMP" ] && echo "La base sera restaurée depuis $(cat "$prev/DUMP") : les saisies faites depuis la mise à jour seront perdues."
    if ! $yes; then
      local ok
      read -rp "Continuer ? [o/N] " ok
      [[ "$ok" =~ ^[oOyY] ]] || die "annulé"
    fi
    rollback
    return
  fi

  local rel="" latest
  if [ -z "$file" ]; then
    rel=$(release_json "$want")
    latest=$(norm "$(jq -r .tag_name <<<"$rel")")
  fi

  if [ "$mode" = check ]; then
    [ -z "$file" ] || die "--check interroge GitHub : pas de --file"
    echo "installée : ${current:-aucune}"
    echo "disponible : $latest"
    [ "$current" = "$latest" ] && echo "à jour" || echo "mise à jour disponible : pantrium-update"
    return
  fi

  # Global on purpose: the EXIT trap runs after main has returned.
  work=$(mktemp -d /tmp/pantrium-update.XXXXXX)
  trap 'rm -rf "$work"' EXIT
  if [ -n "$file" ]; then
    [ -f "$file" ] || die "archive introuvable : $file"
    if [ -f "$file.sha256" ]; then
      (cd "$(dirname "$file")" && sha256sum --quiet -c "$(basename "$file").sha256") || die "somme sha256 incorrecte"
    fi
    cp "$file" "$work/release.tar.gz"
  else
    local name="pantrium-v$latest.tar.gz"
    say "téléchargement de v$latest"
    download_asset "$rel" "$name" "$work/$name"
    download_asset "$rel" "$name.sha256" "$work/$name.sha256"
    (cd "$work" && sha256sum --quiet -c "$name.sha256") || die "somme sha256 incorrecte"
    mv "$work/$name" "$work/release.tar.gz"
  fi
  mkdir "$work/rel"
  tar xzf "$work/release.tar.gz" -C "$work/rel" --strip-components=1
  [ -x "$work/rel/deploy/install.sh" ] || die "archive invalide (pas de deploy/install.sh)"
  local new
  new=$(norm "$(cat "$work/rel/VERSION")")

  if [ "$new" = "$current" ] && ! $force; then
    echo "Déjà à jour ($current)."
    return
  fi

  # First install: nothing to save or roll back. An install without VERSION (before 0.9.0)
  # is upgraded like any other.
  if [ ! -f "$env_file" ]; then
    say "première installation de $new"
    "$work/rel/deploy/install.sh"
    wait_healthy "$new" || die "le serveur ne répond pas : journalctl -u pantrium -n 50"
    say "Pantrium $new installé"
    return
  fi

  current=${current:-inconnue}
  say "mise à jour $current -> $new"
  say "sauvegarde de la base"
  local dump
  dump=$(dump_db "$current")
  echo "   $dump"
  rm -rf "$prev"
  cp -a "$prefix" "$prev"
  echo "$dump" > "$prev/DUMP"
  mkdir -p "$prev/units"
  cp /etc/systemd/system/pantrium.service /etc/systemd/system/pantrium-backup.service \
    /etc/systemd/system/pantrium-backup.timer "$prev/units/"
  # A new version may convert the configuration (0.9.1 drops Caddy): keep what to put back.
  cp -p "$env_file" "$prev/pantrium.env"
  if systemctl is-enabled --quiet caddy 2>/dev/null; then touch "$prev/CADDY"; fi

  if "$work/rel/deploy/install.sh" && wait_healthy "$new"; then
    say "Pantrium $new installé (retour possible : pantrium-update --rollback)"
    return
  fi
  echo "La nouvelle version ne démarre pas, retour à $current." >&2
  journalctl -u pantrium -n 20 --no-pager >&2 || true
  rollback
  exit 1
}

main "$@"
exit
