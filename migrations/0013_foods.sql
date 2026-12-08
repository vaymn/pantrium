-- Reference foods (Anses Ciqual table), shared by every user and read-only for them.
-- Filled at startup from crates/core/data/ciqual.tsv (foods::sync), not by this migration.

CREATE TABLE foods (
    id INTEGER PRIMARY KEY,               -- Ciqual code (alim_code)
    name TEXT NOT NULL,
    name_key TEXT NOT NULL,               -- normalised name (ingredients::normalize_name), for search
    food_group TEXT NOT NULL,
    kcal DOUBLE PRECISION NOT NULL,       -- per 100 g
    protein DOUBLE PRECISION NOT NULL,
    carbs DOUBLE PRECISION NOT NULL,
    fat DOUBLE PRECISION NOT NULL,
    incomplete BOOLEAN NOT NULL           -- a macro was missing in the source (counted as 0)
);

-- Which data file is loaded: one row.
CREATE TABLE food_source (
    singleton BOOLEAN PRIMARY KEY DEFAULT TRUE CHECK (singleton),
    label TEXT,                            -- e.g. "Anses, Table Ciqual 2025"
    digest TEXT NOT NULL,                  -- SHA-256 of the data file
    loaded_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
