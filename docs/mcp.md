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
| `day_summary` | Bilan du jour : totaux, objectifs ajustés par le bonus d'activité, reste, repas et activités avec leurs ids |
| `history` | Totaux par jour sur une période (un an maximum) |
| `get_goals`, `set_goals` | Objectifs journaliers et poids |
| `list_dishes` | Plats préparés (batch avec portions restantes, récurrents), disponibles d'abord. Macros par portion |
| `create_dish`, `update_dish`, `delete_dish` | Plats. Batch : `portions` + `macros_for: total` pour donner les valeurs du plat entier. `update_dish` : `{ id, changes }`, `portions_left` pour corriger le stock |
| `adjust_dish_stock` | Ajoute ou retire des portions du stock sans repas (`delta` relatif, borné entre 0 et le total), appliqué sous verrou |
| `eat_dish` | Enregistre N portions (pas de 0,5) d'un plat comme repas et les décompte du stock, en une transaction. Supprimer ce repas restitue les portions |
| `list_ingredients`, `create_ingredient`, `update_ingredient`, `delete_ingredient` | Ingrédients comptés au poids (`unit: "g"`, macros pour 100 g) ou à la pièce (`unit: "piece"`, macros par pièce : œuf, oignon, gousse). Noms uniques ; suppression, ou changement d'unité, refusés si une recette l'utilise |
| `search_foods`, `create_ingredient_from_food` | Recherche dans la table Ciqual de l'Anses (aliments génériques, valeurs pour 100 g, voir [ciqual.md](ciqual.md)) et création d'un ingrédient qui en copie les valeurs (`unit: "piece"` avec `piece_grams`, le poids d'une pièce). Un ingrédient du même nom existant est renvoyé au lieu d'un doublon |
| `list_recipes`, `create_recipe`, `update_recipe`, `delete_recipe` | Recettes : ingrédients avec une `quantity` entière dans leur unité (grammes ou pièces), macros totales et par portion calculées, `steps` (liste ordonnée d'instructions, 100 au plus, 1 000 caractères chacune ; une étape est une chaîne ou `{ text, items: [{ ingredient_id, quantity? }] }` avec les ingrédients de la recette qu'elle utilise, `quantity` seulement pour une quantité partielle), `description` = remarques (astuces, conservation). `items` et `steps` remplacent chacun toute la liste |
| `import_recipe` | Importe une recette complète en une transaction : réutilise les ingrédients existants (nom sans casse ni accents), crée les manquants avec leur `unit` et soit un `food_id` Ciqual (+ `piece_grams` à la pièce), soit leurs macros pour 100 g ou par pièce (estimées par l'agent) ; un ingrédient existant doit être donné dans son unité, crée la recette et ses étapes (`{ text, ingredients: [{ name, quantity? }] }` possible). Tout ou rien. `dry_run: true` renvoie le résultat sans rien enregistrer. Réponse : `recipe`, `created` (`food` renseigné pour ceux venant de Ciqual), `reused` |
| `duplicate_recipe` | Copie une recette (ingrédients, étapes, remarques) pour en faire une variante ; nom par défaut « <nom> (copie) », numéroté si déjà pris |
| `cook_recipe` | Cuisine une recette : crée un plat batch (totaux × `scale`, divisés en `portions` ; par défaut portions de la recette × `scale`, arrondies à la demi-portion), en une transaction |

Les jours sont au format `YYYY-MM-DD` ; sans jour, c'est aujourd'hui dans le fuseau `PANTRIUM_TZ`.
Dans `changes`, `null` n'est accepté que pour les champs effaçables (`minutes`, `weight_kg`, `note`) et les efface ; ailleurs il est refusé. Une `note` vide efface aussi la note. Chaque champ chiffré décrit son unité dans le schéma (kcal, grammes, minutes, kg).
