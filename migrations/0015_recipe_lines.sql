-- Recipe lines carry their own values, copied when chosen (from a reference food, from one of
-- the user's own foods, or typed): editing or deleting a food no longer touches any recipe.
-- The user's ingredients become "own foods", a personal catalogue of foods Ciqual lacks; the
-- ones copied from Ciqual (still linked, so never edited by hand) are no longer needed.

ALTER TABLE ingredients RENAME TO own_foods;
ALTER TABLE own_foods RENAME CONSTRAINT ingredients_pkey TO own_foods_pkey;
ALTER INDEX ingredients_user_name_idx RENAME TO own_foods_user_name_idx;

-- Lines: a stable id (steps point at it), the values per 100 g / per piece, and where they came
-- from (informative only: the origin may disappear, the line keeps its values).
ALTER TABLE recipe_items
    ADD COLUMN id UUID NOT NULL DEFAULT gen_random_uuid(),
    ADD COLUMN name TEXT,
    ADD COLUMN unit ingredient_unit,
    ADD COLUMN kcal DOUBLE PRECISION,
    ADD COLUMN protein DOUBLE PRECISION,
    ADD COLUMN carbs DOUBLE PRECISION,
    ADD COLUMN fat DOUBLE PRECISION,
    ADD COLUMN food_id INTEGER REFERENCES foods (id) ON DELETE SET NULL,
    -- Weight of one piece, to take per-piece values from a reference food again.
    ADD COLUMN piece_grams DOUBLE PRECISION CHECK (piece_grams > 0),
    ADD COLUMN own_food_id UUID REFERENCES own_foods (id) ON DELETE SET NULL,
    -- Values changed by hand after being copied from the origin.
    ADD COLUMN edited BOOLEAN NOT NULL DEFAULT FALSE;

UPDATE recipe_items ri SET
    name = f.name, unit = f.unit,
    kcal = f.kcal, protein = f.protein, carbs = f.carbs, fat = f.fat,
    food_id = f.food_id, piece_grams = f.piece_grams,
    own_food_id = CASE WHEN f.food_id IS NULL THEN f.id END
FROM own_foods f WHERE f.id = ri.ingredient_id;

ALTER TABLE recipe_items
    ALTER COLUMN name SET NOT NULL,
    ALTER COLUMN unit SET NOT NULL,
    ALTER COLUMN kcal SET NOT NULL,
    ALTER COLUMN protein SET NOT NULL,
    ALTER COLUMN carbs SET NOT NULL,
    ALTER COLUMN fat SET NOT NULL,
    ADD CONSTRAINT recipe_items_piece_grams CHECK (piece_grams IS NULL OR unit = 'piece'),
    DROP CONSTRAINT recipe_items_pkey,
    ADD PRIMARY KEY (id);
CREATE INDEX recipe_items_recipe_idx ON recipe_items (recipe_id, position);
CREATE INDEX recipe_items_own_food_idx ON recipe_items (own_food_id);

-- Step ingredients point at a line. An ingredient listed twice in a recipe maps to its first
-- line; a partial quantity larger than that line becomes "all of it".
ALTER TABLE recipe_step_items ADD COLUMN item_id UUID REFERENCES recipe_items (id) ON DELETE CASCADE;
UPDATE recipe_step_items si SET item_id = (
    SELECT ri.id FROM recipe_items ri
    WHERE ri.recipe_id = si.recipe_id AND ri.ingredient_id = si.ingredient_id
    ORDER BY ri.position LIMIT 1
);
DELETE FROM recipe_step_items WHERE item_id IS NULL;
UPDATE recipe_step_items si SET quantity = NULL
FROM recipe_items ri WHERE ri.id = si.item_id
  AND (SELECT sum(o.quantity) FROM recipe_step_items o WHERE o.item_id = si.item_id) > ri.quantity;
ALTER TABLE recipe_step_items
    DROP COLUMN ingredient_id,
    ALTER COLUMN item_id SET NOT NULL,
    ADD UNIQUE (recipe_id, step_position, item_id);
CREATE INDEX recipe_step_items_item_idx ON recipe_step_items (item_id);

ALTER TABLE recipe_items DROP COLUMN ingredient_id;

-- Own foods: only those typed by hand remain.
DELETE FROM own_foods WHERE food_id IS NOT NULL;
ALTER TABLE own_foods DROP COLUMN food_id, DROP COLUMN piece_grams;
