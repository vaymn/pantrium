-- Ingredients (macros per 100 g) and recipes (ingredients with quantities).
-- Cooking a recipe creates a batch dish; the dish keeps a link to its recipe.

CREATE TABLE ingredients (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id     UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name        TEXT NOT NULL,
    kcal        DOUBLE PRECISION NOT NULL,
    protein     DOUBLE PRECISION NOT NULL,
    carbs       DOUBLE PRECISION NOT NULL,
    fat         DOUBLE PRECISION NOT NULL,
    -- Weight of one piece (an egg, an onion), to enter quantities as pieces.
    piece_g     DOUBLE PRECISION CHECK (piece_g > 0),
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX ingredients_user_name_idx ON ingredients (user_id, lower(name));

CREATE TABLE recipes (
    id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id       UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name          TEXT NOT NULL,
    description   TEXT NOT NULL DEFAULT '',
    portions      DOUBLE PRECISION NOT NULL CHECK (portions > 0),
    default_slot  meal_slot,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX recipes_user_idx ON recipes (user_id);

CREATE TABLE recipe_items (
    recipe_id      UUID NOT NULL REFERENCES recipes(id) ON DELETE CASCADE,
    position       INTEGER NOT NULL,
    -- An ingredient used by a recipe cannot be deleted.
    ingredient_id  UUID NOT NULL REFERENCES ingredients(id) ON DELETE RESTRICT,
    grams          DOUBLE PRECISION NOT NULL CHECK (grams > 0),
    PRIMARY KEY (recipe_id, position)
);
CREATE INDEX recipe_items_ingredient_idx ON recipe_items (ingredient_id);

ALTER TABLE dishes ADD COLUMN recipe_id UUID REFERENCES recipes(id) ON DELETE SET NULL;
