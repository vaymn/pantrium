-- Ordered recipe steps. The free-text description becomes "remarks".

CREATE TABLE recipe_steps (
    recipe_id  UUID NOT NULL REFERENCES recipes(id) ON DELETE CASCADE,
    position   INTEGER NOT NULL,
    text       TEXT NOT NULL CHECK (text <> ''),
    PRIMARY KEY (recipe_id, position)
);

-- Existing multi-line descriptions become one step per non-empty line, without a leading
-- "1." / "2)" / "-" marker. A single-line description stays as a remark, and so does one that
-- would break the step limits (more than 100 steps or a step over 1000 characters).
CREATE TEMPORARY TABLE migrated_steps ON COMMIT DROP AS
SELECT r.id AS recipe_id, (l.n - 1)::int AS position, l.text
FROM recipes r
CROSS JOIN LATERAL (
    SELECT t.text, row_number() OVER (ORDER BY t.ord) AS n
    FROM (
        SELECT ord, btrim(regexp_replace(line, E'^[ \\t]*([0-9]+[.)]|[-*•])[ \\t]+', ''), E' \t\r') AS text
        FROM regexp_split_to_table(r.description, E'\n') WITH ORDINALITY AS s(line, ord)
    ) t
    WHERE t.text <> ''
) l;

DELETE FROM migrated_steps m
WHERE m.recipe_id IN (
    SELECT recipe_id FROM migrated_steps
    GROUP BY recipe_id
    HAVING count(*) < 2 OR count(*) > 100 OR max(char_length(text)) > 1000
);

INSERT INTO recipe_steps (recipe_id, position, text)
SELECT recipe_id, position, text FROM migrated_steps;

UPDATE recipes r SET description = ''
WHERE EXISTS (SELECT 1 FROM recipe_steps s WHERE s.recipe_id = r.id);
