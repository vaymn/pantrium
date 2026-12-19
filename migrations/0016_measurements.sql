-- Body measurements (#186): one entry per user and day, each measurement in cm and optional.
-- Informative only: nothing else reads them.
CREATE TABLE measurements (
    user_id     UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    day         DATE NOT NULL,
    neck        DOUBLE PRECISION,
    shoulders   DOUBLE PRECISION,
    chest       DOUBLE PRECISION,
    waist       DOUBLE PRECISION,
    hips        DOUBLE PRECISION,
    arm_left    DOUBLE PRECISION,
    arm_right   DOUBLE PRECISION,
    thigh_left  DOUBLE PRECISION,
    thigh_right DOUBLE PRECISION,
    calf_left   DOUBLE PRECISION,
    calf_right  DOUBLE PRECISION,
    note        TEXT,
    PRIMARY KEY (user_id, day)
);
-- "At least one measurement" is checked by the core after the upsert, in its transaction: a
-- CHECK constraint would also apply to the INSERT half of the upsert, before the conflict, and
-- refuse completing a day with a cleared value.
