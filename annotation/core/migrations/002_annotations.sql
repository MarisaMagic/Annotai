CREATE TABLE categories (
    category_id TEXT PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    version INTEGER NOT NULL CHECK(version > 0),
    external_namespace TEXT,
    external_id TEXT,
    CHECK((external_namespace IS NULL) = (external_id IS NULL)),
    UNIQUE(external_namespace, external_id)
);
CREATE TABLE objects (
    object_id TEXT PRIMARY KEY,
    image_id TEXT NOT NULL REFERENCES images(image_id),
    content_version TEXT NOT NULL,
    category_id TEXT NOT NULL REFERENCES categories(category_id),
    version INTEGER NOT NULL CHECK(version > 0),
    geometry_type TEXT NOT NULL CHECK(geometry_type = 'box'),
    protected INTEGER NOT NULL CHECK(protected IN (0,1)),
    origin_json TEXT NOT NULL,
    external_namespace TEXT,
    external_id TEXT,
    CHECK((external_namespace IS NULL) = (external_id IS NULL)),
    UNIQUE(image_id, content_version, external_namespace, external_id)
);
CREATE INDEX objects_image ON objects(image_id, object_id);
CREATE TABLE box_geometries (
    object_id TEXT PRIMARY KEY REFERENCES objects(object_id) ON DELETE CASCADE,
    x REAL NOT NULL CHECK(x >= 0),
    y REAL NOT NULL CHECK(y >= 0),
    width REAL NOT NULL CHECK(width > 0),
    height REAL NOT NULL CHECK(height > 0)
);
CREATE TABLE annotation_history (
    revision INTEGER NOT NULL CHECK(revision > 0),
    ordinal INTEGER NOT NULL CHECK(ordinal >= 0),
    image_id TEXT NOT NULL REFERENCES images(image_id),
    object_id TEXT NOT NULL,
    actor TEXT NOT NULL CHECK(actor IN ('human','agent','import')),
    before_json TEXT,
    after_json TEXT,
    PRIMARY KEY(revision, ordinal)
);
PRAGMA user_version = 2;
