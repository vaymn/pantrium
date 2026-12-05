#!/usr/bin/env bash
# Installs or upgrades Pantrium inside a Debian 13 LXC container. Run as root from an
# extracted release archive:  tar xzf pantrium-<v>.tar.gz && cd pantrium-<v> && ./deploy/install.sh
# Safe to re-run: the first run asks for the domain, later runs only replace binaries and
# static files, then restart (migrations run at startup).
# Non-interactive first run (used by deploy/install/pantrium-install.sh): PANTRIUM_DOMAIN=<domain>.
# Plain HTTP on port 80, local network only: no reverse proxy, no certificate.
set -euo pipefail
[ "$(id -u)" = 0 ] || { echo "run as root" >&2; exit 1; }
src=$(cd "$(dirname "$0")/.." && pwd)
prefix=/opt/pantrium
env_file=/etc/pantrium.env

first_install=false
if [ ! -f "$env_file" ]; then
  first_install=true
  # Ask everything before changing anything.
  domain=${PANTRIUM_DOMAIN:-}
  if [ -n "$domain" ] && ! [[ "$domain" =~ ^[A-Za-z0-9.-]+$ ]]; then echo "Domaine invalide : $domain" >&2; exit 1; fi
  while [ -z "$domain" ]; do
    read -rp "Nom de domaine (ex. pantrium.maison.lan) : " domain
    domain=$(echo "$domain" | tr -d '[:space:]')
    if ! [[ "$domain" =~ ^[A-Za-z0-9.-]+$ ]]; then echo "Domaine invalide." >&2; domain=""; fi
  done
fi

export DEBIAN_FRONTEND=noninteractive
apt-get update -qq </dev/null
apt-get install -y -qq postgresql curl jq </dev/null >/dev/null

# The package may leave the cluster stopped (or, on some images, not created): make sure it
# runs before talking to it.
# (Capture first: `cmd | grep -q` under pipefail can fail on SIGPIPE.)
if [ -z "$(pg_lsclusters -h)" ]; then
  pg_createcluster "$(ls /usr/lib/postgresql | sort -V | tail -n 1)" main >/dev/null
fi
# Must be enabled, or PostgreSQL would not come back after a reboot of the container.
systemctl enable postgresql >/dev/null 2>&1
systemctl start postgresql >/dev/null 2>&1 || true
pg_lsclusters -h | awk '$4 != "online" {print $1, $2}' | while read -r v c; do pg_ctlcluster "$v" "$c" start; done
for _ in $(seq 30); do runuser -u postgres -- pg_isready -q && break; sleep 1; done
runuser -u postgres -- pg_isready -q || { echo "PostgreSQL did not start" >&2; exit 1; }

id pantrium >/dev/null 2>&1 || useradd --system --home "$prefix" --shell /usr/sbin/nologin pantrium
install -d -o root -g root "$prefix" "$prefix/bin"
install -d -o pantrium -g pantrium -m 0700 /var/backups/pantrium

install -m 0755 "$src/bin/pantrium-server" "$src/bin/pantrium-mcp" "$prefix/bin/"
rm -rf "$prefix/static.new" && cp -r "$src/static" "$prefix/static.new"
rm -rf "$prefix/static" && mv "$prefix/static.new" "$prefix/static"
install -m 0755 "$src/deploy/backup.sh" "$prefix/bin/pantrium-backup"
# install(1) writes a new file: a running pantrium-update keeps reading its old copy.
install -m 0755 "$src/deploy/update.sh" /usr/local/bin/pantrium-update
if [ -f "$src/VERSION" ]; then install -m 0644 "$src/VERSION" "$prefix/VERSION"; fi

if $first_install; then
  password=$(head -c 24 /dev/urandom | base64 | tr -dc 'A-Za-z0-9')
  # Idempotent: a previous interrupted run may have created the role or the database.
  if runuser -u postgres -- psql -tAc "SELECT 1 FROM pg_roles WHERE rolname = 'pantrium'" | grep -q 1; then
    runuser -u postgres -- psql -q -c "ALTER ROLE pantrium LOGIN PASSWORD '$password'"
  else
    runuser -u postgres -- psql -q -c "CREATE ROLE pantrium LOGIN PASSWORD '$password'"
  fi
  runuser -u postgres -- psql -tAc "SELECT 1 FROM pg_database WHERE datname = 'pantrium'" | grep -q 1 \
    || runuser -u postgres -- createdb -O pantrium pantrium

  tmp=$(mktemp /etc/pantrium.env.XXXXXX)
  cat > "$tmp" <<ENV
DATABASE_URL=postgres://pantrium:$password@localhost:5432/pantrium
PANTRIUM_BIND=0.0.0.0:80
PANTRIUM_STATIC_DIR=$prefix/static
PANTRIUM_TZ=Europe/Paris
PANTRIUM_SECURE_COOKIE=false
# Hosts accepted by /mcp: the domain and the container's addresses (edit if the IP changes).
PANTRIUM_ALLOWED_HOSTS=$domain,$(hostname -I 2>/dev/null | xargs | tr ' ' ','),localhost,127.0.0.1
RUST_LOG=info
ENV
  chown root:pantrium "$tmp" && chmod 0640 "$tmp" && mv "$tmp" "$env_file"
fi
# Installs from before plain HTTP (0.9.0) ran Caddy in front: convert them. pantrium-update
# saved the env file and the Caddy state first, so a rollback restores both.
rm -f /etc/systemd/system/caddy.service.d/pantrium.conf
if systemctl is-enabled --quiet caddy 2>/dev/null; then
  # pantrium-update 0.9.0 (the one running this upgrade) does not save them: do it here.
  if [ -d /opt/pantrium.prev ] && [ ! -f /opt/pantrium.prev/pantrium.env ]; then
    cp -p "$env_file" /opt/pantrium.prev/pantrium.env
    touch /opt/pantrium.prev/CADDY
  fi
  systemctl disable --now caddy.service >/dev/null
  hosts="$(hostname -I 2>/dev/null | xargs | tr ' ' ','),localhost,127.0.0.1"
  sed -i -e 's|^PANTRIUM_BIND=.*|PANTRIUM_BIND=0.0.0.0:80|' \
    -e 's|^PANTRIUM_SECURE_COOKIE=.*|PANTRIUM_SECURE_COOKIE=false|' \
    -e "s|^PANTRIUM_ALLOWED_HOSTS=\(.*\)|PANTRIUM_ALLOWED_HOSTS=\1,$hosts|" "$env_file"
  echo "Caddy désactivé : Pantrium est maintenant servi en HTTP sur le port 80."
fi

install -m 0644 "$src/deploy/pantrium.service" "$src/deploy/pantrium-backup.service" "$src/deploy/pantrium-backup.timer" /etc/systemd/system/
systemctl daemon-reload
systemctl enable --now pantrium.service pantrium-backup.timer
systemctl restart pantrium.service
if $first_install; then
  echo "OK. Créer l'utilisateur : runuser -u pantrium -- bash -c 'set -a; . $env_file; $prefix/bin/pantrium-server set-password <adresse e-mail>'"
  echo "    puis en faire l'administrateur : même commande avec set-admin <adresse e-mail>"
else
  echo "Mise à jour terminée ($(cat "$src/VERSION" 2>/dev/null || echo '?'))."
fi
