-- The login identifier becomes an e-mail address (#142). Stored normalised (trimmed, lowercase),
-- so the existing UNIQUE constraint makes it unique regardless of case. Existing values are kept:
-- the format is only checked when an address is set (they cannot be turned into addresses here).
ALTER TABLE users RENAME COLUMN name TO email;
ALTER TABLE users RENAME CONSTRAINT users_name_key TO users_email_key;
UPDATE users SET email = lower(btrim(email));
