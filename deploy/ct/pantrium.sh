#!/usr/bin/env bash
# Creates a Pantrium LXC container on a Proxmox VE host, then installs the latest release in it
# with pantrium-update. Run as root on the Proxmox host:
#
#   ./pantrium.sh              asks the questions (Enter keeps the default)
#   ./pantrium.sh --dry-run    asks the same questions, prints the pct / pveam commands only
#
# While the repository is private, fetch this script with the same token it asks for:
#   curl -fsSL -H "Authorization: Bearer <token>" -H "Accept: application/vnd.github.raw" \
#     https://api.github.com/repos/vaymn/pantrium/contents/deploy/ct/pantrium.sh -o pantrium.sh
#
# Changes nothing on the host besides the new container (and the Debian template download).
set -euo pipefail

repo=${PANTRIUM_REPO:-vaymn/pantrium}
dry=false
[ "${1:-}" = "--dry-run" ] && dry=true

die() { echo "pantrium.sh: $*" >&2; exit 1; }
say() { printf '\n== %s\n' "$*"; }
run() { if $dry; then printf '+ %q' "$1"; shift; printf ' %q' "$@"; echo; else "$@"; fi; }
ask() { # var=$(ask <question> <default>); the prompt goes to stderr
  local a
  read -rp "$1 [$2] : " a || true
  echo "${a:-$2}"
}

if ! $dry; then
  [ "$(id -u)" = 0 ] || die "à lancer en root sur l'hôte Proxmox"
  command -v pct >/dev/null || die "pct introuvable : ce script tourne sur l'hôte Proxmox, pas dans un conteneur"
fi

if $dry; then next_id=100; else next_id=$(pvesh get /cluster/nextid); fi
say "Conteneur"
ctid=$(ask "ID du conteneur" "$next_id")
[[ "$ctid" =~ ^[0-9]+$ ]] || die "ID invalide : $ctid"
if ! $dry && { pct status "$ctid" >/dev/null 2>&1 || qm status "$ctid" >/dev/null 2>&1; }; then
  die "l'ID $ctid est déjà utilisé"
fi
hostname=$(ask "Nom d'hôte" pantrium)
storage=$(ask "Stockage du disque" local-lvm)
tpl_storage=$(ask "Stockage des templates" local)
disk=$(ask "Disque (Go)" 4)
cores=$(ask "vCPU" 1)
memory=$(ask "RAM (Mo)" 512)
bridge=$(ask "Bridge réseau" vmbr0)
ip=$(ask "IP (dhcp ou CIDR, ex. 192.168.1.50/24)" dhcp)
net="name=eth0,bridge=$bridge,ip=$ip"
if [ "$ip" != dhcp ]; then
  [[ "$ip" =~ ^[0-9.]+/[0-9]+$ ]] || die "IP invalide : $ip"
  gw=$(ask "Passerelle" "${ip%.*}.1")
  net="$net,gw=$gw"
fi

say "Pantrium"
domain=$(ask "Nom de domaine (doit pointer sur l'IP du conteneur)" "$hostname.lan")
[[ "$domain" =~ ^[A-Za-z0-9.-]+$ ]] || die "domaine invalide : $domain"
tls=$(ask "Réseau fermé, certificat interne Caddy (tls internal) ? o/n" o)
case $tls in [nN]*) tls=no ;; *) tls=yes ;; esac
echo "Token GitHub en lecture seule (fine-grained, Contents: Read-only sur $repo) :"
read -rsp "token : " token || true
echo
$dry || [ -n "$token" ] || die "token requis tant que le dépôt est privé"
app_user=$(ask "Utilisateur de l'application" moi)
pw=""
if ! $dry; then
  while [ -z "$pw" ]; do
    read -rsp "Mot de passe de $app_user : " pw; echo
    read -rsp "Confirmation : " pw2; echo
    [ "$pw" = "$pw2" ] || { echo "Les mots de passe diffèrent."; pw=""; }
  done
fi

say "Template Debian 13"
if $dry; then
  tpl=debian-13-standard_13.1-2_amd64.tar.zst
else
  pveam update >/dev/null
  tpl=$(pveam available --section system | awk '/debian-13-standard/ {print $2}' | sort -V | tail -n 1)
fi
[ -n "$tpl" ] || die "template Debian 13 introuvable (pveam available --section system)"
if $dry || ! pveam list "$tpl_storage" | grep -qF "$tpl"; then
  run pveam download "$tpl_storage" "$tpl"
fi

say "Création du conteneur $ctid"
run pct create "$ctid" "$tpl_storage:vztmpl/$tpl" \
  --hostname "$hostname" --cores "$cores" --memory "$memory" --swap 512 \
  --rootfs "$storage:$disk" --net0 "$net" \
  --unprivileged 1 --features nesting=1 --onboot 1 --start 1

say "Réseau"
if ! $dry; then
  for _ in $(seq 60); do pct exec "$ctid" -- getent hosts api.github.com >/dev/null 2>&1 && break; sleep 1; done
  pct exec "$ctid" -- getent hosts api.github.com >/dev/null || die "le conteneur n'a pas de réseau (DNS)"
fi

say "Installation"
run pct exec "$ctid" -- bash -c "apt-get update -qq && DEBIAN_FRONTEND=noninteractive apt-get install -y -qq curl jq ca-certificates >/dev/null"
# pantrium-update comes from the repository; install.sh then keeps it up to date.
upd=$(mktemp) cfg=$(mktemp)
trap 'rm -f "$upd" "$cfg"' EXIT
here=$(cd "$(dirname "$0")" && pwd)
if [ -f "$here/../update.sh" ]; then
  cp "$here/../update.sh" "$upd"
elif ! $dry; then
  # Token through stdin, not the command line (visible in ps).
  printf 'header = "Authorization: Bearer %s"\n' "$token" | curl -fsSL --config - -H "Accept: application/vnd.github.raw" \
    "https://api.github.com/repos/$repo/contents/deploy/update.sh" -o "$upd" || die "téléchargement de update.sh impossible (token ?)"
fi
printf 'PANTRIUM_REPO=%s\nGITHUB_TOKEN=%s\n' "$repo" "$token" > "$cfg"
run pct push "$ctid" "$upd" /usr/local/bin/pantrium-update --perms 0755
run pct push "$ctid" "$cfg" /etc/pantrium-update.env --perms 0600
run pct exec "$ctid" -- env PANTRIUM_DOMAIN="$domain" PANTRIUM_TLS_INTERNAL="$tls" pantrium-update

say "Utilisateur $app_user"
if $dry; then
  run pct exec "$ctid" -- runuser -u pantrium -- bash -c "set -a; . /etc/pantrium.env; /opt/pantrium/bin/pantrium-server set-password $app_user"
else
  # shellcheck disable=SC2016 # $0 expands in the container's shell, not here
  printf '%s\n' "$pw" | pct exec "$ctid" -- runuser -u pantrium -- bash -c \
    'set -a; . /etc/pantrium.env; exec /opt/pantrium/bin/pantrium-server set-password "$0"' "$app_user"
fi

say "Terminé"
echo "Pantrium : https://$domain (faire pointer ce nom sur l'IP du conteneur)"
if [ "$tls" = yes ]; then
  echo "Certificat racine à installer sur les appareils :"
  echo "  pct pull $ctid /var/lib/caddy/.local/share/caddy/pki/authorities/local/root.crt pantrium-root.crt"
fi
echo "Mises à jour : pct enter $ctid, puis pantrium-update (--check, --rollback, --help)"
