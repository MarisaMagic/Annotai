# Annotai core: project, image and box operations

Independent executable/library; no OpenCode/session database dependency. Build and test from the repository root with `scripts/annotation.ps1`. The fixed executable is `.runtime/annotation-core/target/debug/annotai-core.exe` on Windows. Send one UTF-8 protocol-v1 JSON document to stdin, close stdin, read the single stdout response, inspect `ok` and the process status. Existing envelope/ingress behavior is unchanged.

## Operations

All payloads are typed and reject unknown fields. Paths are nonempty UTF-8 strings of at most 4096 bytes without control characters. `workspace_root` must already be a directory. `management_directory` is optional/null; its default is `<workspace_root>/.annotai`. Relative management paths resolve against the root; absolute locations are supported. Database filename: `project.sqlite3`.

| Operation | Payload | Envelope `project_id` | Result |
| --- | --- | --- | --- |
| `project.create` | `{workspace_root, management_directory?}` | optional; if supplied must match an existing project | `ProjectInfo` |
| `project.open` | same | optional; if supplied must match | `ProjectInfo` |
| `project.upgrade` | same | required and matching | `ProjectInfo` |
| `images.index` | `{workspace_root, management_directory?, paths}` | required and matching | `IndexResult` |
| `images.list` | `{workspace_root, management_directory?, cursor?, limit?}` | required and matching | `ImagePage` |

Only explicit create initializes storage. Repeating create on a valid same-root project reopens without resetting ID/schema/revision. New creation requires an empty management directory (or one not yet present), atomically reserves a nonexistent database, and initializes it transactionally. Pre-existing empty/unrelated/malformed/future-version files are never replaced. Open/list do not create directories, databases, or run migrations. A failed first initialization can leave the newly reserved empty database/directory for manual inspection; no user file is automatically deleted.

Example requests (replace IDs/paths with returned values):

```json
{"version":1,"request_id":"create-1","operation":"project.create","payload":{"workspace_root":"D:/data/images"}}
{"version":1,"request_id":"open-1","operation":"project.open","payload":{"workspace_root":"D:/data/images"}}
{"version":1,"request_id":"index-1","operation":"images.index","project_id":"<returned-project-id>","payload":{"workspace_root":"D:/data/images","paths":["portrait.png","D:/authorized-other/image.jpg"]}}
{"version":1,"request_id":"list-1","operation":"images.list","project_id":"<returned-project-id>","payload":{"workspace_root":"D:/data/images","limit":100}}
```

Success envelope: `{"version":1,"request_id":"...","ok":true,"result":...}`. Failure envelope contains `ok:false,error:{code,message}` instead; no underlying OS/SQLite errors or incidental private paths are exposed. Project errors use exit 2; existing transport I/O behavior is unchanged. Paths returned as image context are caller-authorized original source references, not permission grants.

## Exported Rust API and JSON result types

`protocol::{execute,read_request,Request,Response,ProtocolError}` and root re-exports remain available. New modules/functions:

```rust
pub fn project::create(location: ProjectLocation, expected_id: Option<&str>) -> Result<ProjectInfo, ProtocolError>;
pub fn project::open(location: ProjectLocation, expected_id: Option<&str>) -> Result<ProjectInfo, ProtocolError>;
pub fn images::index(request: IndexRequest, project_id: Option<&str>) -> Result<IndexResult, ProtocolError>;
pub fn images::list(request: ListRequest, project_id: Option<&str>) -> Result<ImagePage, ProtocolError>;
```

All public request/result structs derive `Debug, Deserialize, Serialize`; all fields are public. Rust types (field names equal JSON keys; optional result fields serialize as null):

