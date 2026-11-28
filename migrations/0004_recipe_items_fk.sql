-- Deleting a user cascades to both recipes and ingredients; a RESTRICT/NO ACTION reference from
-- recipe_items to ingredients made that cascade fail. The reference now cascades, and refusing
-- to delete an ingredient still used by a recipe is enforced by ingredients::delete instead.
ALTER TABLE recipe_items DROP CONSTRAINT recipe_items_ingredient_id_fkey;
ALTER TABLE recipe_items
    ADD CONSTRAINT recipe_items_ingredient_id_fkey
    FOREIGN KEY (ingredient_id) REFERENCES ingredients(id) ON DELETE CASCADE;
