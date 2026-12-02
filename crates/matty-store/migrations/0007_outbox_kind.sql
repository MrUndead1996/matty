-- The post's type for a queued send, such as `burn_on_read`, or '' for a
-- regular message, so a send queued offline keeps it.
ALTER TABLE outbox ADD COLUMN kind TEXT NOT NULL DEFAULT '';
