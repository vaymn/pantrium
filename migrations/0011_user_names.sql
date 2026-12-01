-- First and last name, optional, separate from the login address (#143, #140).
ALTER TABLE users ADD COLUMN first_name TEXT, ADD COLUMN last_name TEXT;
