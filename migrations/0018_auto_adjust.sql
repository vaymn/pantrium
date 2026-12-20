-- Goals applied automatically from the trends (#194): an opt-in setting and the log of the
-- adjustments (to tell the user and to undo them).
ALTER TABLE goals ADD COLUMN auto_adjust BOOLEAN NOT NULL DEFAULT false;

CREATE TABLE goal_adjustments (
    id             UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id        UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    -- Day of the adjustment in PANTRIUM_TZ: at most one every 7 days.
    day            DATE NOT NULL,
    at             TIMESTAMPTZ NOT NULL DEFAULT now(),
    goals_before   JSONB NOT NULL,
    goals_after    JSONB NOT NULL,
    answers_before JSONB,
    sport_in_goal_before BOOLEAN NOT NULL,
    weight_kg      DOUBLE PRECISION,
    body_fat_pct   DOUBLE PRECISION,
    -- Undone: goals and answers put back; the next adjustment waits 7 days from this day.
    undone_on      DATE,
    seen_at        TIMESTAMPTZ
);
CREATE INDEX goal_adjustments_user_day ON goal_adjustments (user_id, day DESC);
