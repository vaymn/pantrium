-- Onboarding questionnaire (#119): the answers, kept to prefill a new pass and to recompute.
-- `answers` is validated by `pantrium_core::profile::Answers`; NULL until first saved.
CREATE TABLE profiles (
    user_id    UUID PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    answers    JSONB,
    -- "Plus tard" on the onboarding banner: not offered again.
    dismissed  BOOLEAN NOT NULL DEFAULT false,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- The user's usual sport is included in the kcal goal ("je ne note pas mes séances"): the
-- per-session activity bonus is then off, so sport is not counted twice.
ALTER TABLE goals ADD COLUMN sport_in_goal BOOLEAN NOT NULL DEFAULT false;
