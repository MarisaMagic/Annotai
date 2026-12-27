use crate::project::{self, error, path_text, ProjectInfo, ProjectLocation, SCHEMA_VERSION};
use crate::protocol::ProtocolError;
use rusqlite::{Connection, OpenFlags, TransactionBehavior};
use std::path::Path;
use std::time::Duration;

pub const APPLICATION_ID: i64 = 1_095_650_895;
pub const BUSY_TIMEOUT_MILLIS: u64 = 1500;
pub(crate) struct Store {
    pub connection: Connection,
    pub info: ProjectInfo,
}

pub(crate) fn db_error(e: rusqlite::Error) -> ProtocolError {
    if matches!(&e, rusqlite::Error::SqliteFailure(code, _) if code.extended_code == rusqlite::ffi::SQLITE_READONLY_ROLLBACK)
    {
        return recovery_required();
    }
    match e.sqlite_error_code() {
        Some(rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked) => error(
            "storage_busy",
            "Project storage is busy; retry the operation.",
        ),
        Some(rusqlite::ErrorCode::ReadOnly | rusqlite::ErrorCode::PermissionDenied | rusqlite::ErrorCode::CannotOpen) => error("storage_permission", "Project storage cannot be opened with the required permissions; check database and management directory access."),
        _ => error("storage_error", "Unable to access project storage."),
    }
}
fn invalid_schema(e: rusqlite::Error) -> ProtocolError {
    let mapped = db_error(e);
    if mapped.code == "storage_busy"
        || mapped.code == "recovery_required"
        || matches!(mapped.code.as_str(), "storage_permission")
    {
        mapped
    } else {
        error(
            "invalid_project",
            "Project storage is malformed or not an Annotai project.",
        )
    }
}
fn recovery_required() -> ProtocolError {
    error("recovery_required", "Project has an interrupted transaction. Allow write access to the database and management directory, then reopen; keep its journal beside the database.")
}
fn connect(path: &Path, write: bool) -> Result<Connection, ProtocolError> {
    let flags = if write {
        OpenFlags::SQLITE_OPEN_READ_WRITE
    } else {
        OpenFlags::SQLITE_OPEN_READ_ONLY
    };
    let c = Connection::open_with_flags(path, flags | OpenFlags::SQLITE_OPEN_NO_MUTEX)
        .map_err(db_error)?;
    c.busy_timeout(Duration::from_millis(BUSY_TIMEOUT_MILLIS))
        .map_err(db_error)?;
    c.execute_batch("PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF;")
        .map_err(db_error)?;
    Ok(c)
}
fn validate(
    c: &Connection,
    root: &Path,
    management: &Path,
    expected_id: Option<&str>,
    integrity: bool,
) -> Result<ProjectInfo, ProtocolError> {
    let version: i64 = c
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(invalid_schema)?;
    if version > i64::from(SCHEMA_VERSION) {
        return Err(error(
            "unsupported_schema",
            "Project schema is newer than this core supports.",
        ));
    }
    let app: i64 = c
        .query_row("PRAGMA application_id", [], |r| r.get(0))
        .map_err(invalid_schema)?;
    if !(1..=i64::from(SCHEMA_VERSION)).contains(&version) || app != APPLICATION_ID {
        return Err(error(
            "invalid_project",
            "Project storage is malformed or not an Annotai project.",
        ));
    }
    if integrity {
        let check: String = c
            .query_row("PRAGMA quick_check(1)", [], |r| r.get(0))
            .map_err(invalid_schema)?;
        if check != "ok" {
            return Err(error(
                "invalid_project",
                "Project storage failed integrity validation.",
            ));
        }
    }
    // Compare against the actual migration's schema, not only column names:
    // reject added triggers/views and missing/replaced constraints before writes.
    let template = Connection::open_with_flags(
        ":memory:",
        OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_CREATE
            | OpenFlags::SQLITE_OPEN_MEMORY,
    )
    .map_err(db_error)?;
    template
        .execute_batch(include_str!("../migrations/001_initial.sql"))
        .map_err(db_error)?;
    if version >= 2 {
        template
            .execute_batch(include_str!("../migrations/002_annotations.sql"))
            .map_err(db_error)?;
    }
    if version >= 3 {
        template
            .execute_batch(include_str!("../migrations/003_protection.sql"))
            .map_err(db_error)?;
    }
    if version >= 4 {
        template
            .execute_batch(include_str!("../migrations/004_commit_time.sql"))
            .map_err(db_error)?;
    }
    if schema(c)? != schema(&template)? {
        return Err(error(
            "invalid_project",
            "Project schema does not match the supported format.",
        ));
    }
    if integrity {
        let broken: bool = c
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM pragma_foreign_key_check)",
                [],
                |r| r.get(0),
            )
            .map_err(invalid_schema)?;
        if broken {
            return Err(error(
                "invalid_project",
                "Project references failed integrity validation.",
            ));
        }
    }
    // Validate all columns before any writable access. No migration of unknown files.
    c.prepare("SELECT source_id,project_id,source_path,fingerprint FROM sources")
        .map_err(invalid_schema)?;
    c.prepare(
        "SELECT image_id,source_id,raw_width,raw_height,orientation,status,reason FROM images",
    )
    .map_err(invalid_schema)?;
    let (id, saved_root, revision): (String, String, i64) = c
        .query_row(
            "SELECT project_id,workspace_root,revision FROM project WHERE singleton=1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(invalid_schema)?;
    let count: i64 = c
        .query_row("SELECT count(*) FROM project", [], |r| r.get(0))
        .map_err(invalid_schema)?;
    if count != 1 || revision < 0 || id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(error("invalid_project", "Project metadata is malformed."));
    }
    if saved_root != path_text(root)? {
        return Err(error(
            "workspace_mismatch",
            "Project belongs to a different workspace root.",
        ));
    }
    if expected_id.is_some_and(|expected| expected != id) {
        return Err(error(
            "project_id_mismatch",
            "Project ID does not match this project.",
        ));
    }
    Ok(ProjectInfo {
        project_id: id,
        workspace_root: saved_root,
        management_directory: path_text(management)?,
        schema_version: version as u32,
        revision: revision as u64,
    })
}
type SchemaObject = (String, String, String, Option<String>);
fn schema(c: &Connection) -> Result<Vec<SchemaObject>, ProtocolError> {
    // Compare every object, including the migration's known internal indexes.
    // Pattern-based exclusion can accidentally hide legal user object names.
    c.prepare("SELECT type,name,tbl_name,sql FROM sqlite_schema ORDER BY type,name")
        .map_err(invalid_schema)?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .map_err(invalid_schema)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(invalid_schema)
}
pub(crate) fn open(
    location: &ProjectLocation,
    expected_id: Option<&str>,
    write: bool,
) -> Result<Store, ProtocolError> {
    let (root, management) = project::locations(location)?;
    let db = management.join("project.sqlite3");
    if !db.exists() {
        return Err(error(
            "project_not_found",
            "No project exists at this management location.",
        ));
    }
    if !db.is_file() {
        return Err(error(
            "invalid_project",
            "Project storage must be a regular database file.",
        ));
    }
    // Always probe read-only FIRST: opening unknown hot files writable would
    // let SQLite mutate them before our exact-format guard can run.
    let probe = connect(&db, false)?;
    probe.execute_batch("BEGIN").map_err(invalid_schema)?;
    match validate(&probe, &root, &management, expected_id, !write) {
        Ok(info) if !write => {
            return Ok(Store {
                connection: probe,
                info,
            })
        }
        Ok(_) => {}
        Err(e) if e.code == "recovery_required" => {
            drop(probe);
            recovery_preflight(&db, &root, &management, expected_id)?;
            let recovered = connect(&db, true).map_err(|e| {
                if e.code == "storage_busy" {
                    e
                } else {
                    recovery_required()
                }
            })?;
            recovered
                .execute_batch(if write { "BEGIN IMMEDIATE" } else { "BEGIN" })
                .map_err(|e| {
                    let mapped = db_error(e);
                    if mapped.code == "storage_busy" {
                        mapped
                    } else {
                        recovery_required()
                    }
                })?;
            let info = validate(&recovered, &root, &management, expected_id, true)?;
            return Ok(Store {
                connection: recovered,
                info,
            });
        }
        Err(e) => return Err(e),
    }
    drop(probe);
    let connection = connect(&db, true)?;
    // Hold a single schema/data snapshot through validation and the caller's
    // query/write work. Writers take their reserved lock before validation.
    connection
        .execute_batch(if write { "BEGIN IMMEDIATE" } else { "BEGIN" })
        .map_err(invalid_schema)?;
    let info = validate(&connection, &root, &management, expected_id, true)?;
    Ok(Store { connection, info })
}
fn recovery_preflight(
    db: &Path,
    root: &Path,
    management: &Path,
    expected_id: Option<&str>,
) -> Result<(), ProtocolError> {
    // This connection is ONLY a non-recovering format/identity probe, never a
    // data snapshot. Spill may leave data inconsistent; verify integrity AFTER
    // SQLite's own rollback. Fail closed if the schema/metadata is unrecognizable.
    let text = path_text(db)?;
    let text = text
        .strip_prefix(r"\\?\UNC\")
        .map(|p| format!("//{p}"))
        .unwrap_or_else(|| text.strip_prefix(r"\\?\").unwrap_or(&text).to_owned());
    let text = if cfg!(windows) {
        text.replace('\\', "/")
    } else {
        text
    };
    let mut escaped = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-_.:".contains(&byte) {
            escaped.push(byte as char);
        } else {
            escaped.push_str(&format!("%{byte:02X}"));
        }
    }
    let uri = format!(
        "file:{}{}?immutable=1&mode=ro",
        if escaped.as_bytes().get(1) == Some(&b':') {
            "/"
        } else {
            ""
        },
        escaped
    );
    let probe = Connection::open_with_flags(
        uri,
        OpenFlags::SQLITE_OPEN_READ_ONLY
            | OpenFlags::SQLITE_OPEN_URI
            | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(invalid_schema)?;
    probe
        .execute_batch("PRAGMA trusted_schema=OFF")
        .map_err(invalid_schema)?;
    validate(&probe, root, management, expected_id, false)?;
    Ok(())
}
pub(crate) fn create(
    location: &ProjectLocation,
    expected_id: Option<&str>,
) -> Result<ProjectInfo, ProtocolError> {
    let (root, management) = project::locations(location)?;
    let db = management.join("project.sqlite3");
    if db.exists() {
        return Ok(open(location, expected_id, false)?.info);
    }
    if expected_id.is_some() {
        return Err(error(
            "project_id_mismatch",
            "Project ID cannot select a project that does not exist.",
        ));
    }
    if management.exists()
        && std::fs::read_dir(&management)
            .map_err(|_| error("storage_error", "Unable to inspect management directory."))?
            .next()
            .is_some()
    {
        return Err(error(
            "management_conflict",
            "Management directory contains unrelated files; select an empty directory.",
        ));
    }
    std::fs::create_dir_all(&management).map_err(|_| {
        error(
            "storage_error",
            "Management directory could not be created.",
        )
    })?;
    // Atomic reservation rejects races/conflicts, including pre-existing empty files.
    let reservation = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&db)
        .map_err(|_| {
            error(
                "management_conflict",
                "Project database already exists or cannot be reserved.",
            )
        })?;
    drop(reservation);
    let mut connection = connect(&db, true)?;
    let tx = connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(db_error)?;
    tx.execute_batch(include_str!("../migrations/001_initial.sql"))
        .map_err(db_error)?;
    migrate_v2(&tx)?;
    migrate_v3(&tx)?;
    migrate_v4(&tx)?;
    tx.execute("INSERT INTO project(singleton,project_id,workspace_root,revision) VALUES(1,lower(hex(randomblob(16))),?1,0)",[path_text(&root)?]).map_err(db_error)?;
    tx.commit().map_err(db_error)?;
    validate(&connection, &root, &management, None, true)
}

pub(crate) fn require_v2(store: &Store) -> Result<(), ProtocolError> {
    if store.info.schema_version < 2 {
        return Err(error(
            "upgrade_required",
            "Explicit project.upgrade is required for this operation.",
        ));
    }
    Ok(())
}

pub(crate) fn require_v3(store: &Store) -> Result<(), ProtocolError> {
    if store.info.schema_version < 3 {
        return Err(error(
            "upgrade_required",
            "Explicit project.upgrade is required for this operation.",
        ));
    }
    Ok(())
}
pub(crate) fn require_v4(store: &Store) -> Result<(), ProtocolError> {
    if store.info.schema_version < 4 {
        return Err(error(
            "upgrade_required",
            "Explicit project.upgrade is required before writing this project.",
        ));
    }
    Ok(())
}
pub(crate) fn commit_time(c: &Connection) -> Result<String, ProtocolError> {
    c.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')", [], |r| {
        r.get(0)
    })
    .map_err(db_error)
}

