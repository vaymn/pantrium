# Déploiement (LXC Proxmox)

Cible : un conteneur LXC **Debian 13**. Tout tourne dans le conteneur : PostgreSQL, le serveur
Pantrium (service systemd, écoute sur `127.0.0.1:8080`) et Caddy en reverse proxy HTTPS.

## 1. Créer le conteneur

Dans Proxmox : template Debian 13, 1 vCPU, 512 Mo de RAM, 4 Go de disque suffisent.
Donner au conteneur une IP fixe et un nom DNS (ex. `pantrium.maison.lan`) qui pointe dessus.

## 2. Construire la release

Sur une machine Debian 13 (même glibc que le conteneur) avec Rust et Node :

```sh
./deploy/build-release.sh        # → target/pantrium-<version>.tar.gz
scp target/pantrium-<version>.tar.gz root@pantrium.maison.lan:
```

## 3. Installer

Dans le conteneur, en root :

```sh
tar xzf pantrium-<version>.tar.gz && cd pantrium-<version>
./deploy/install.sh              # 1re installation : demande le domaine et le mode TLS
```

Première installation : demande le domaine et le mode TLS avant toute modification, puis installe
PostgreSQL et Caddy, crée l'utilisateur système `pantrium`, la base et son rôle (mot de passe aléatoire),
`/etc/pantrium.env`, les unités systemd et `/etc/caddy/Caddyfile`. Le script peut être relancé sans
risque, y compris après une première installation interrompue.

Mises à jour : relancer le même script depuis la nouvelle archive. Il remplace les binaires et les
fichiers statiques puis redémarre (les migrations s'appliquent au démarrage). Il ne touche ni à
`/etc/pantrium.env` ni au Caddyfile.

Créer ensuite l'utilisateur de l'application :

```sh
runuser -u pantrium -- bash -c 'set -a; . /etc/pantrium.env; /opt/pantrium/bin/pantrium-server set-password moi'
```

## 4. HTTPS

`/etc/caddy/Caddyfile` est écrit une seule fois, avec le domaine en dur (Caddy ne lit pas
`/etc/pantrium.env`, qui contient le mot de passe de la base). Il peut ensuite être modifié librement :
- **domaine public** joignable sur 80/443 : certificat Let's Encrypt automatique ;
- **réseau fermé** (`tls internal`, proposé par défaut à l'installation) : Caddy utilise sa propre autorité ;
  installer sa racine, `/var/lib/caddy/.local/share/caddy/pki/authorities/local/root.crt`, sur les appareils.

Le cookie de session est `Secure` : l'interface doit être servie en HTTPS.

## 5. Sauvegardes

`pantrium-backup.timer` lance chaque nuit à 3 h 30 un `pg_dump` dans `/var/backups/pantrium`
(14 derniers conservés, lisibles par `pantrium` seulement : ils contiennent les hash de mots de passe). Pensez à inclure ce dossier dans les sauvegardes Proxmox (vzdump) ou à
le copier ailleurs.

Restaurer :

```sh
systemctl stop pantrium
runuser -u pantrium -- bash -c 'set -a; . /etc/pantrium.env; pg_restore --clean --if-exists -d "$DATABASE_URL" /var/backups/pantrium/pantrium-AAAA-MM-JJ.dump'
systemctl start pantrium
```

## Tester l'installation

`deploy/test/install-test.sh` rejoue l'installation dans un conteneur Docker Debian 13 avec systemd
(équivalent du LXC) : installation neuve, HTTPS via Caddy, connexion, token MCP, sauvegarde, puis
mise à jour. Il tourne aussi en CI (workflow « Install test ») quand `deploy/` ou `migrations/` change.

```sh
./deploy/test/install-test.sh                 # construit la release puis teste
./deploy/test/install-test.sh target/pantrium-<v>.tar.gz
```

## Configuration (`/etc/pantrium.env`)

| Variable | Rôle |
|---|---|
| `DATABASE_URL` | Connexion PostgreSQL |
| `PANTRIUM_BIND` | Adresse d'écoute (`127.0.0.1:8080` derrière Caddy) |
| `PANTRIUM_STATIC_DIR` | Frontend construit |
| `PANTRIUM_TZ` | Fuseau de l'utilisateur, pour « aujourd'hui » |
| `PANTRIUM_SECURE_COOKIE` | Cookie de session `Secure` (laisser `true` en HTTPS) |
| `PANTRIUM_ALLOWED_HOSTS` | Hôtes acceptés par `/mcp` (protection DNS rebinding) : le domaine |

## Commandes utiles

```sh
systemctl status pantrium            # état
journalctl -u pantrium -f            # logs
runuser -u pantrium -- bash -c 'set -a; . /etc/pantrium.env; /opt/pantrium/bin/pantrium-server create-token moi "Claude Code"'
```

## Sécurité

- Connexion : après 5 échecs depuis une même IP (20 pour un même nom), délai croissant jusqu'à 15 min
  (réponse 429 avec `Retry-After`). L'IP est lue dans `X-Forwarded-For` posé par Caddy.
- Les tokens d'API n'expirent pas et **survivent à un changement de mot de passe** (pour ne pas couper
  l'agent). En cas de fuite, révoquer le token depuis le menu ☰.
