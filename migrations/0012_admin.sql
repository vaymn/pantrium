-- Account administration (#144): roles, disabled and anonymised accounts, last login, and a
-- forced password change after an admin reset.
ALTER TABLE users
    ADD COLUMN role TEXT NOT NULL DEFAULT 'user' CHECK (role IN ('user', 'admin')),
    ADD COLUMN disabled_at TIMESTAMPTZ,
    ADD COLUMN anonymized_at TIMESTAMPTZ,
    ADD COLUMN last_login_at TIMESTAMPTZ,
    ADD COLUMN must_change_password BOOLEAN NOT NULL DEFAULT false;
