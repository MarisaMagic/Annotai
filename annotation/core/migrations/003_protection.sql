CREATE TABLE annotation_tombstones (
    object_id TEXT PRIMARY KEY,
    image_id TEXT NOT NULL REFERENCES images(image_id),
    content_version TEXT NOT NULL,
    version INTEGER NOT NULL CHECK(version > 0),
    actor TEXT NOT NULL CHECK(actor IN ('human','agent','import')),
    snapshot_json TEXT NOT NULL,
    external_namespace TEXT,
    external_id TEXT
);
CREATE INDEX tombstones_image ON annotation_tombstones(image_id,content_version);
CREATE INDEX tombstones_external ON annotation_tombstones(image_id,content_version,external_namespace,external_id);
CREATE TABLE annotation_submissions (
    submission_id TEXT PRIMARY KEY,
    image_id TEXT NOT NULL REFERENCES images(image_id),
    content_version TEXT NOT NULL,
    actor TEXT NOT NULL CHECK(actor IN ('human','agent','import')),
    semantics_json TEXT NOT NULL,
    outcome_json TEXT NOT NULL
);
CREATE TABLE annotation_conflicts (
    submission_id TEXT NOT NULL REFERENCES annotation_submissions(submission_id),
    operation_index INTEGER NOT NULL CHECK(operation_index >= 0),
    image_id TEXT NOT NULL REFERENCES images(image_id),
    content_version TEXT NOT NULL,
    code TEXT NOT NULL,
    candidate_json TEXT NOT NULL,
    PRIMARY KEY(submission_id,operation_index)
);
CREATE INDEX conflicts_image ON annotation_conflicts(image_id,submission_id,operation_index);
CREATE TABLE annotation_history_links (
    revision INTEGER NOT NULL,
    ordinal INTEGER NOT NULL,
    submission_id TEXT NOT NULL REFERENCES annotation_submissions(submission_id),
    undo_revision INTEGER,
    undo_ordinal INTEGER,
    PRIMARY KEY(revision,ordinal),
    FOREIGN KEY(revision,ordinal) REFERENCES annotation_history(revision,ordinal)
);
CREATE TABLE category_history (
    revision INTEGER NOT NULL,
    ordinal INTEGER NOT NULL,
    category_id TEXT NOT NULL,
    actor TEXT NOT NULL CHECK(actor IN ('human','agent','import')),
    before_json TEXT,
    after_json TEXT,
    PRIMARY KEY(revision,ordinal)
);
CREATE TABLE category_protection (category_id TEXT PRIMARY KEY);
PRAGMA user_version=3;
