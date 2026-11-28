CREATE TYPE meal_slot AS ENUM ('breakfast', 'lunch', 'snack', 'dinner');
CREATE TYPE entry_source AS ENUM ('app', 'claude');
CREATE TYPE dish_kind AS ENUM ('batch', 'recurring');

CREATE TABLE settings (
    id            SMALLINT PRIMARY KEY DEFAULT 1 CHECK (id = 1),
    goal_kcal     INTEGER NOT NULL DEFAULT 2200,
    goal_protein  NUMERIC(6,1) NOT NULL DEFAULT 140,
    goal_carbs    NUMERIC(6,1) NOT NULL DEFAULT 240,
    goal_fat      NUMERIC(6,1) NOT NULL DEFAULT 75,
    weight_kg     NUMERIC(5,1)
);
INSERT INTO settings DEFAULT VALUES;

-- Macros on dishes are per portion.
CREATE TABLE dishes (
    id             UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    kind           dish_kind NOT NULL,
    name           TEXT NOT NULL,
    description    TEXT NOT NULL DEFAULT '',
    default_slot   meal_slot,
    portions       NUMERIC(6,1),
    portions_left  NUMERIC(6,1),
    kcal           INTEGER NOT NULL DEFAULT 0,
    protein        NUMERIC(6,1) NOT NULL DEFAULT 0,
    carbs          NUMERIC(6,1) NOT NULL DEFAULT 0,
    fat            NUMERIC(6,1) NOT NULL DEFAULT 0,
    created_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_used_at   TIMESTAMPTZ,
    CHECK (kind = 'recurring' OR (portions > 0 AND portions_left >= 0 AND portions_left <= portions))
);

CREATE TABLE meals (
    id           UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    day          DATE NOT NULL,
    slot         meal_slot NOT NULL,
    name         TEXT NOT NULL,
    description  TEXT NOT NULL DEFAULT '',
    kcal         INTEGER NOT NULL DEFAULT 0,
    protein      NUMERIC(6,1) NOT NULL DEFAULT 0,
    carbs        NUMERIC(6,1) NOT NULL DEFAULT 0,
    fat          NUMERIC(6,1) NOT NULL DEFAULT 0,
    dish_id      UUID REFERENCES dishes(id) ON DELETE SET NULL,
    portions     NUMERIC(4,1),
    source       entry_source NOT NULL DEFAULT 'app',
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX meals_day_idx ON meals (day);

CREATE TABLE activities (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    day         DATE NOT NULL,
    name        TEXT NOT NULL,
    minutes     INTEGER,
    kcal        INTEGER NOT NULL DEFAULT 0,
    source      entry_source NOT NULL DEFAULT 'app',
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX activities_day_idx ON activities (day);