- `project::ProjectLocation { workspace_root:String, management_directory:Option<String> }`.
- `project::ProjectInfo { project_id:String, workspace_root:String, management_directory:String, schema_version:u32, revision:u64 }`.
- `images::IndexRequest { workspace_root:String, management_directory:Option<String>, paths:Vec<String> }`.
- `images::ListRequest { workspace_root:String, management_directory:Option<String>, cursor:Option<String>, limit:Option<u32> }`.
- `images::ImageRecord { image_id:String, source_id:String, source_path:String, raw_width:Option<u32>, raw_height:Option<u32>, display_width:Option<u32>, display_height:Option<u32>, orientation:Option<u8>, coordinate_basis:String, status:String, reason:Option<String>, content_version:Option<String> }`. New nullable token field defaults to null when deserializing older responses.
- `images::IndexResult { project_id:String, revision:u64, entries:Vec<ImageRecord> }`.
- `images::ImagePage { project_id:String, revision:u64, images:Vec<ImageRecord>, next_cursor:Option<String> }`.

`project::SCHEMA_VERSION=2`, `project::MAX_PATH_BYTES=4096`; `store::APPLICATION_ID=1095650895`, `store::BUSY_TIMEOUT_MILLIS=1500`. Store connections/helpers are crate-private.

## SQLite format and identity

Migrations: immutable `migrations/001_initial.sql`, additive `002_annotations.sql`. New projects initialize SQLite `user_version=2`, `application_id=1095650895`; exact schema, quick integrity and foreign-key checks precede use. Schema comparison includes every `sqlite_schema` object, including known internal indexes. Valid v1 projects can be opened/listed read-only; `images.index` and all category/annotation operations require explicit upgrade and otherwise return `upgrade_required`. `project.upgrade(ProjectLocation, Option<&str>)` requires the matching ID, upgrades only known v1→v2 in one immediate transaction in the same database, preserves project ID/revision/source/image data, and is a no-op on v2. Failed migration/commit rolls back; newer or modified schemas are refused. No query silently migrates. Connections enable foreign keys and disable trusted schema, with a 1500 ms busy timeout. No WAL is enabled by this implementation.

Validation cost is **not page-bounded**: every open/list/index currently runs `quick_check(1)` and `foreign_key_check` across the database, even for a one-image page. The `1` limits reported integrity errors, not scanned rows. These checks hold the database transaction during validation; indexing holds its writer reservation as well. Large-project latency and contention from these scans have not been benchmarked. They remain unchanged in this milestone; page-size bounds do not imply O(page size) database work.

- `project(singleton PK CHECK=1, project_id UNIQUE, workspace_root, revision CHECK>=0)`.
- `sources(source_id PK, project_id FK project, source_path UNIQUE, fingerprint nullable)`.
- `images(image_id PK, source_id UNIQUE FK sources, raw_width, raw_height, orientation, status, reason)` with dimension/orientation/status consistency constraints.

