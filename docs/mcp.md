# Serveur MCP

Le serveur MCP (`pantrium-mcp`) est l'interface principale : l'agent estime les apports et les
dépenses, puis les enregistre. Il note son hypothèse d'estimation dans `note`.

Deux transports :
- **HTTP distant** (recommandé) : `http://<domaine>/mcp`, servi par `pantrium-server`, authentifié par un
  token d'API (`Authorization: Bearer pnt_…`). Le token détermine l'utilisateur.
- **stdio** (local) : le binaire `pantrium-mcp`, qui se connecte directement à la base et agit pour
  `PANTRIUM_DEFAULT_USER`.

## Token d'API

Dans l'interface : menu ☰ → Paramètres (`/compte/parametres`) → « Créer un token » (affiché une seule fois, avec les
exemples de configuration ci-dessous déjà remplis avec l'URL et le token, prêts à copier), ou en ligne de commande :
`pantrium-server create-token <adresse e-mail> "Claude Code"`. Un token se renomme ou se révoque depuis la même page.
Un token n'expire pas et reste valide après un changement de mot de passe : le révoquer s'il a fuité.

## HTTP distant

Claude Code :

```sh
claude mcp add --transport http pantrium http://pantrium.maison.lan/mcp \
  --header "Authorization: Bearer pnt_…"
```

Client configuré par fichier JSON :

```json
{
  "mcpServers": {
    "pantrium": {
      "type": "http",
      "url": "http://pantrium.maison.lan/mcp",
      "headers": { "Authorization": "Bearer pnt_…" }
    }
  }
}
```

Tout client MCP qui permet d'ajouter un en-tête `Authorization` fonctionne de la même façon.

**claude.ai (connecteurs personnalisés)** : à notre connaissance, l'interface de claude.ai ne permet pas
de saisir un en-tête `Authorization` fixe ; elle attend un serveur sans authentification ou avec OAuth.
Pantrium n'implémente pas OAuth pour l'instant : depuis claude.ai, passer par Claude Code / Claude Desktop,
ou ajouter OAuth (à planifier). Le serveur doit aussi être joignable depuis Internet pour claude.ai.

## stdio (local)

### Build

```sh
cargo build --release -p pantrium-mcp   # binaire : target/release/pantrium-mcp
```

Variables d'environnement : `DATABASE_URL` (obligatoire), `PANTRIUM_TZ` (fuseau de l'utilisateur, défaut `Europe/Paris` : sert à déterminer « aujourd'hui », indépendamment du fuseau de la machine), `PANTRIUM_DEFAULT_USER` (obligatoire : l'adresse e-mail du compte, créé s'il n'existe pas ;
doit correspondre à celui du serveur HTTP pour voir les mêmes données). Les migrations sont
appliquées au démarrage.

### Claude Code

```sh
claude mcp add pantrium \
  -e DATABASE_URL=postgres://pantrium:pantrium@localhost:5432/pantrium \
  -- /chemin/vers/pantrium/target/release/pantrium-mcp
```

### Claude Desktop

Dans `claude_desktop_config.json` :

```json
{
  "mcpServers": {
    "pantrium": {
      "command": "/chemin/vers/pantrium/target/release/pantrium-mcp",
      "env": { "DATABASE_URL": "postgres://pantrium:pantrium@localhost:5432/pantrium" }
    }
  }
}
```

## Outils

