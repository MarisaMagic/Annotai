-- Unknown legacy times remain NULL. Never infer them from file metadata.
ALTER TABLE annotation_history ADD COLUMN committed_at_utc TEXT;
ALTER TABLE annotation_submissions ADD COLUMN committed_at_utc TEXT;
ALTER TABLE category_history ADD COLUMN committed_at_utc TEXT;
PRAGMA user_version=4;
