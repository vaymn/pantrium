# Aliments de référence (Ciqual)

Pantrium embarque la table de composition nutritionnelle **Ciqual** de l'Anses, commune à tous
les comptes et en lecture seule : on y cherche des aliments pour créer ses ingrédients
(`GET /api/foods?q=…`, outil MCP `search_foods`). Aucun appel réseau à l'exécution.

Source : Anses, Table de composition nutritionnelle des aliments Ciqual,
https://ciqual.anses.fr, sous Licence Ouverte Etalab 2.0. La mention de la source (avec
l'année) est affichée par l'application à côté des résultats.

## Mettre à jour les données

1. Télécharger l'export **XML** sur la page de téléchargement de https://ciqual.anses.fr (archive `.7z` depuis la version 2025, par ex. `2025_11_03.7z`; les liens 2020 de data.gouv.fr ne marchent plus) et l'extraire.
2. `tools/ciqual-convert.py <dossier> "Anses, Table Ciqual <année>" > crates/core/data/ciqual.tsv`
3. Committer `crates/core/data/ciqual.tsv` et publier une version.

Le fichier est intégré au binaire et chargé dans la table `foods` au démarrage, seulement s'il a
changé (empreinte SHA-256 dans `food_source`). Les valeurs sont gardées telles que Ciqual les
écrit et interprétées par `pantrium_core::foods::parse_value` : « traces » et « < x » comptent
pour 0, « - » est une valeur manquante (comptée 0, l'aliment est marqué `incomplete` ; sans
énergie, elle est recalculée en 4/4/9). Les ingrédients créés depuis un aliment en ont copié les
valeurs : une mise à jour ne les modifie pas.
