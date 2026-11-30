#!/usr/bin/env bash
# Runs inside the new LXC, started by the community-scripts engine for deploy/ct/pantrium.sh.
# Installs pantrium-update from this repository, lets it install the latest release
# (deploy/install.sh: PostgreSQL, systemd, nightly dump), then creates the app user.
# Source: https://github.com/vaymn/pantrium

source /dev/stdin <<<"$FUNCTIONS_FILE_PATH"
color
verb_ip6
catch_errors
setting_up_container
network_check
update_os

msg_info "Installing Dependencies"
$STD apt install -y curl jq ca-certificates
msg_ok "Installed Dependencies"

repo_url="${COMMUNITY_SCRIPTS_URL:-https://raw.githubusercontent.com/vaymn/pantrium/main/deploy}"
msg_info "Installing pantrium-update"
curl -fsSL "${repo_url}/update.sh" -o /usr/local/bin/pantrium-update
chmod 0755 /usr/local/bin/pantrium-update
printf 'PANTRIUM_REPO=vaymn/pantrium\n' >/etc/pantrium-update.env
chmod 0600 /etc/pantrium-update.env
msg_ok "Installed pantrium-update"

# Accepted by /mcp besides the container's IP (install.sh adds the IPs itself).
default_domain="$(hostname).lan"
read -r -p "${TAB3}Nom de domaine de Pantrium [${default_domain}] : " domain
domain="${domain:-$default_domain}"

msg_info "Installing Pantrium (latest release)"
PANTRIUM_DOMAIN="$domain" $STD pantrium-update
msg_ok "Installed Pantrium $(cat /opt/pantrium/VERSION)"

read -r -p "${TAB3}Utilisateur de l'application [moi] : " app_user
app_user="${app_user:-moi}"
pw=""
while [[ -z "$pw" ]]; do
  read -r -s -p "${TAB3}Mot de passe de ${app_user} : " pw; echo
  read -r -s -p "${TAB3}Confirmation : " pw2; echo
  [[ "$pw" == "$pw2" ]] || { msg_warn "Les mots de passe diffèrent."; pw=""; }
done
# Through stdin, never on a command line (visible in ps).
printf '%s\n' "$pw" | runuser -u pantrium -- bash -c 'set -a; . /etc/pantrium.env; exec /opt/pantrium/bin/pantrium-server set-password "$1"' _ "$app_user" 2>/dev/null
unset pw pw2
msg_ok "Created user ${app_user}"

motd_ssh
customize

# `update` in the container: Pantrium's own updater rather than the community-scripts helper,
# which only knows the scripts listed on their website.
cat >/usr/bin/update <<'EOF'
#!/usr/bin/env bash
exec /usr/local/bin/pantrium-update "$@"
EOF
chmod +x /usr/bin/update
cleanup_lxc
