-- All user data is scoped by user_id (single user today, multi-user ready).
-- Macros are stored as DOUBLE PRECISION; kcal is rounded to an integer by the app.

CREATE TYPE meal_slot AS ENUM ('breakfast', 'lunch', 'snack', 'dinner');
CREATE TYPE dish_kind AS ENUM ('batch', 'recurring');

CREATE TABLE users (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name        TEXT NOT NULL UNIQUE,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE goals (
    user_id    UUID PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    kcal       DOUBLE PRECISION NOT NULL DEFAULT 2200,
    protein    DOUBLE PRECISION NOT NULL DEFAULT 140,
    carbs      DOUBLE PRECISION NOT NULL DEFAULT 240,
    fat        DOUBLE PRECISION NOT NULL DEFAULT 75,
    weight_kg  DOUBLE PRECISION
);

-- Macros on dishes are per portion.
CREATE TABLE dishes (
    id             UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id        UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    kind           dish_kind NOT NULL,
    name           TEXT NOT NULL,
    description    TEXT NOT NULL DEFAULT '',
    default_slot   meal_slot,
    portions       DOUBLE PRECISION,
    portions_left  DOUBLE PRECISION,
    kcal           DOUBLE PRECISION NOT NULL DEFAULT 0,
    protein        DOUBLE PRECISION NOT NULL DEFAULT 0,
    carbs          DOUBLE PRECISION NOT NULL DEFAULT 0,
    fat            DOUBLE PRECISION NOT NULL DEFAULT 0,
    created_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_used_at   TIMESTAMPTZ,
    CHECK (kind = 'recurring' OR (portions > 0 AND portions_left >= 0 AND portions_left <= portions))
);
CREATE INDEX dishes_user_idx ON dishes (user_id);

CREATE TABLE meals (
    id           UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id      UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    day          DATE NOT NULL,
    slot         meal_slot NOT NULL,
    name         TEXT NOT NULL,
    description  TEXT NOT NULL DEFAULT '',
    kcal         DOUBLE PRECISION NOT NULL DEFAULT 0,
    protein      DOUBLE PRECISION NOT NULL DEFAULT 0,
    carbs        DOUBLE PRECISION NOT NULL DEFAULT 0,
    fat          DOUBLE PRECISION NOT NULL DEFAULT 0,
    note         TEXT,
    dish_id      UUID REFERENCES dishes(id) ON DELETE SET NULL,
    portions     DOUBLE PRECISION,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX meals_user_day_idx ON meals (user_id, day);

CREATE TABLE activities (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id     UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    day         DATE NOT NULL,
    name        TEXT NOT NULL,
    minutes     DOUBLE PRECISION,
    kcal        DOUBLE PRECISION NOT NULL DEFAULT 0,
    note        TEXT,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX activities_user_day_idx ON activities (user_id, day);
