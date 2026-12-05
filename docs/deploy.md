# Déploiement (LXC Proxmox)

Cible : un conteneur LXC **Debian 13**. Tout tourne dans le conteneur : PostgreSQL, le serveur
Pantrium (service systemd, écoute en **HTTP simple sur le port 80**). Tout reste sur le réseau local :
pas de reverse proxy, pas de certificat à installer sur les appareils.

Pour Docker plutôt qu'un LXC, voir [docker.md](docker.md).

Trois parcours :
- **création automatique** depuis l'hôte Proxmox avec `deploy/ct/pantrium.sh` (recommandé) ;
- **installation manuelle** dans un conteneur existant ;
- **mises à jour** avec `pantrium-update`, quel que soit le parcours d'installation.

Les versions sont publiées en GitHub Releases (voir « Publier une version »), téléchargeables sans
compte ni token (dépôt public).

## 1. Création automatique (hôte Proxmox)

Le script reprend l'assistant des [community-scripts](https://community-scripts.org) (le même que
pour leurs applications) avec les scripts de ce dépôt. Pantrium n'est pas publié sur leur site.
Sur l'hôte Proxmox, en root :

```sh
bash -c "$(curl -fsSL https://raw.githubusercontent.com/vaymn/pantrium/main/deploy/ct/pantrium.sh)"
```

L'assistant propose les réglages par défaut (Debian 13, 1 vCPU, 512 Mo de RAM, 4 Go de disque,
DHCP) ou un mode avancé : ID, nom, stockage, IP fixe, bridge, VLAN, clé SSH… Il crée le conteneur
non privilégié puis y lance `deploy/install/pantrium-install.sh`, qui :
1. installe `pantrium-update` ;
2. demande le **nom de domaine** (par défaut `<nom du conteneur>.lan`), que le MCP accepte en plus
   de l'IP ;
3. télécharge la dernière release et fait la première installation (PostgreSQL, service, sauvegarde
   nocturne) ;
4. demande l'**utilisateur** de l'application et son **mot de passe** (vide = mot de passe généré,
   affiché à la fin ; sans terminal, valeurs par défaut et mot de passe généré) ;
5. remplace la commande `update` du conteneur par `pantrium-update`.

L'URL de l'app (`http://<IP>`) et celle du MCP s'affichent à la fin. Le domaine doit pointer sur
l'IP du conteneur (DNS local ou `/etc/hosts` des appareils). La télémétrie des community-scripts est
désactivée (`DIAGNOSTICS=no`).

## 2. Installation manuelle

Créer le conteneur dans Proxmox : template Debian 13, 1 vCPU, 512 Mo de RAM, 4 Go de disque.
Lui donner une IP fixe et un nom DNS (ex. `pantrium.maison.lan`). Puis récupérer une archive,
soit depuis la page Releases de GitHub, soit en la construisant sur une machine Debian 13 (même
glibc que le conteneur) avec Rust et Node :

```sh
./deploy/build-release.sh        # → target/pantrium-<version>.tar.gz (+ .sha256)
scp target/pantrium-<version>.tar.gz* root@pantrium.maison.lan:
```

Dans le conteneur, en root :

```sh
tar xzf pantrium-<version>.tar.gz && cd pantrium-<version>
./deploy/install.sh              # 1re installation : demande le domaine
```

Première installation : demande le domaine avant toute modification (ou le lit dans
`PANTRIUM_DOMAIN`), puis installe PostgreSQL, crée
l'utilisateur système `pantrium`, la base et son rôle (mot de passe aléatoire), `/etc/pantrium.env`,
les unités systemd et la commande `pantrium-update`. Le script peut être
relancé sans risque, y compris après une première installation interrompue.

Créer ensuite l'utilisateur de l'application (l'identifiant est son adresse e-mail ; la même
commande réinitialise un mot de passe oublié) :

```sh
runuser -u pantrium -- bash -c 'set -a; . /etc/pantrium.env; /opt/pantrium/bin/pantrium-server set-password moi@exemple.fr'
```

