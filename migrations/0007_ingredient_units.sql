-- An ingredient is counted by weight (macros per 100 g, quantities in grams) or by piece
-- (macros per piece, quantities in pieces). The piece weight and its conversion go away.

CREATE TYPE ingredient_unit AS ENUM ('g', 'piece');
ALTER TABLE ingredients ADD COLUMN unit ingredient_unit NOT NULL DEFAULT 'g';

-- Ingredients that had a piece weight become counted by piece: quantities in pieces (full
-- precision, so every recipe keeps exactly the same kcal), macros per piece.
UPDATE recipe_items ri SET grams = ri.grams / i.piece_g
FROM ingredients i WHERE i.id = ri.ingredient_id AND i.piece_g IS NOT NULL;
UPDATE recipe_step_items si SET grams = si.grams / i.piece_g
FROM ingredients i WHERE i.id = si.ingredient_id AND i.piece_g IS NOT NULL AND si.grams IS NOT NULL;
UPDATE ingredients SET
    unit = 'piece',
    kcal = kcal * piece_g / 100,
    protein = protein * piece_g / 100,
    carbs = carbs * piece_g / 100,
    fat = fat * piece_g / 100
WHERE piece_g IS NOT NULL;

ALTER TABLE ingredients DROP COLUMN piece_g;
ALTER TABLE recipe_items RENAME COLUMN grams TO quantity;
ALTER TABLE recipe_step_items RENAME COLUMN grams TO quantity;
