-- Ordered recipe steps. The free-text description becomes "remarks".

CREATE TABLE recipe_steps (
    recipe_id  UUID NOT NULL REFERENCES recipes(id) ON DELETE CASCADE,
    position   INTEGER NOT NULL,
    text       TEXT NOT NULL CHECK (text <> ''),
    PRIMARY KEY (recipe_id, position)
);

-- Existing multi-line descriptions become one step per non-empty line; a single-line
-- description stays as a remark.
INSERT INTO recipe_steps (recipe_id, position, text)
SELECT r.id, (l.n - 1)::int, l.text
FROM recipes r
CROSS JOIN LATERAL (
    SELECT btrim(line, E' \t\r') AS text, row_number() OVER (ORDER BY ord) AS n
    FROM regexp_split_to_table(r.description, E'\n') WITH ORDINALITY AS t(line, ord)
    WHERE btrim(line, E' \t\r') <> ''
) l
WHERE (SELECT count(*) FROM regexp_split_to_table(r.description, E'\n') AS x(line)
       WHERE btrim(line, E' \t\r') <> '') > 1;

UPDATE recipes r SET description = ''
WHERE EXISTS (SELECT 1 FROM recipe_steps s WHERE s.recipe_id = r.id);