Puis en faire l'administrateur (page `/admin` : comptes, réinitialisation de mot de passe,
désactivation, anonymisation, suppression ; jamais les données des utilisateurs) :

```sh
runuser -u pantrium -- bash -c 'set -a; . /etc/pantrium.env; /opt/pantrium/bin/pantrium-server set-admin moi@exemple.fr'
```

Le script Proxmox (`ct/pantrium.sh`) le fait pour le compte qu'il crée.

Changer l'adresse d'un compte : `pantrium-server set-email <ancienne> <nouvelle>` (même préfixe
`runuser`). Depuis la version 0.10, l'identifiant doit être une adresse e-mail : un compte créé
avant avec un simple nom se renomme ainsi.

## 3. Accès (HTTP, réseau local)

L'app est servie en HTTP sur le port 80 du conteneur : `http://<domaine>` ou `http://<IP>`, et le MCP
sur `http://<domaine>/mcp`. Le service tourne sous l'utilisateur `pantrium`, qui a seulement le droit
d'ouvrir le port 80 (`CAP_NET_BIND_SERVICE`).

- Rien n'est chiffré : à garder sur le réseau local, **ne pas exposer le port 80 sur internet**.
- Le MCP n'accepte que les noms listés dans `PANTRIUM_ALLOWED_HOSTS` (protection DNS rebinding) :
  le domaine et les IP du conteneur à l'installation. Si l'IP change (DHCP) ou pour un autre nom,
  l'ajouter dans `/etc/pantrium.env` puis `systemctl restart pantrium`. Une IP fixe est plus simple.
- Une installation 0.9.0 (avec Caddy) est convertie à la mise à jour : Caddy est désactivé (le
  paquet reste installé), Pantrium passe sur le port 80 et les IP du conteneur sont ajoutées aux
  hôtes acceptés. `pantrium-update --rollback` remet la configuration et Caddy.

## 4. Mises à jour

Dans le conteneur (`pct enter <id>` depuis l'hôte), en root :

```sh
pantrium-update --check          # version installée et dernière disponible, ne change rien
pantrium-update                  # dernière release
pantrium-update v0.9.0           # une version précise
pantrium-update --file pantrium-v0.9.0.tar.gz   # archive copiée avec scp (vérifie le .sha256 à côté s'il existe)
pantrium-update --rollback       # retour à la version précédente (demande confirmation)
```

Une mise à jour :
1. compare la version demandée à `/opt/pantrium/VERSION` et s'arrête si elle est déjà installée
   (`--force` pour réinstaller) ;
2. télécharge l'archive et vérifie sa somme sha256 ;
3. fait un `pg_dump` dans `/var/backups/pantrium/pre-update-<ancienne version>-<date>.dump`
   (les 5 derniers sont gardés, à part de la rotation nocturne) ;
4. garde l'installation actuelle dans `/opt/pantrium.prev` ;
5. lance `deploy/install.sh` de la nouvelle archive (binaires, fichiers statiques, `pantrium-update`
   lui-même ; pas `/etc/pantrium.env`) ; les migrations s'appliquent au démarrage ;
6. vérifie que `/api/health` répond avec la nouvelle version en moins de 30 s.

Si le serveur ne répond pas, retour automatique : anciens binaires remis, **base recréée depuis le
dump** (les migrations de la nouvelle version ont pu passer), service redémarré.
`pantrium-update --rollback` fait la même chose à la main après une mise à jour réussie : les
saisies faites depuis la mise à jour sont alors perdues.

Hors périmètre : `apt upgrade` du conteneur (Debian, PostgreSQL) reste manuel.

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

## Publier une version

1. Monter la version dans `Cargo.toml` (`[workspace.package] version`), PR, merge dans `main`.
2. Taguer `main` et pousser le tag :
   ```sh
   git checkout main && git pull
   git tag v0.9.0 && git push origin v0.9.0
   ```
3. Le workflow « Release » vérifie que le tag correspond à `Cargo.toml`, construit l'archive dans
   un conteneur Debian 13, rejoue le test d'installation dessus, puis publie la GitHub Release
   (archive, `.sha256`, notes générées depuis les PR). `pantrium-update --check` la voit alors.
   Il pousse aussi l'image Docker testée sur `ghcr.io/vaymn/pantrium` (`<version>`, et `latest`
   sauf pour une pré-version `-rc…`). À la première publication, rendre le paquet public une fois
   (voir [docker.md](docker.md)).

