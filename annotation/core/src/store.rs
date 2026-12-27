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
    match e.sqlite_error_code() {
        Some(rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked) => error(
            "storage_busy",
            "Project storage is busy; retry the operation.",
        ),
        _ => error("storage_error", "Unable to access project storage."),
    }
}
fn invalid_schema(e: rusqlite::Error) -> ProtocolError {
    let mapped = db_error(e);
    if mapped.code == "storage_busy" {
        mapped
    } else {
        error(
            "invalid_project",
            "Project storage is malformed or not an Annotai project.",
        )
    }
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
    if version != i64::from(SCHEMA_VERSION) || app != APPLICATION_ID {
        return Err(error(
            "invalid_project",
            "Project storage is malformed or not an Annotai project.",
        ));
    }
    let check: String = c
        .query_row("PRAGMA quick_check(1)", [], |r| r.get(0))
        .map_err(invalid_schema)?;
    if check != "ok" {
        return Err(error(
            "invalid_project",
            "Project storage failed integrity validation.",
        ));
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
    if schema(c)? != schema(&template)? {
        return Err(error(
            "invalid_project",
            "Project schema does not match the supported format.",
        ));
    }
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
        schema_version: SCHEMA_VERSION,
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
    let connection = connect(&db, write)?;
    // Hold a single schema/data snapshot through validation and the caller's
    // query/write work. Writers take their reserved lock before validation.
    connection
        .execute_batch(if write { "BEGIN IMMEDIATE" } else { "BEGIN" })
        .map_err(invalid_schema)?;
    let info = validate(&connection, &root, &management, expected_id)?;
    Ok(Store { connection, info })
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
    tx.execute("INSERT INTO project(singleton,project_id,workspace_root,revision) VALUES(1,lower(hex(randomblob(16))),?1,0)",[path_text(&root)?]).map_err(db_error)?;
    tx.commit().map_err(db_error)?;
    validate(&connection, &root, &management, None)
}
