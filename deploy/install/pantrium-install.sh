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

# Answers come from the terminal: under lxc-attach stdin is not one, so read where the engine says
# (/dev/tty). With nobody to answer (unattended run), defaults and a generated password.
tty_src="$(_cs_stdin_source 2>/dev/null)" || tty_src=""
ask() { # ask <prompt> <default>
  local answer=""
  [[ -n "$tty_src" ]] && read -r -p "${TAB3}$1 [$2] : " answer <"$tty_src"
  echo "${answer:-$2}"
}

# Accepted by /mcp besides the container's IP (install.sh adds the IPs itself).
domain="$(ask "Nom de domaine de Pantrium" "$(hostname).lan")"

msg_info "Installing Pantrium (latest release)"
PANTRIUM_DOMAIN="$domain" $STD pantrium-update
msg_ok "Installed Pantrium $(cat /opt/pantrium/VERSION)"

# The login is an e-mail address: asked again until it looks like one (the server checks it too).
for _ in 1 2 3; do
  app_user="$(ask "Adresse e-mail du compte de l'application" moi@pantrium.local)"
  [[ "$app_user" =~ ^[^@[:space:]]+@[^@[:space:]]+\.[^@[:space:]]{2,}$ ]] && break
  echo -e "${TAB3}Adresse e-mail invalide."
  app_user=""
done
[[ -n "$app_user" ]] || { msg_error "No valid e-mail address given"; exit 1; }
pw="" generated=""
if [[ -n "$tty_src" ]]; then
  for _ in 1 2 3; do
    read -r -s -p "${TAB3}Mot de passe de ${app_user} (vide = généré) : " pw <"$tty_src"; echo
    [[ -z "$pw" ]] && break
    read -r -s -p "${TAB3}Confirmation : " pw2 <"$tty_src"; echo
    [[ "$pw" == "$pw2" ]] && break
    msg_warn "Les mots de passe diffèrent."
    pw=""
  done
fi
if [[ -z "$pw" ]]; then
  pw="$(random_password 16)"
  generated="$pw"
fi
# Through stdin, never on a command line (visible in ps).
printf '%s\n' "$pw" | runuser -u pantrium -- bash -c 'set -a; . /etc/pantrium.env; exec /opt/pantrium/bin/pantrium-server set-password "$1"' _ "$app_user"
unset pw pw2
# The first account is the owner's: it administers the others (/admin). Releases before the
# administration page have no set-admin: then only say how to do it after an update.
if runuser -u pantrium -- bash -c 'set -a; . /etc/pantrium.env; exec /opt/pantrium/bin/pantrium-server set-admin "$1"' _ "$app_user" >/dev/null 2>&1; then
  msg_ok "Created user ${app_user} (administrator)"
else
  msg_ok "Created user ${app_user}"
  echo -e "${TAB3}(administrateur après une mise à jour : pantrium-server set-admin ${app_user}, voir docs/deploy.md)"
fi
if [[ -n "$generated" ]]; then
  echo -e "${TAB3}Mot de passe généré pour ${app_user} : ${generated}"
  echo -e "${TAB3}(à noter ; pour le changer : set-password, voir docs/deploy.md)"
fi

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