La version embarquée dans le serveur vient de `git describe` (`0.9.0` sur le tag,
`0.9.0-3-gabc1234` après) ; elle est affichée dans la fiche Compte et renvoyée par `/api/health`.

## Tester l'installation

`deploy/test/install-test.sh` rejoue l'installation dans un conteneur Docker Debian 13 avec systemd
(équivalent du LXC) : installation neuve via `pantrium-update --file`, HTTP sur le port 80 (domaine et IP), connexion,
token MCP, sauvegarde, puis mises à jour : même version (rien ne change), `--force`, `--rollback`
(base restaurée) et release cassée (retour automatique sans perte). En CI, il est précédé de
`shellcheck` et de `deploy/test/ct-install-test.sh`, qui rejoue `deploy/install/pantrium-install.sh` avec les vraies fonctions des community-scripts (dernière release publiée). Il tourne aussi en CI (workflow « Install test ») quand `deploy/` ou `migrations/` change.

```sh
./deploy/test/install-test.sh                 # construit la release puis teste
./deploy/test/install-test.sh target/pantrium-<v>.tar.gz
```

## Configuration (`/etc/pantrium.env`)

| Variable | Rôle |
|---|---|
| `DATABASE_URL` | Connexion PostgreSQL |
| `PANTRIUM_BIND` | Adresse d'écoute (`0.0.0.0:80`) |
| `PANTRIUM_STATIC_DIR` | Frontend construit |
| `PANTRIUM_TZ` | Fuseau de l'utilisateur, pour « aujourd'hui » |
| `PANTRIUM_SECURE_COOKIE` | Cookie de session `Secure` : `false` en HTTP, `true` seulement derrière HTTPS |
| `PANTRIUM_TRUST_PROXY` | `true` seulement derrière un reverse proxy : l'IP du client est alors lue dans `X-Forwarded-For` |
| `PANTRIUM_SIGNUP` | Création de compte depuis la page de connexion : `true` par défaut, `false` = comptes créés seulement avec `set-password` |
| `PANTRIUM_ALLOWED_HOSTS` | Hôtes acceptés par `/mcp` (protection DNS rebinding) : le domaine |

## Commandes utiles

```sh
systemctl status pantrium            # état
journalctl -u pantrium -f            # logs
runuser -u pantrium -- bash -c 'set -a; . /etc/pantrium.env; /opt/pantrium/bin/pantrium-server create-token moi@exemple.fr "Claude Code"'
```

## Sécurité

- Connexion : après 5 échecs depuis une même IP (20 pour une même adresse), délai croissant jusqu'à 15 min
  (réponse 429 avec `Retry-After`). L'IP est celle de la connexion ; `X-Forwarded-For` est ignoré
  (falsifiable) sauf avec `PANTRIUM_TRUST_PROXY=true`.
- Inscription : 5 tentatives par IP et par heure. Mot de passe de 10 à 128 caractères, refusé s'il
  figure parmi les mots de passe les plus courants ou reprend l'adresse. À fermer
  (`PANTRIUM_SIGNUP=false`) si l'app est joignable par des personnes qui ne doivent pas avoir de compte.
- HTTP simple : sur le réseau local, mots de passe et cookies circulent en clair.
- Les tokens d'API n'expirent pas et **survivent à un changement de mot de passe** (pour ne pas couper
  l'agent). En cas de fuite, révoquer le token depuis menu ☰ → Paramètres.