pub(crate) fn require_id(id: Option<&str>) -> Result<(), ProtocolError> {
    if id.is_none() {
        return Err(error(
            "project_id_required",
            "This operation requires a project ID.",
        ));
    }
    Ok(())
}

pub(crate) fn upgrade(
    location: &ProjectLocation,
    expected_id: Option<&str>,
) -> Result<ProjectInfo, ProtocolError> {
    require_id(expected_id)?;
    let store = open(location, expected_id, true)?;
    if store.info.schema_version == SCHEMA_VERSION {
        return Ok(store.info);
    }
    if store.info.schema_version == 1 {
        migrate_v2(&store.connection)?;
    }
    if store.info.schema_version < 3 {
        migrate_v3(&store.connection)?;
    }
    migrate_v4(&store.connection)?;
    let (root, management) = project::locations(location)?;
    let info = validate(&store.connection, &root, &management, expected_id, true)?;
    store.connection.execute_batch("COMMIT").map_err(db_error)?;
    Ok(info)
}

pub(crate) fn next_revision(store: &Store) -> Result<u64, ProtocolError> {
    let next = store
        .info
        .revision
        .checked_add(1)
        .filter(|n| *n <= i64::MAX as u64)
        .ok_or_else(|| error("storage_error", "Project revision is exhausted."))?;
    store
        .connection
        .execute(
            "UPDATE project SET revision=?1 WHERE singleton=1",
            [next as i64],
        )
        .map_err(db_error)?;
    Ok(next)
}

