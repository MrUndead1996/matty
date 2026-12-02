-- The server a shared channel brought the post from, or '' for one written
-- on this server, so a delete can warn that the other copy stays.
ALTER TABLE posts ADD COLUMN remote_id TEXT NOT NULL DEFAULT '';
