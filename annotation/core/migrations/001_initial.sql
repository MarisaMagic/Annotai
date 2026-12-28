PRAGMA application_id = 1095650895;
PRAGMA user_version = 1;
CREATE TABLE project (
    singleton INTEGER PRIMARY KEY CHECK(singleton = 1),
    project_id TEXT NOT NULL UNIQUE,
    workspace_root TEXT NOT NULL,
    revision INTEGER NOT NULL CHECK(revision >= 0)
);
CREATE TABLE sources (
    source_id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES project(project_id),
    source_path TEXT NOT NULL UNIQUE,
    fingerprint TEXT
);
CREATE TABLE images (
    image_id TEXT PRIMARY KEY,
    source_id TEXT NOT NULL UNIQUE REFERENCES sources(source_id),
    raw_width INTEGER,
    raw_height INTEGER,
    orientation INTEGER CHECK(orientation BETWEEN 1 AND 8),
    status TEXT NOT NULL CHECK(status IN ('ready','unavailable')),
    reason TEXT,
    CHECK((raw_width IS NULL AND raw_height IS NULL) OR (raw_width > 0 AND raw_height > 0)),
    CHECK((status='ready' AND reason IS NULL AND orientation=1 AND raw_width IS NOT NULL)
       OR (status='unavailable' AND reason IS NOT NULL))
);
