-- Recipe ingredients used by a step, with an optional partial quantity (NULL = the recipe's
-- whole quantity of that ingredient). Replaced together with the steps; the ingredient must be
-- in the recipe (checked by recipes::set_steps, and pruned when it leaves the recipe).

CREATE TABLE recipe_step_items (
    recipe_id      UUID NOT NULL,
    step_position  INTEGER NOT NULL,
    position       INTEGER NOT NULL,
    ingredient_id  UUID NOT NULL REFERENCES ingredients(id) ON DELETE CASCADE,
    grams          DOUBLE PRECISION CHECK (grams > 0),
    PRIMARY KEY (recipe_id, step_position, position),
    UNIQUE (recipe_id, step_position, ingredient_id),
    FOREIGN KEY (recipe_id, step_position) REFERENCES recipe_steps (recipe_id, position) ON DELETE CASCADE
);
CREATE INDEX recipe_step_items_ingredient_idx ON recipe_step_items (ingredient_id);