| Outil | Rôle |
|---|---|
| `log_meal`, `update_meal`, `delete_meal` | Repas. Mise à jour : `{ id, changes: { … } }`, seuls les champs fournis changent, un champ inconnu est refusé |
| `log_activity`, `update_activity`, `delete_activity` | Activités (kcal dépensées en plus d'une journée normale) |
| `day_summary` | Bilan du jour : totaux, `base_goals` (avant bonus), `bonus`, `goals` (objectifs du jour, bonus compris), `remaining_kcal` (le reste à annoncer), repas et activités avec leurs ids |
| `history` | Totaux par jour sur une période (un an maximum) |
| `get_goals`, `set_goals` | Objectifs journaliers de base (sans le bonus du jour) et poids. `auto_adjust` (à changer seulement à la demande de l'utilisateur) : les objectifs recalculés avec les tendances sont appliqués seuls, au plus une fois tous les 7 jours, et signalés par `goals_adjusted` dans `day_summary`. `sport_in_goal` : `false` = le sport n'est pas dans l'objectif de base, chaque activité notée ajoute un bonus (50 % des kcal, plafonné à 400) ; `true` = le sport habituel y est déjà, les activités n'ajoutent rien |
| `log_weight`, `list_weights`, `delete_weight`, `get_expenditure_estimate` | Pesées (une par jour, tendance sur 7 jours) et dépense observée. `get_expenditure_estimate` renvoie `proposal` (ajustement personnel) ou, sinon, `update` : les objectifs recalculés avec la tendance du poids et celle de la masse grasse (moyenne d'au moins 2 relevés sur 28 jours) dès que l'objectif bouge de 50 kcal ; rien n'est appliqué sans `apply_goals`, sauf réglage `auto_adjust` (voir `set_goals`) |
| `log_measurements`, `list_measurements`, `delete_measurements` | Mensurations en cm (cou, épaules, poitrine, tour de taille, hanches, bras, cuisse et mollet gauche/droit) et masse grasse en % (`body_fat_pct`, 3–70, mesurée, jamais estimée), un relevé par jour : renoter le même jour complète le relevé (champ absent gardé, `null` l'efface, au moins une mesure). `list_measurements` (90 derniers jours par défaut) renvoie `measurements` et `changes` (première et dernière valeur de chaque mesure, écart en cm, en points pour la masse grasse). Les tours ne changent jamais les objectifs ; la masse grasse entre dans la tendance de `update` (voir `get_expenditure_estimate`), appliquée seulement avec `apply_goals` ou par le réglage `auto_adjust` |
| `list_dishes` | Plats préparés (batch avec portions restantes, récurrents), disponibles d'abord. Macros par portion. `deletes_at` : date à laquelle un plat épuisé sera supprimé s'il n'est pas réapprovisionné (réglage de l'utilisateur, à changer dans l'appli), sinon `null` |
| `create_dish`, `update_dish`, `delete_dish` | Plats. Batch : `portions` + `macros_for: total` pour donner les valeurs du plat entier. `update_dish` : `{ id, changes }`, `portions_left` pour corriger le stock |
| `adjust_dish_stock` | Ajoute ou retire des portions du stock sans repas (`delta` relatif, borné entre 0 et le total), appliqué sous verrou |
| `eat_dish` | Enregistre N portions (pas de 0,5) d'un plat comme repas et les décompte du stock, en une transaction. Supprimer ce repas restitue les portions |
| `list_own_foods`, `create_own_food`, `update_own_food`, `delete_own_food` | « Mes aliments » : les aliments absents de Ciqual (produits de marque, préparations maison), au poids (`unit: "g"`, valeurs pour 100 g) ou à la pièce (`unit: "piece"`). Noms uniques. Les modifier ou les supprimer ne change aucune recette (les lignes en sont des copies) |
| `search_foods` | Recherche par nom dans mes aliments (`own`, à utiliser comme `own_food_id`) et dans la table Ciqual de l'Anses (`foods`, aliments génériques, valeurs pour 100 g, code à utiliser comme `food_id`, voir [ciqual.md](ciqual.md)) |
| `list_recipes`, `create_recipe`, `update_recipe`, `delete_recipe` | Recettes : des lignes, chacune avec sa propre copie des valeurs (`food_id` Ciqual + `piece_grams` à la pièce, `own_food_id`, ou les quatre valeurs saisies) et une `quantity` entière dans son unité ; macros totales et par portion calculées ; l'origine est gardée pour information (`edited` si les valeurs ont été retouchées). `steps` (100 au plus, 1 000 caractères chacune ; une étape est une chaîne ou `{ text, items: [{ item, quantity? }] }`, `item` = position de la ligne à partir de 0, ou `item_id` = id d'une ligne existante), `description` = remarques. `items` et `steps` remplacent chacun toute la liste ; une ligne gardée se donne par son `id` (`{ id, quantity }` garde ses valeurs). `POST /api/recipes/{id}/items/{item}/refresh` recopie les valeurs de l'origine |
| `import_recipe` | Importe une recette complète en une transaction : chaque ingrédient copie les valeurs d'un `food_id` Ciqual (+ `piece_grams` à la pièce) ou d'un `own_food_id`, ou donne des valeurs estimées par l'agent ; les étapes nomment leurs ingrédients (`{ text, ingredients: [{ name, quantity? }] }`). Ne crée aucun aliment. Tout ou rien. `dry_run: true` renvoie le résultat sans rien enregistrer. Réponse : `recipe`, `estimated` (lignes aux valeurs estimées) |
| `duplicate_recipe` | Copie une recette (ingrédients, étapes, remarques) pour en faire une variante ; nom par défaut « <nom> (copie) », numéroté si déjà pris |
| `cook_recipe` | Cuisine une recette : crée un plat batch (totaux × `scale`, divisés en `portions` ; par défaut portions de la recette × `scale`, arrondies à la demi-portion), en une transaction |

Les jours sont au format `YYYY-MM-DD` ; sans jour, c'est aujourd'hui dans le fuseau `PANTRIUM_TZ`.
Dans `changes`, `null` n'est accepté que pour les champs effaçables (`minutes`, `weight_kg`, `note`, les mensurations) et les efface ; ailleurs il est refusé. Une `note` vide efface aussi la note. Chaque champ chiffré décrit son unité dans le schéma (kcal, grammes, minutes, kg, cm).
