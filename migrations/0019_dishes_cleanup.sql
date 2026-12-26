-- Batch dishes out of stock deleted automatically after a while (#204), an opt-in setting.
-- When the stock reached 0; NULL while portions are left, and for recurring dishes.
ALTER TABLE dishes ADD COLUMN emptied_at TIMESTAMPTZ;
UPDATE dishes SET emptied_at = now() WHERE kind = 'batch' AND portions_left = 0;
-- When the user switched the setting on; NULL = off. The delay counts from the later of the two.
ALTER TABLE users ADD COLUMN dishes_cleanup_since TIMESTAMPTZ;
