-- Weigh-ins (#124): one per day (the last one replaces it), for the trend and the observed
-- expenditure.
CREATE TABLE weights (
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    day     DATE NOT NULL,
    kg      DOUBLE PRECISION NOT NULL,
    note    TEXT,
    PRIMARY KEY (user_id, day)
);
