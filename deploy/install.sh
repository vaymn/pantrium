#!/usr/bin/env bash
# Installs or upgrades Pantrium inside a Debian 13 LXC container. Run as root from an
# extracted release archive:  tar xzf pantrium-<v>.tar.gz && cd pantrium-<v> && ./deploy/install.sh
# First install sets up PostgreSQL, the system user, /etc/pantrium.env, systemd units and Caddy.
# Upgrades only replace binaries and static files, then restart (migrations run at startup).
set -euo pipefail
[ "$(id -u)" = 0 ] || { echo "run as root" >&2; exit 1; }
src=$(cd "$(dirname "$0")/.." && pwd)
prefix=/opt/pantrium

apt-get update -qq
apt-get install -y -qq postgresql caddy >/dev/null

id pantrium >/dev/null 2>&1 || useradd --system --home "$prefix" --shell /usr/sbin/nologin pantrium
install -d -o root -g root "$prefix" "$prefix/bin"
install -d -o pantrium -g pantrium -m 0750 /var/backups/pantrium

install -m 0755 "$src/bin/pantrium-server" "$src/bin/pantrium-mcp" "$prefix/bin/"
rm -rf "$prefix/static" && cp -r "$src/static" "$prefix/static"
install -m 0755 "$src/deploy/backup.sh" "$prefix/bin/pantrium-backup"

if [ ! -f /etc/pantrium.env ]; then
  password=$(head -c 24 /dev/urandom | base64 | tr -d '/+=')
  runuser -u postgres -- psql -q -c "CREATE ROLE pantrium LOGIN PASSWORD '$password'"
  runuser -u postgres -- createdb -O pantrium pantrium
  read -rp "Nom de domaine (ex. pantrium.maison.lan) : " domain
  umask 077
  cat > /etc/pantrium.env <<ENV
DATABASE_URL=postgres://pantrium:$password@localhost:5432/pantrium
PANTRIUM_BIND=127.0.0.1:8080
PANTRIUM_STATIC_DIR=$prefix/static
PANTRIUM_TZ=Europe/Paris
PANTRIUM_SECURE_COOKIE=true
PANTRIUM_ALLOWED_HOSTS=$domain
PANTRIUM_DOMAIN=$domain
RUST_LOG=info
ENV
  chown root:pantrium /etc/pantrium.env && chmod 0640 /etc/pantrium.env
fi

install -m 0644 "$src/deploy/pantrium.service" "$src/deploy/pantrium-backup.service" "$src/deploy/pantrium-backup.timer" /etc/systemd/system/
install -m 0644 "$src/deploy/Caddyfile" /etc/caddy/Caddyfile
# Caddy reads PANTRIUM_DOMAIN from its environment.
install -d /etc/systemd/system/caddy.service.d
printf '[Service]\nEnvironmentFile=/etc/pantrium.env\n' > /etc/systemd/system/caddy.service.d/pantrium.conf

systemctl daemon-reload
systemctl enable --now pantrium.service pantrium-backup.timer
systemctl restart pantrium.service caddy.service
echo "OK. Créer l'utilisateur : runuser -u pantrium -- bash -c 'set -a; . /etc/pantrium.env; $prefix/bin/pantrium-server set-password <nom>'"
