-- An ingredient can be made from a reference food: its values are copied, the link only says
-- where they came from (and allows taking them again). piece_grams: weight of one piece, to
-- turn the food's per-100 g values into per-piece ones.

ALTER TABLE ingredients
    ADD COLUMN food_id INTEGER REFERENCES foods (id) ON DELETE SET NULL,
    ADD COLUMN piece_grams DOUBLE PRECISION CHECK (piece_grams > 0),
    ADD CONSTRAINT piece_grams_only_by_piece CHECK (piece_grams IS NULL OR unit = 'piece');