Project IDs are persisted 16-byte SQLite `randomblob` values encoded as 32 lowercase hex digits. Source/image IDs are 64 lowercase hex digits: SHA-256 over length-prefixed parts (each length u64 little endian), respectively `["source-v1", project_id, source_identity]` and `["image-v1", project_id, source_identity]`. Content fingerprints hash `["content-v1", encoded_original_bytes]` using the same framing. IDs are path identities, not content identities: replacing contents and explicitly reindexing retains IDs; moving a file changes its ID. Existing source paths are canonicalized, missing paths canonicalize the existing prefix and normalize suffixes. Windows identity strings are lowercased; non-Windows paths are never case-folded. Windows case-sensitive directories are outside this first-milestone identity convention. Hard links remain distinct paths; symlinks canonicalize to their targets while resolvable. Source paths are returned unchanged in canonical spelling (Windows may use `\\?\` paths). Project roots cannot silently move to a different root.

Each nonempty index call is a single immediate transaction, increments revision once, and returns entries in input order (duplicates are allowed and refer to the same stored image). Empty index is a no-op. Decode/read failures are stored per source and do not discard other valid entries; a storage failure rolls back the entire batch/revision. No scanner, copying, rewriting, downscaling, or deletion of originals.

## Image bounds, orientation, pagination

`images::{MAX_BATCH_SIZE=200, DEFAULT_PAGE_SIZE=100, MAX_PAGE_SIZE=200, MAX_SOURCE_BYTES=33554432, MAX_DECODE_BYTES=134217728, MAX_IMAGE_DIMENSION=32768}`. Source reads have a cap plus one sentinel byte. Only JPEG/PNG are compiled/enabled. Actual pixels must decode, not merely the size header; width/height limits and an explicit total output-byte check precede allocation. The decoder allocation limit is additionally set to 128 MiB (upstream auxiliary allocation enforcement is best-effort, not a hard whole-process memory ceiling). No production time watchdog.

`coordinate_basis` is always `raw_pixels`: raw decoded pixel axes, top-left origin, x right, y down; no EXIF transform is applied. `raw_width/raw_height` are never fitted/downscaled dimensions. `display_width/display_height` describe the declared EXIF transform and swap for 5–8. They are not evidence that a preview mapping is available.

| EXIF | Declared display transform | Status |
| --- | --- | --- |
| 1 / absent EXIF | identity | ready if full decode succeeds |
| 2 | horizontal reflection | unavailable |
| 3 | 180° | unavailable |
| 4 | vertical reflection | unavailable |
| 5 | transpose | unavailable |
| 6 | 90° clockwise | unavailable |
| 7 | transverse | unavailable |
| 8 | 270° clockwise | unavailable |

Nonidentity reason: `orientation_transform_unavailable`. Invalid/unprovable EXIF orientation (including an EXIF chunk without a provable tag) is `orientation:null`, display size null, `orientation_unknown`; never silently identity. Decode failures may have null dimensions/orientation or known header dimensions, but never status ready. Other per-entry reasons: `source_missing`, `source_unreadable`, `source_not_file`, `source_too_large`, `unsupported_format`, `decode_limit`, `decode_failed`, `source_changed`.

List returns at most `limit` records sorted by image ID, with an explicit nullable continuation cursor `v1:<project-id>:<last-image-id>`. Limit must be 1–200; foreign/malformed/nonexistent cursors are invalid. Page records, revision and cursor are materialized within one database snapshot; statements, the read transaction and its connection are released **before** checking source files, so file hashing does not retain a reader lock or block writer commits. Cursors are seek pagination, not a frozen snapshot across calls; pause indexing or compare revisions for a stable traversal. List rechecks source bytes/fingerprints without writing the database; changed/missing files are overlaid unavailable until explicit reindex. Returned dimensions remain the indexed raw dimensions when changed. File checks are not an atomic snapshot of each other or the materialized database page, nor of a later consumer read; downstream consumers must validate again before editing/export.

Operation error codes: `invalid_payload`, `invalid_workspace`, `invalid_management_directory`, `management_conflict`, `project_not_found`, `invalid_project`, `unsupported_schema`, `workspace_mismatch`, `project_id_required`, `project_id_mismatch`, `storage_busy`, `storage_error`. Per-entry unavailability is a successful batch result, not a top-level transport error.

## Flat categories and validated boxes (v2)

Task4 core contract only; live editing is **not accepted for production** until Task5 protection/replay/tombstone/undo verification. No hierarchy, auto-matching, replace-all, model invocation, GUI transform, export, or replay guarantee.

All following payloads reject unknown fields and require a matching envelope `project_id`; `workspace_root` and optional `management_directory` have the existing location semantics. Strings used as category names, external IDs/namespaces and source labels must be nonblank, control-free and ≤256 UTF-8 bytes. Names/mappings are exact/case-sensitive, not normalized. IDs are core-generated 32-lowercase-hex strings, project-scoped by storage; never external import/run IDs. Every apply batch is capped at 200 operations, including file ingestion. No-op/error/conflict does not advance revision. One successful effective batch advances project revision once, regardless of object count.

| Operation | Additional payload fields | Result |
| --- | --- | --- |
| `categories.list` | `cursor?:string, limit?:u32` | `CategoryPage` |
| `categories.apply` | `operations:CategoryOperation[]` | `categories::ApplyReport` |
| `annotations.list` | `image_id:string, content_version:string, cursor?:string, limit?:u32` | `ObjectPage` |
| `annotations.apply` | `image_id:string, content_version:string, operations:Change[]` | `annotations::ApplyReport` |
| `annotations.apply_file` | `path:string` | same annotation report |

`annotations.apply_file` reads exactly one explicitly authorized regular JSON file, absolute or relative to workspace root (not a scanner). File is capped at 1 MiB with metadata precheck and cap+sentinel read. Shape is `FileBatch {image_id,content_version,operations}` only; location/project ID/actor cannot be overridden by file contents. It invokes the identical common apply entry after reading. No format detection or arbitrary multi-image import transaction.

Exact public Rust API additions:

```rust
project::upgrade(ProjectLocation, Option<&str>) -> Result<ProjectInfo, ProtocolError>;
categories::list(categories::ListRequest, Option<&str>) -> Result<CategoryPage, ProtocolError>;
categories::apply(categories::ApplyRequest, Option<&str>, Actor) -> Result<categories::ApplyReport, ProtocolError>;
annotations::list(annotations::ListRequest, Option<&str>) -> Result<ObjectPage, ProtocolError>;
annotations::apply_changes(ChangeSet, Option<&str>, Actor) -> Result<annotations::ApplyReport, ProtocolError>;
annotation_files::apply_file(FileRequest, Option<&str>, Actor) -> Result<annotations::ApplyReport, ProtocolError>;
geometry::BBox::validate(&self, width:u32, height:u32) -> Result<(), ProtocolError>;
```

Types (all fields public, Debug/Deserialize/Serialize unless noted; `?` below means `Option<T>`, not a distinct Rust syntax):

- `geometry::BBox(pub f64,pub f64,pub f64,pub f64)` serializes as `[x,y,width,height]`; Clone/Copy/PartialEq. Finite values/sums, x/y≥0, width/height>0 and x+w≤raw_width, y+h≤raw_height; exact bottom/right edges allowed. No truncation, clamp or GUI scaling.
- `categories::ExternalId {namespace:String,id:String}`; Clone/PartialEq. Immutable mapping.
- `Category {category_id:String,name:String,version:u64,external:Option<ExternalId>}`; Clone.
- `CategoryOperation` tagged by `op`: `Create {name:String,external:Option<ExternalId>}` (`create`), `Rename {category_id:String,expected_version:u64,name:String}` (`rename`), `Delete {category_id:String,expected_version:u64}` (`delete`).
- `categories::ApplyRequest {workspace_root:String,management_directory:Option<String>,operations:Vec<CategoryOperation>}`.
- `CategoryChange {category_id:String,version:u64,deleted:bool}`.
- `categories::ApplyReport {project_id:String,revision:u64,status:String,changed:Vec<CategoryChange>}`; status `changed|noop`.
- `categories::ListRequest {workspace_root:String,management_directory:Option<String>,cursor:Option<String>,limit:Option<u32>}`.
- `CategoryPage {project_id:String,revision:u64,categories:Vec<Category>,next_cursor:Option<String>}`.
- `annotations::Actor {Human,Agent,Import}` is Debug/Clone/Copy/PartialEq/Eq **only**, not deserializable. Separate trusted argument, no payload authority. Public `execute`/executable fixes actor to `Agent` for both category and annotation writes/files. Local code/filesystem access is not a security sandbox.
- `Origin {external:Option<ExternalId>,source_label:Option<String>,model_score:Option<f64>}`; Clone/PartialEq. Optional finite score in [0,1] describes **originating content**, not current confidence. Origin is set only on create, immutable on manual/class/geometry edits; external mapping unique per image+content+namespace+ID. No score matching/ranking logic.
- `ObjectRecord {object_id:String,image_id:String,content_version:String,category_id:String,version:u64,geometry_type:String,bbox:BBox,protected:bool,origin:Origin}`; Clone/PartialEq. `geometry_type="box"` only. Human create/effective edit protects automatically; agent/import cannot modify/delete protected records. No payload can turn protection off. Nonhuman category rename is also blocked when used by protected objects. Any referenced category deletion is refused.
- `Change` tagged by `op`: `Create {category_id:String,bbox:BBox,origin:Option<Origin>}`; `Update {object_id:String,expected_version:u64,category_id:String,bbox:BBox}`; `Delete {object_id:String,expected_version:u64}`. At most one operation per existing object per batch. New stable ID/version1; effective update preserves ID, increments version. Identical update is no-op; protected nonhuman update is conservatively refused even if identical.
- `ChangeSet {workspace_root:String,management_directory:Option<String>,image_id:String,content_version:String,operations:Vec<Change>}`.
- `ObjectChange {object_id:String,version:u64,deleted:bool}`; deletion reports next version (no persisted tombstone yet).
- `ApplyIssue {operation_index:usize,code:String}`.
- `annotations::ApplyReport {project_id:String,revision:u64,status:String,changed:Vec<ObjectChange>,issues:Vec<ApplyIssue>}`; `status=changed|noop|rejected|conflict`. Any operation issue rejects the **entire per-image batch**, returning no changed IDs. Conflict wins if any issue is version/protection/external-map/object-source conflict. No giant object snapshots in apply results.
- `annotations::ListRequest {workspace_root:String,management_directory:Option<String>,image_id:String,content_version:String,cursor:Option<String>,limit:Option<u32>}`.
- `ObjectPage {project_id:String,revision:u64,image_id:String,content_version:String,objects:Vec<ObjectRecord>,next_cursor:Option<String>}`.
- `annotation_files::FileRequest {workspace_root:String,management_directory:Option<String>,path:String}`, `FileBatch {image_id:String,content_version:String,operations:Vec<Change>}`.

Pagination defaults 100, range 1–200, ordered by category/object ID; cursors `categories-v1:<project-id>:<category-id>` and `objects-v1:<project-id>:<image-id>:<content-version>:<object-id>`. Foreign/nonexistent/malformed cursors are invalid; seek pages are not cross-call snapshots and a deleted continuation anchor is invalid. Object page materialization releases the read transaction/connection **before** hashing source bytes.

### Source token, transaction and history

`ImageRecord.content_version` is the indexed encoded-byte fingerprint described above, nullable on unreadable sources. Index/list return the same token; list's unavailable overlay does **not** replace it with unchecked new bytes. Annotation queries/changes require a non-null matching token; readiness comes from indexed full decode and write-time source hash. Replacing same-size content before reindex gives `source_changed`; after reindex same image ID/new token gives `source_version_conflict` for old callers. Objects retain their original token: new-token pages exclude old geometry and new-token writes cannot mutate old-token objects (`object_source_conflict`). Restoring exactly the same bytes restores the same content identity. The token is not authorization or an immutable filesystem snapshot; files may still change after checks. Apply holds an immediate writer reservation while hashing one capped source; unlike list this can block other writers and increase latency.

v2 adds `categories`, `objects`, `box_geometries` (separate one-to-one object/type association), and `annotation_history`. Foreign keys prevent unknown image/category references. Annotation entry validates all operations before writes; effective mutations, revision and history commit together. `annotation_history(revision,ordinal,image_id,object_id,actor,before_json,after_json)` uses one revision per batch, zero-based effective-mutation ordinal, trusted actor label, nullable full `ObjectRecord` before/after. Deleted objects/geometry are physically removed in Task4; history retains their snapshot but **is not** a replay/undo/tombstone implementation. Origin mapping may be reused after deletion until Task5 conservative replay rules. Category batches are transactional and versioned but have no separate history table in Task4. Revision/object version exhaustion is refused, not wrapped.

Additional top-level errors: `upgrade_required`, `image_not_found`, `image_unavailable`, `source_changed`, `source_version_conflict`, `category_conflict`, `category_not_found`, `category_in_use`, `version_conflict`, `protected_object`, `batch_file_unreadable`, `batch_file_too_large` (category errors are top-level). Annotation operation issues: `invalid_payload`, `invalid_geometry`, `category_not_found`, `object_not_found`, `object_image_mismatch`, `object_source_conflict`, `version_conflict`, `version_exhausted`, `protected_object`, `external_id_conflict`, `duplicate_object_operation`. Storage failures remain top-level and roll back all changes. Error messages never echo batch contents or incidental file paths.