pub(crate) fn new_id(c: &Connection) -> Result<String, ProtocolError> {
    c.query_row("SELECT lower(hex(randomblob(16)))", [], |r| r.get(0))
        .map_err(db_error)
}

fn migrate_v2(c: &Connection) -> Result<(), ProtocolError> {
    // Caller owns the immediate transaction; any failure must roll it back.
    c.execute_batch(include_str!("../migrations/002_annotations.sql"))
        .map_err(db_error)
}
fn migrate_v4(c: &Connection) -> Result<(), ProtocolError> {
    c.execute_batch(include_str!("../migrations/004_commit_time.sql"))
        .map_err(db_error)
}

fn migrate_v3(c: &Connection) -> Result<(), ProtocolError> {
    c.execute_batch(include_str!("../migrations/003_protection.sql"))
        .map_err(db_error)?;
    // v2 did not record category actors; do not invent attribution or allow
    // unknown prior human names to be overwritten by the next agent run.
    c.execute(
        "INSERT INTO category_protection SELECT category_id FROM categories",
        [],
    )
    .map_err(db_error)?;
    // Preserve v2 deletion identities from the last history entry, without rewriting history.
    let mut q=c.prepare("SELECT h.before_json,h.actor FROM annotation_history h WHERE h.after_json IS NULL AND h.before_json IS NOT NULL AND NOT EXISTS(SELECT 1 FROM annotation_history n WHERE n.object_id=h.object_id AND (n.revision>h.revision OR (n.revision=h.revision AND n.ordinal>h.ordinal))) AND NOT EXISTS(SELECT 1 FROM objects o WHERE o.object_id=h.object_id)").map_err(db_error)?;
    let rows = q
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        .map_err(db_error)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_error)?;
    for (json, actor) in rows {
        let record: crate::annotations::ObjectRecord = serde_json::from_str(&json)
            .map_err(|_| error("invalid_project", "Historical object record is malformed."))?;
        crate::protection::save_tombstone(c, &record, &actor)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn v4_migration_disruption_rolls_back_all_columns_and_version() {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch(include_str!("../migrations/001_initial.sql"))
            .unwrap();
        c.execute_batch(include_str!("../migrations/002_annotations.sql"))
            .unwrap();
        c.execute_batch(include_str!("../migrations/003_protection.sql"))
            .unwrap();
        let before = schema(&c).unwrap();
        c.execute_batch("BEGIN IMMEDIATE").unwrap();
        migrate_v4(&c).unwrap();
        assert_eq!(
            c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            4
        );
        c.execute_batch("ROLLBACK").unwrap();
        assert_eq!(schema(&c).unwrap(), before);
        assert_eq!(
            c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            3
        );
    }
    #[test]
    fn v3_migration_disk_full_preserves_v2_schema_and_history() {
        let c = Connection::open_with_flags(
            ":memory:",
            OpenFlags::SQLITE_OPEN_READ_WRITE
                | OpenFlags::SQLITE_OPEN_CREATE
                | OpenFlags::SQLITE_OPEN_MEMORY,
        )
        .unwrap();
        c.execute_batch(include_str!("../migrations/001_initial.sql"))
            .unwrap();
        c.execute_batch(include_str!("../migrations/002_annotations.sql"))
            .unwrap();
        c.execute(
            "INSERT INTO project VALUES(1,'0123456789abcdef0123456789abcdef','root',17)",
            [],
        )
        .unwrap();
        let before = schema(&c).unwrap();
        let pages: i64 = c.query_row("PRAGMA page_count", [], |r| r.get(0)).unwrap();
        c.execute_batch(&format!(
            "PRAGMA max_page_count={}; BEGIN IMMEDIATE",
            pages + 2
        ))
        .unwrap();
        assert_eq!(migrate_v3(&c).unwrap_err().code, "storage_error");
        if !c.is_autocommit() {
            c.execute_batch("ROLLBACK").unwrap();
        }
        assert_eq!(schema(&c).unwrap(), before);
        assert_eq!(
            c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            2
        );
        assert_eq!(
            c.query_row("SELECT revision FROM project", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            17
        );
    }
    #[test]
    fn migration_disk_full_rolls_back_schema_and_preserves_v1_rows() {
        let path = std::env::temp_dir().join(format!(
            "annotai-migration-{}-{}.sqlite3",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let c = Connection::open(&path).unwrap();
        c.execute_batch(include_str!("../migrations/001_initial.sql"))
            .unwrap();
        c.execute(
            "INSERT INTO project VALUES(1,'0123456789abcdef0123456789abcdef','root',17)",
            [],
        )
        .unwrap();
        c.execute("INSERT INTO sources VALUES('source','0123456789abcdef0123456789abcdef','original','fingerprint')",[]).unwrap();
        c.execute(
            "INSERT INTO images VALUES('image','source',10,8,1,'ready',NULL)",
            [],
        )
        .unwrap();
        let original_schema = schema(&c).unwrap();
        let pages: i64 = c.query_row("PRAGMA page_count", [], |r| r.get(0)).unwrap();
        c.execute_batch(&format!(
            "PRAGMA max_page_count={}; BEGIN IMMEDIATE",
            pages + 2
        ))
        .unwrap();
        assert_eq!(migrate_v2(&c).unwrap_err().code, "storage_error");
        drop(c);
        let c = Connection::open(&path).unwrap();
        assert_eq!(schema(&c).unwrap(), original_schema);
        assert_eq!(
            c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            1
        );
        assert_eq!(
            c.query_row("SELECT revision FROM project", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            17
        );
        assert_eq!(
            c.query_row(
                "SELECT fingerprint FROM sources WHERE source_id='source'",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
            "fingerprint"
        );
        assert_eq!(
            c.query_row("SELECT count(*) FROM images", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            1
        );
        drop(c);
        std::fs::remove_file(path).unwrap();
    }
}
