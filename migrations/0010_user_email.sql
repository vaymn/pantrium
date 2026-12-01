-- The login identifier becomes an e-mail address (#142), stored normalised (trimmed, lowercase).
-- The format is only checked when an address is set: existing values are not turned into
-- addresses here (renamed with `pantrium-server set-email`).
ALTER TABLE users RENAME COLUMN name TO email;
ALTER TABLE users RENAME CONSTRAINT users_name_key TO users_email_key;
-- Normalise the existing values, except those that would collide with another one once
-- normalised (old free-form names such as `Bob` and `bob`): those stay as they are.
UPDATE users u SET email = lower(btrim(u.email))
WHERE NOT EXISTS (
    SELECT 1 FROM users o
    WHERE o.id <> u.id AND lower(btrim(o.email)) = lower(btrim(u.email))
);
-- Unique regardless of case, enforced by the database whatever the caller. Skipped (with a
-- notice) only while such colliding old names remain.
DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM users GROUP BY lower(email) HAVING count(*) > 1) THEN
        CREATE UNIQUE INDEX users_email_lower_key ON users (lower(email));
    ELSE
        RAISE NOTICE 'users: logins differing only by case remain, users_email_lower_key not created';
    END IF;
END $$;
