# Déploiement avec Docker

Alternative au conteneur LXC ([deploy.md](deploy.md)) : deux conteneurs gérés par Docker Compose,
l'application (`app`) et PostgreSQL 17 (`db`), les données dans le volume `pantrium_pgdata`.
L'app est servie en HTTP simple, sur le port 80 de la machine par défaut.

Prérequis : Docker Engine avec le plugin Compose (`docker compose version`), et environ 1 Go de
disque. Pour construire l'image soi-même, il faut en plus environ 4 Go libres pendant la
construction et compter 5 à 15 minutes selon la machine.

## 1. Récupérer les fichiers de déploiement

```sh
git clone https://github.com/vaymn/pantrium.git
cd pantrium/deploy/docker
cp .env.example .env
```

Modifier `.env` :
- `POSTGRES_PASSWORD` : un mot de passe aléatoire (`openssl rand -hex 24`). Il ne faut plus le
  changer après le premier démarrage, car la base garde celui avec lequel elle a été créée.
- `PANTRIUM_ALLOWED_HOSTS` : les noms et IP par lesquels on joindra l'app, séparés par des
  virgules (ex. `pantrium.lan,192.168.1.20,localhost,127.0.0.1`). Le MCP refuse les autres.
- `PANTRIUM_PORT` : le port sur la machine (80 par défaut).

Toutes les commandes suivantes se lancent depuis `deploy/docker`.

## 2a. Démarrer avec l'image publiée (le plus simple)

Chaque release publie l'image `ghcr.io/vaymn/pantrium` (tags `latest` et numéro de version) :

```sh
docker compose pull
docker compose up -d
```

À la toute première publication, GitHub crée le paquet en **privé** même si le dépôt est public :
sur GitHub, *Packages → pantrium → Package settings → Change visibility → Public*, une seule fois.
Sinon `docker compose pull` échoue avec « denied » ou « unauthorized ».

Pour figer une version, mettre `PANTRIUM_IMAGE=ghcr.io/vaymn/pantrium:0.9.1` dans `.env`.

## 2b. Construire l'image directement sur la machine

Sans passer par l'image publiée, depuis le dépôt cloné (`git checkout v0.9.1` pour une version
précise, sinon `main`) :

```sh
export PANTRIUM_IMAGE=pantrium:local                      # ne pas écraser le tag ghcr.io
export PANTRIUM_VERSION=$(git describe --tags --always)   # affiché dans l'app (facultatif)
docker compose build app
docker compose up -d
```

Mettre plutôt `PANTRIUM_IMAGE=pantrium:local` dans `.env` : sinon un `docker compose pull`
ultérieur remplacerait l'image construite. Le build se fait entièrement dans Docker (Node pour
l'interface, Rust pour le serveur) : rien d'autre à installer sur la machine. Ensuite,
`docker image prune` récupère la place prise par les étapes de construction.

## 3. Vérifier et créer l'utilisateur

```sh
docker compose ps                                        # app et db « healthy »
curl http://localhost/api/health                         # {"ok":true,…} (localhost:<port> si pas 80)
docker compose exec app pantrium-server set-password moi@exemple.fr # demande le mot de passe
```

L'app est sur `http://<nom ou IP de la machine>` (avec `:<port>` si `PANTRIUM_PORT` n'est pas 80).

## 4. MCP (Claude Code et autres agents)

```sh
docker compose exec app pantrium-server create-token moi@exemple.fr "Claude Code"
```

Le token (`pnt_…`) ne s'affiche qu'une fois. L'URL du MCP est `http://<nom ou IP>/mcp`. Pour
configurer le client, voir [mcp.md](mcp.md).

## Mises à jour

Les migrations de la base s'appliquent toutes seules au démarrage. Faire d'abord une sauvegarde
(voir plus bas), puis :

```sh
# image publiée
docker compose pull && docker compose up -d
# image construite sur la machine
git pull && docker compose build app && docker compose up -d
```

Pour revenir en arrière, relancer l'ancienne version (`PANTRIUM_IMAGE=ghcr.io/vaymn/pantrium:<ancienne>`
ou `git checkout <ancien tag>` puis un nouveau build) **et** restaurer la sauvegarde d'avant la mise à
jour : une ancienne version ne connaît pas les migrations plus récentes.

## Sauvegardes

Contrairement au LXC, aucune sauvegarde n'est automatique. Pour en faire une :

```sh
docker compose exec -T db pg_dump -U pantrium -Fc pantrium > pantrium-$(date +%F).dump
```

Pour une sauvegarde chaque nuit, créer le dossier `backups` (`mkdir backups`) puis ajouter au
crontab de la machine (`crontab -e`) :

```
0 3 * * * cd /chemin/vers/pantrium/deploy/docker && docker compose exec -T db pg_dump -U pantrium -Fc pantrium > backups/pantrium-$(date +\%F).dump
```

Les sauvegardes s'accumulent sans jamais être supprimées : ajouter par exemple
`find backups -name "*.dump" -mtime +30 -delete` pour ne garder qu'un mois. Si `docker` n'est pas
dans `/usr/bin`, mettre son chemin complet dans la ligne cron (`command -v docker`).

Restauration (efface les données actuelles) :

```sh
docker compose stop app
docker compose exec -T db pg_restore -U pantrium -d pantrium --clean --if-exists < pantrium-AAAA-MM-JJ.dump
docker compose start app
```

## Dépannage

- Logs : `docker compose logs -f app`.
- `PANTRIUM_ALLOWED_HOSTS must list at least one host` ou MCP refusé : vérifier la variable dans
  `.env`, puis `docker compose up -d` pour l'appliquer.
- Mot de passe PostgreSQL changé après coup : remettre l'ancien dans `.env`. Sinon, repartir de zéro
  avec `docker compose down -v`, qui **supprime toutes les données**.
- Derrière un reverse proxy HTTPS : `PANTRIUM_SECURE_COOKIE=true` et `PANTRIUM_TRUST_PROXY=true`.
