# Annotai core: project, image and box operations

Independent executable/library; no OpenCode/session database dependency. Build and test from the repository root with `scripts/annotation.ps1`. The fixed executable is `.runtime/annotation-core/target/debug/annotai-core.exe` on Windows. Send one UTF-8 protocol-v1 JSON document to stdin, close stdin, read the single stdout response, inspect `ok` and the process status. Existing envelope/ingress behavior is unchanged.

The dev profile uses `opt-level=2` because the launcher runs this fixed debug-path executable for interactive image decoding, resampling and hashing. Debug information, assertions and validation remain enabled; preview quality, limits and database checks are unchanged. Rebuild through `scripts/annotation.ps1 -Action Build` after pulling a profile change.

## Operations

All payloads are typed and reject unknown fields. Paths are nonempty UTF-8 strings of at most 4096 bytes without control characters. `workspace_root` must already be a directory. `management_directory` is optional/null; its default is `<workspace_root>/.annotai`. Relative management paths resolve against the root; absolute locations are supported. Database filename: `project.sqlite3`.

| Operation | Payload | Envelope `project_id` | Result |
| --- | --- | --- | --- |
| `project.create` | `{workspace_root, management_directory?}` | optional; if supplied must match an existing project | `ProjectInfo` |
| `project.open` | same | optional; if supplied must match | `ProjectInfo` |
| `project.resolve` | same | unused | canonical `ProjectLocation`, read-only, no storage initialization |
| `project.upgrade` | same | required and matching | `ProjectInfo` |
| `images.index` | `{workspace_root, management_directory?, paths}` | required and matching | `IndexResult` |
| `images.list` | `{workspace_root, management_directory?, cursor?, limit?}` | required and matching | `ImagePage` |
| `images.preview` | `{workspace_root, management_directory?, image_id, content_version, max_side?}` | required and matching | `preview::Preview` |
| `images.view` | preview fields plus `crop?:{x,y,width,height},overlay?:bool` | required and matching | `preview::View` |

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

`project::SCHEMA_VERSION=4`, `project::MAX_PATH_BYTES=4096`; `store::APPLICATION_ID=1095650895`, `store::BUSY_TIMEOUT_MILLIS=1500`. Store connections/helpers are crate-private.

## SQLite format and identity

Migrations: immutable `001_initial.sql`, `002_annotations.sql`, `003_protection.sql`, and additive `004_commit_time.sql`. New projects initialize SQLite `user_version=4`, `application_id=1095650895`; exact schema, quick integrity and foreign-key checks precede use. Schema comparison includes every `sqlite_schema` object, including known internal indexes. Valid v1–v3 projects retain their existing reads without migration (v1 image reads; v2 category/object reads; v3 history/submission reads). **All writes require v4**, except explicit `project.upgrade`. Upgrade requires the matching ID, runs missing additive migrations in one immediate transaction in the same database, preserves existing rows/IDs/revision/history and outcome byte strings, and is a no-op on v4. Latest v2 deletion snapshots become tombstones; old history is not rewritten. All preexisting v2 categories receive conservative protection because v2 lacks category actor history (no fabricated attribution); trusted Human can still edit them. Failed migration/commit rolls back; newer or modified schemas are refused. No query silently migrates. Connections enable foreign keys and disable trusted schema, with a 1500 ms busy timeout. No WAL is enabled by this implementation.

Crash rollback is **not schema migration**. Ordinary opens first use a read-only connection. Only SQLite's specific hot-journal `SQLITE_READONLY_ROLLBACK` result permits a recovery attempt: a non-recovering immutable connection checks known version/application ID/exact schema/root/project metadata, then a READ_WRITE/**NO_CREATE** connection lets SQLite perform its built-in rollback before full integrity validation. No manual journal edits/deletion. Unknown/future/modified formats are refused without writable recovery. If interrupted schema/metadata itself cannot be recognized, recovery fails closed; retain database and journal for inspection. Concurrent arbitrary filesystem replacement is not a sandboxed threat model. Recovery on read-only storage reports actionable `recovery_required`; permission/open errors use `storage_permission`, contention remains `storage_busy`, not malformed-project diagnosis.

### UTC commit-attempt timestamps (v4)

Migration004 appends nullable `committed_at_utc TEXT` to `annotation_history`, `annotation_submissions`, and `category_history`. Existing records stay **NULL / Unknown**, including saved outcome JSON that lacks the field; no mtime/date guesses. New annotation apply/undo submissions (including noop/conflict-only) expose `ApplyReport.committed_at_utc:Option<String>`; new history records expose the same field. New category-history rows share one timestamp per effective category batch. The core captures SQLite VFS wall-clock UTC once at the formal persistence/commit attempt using `strftime('%Y-%m-%dT%H:%M:%fZ','now')`: RFC3339 `YYYY-MM-DDTHH:MM:SS.sssZ`. All annotation history rows and submission/outcome in that atomic commit share it. Failed transactions persist neither timestamps nor outcomes. Replay/lookup returns the original value (legacy null), never retimes or rewrites old JSON. This is not exact disk-commit time, trusted causality, or a monotonic clock; revisions remain ordering authority. No new runtime dependency.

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

Operation error codes: `invalid_payload`, `invalid_workspace`, `invalid_management_directory`, `management_conflict`, `project_not_found`, `invalid_project`, `unsupported_schema`, `workspace_mismatch`, `project_id_required`, `project_id_mismatch`, `storage_busy`, `storage_permission`, `recovery_required`, `storage_error`. Per-entry unavailability is a successful batch result, not a top-level transport error.

### Indexed, bounded preview (GUI / future view tools)

`preview::preview(PreviewRequest, Option<&str>) -> Result<Preview, ProtocolError>` is read-only. It accepts **no source path, URL, destination or arbitrary file-fetch fields**: the image must already be explicitly indexed in the selected project, ready in raw identity orientation, and match the supplied content token. Alternate management locations and indexed authorized sources outside the workspace are supported. The DB snapshot/connection is released before bounded source read, token hashing, decoder allocation, resize and encode; source bytes and project revision are never modified. Existing source/decode caps remain 32 MiB / 128 MiB, dimensions ≤32768, decoder auxiliary limits best-effort. Files can change again after checking; this is not an immutable filesystem snapshot.

`PreviewRequest {workspace_root:String,management_directory:Option<String>,image_id:String,content_version:String,max_side:Option<u32>}` rejects unknown fields. Default maximum side2048; allowed1–4096 (GUI thumbnails256). Full-frame preview only, no crop/EXIF correction. Output adaptively halves the requested maximum until encoded bytes fit **450000 bytes**, with a bounded encoder writer; it never silently claims the requested resolution was delivered. JPEG for opaque images, PNG for alpha. A noisy image may therefore be much smaller than2048/4096. No original-resolution viewing guarantee.

`Preview {project_id:String,revision:u64,image_id:String,content_version:String,raw_width:u32,raw_height:u32,width:u32,height:u32,raw_per_preview:[f64;2],format:String,encoded:Vec<u8>}`. JSON `encoded` is a bounded array of bytes (worst-case JSON <1.81 MB); no base64/original file bytes retained. `width,height` are actual returned decoded dimensions, `raw_per_preview=[raw_width/width,raw_height/height]`, raw origin[0,0]. Image and boxes compose in raw coordinates; preview rounding must not redefine raw dimensions. Unavailable/nonidentity/unknown EXIF refuses `image_unavailable`; replaced bytes refuse `source_changed`, reindexed mismatching token `source_version_conflict`; oversized side/unknown path field `invalid_payload`; decode/output errors remain explicit (`decode_failed`, `decode_limit`, `preview_limit`).

`images.view` reuses these exact source/EXIF/token/decode/encoded-byte limits. Optional
integer raw crop must have positive dimensions and lie wholly inside the raw image;
no clamp or arbitrary path. `preview::View` flattens Preview and adds
`raw_origin:[u32;2],raw_extent:[u32;2],coordinate_basis:"raw_pixels",overlay:bool,overlay_objects:usize`.
`raw_per_preview=[crop_width/width,crop_height/height]`; raw point = origin +
returned point × scale. Without crop the extent is the whole raw image. A small crop
can deliver original pixel detail, but adaptive output reduction still applies and
actual dimensions are authoritative. Optional overlay reads **saved core objects**,
≤1000, with one revision across all pages (`view_changed` otherwise), amber protected /
green ordinary edges, no fabricated crop-boundary edges or guessed labels. Source
bytes/revision unchanged. The underlying full source still decodes within the existing
128 MiB budget; this is not an unlimited tiled decoder or filesystem snapshot.

## Flat categories and validated boxes (v3)

Core storage/protection contract; GUI and model bridges remain future work. No hierarchy, auto-matching, replace-all, model invocation or GUI transform. Bounded COCO detection conversion is documented below.

All following payloads reject unknown fields and require a matching envelope `project_id`; `workspace_root` and optional `management_directory` have the existing location semantics. Strings used as category names, external IDs/namespaces and source labels must be nonblank, control-free and ≤256 UTF-8 bytes. Names/mappings are exact/case-sensitive, not normalized. IDs are core-generated 32-lowercase-hex strings, project-scoped by storage; never external import/run IDs. Every apply batch is capped at 200 operations, including file ingestion. No-op/error/conflict does not advance revision. One successful effective batch advances project revision once, regardless of object count.

| Operation | Additional payload fields | Result |
| --- | --- | --- |
| `categories.list` | `cursor?:string, limit?:u32` | `CategoryPage` |
| `categories.apply` | `operations:CategoryOperation[]` | `categories::ApplyReport` |
| `annotations.list` | `image_id:string, content_version:string, cursor?:string, limit?:u32` | `ObjectPage` |
| `annotations.apply` | `submission_id:string, image_id:string, content_version:string, operations:Change[]` | `annotations::ApplyReport` |
| `annotations.apply_file` | `path:string` | flattened annotation report plus actual `image_id,content_version` |
| `annotations.submission` | `submission_id:string` | `history::SubmissionResult` |
| `annotations.conflicts` | `image_id:string, cursor?:string, limit?:u32` | `history::ConflictPage` |
| `annotations.history` | `image_id:string, cursor?:string, limit?:u32` | `history::HistoryPage` |
| `annotations.undo` | `submission_id:string, image_id:string, content_version:string, revision:u64, ordinal:u32` | same annotation report |

`annotations.apply_file` reads exactly one explicitly authorized regular JSON file, absolute or relative to workspace root (not a scanner). File is capped at 1 MiB with metadata precheck and cap+sentinel read. Shape is `FileBatch {submission_id,image_id,content_version,operations}` only; location/project ID/actor cannot be overridden by file contents. It invokes the identical common apply entry after reading. No format detection or arbitrary multi-image import transaction. `submission_id` is required: old Task4 write payloads fail `invalid_payload`, never receive a random retry identity.

Exact public Rust API additions:

```rust
project::upgrade(ProjectLocation, Option<&str>) -> Result<ProjectInfo, ProtocolError>;
categories::list(categories::ListRequest, Option<&str>) -> Result<CategoryPage, ProtocolError>;
categories::apply(categories::ApplyRequest, Option<&str>, Actor) -> Result<categories::ApplyReport, ProtocolError>;
annotations::list(annotations::ListRequest, Option<&str>) -> Result<ObjectPage, ProtocolError>;
annotations::apply_changes(ChangeSet, Option<&str>, Actor) -> Result<annotations::ApplyReport, ProtocolError>;
annotation_files::apply_file(FileRequest, Option<&str>, Actor) -> Result<annotation_files::FileReport, ProtocolError>;
geometry::BBox::validate(&self, width:u32, height:u32) -> Result<(), ProtocolError>;
protocol::execute_with_actor(Request, Actor) -> Response;
history::submission(SubmissionRequest, Option<&str>) -> Result<SubmissionResult, ProtocolError>;
history::conflicts(QueryRequest, Option<&str>) -> Result<ConflictPage, ProtocolError>;
history::list(QueryRequest, Option<&str>) -> Result<HistoryPage, ProtocolError>;
history::undo(UndoRequest, Option<&str>, Actor) -> Result<annotations::ApplyReport, ProtocolError>;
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
- `annotations::Actor {Human,Agent,Import}` is Debug/Clone/Copy/PartialEq/Eq **only**, not deserializable. Separate trusted argument, no payload authority. Public `execute` defaults to `Agent`; `execute_with_actor` supplies fixed trusted context. The executable accepts **no arguments** (Agent) or **exactly `--actor human`** (Human); all other arguments exit2 without reading stdin. This is controlled-call labeling, NOT authentication/privilege separation. Future GUI bridge chooses the fixed human invocation; future model/MCP bridge MUST invoke with no actor flags and MUST NOT forward model args into process arguments. Malicious local shell/filesystem code can invoke the same switch or alter the database. No sandbox or file-permission claim.
- `Origin {external:Option<ExternalId>,source_label:Option<String>,model_score:Option<f64>}`; Clone/PartialEq. Optional finite score in [0,1] describes **originating content**, not current confidence. Origin is set only on create, immutable on manual/class/geometry edits; external mapping unique per image+content+namespace+ID. No score matching/ranking logic.
- `ObjectRecord {object_id:String,image_id:String,content_version:String,category_id:String,version:u64,geometry_type:String,bbox:BBox,protected:bool,origin:Origin}`; Clone/PartialEq. `geometry_type="box"` only. Human create/effective edit protects automatically; agent/import cannot modify/delete protected records. No payload can turn protection off. Nonhuman category rename is also blocked when used by protected objects. Any referenced category deletion is refused.
- `Change` tagged by `op`: `Create {category_id:String,bbox:BBox,origin:Option<Origin>}`; `Update {object_id:String,expected_version:u64,category_id:String,bbox:BBox}`; `Delete {object_id:String,expected_version:u64}`. At most one operation per existing object per batch. New stable ID/version1; effective update preserves ID, increments version. Identical update is no-op; protected nonhuman update is conservatively refused even if identical.
- `ChangeSet {workspace_root:String,management_directory:Option<String>,submission_id:String,image_id:String,content_version:String,operations:Vec<Change>}`.
- `ObjectChange {object_id:String,version:u64,deleted:bool}`; deletion reports persisted tombstone version.
- `ApplyIssue {operation_index:usize,code:String}`.
- `annotations::ApplyReport {project_id:String,revision:u64,current_revision:u64,submission_id:String,replayed:bool,status:String,changed:Vec<ObjectChange>,issues:Vec<ApplyIssue>,committed_at_utc:Option<String>}`; `status=changed|partial|noop|rejected|conflict`. Safe independent operations commit together; `partial` means both effective changes and issues. With no effective changes: conflict wins for version/protection/mapping/source/tombstone/ambiguity issues, otherwise rejected, or noop with no issues. All issues retain zero-based original input index. No giant object snapshots in apply results. UTC field defaults null when deserializing immutable legacy outcomes.
- `annotations::ListRequest {workspace_root:String,management_directory:Option<String>,image_id:String,content_version:String,cursor:Option<String>,limit:Option<u32>}`.
- `ObjectPage {project_id:String,revision:u64,image_id:String,content_version:String,objects:Vec<ObjectRecord>,next_cursor:Option<String>}`.
- `annotation_files::FileRequest {workspace_root:String,management_directory:Option<String>,path:String}`, `FileBatch {submission_id:String,image_id:String,content_version:String,operations:Vec<Change>}`.

Pagination defaults 100, range 1–200, ordered by category/object ID; cursors `categories-v1:<project-id>:<category-id>` and `objects-v1:<project-id>:<image-id>:<content-version>:<object-id>`. Foreign/nonexistent/malformed cursors are invalid; seek pages are not cross-call snapshots and a deleted continuation anchor is invalid. Object page materialization releases the read transaction/connection **before** hashing source bytes.

### Source token, transaction and history

`ImageRecord.content_version` is the indexed encoded-byte fingerprint described above, nullable on unreadable sources. Index/list return the same token; list's unavailable overlay does **not** replace it with unchecked new bytes. Annotation queries/changes require a non-null matching token; readiness comes from indexed full decode and write-time source hash. Replacing same-size content before reindex gives `source_changed`; after reindex same image ID/new token gives `source_version_conflict` for old callers. Objects retain their original token: new-token pages exclude old geometry and new-token writes cannot mutate old-token objects (`object_source_conflict`). Restoring exactly the same bytes restores the same content identity. The token is not authorization or an immutable filesystem snapshot; files may still change after checks. Apply holds an immediate writer reservation while hashing one capped source; unlike list this can block other writers and increase latency.

v2 adds `categories`, `objects`, `box_geometries` (separate one-to-one object/type association), and `annotation_history`. v3 adds `annotation_tombstones`, `annotation_submissions`, `annotation_conflicts`, `annotation_history_links`, `category_history`, `category_protection` and their indexes; exact columns/constraints are in migration003. No database rebuild. `annotation_history(revision,ordinal,image_id,object_id,actor,before_json,after_json)` remains unchanged, with one revision per effective batch, zero-based effective-mutation ordinal and nullable full `ObjectRecord` before/after. Deletes remove live rows/geometry but persist identity, next version, deleting actor, full before snapshot and external mapping in tombstones. Undo restoration removes that active tombstone and appends history; deletion evidence remains in history. Revision/object version exhaustion is refused, not wrapped.

### Partition, identity, replay and undo rules

Snapshot JSON parsing enables `serde_json/float_roundtrip`: finite f64 geometry/provenance values retain their exact value through persisted JSON and history queries. Undo compares exact live/saved object state, with no geometric epsilon/tolerance.

- Entire malformed shape/oversized batch, nonfinite typed Rust float (no JSON representation), wrong project, unavailable/changed source or mismatching token rejects top-level without an outcome. Otherwise preplan per operation; accepted subset, object/geometry/tombstone changes, history+links, conflicts and submission outcome commit **atomically**. Any write/commit/storage failure rolls everything back. Conflict-only/noop submissions persist outcomes without advancing project revision; revision tracks effective annotation/category/index changes, not conflict queue updates.
- Stable IDs plus expected object versions and source token are primary. Missing predictions are never deletes. Explicit IDs cannot mutate another image/content or a protected object. Competing operations on one existing ID are all rejected. Create external mappings cannot reuse live/deleted identity. Distinct submissions are new runs, not deduplication keys for an external model run.
- Nonhuman unbound creates intersecting ANY live or tombstoned box are quarantined `ambiguous_identity`, regardless of category, confidence, run label or external namespace. Any positive-area intersection counts; touching edges do not. All pairs in the complete nonhuman planned final proposals (create/create, create/update, update/update) are compared symmetrically before persistence; all overlapping competitors are quarantined with original input indices, never first/highest score wins. Independent proposals may still commit. Nonhuman updates also cannot move across another live/deleted identity. This deliberately causes false-positive conflicts for occlusion/adjacent merged predictions; it is **not universal visual recognition** and cannot prove that a spatially disjoint unknown prediction depicts the same deleted entity. Matching suggestions remain agent/task choices; trusted human resolution uses explicit edits/undo. No global IoU/confidence threshold or automatic merge/deletion.

Legacy undo category uncertainty: a history target without a v3 submission link has no category-tracking boundary. Nonhuman restoration into a migration-protected legacy category returns saved `undo_category_conflict`, even when `category_history` is empty; empty history is not proof of no earlier Human rename. Proven v3 targets keep normal dependency-checked undo, including on legacy categories. Trusted Human may explicitly resolve an uncertain legacy restore. No history/authorship is invented and no schema migration is added for this guard.
- Submission IDs are project-wide, nonblank/control-free ≤256-byte strings shared by apply/file/undo. Comparison stores canonical typed JSON semantics: operation kind, project, actor, image, content token and ordered operations (or undo revision/ordinal). Workspace spellings, JSON key order, file-vs-inline route and request_id are not semantics. Optional omitted/null typed fields normalize; numeric representations follow typed serialization. Same ID/different semantics or actor fails `submission_id_conflict`.
- Same semantics replay returns original outcome/IDs/revision with `replayed:true` and `current_revision` from the current DB snapshot; no source reread or mutation. A saved outcome remains queryable/replayable after source replacement but is NOT a current annotation snapshot: clients must refresh list/source and must not repaint saved old geometry. New submissions always check current source bytes/token. Unknown timeout outcome: query `annotations.submission`; null means no committed record in that snapshot and the exact request may be retried.
- Undo targets exactly one `(revision,ordinal)` for the given image+content. It appends one compensating history record and link to target, retaining stable ID and incrementing version (delete v1→tombstone v2→restore v3). No revision rewind/full-image snapshot replacement. Any later history on the same object (including prior undo/ABA), changed live snapshot, exhausted/missing deletion identity, nonhuman undo touching human protection/deletion or restoring over another live/deleted identity, or missing/later-changed restored category is a saved conflict. Unrelated later objects/categories are never rewritten. Effective trusted Human undo protects restored content. Categories have minimal full before/after history and persistent protection for effective Human category changes; no taxonomy branch/undo engine or category submission replay.

### Query types and JSON examples (v3)

All request/result structs below are public Debug/Deserialize/Serialize; request structs deny unknown fields. Location fields mean `workspace_root:String,management_directory:Option<String>`. Optional results serialize null.

- `history::SubmissionRequest {location fields,submission_id:String}`; `SubmissionResult {project_id:String,current_revision:u64,outcome:Option<ApplyReport>}`. Lookup returns saved outcome unchanged (`replayed:false` as originally stored), with outer current revision.
- `history::QueryRequest {location fields,image_id:String,cursor:Option<String>,limit:Option<u32>}` (default100,1–200). `ConflictRecord {submission_id:String,operation_index:usize,image_id:String,content_version:String,code:String,candidate:serde_json::Value}`; candidate is the full rejected Change (or UndoRequest), not a reconstructed suggestion. `ConflictPage {project_id:String,current_revision:u64,conflicts:Vec<ConflictRecord>,next_cursor:Option<String>}`. Order submission_id then operation_index; cursor `conflicts-v1:<project>:<image>:<JSON [submission_id,index]>`.
- `HistoryRecord {revision:u64,ordinal:u32,image_id:String,object_id:String,actor:String,before:Option<ObjectRecord>,after:Option<ObjectRecord>,submission_id:Option<String>,undo_revision:Option<u64>,undo_ordinal:Option<u32>,committed_at_utc:Option<String>}`; v2 rows retain null link fields, pre-v4 rows have null UTC time. `HistoryPage {project_id:String,current_revision:u64,history:Vec<HistoryRecord>,next_cursor:Option<String>}` ordered revision,ordinal; cursor `history-v1:<project>:<image>:<JSON [revision,ordinal]>`. Query cursors are image/project-scoped seek positions, not cross-page frozen snapshots.
- `UndoRequest {location fields,submission_id:String,image_id:String,content_version:String,revision:u64,ordinal:u32}`.

```json
{"version":1,"request_id":"transport-attempt-1","operation":"annotations.apply","project_id":"<project>","payload":{"workspace_root":"D:/data/images","submission_id":"run-2-image-1","image_id":"<image>","content_version":"<token>","operations":[{"op":"update","object_id":"<car>","expected_version":1,"category_id":"<vehicle>","bbox":[2,2,17,17]},{"op":"create","category_id":"<vehicle>","bbox":[70,40,20,20]}]}}
{"version":1,"request_id":"lookup","operation":"annotations.submission","project_id":"<project>","payload":{"workspace_root":"D:/data/images","submission_id":"run-2-image-1"}}
{"version":1,"request_id":"undo","operation":"annotations.undo","project_id":"<project>","payload":{"workspace_root":"D:/data/images","submission_id":"undo-1","image_id":"<image>","content_version":"<token>","revision":7,"ordinal":0}}
```

File contents (no envelope/location/project/actor/protected overrides):
```json
{"submission_id":"run-2-image-1","image_id":"<image>","content_version":"<token>","operations":[{"op":"create","category_id":"<vehicle>","bbox":[70,40,20,20],"origin":{"external":{"namespace":"run-2","id":"bus-1"},"source_label":"detector","model_score":0.9}}]}
```

Additional v3 codes: top-level `submission_id_conflict`, `history_not_found`, `protected_category`; per-operation/saved undo conflicts `tombstone_conflict`, `ambiguous_identity`, `undo_dependency_conflict`, `undo_category_conflict`. No unresolved-candidate GUI, conflict deletion/resolution manager, OS authentication, storage health registry or performance claim is included.

Additional top-level errors: `upgrade_required`, `image_not_found`, `image_unavailable`, `source_changed`, `source_version_conflict`, `category_conflict`, `category_not_found`, `category_in_use`, `version_conflict`, `protected_object`, `batch_file_unreadable`, `batch_file_too_large` (category errors are top-level). Annotation operation issues: `invalid_payload`, `invalid_geometry`, `category_not_found`, `object_not_found`, `object_image_mismatch`, `object_source_conflict`, `version_conflict`, `version_exhausted`, `protected_object`, `external_id_conflict`, `duplicate_object_operation`. Storage failures remain top-level and roll back all changes. Error messages never echo batch contents or incidental file paths.

## Bounded COCO detection import/export (v3)

`coco.import` and `coco.export` require an existing explicit v3 project and matching envelope project ID. They never create/upgrade/index a project, create categories, scan roots, install tools, copy images, replace all annotations, delete missing labels, or modify input files. Standard executable/default Agent routing supports these fixed conversion operations; the adapter supplies `Actor::Import` internally, not from JSON or a CLI actor flag. All request/binding types deny unknown fields. Public Rust API:

Read-only `coco.inspect` accepts `{workspace_root,management_directory?,path,image_root}`
and matching project ID. It reuses the original bounded parser/path/reference/geometry
validation and returns `{project_id,revision,source_path,source_digest,image_root,
images:[{external_id,path,width,height}],categories:[{external_id,name}],annotation_count,unsupported}`.
No annotation dump, indexing, category creation or imported marker. Preparation is
bounded to200 categories as well as200 images. Use returned explicit paths with ordinary
`images.index` (input-order entries), create selected missing categories through
`categories.apply`, and pass explicit mappings to `coco.import`. Reusing an existing
category is an explicit user/Agent choice, not an automatic name merge. Import rereads
the original file and retains original bytes' digest/semantics as before. The inspection
manifest is not write authority or a guarantee the input/source stays unchanged.

```rust
coco::import(coco::ImportRequest, Option<&str>) -> Result<coco::ImportReport, ProtocolError>;
coco::export(coco::ExportRequest, Option<&str>) -> Result<coco::ExportReport, ProtocolError>;
```

Types are public Debug/Deserialize/Serialize. Import request fields:

- `workspace_root:String, management_directory:Option<String>`: existing location rules.
- `path:String`: explicitly authorized COCO JSON file; relative to workspace or absolute.
- `image_root:String`: explicitly selected existing image directory, relative to workspace or absolute.
- `source_namespace:String, submission_id:String`: nonblank/control-free ≤256-byte caller source label and stable invocation identity.
- `images:Vec<ImageBinding {external_id:u64,image_id:String,content_version:String}>`: **exactly** one binding for every input COCO image. Explicit already-indexed core ID and current fingerprint; never basename lookup.
- `categories:Vec<CategoryBinding {external_id:u64,category_id:String}>`: **exactly** one binding per input category. Existing core category name must match input name; no guessed/implicit name merge. Source mapping is immutable after a committed attempt.

COCO input has required arrays `images:[{id,file_name,width,height}]`, `categories:[{id,name}]`, `annotations:[{id,image_id,category_id,bbox:[x,y,w,h]}]`. Additional original fields are retained in durable import semantics (including metadata, image/category extras, per-image annotation extras), not interpreted as write authority. IDs are integers 0–9007199254740991; nonconsecutive IDs retained, never array offsets. Duplicate image/category/annotation IDs, duplicate normalized paths, category names, core mappings, unknown references, invalid boxes/categories and unauthorized paths fail `invalid_coco` before mutations. Finite f64 raw-pixel boxes retain exact parsed values; no rounding/clamp/EXIF correction. Current actual source dimensions must match COCO. Relative paths must use `/`, without `..`, drive or UNC syntax. Absolute image paths are supported only inside the selected canonical image root; symlink escape is refused. Windows same-root case-sensitive directories remain outside the existing identity convention.

**Hard input caps:** `MAX_COCO_BYTES=16777216` (metadata + capped sentinel read), `MAX_IMAGES=200`, `MAX_BOXES_PER_IMAGE=200`. Exceeding any cap returns `coco_limit_exceeded` with exact limits, before any project mutation; no truncation. This is per-call selected-subset support, **not full Songdo ingestion**. Existing protocol envelope cap is still 1MiB. JSON/category/reference validation completes for the entire file first. Image source/dimension/storage problems are then reported per image; each image uses the shared immediate annotation transaction. Reports are not whole-file atomic: earlier committed valid images remain if a later image fails. Binding checks repeat under each writer reservation.

Internal object namespace is `coco:` + existing framed SHA256 digest of `["coco-source-v1", source_namespace, canonical input path, canonical image_root]`. External IDs are immutable decimal strings; source/root/namespace changes cannot silently merge IDs. Mapping/category/image/object cross-image reassignment is refused. Only private typed COCO import intent permits distinct declared identities to overlap. It checks persisted COCO-create provenance, not `origin.source_label`, a model-provided namespace or even generic Rust `Actor::Import` alone. Imported objects are **not human-protected**. Human-protected objects and every tombstoned region remain conservative conflicts; same-key tombstones never resurrect. Existing-key changes resolve the exact immutable key and current object version under the same writer transaction, retaining source-token/protection/validation/history/conflict/replay checks. Safe subset can commit; absent annotations never delete existing objects. Ordinary Agent spatial rules remain unchanged.

`ImportReport {project_id,source_namespace,source_path,source_digest,image_root,imported,skipped,failed,conflicts,images,unsupported}` counts **images**: imported=successful nonreplay, skipped=successful replay, failed=top-level per-image errors, conflicts=images with saved operation issues (including replayed conflicts). Each `ImageOutcome {external_id,image_id,status,error:Option<String>,outcome:Option<annotations::ApplyReport>}` has status `processed|processed_empty|replayed|conflict|failed`. Actual changed object IDs/counts and rejected input indices are in `outcome`. Zero input boxes mean explicit processed-empty only after source validation and committed empty submission; they do not erase previous objects. Unknown/uncommitted/failed work never becomes an empty COCO label.

Stable child submission ID = `coco:` + framed digest of `[submission_id, internal namespace, external image ID as little-endian u64]`. Durable semantics contain input digest `digest(["coco-bytes-v1", original_bytes])`, exact image/token/bindings/categories/annotations and recoverable original references/metadata. Same child ID+semantics replays once without rereading image bytes; another request ID does not matter. Changed file bytes (even whitespace), token, mapping or semantics under the same submission ID refuses `submission_id_conflict`; use a new invocation identity only for an intentional new run. Per-image returned child IDs support `annotations.submission` lookup after an uncertain result. Input-file readability/preflight is required even for adapter retries; saved child outcomes remain queryable independently. Source/dimension/storage failures before commit do not save a successful processing marker or submission; retry exact unchanged input after resolving the cause. Conflict-only outcomes are durable. No source originals or raw file bytes are rewritten/archived; keep the original file for byte-for-byte recovery.

Only basic axis-aligned detection is supported. Active `segmentation`, `keypoints`, `num_keypoints`, `iscrowd`, `ignore` fields are explicitly listed in `unsupported`; rich semantics are retained as original metadata but **not** converted or claimed supported. Output is detection-only (`iscrowd:0`, rectangular area), not rich-label roundtrip. No quality claim follows from conversion.

Export fields: `workspace_root:String,management_directory:Option<String>,image_ids:Vec<String>,destination:String` suffice for **project-native export**, with no reference labels or import needed. Selection is explicit, unique and ≤200 core IDs; destination is a **new directory** under an existing authorized parent. Optional `path:Option<String>,image_root:Option<String>,source_namespace:Option<String>` select source-aware mappings: supply all three non-null fields, or omit/null all three for native mode; partial triples fail `invalid_payload`. Existing JSON requests supplying the three original strings remain supported. Rust `ExportRequest` changes these three fields from `String` to `Option<String>`; direct Rust callers must wrap existing strings in `Some`. Neither mode rereads original COCO JSON.

Both modes export **all current live objects** of selected available current-token images, regardless of Agent/Human/import ancestry, external origin, protection or class creation route. Export mapping grants no write/import authority and never changes origin, protection, project storage or source bytes. Current live objects prove recorded work; a durable issue-free current-token ordinary Agent/Human/import submission (`changed|noop`, including explicit zero operations) also proves work and can establish processed-empty when no objects remain. No live objects and no successful submission is unprocessed, not a negative. Every committed current-token submission is retained in manifest `work_evidence:[{submission_id,actor,status,revision,issues}]`, newest first. Latest rejected/conflicted/partial work marks image `failed`/`submission_issues`, even if prior work succeeded; nonempty current live data is still exported with `included:true` and this failure flag, rather than lost. A failed latest attempt with no current objects is omitted, not published as a negative. Older conflicts remain visible even after a later successful submission. Thus `failed` can overlap `exported`; `exported` is actual COCO image count, not a completeness/quality score. Precommit errors with no durable outcome remain in caller's operation report, not an invented DB status registry.

One DB read transaction materializes the whole selection, work evidence, mappings, current needed categories/boxes and revision; it ends before source hashing/output. Current bytes must match indexed tokens: stale/missing/unavailable images are failed and excluded regardless of work evidence. Files can change again after checking; no filesystem snapshot guarantee. Current raw indexed dimensions and exact finite f64 box values are used, including edited/native values. Export includes **only current categories referenced by exported objects**. Unused/deleted historical categories are omitted (their IDs may still be reserved for collision avoidance); a genuinely required missing category returns `category_not_found`, not a generic missing-row storage error.

Export ID allocation is read-only and deterministic: each kind (images/objects/categories) has its own integer space 0–9007199254740991. Native mode allocates the smallest free positive IDs in sorted stable core-ID order. Source-aware mode gathers declared source bindings from all committed matching source import submissions on each selected current token, reserves their IDs (including omitted annotations/deleted unused classes), preserves nonconflicting source IDs for corresponding current records, then allocates native/new records around reservations. Conflicting historical claims are remapped deterministically rather than producing duplicate IDs. Native objects and newly created classes always receive mappings; no fake import provenance or source-label fabrication is needed. Manifest `id_mappings:{images:{<core-id>:<coco-id>},objects:{...},categories:{...}}` records every allocated mapping; pre-hash snapshot mappings may include records later excluded by a source availability check. Mapping stability is guaranteed for identical selected ID set, snapshot and source mode; reordering selection does not change mappings, but additions/removals or changed snapshot/source history can change generated IDs. Mappings are **not persisted globally** and are not write tokens. Original source IDs are preserved where unambiguous; across changed selections use manifest mappings, not an assumed global native numbering.

Output layout: `<destination>/annotations.json` + `<destination>/manifest.json`. `images.file_name` is the absolute canonical original image path (including Unicode/duplicate basenames), directly resolvable on the exporting host, **not** a nonexistent `images/` folder; no copies or portability promise. Manifest retains all selected IDs/tokens/source references, optional namespace/root/input digests, revision, work evidence, ID mappings, processed/processed_empty/unprocessed/failed status/reasons, per-image `included:bool`, selected denominator, unsupported semantics and `quality_verified:false`. A subset never silently shrinks the coverage denominator. `ExportReport {project_id,revision,destination,selected,exported,failed,unprocessed,annotations,quality_verified:false}` counts exported COCO images/boxes separately.

Files are `create_new`/synced in an atomically reserved sibling `.annotai-coco-<random>.partial` directory, then renamed to the fresh final directory. **Windows-only atomic no-clobber finalization** is implemented and race-tested; other OSes return `atomic_finalize_unavailable` retaining labeled partial staging rather than silently weakening the guarantee. Pre-existing destinations (including empty directory/file) refuse `output_exists`; concurrent exporters have exactly one winner. Errors/interruption may leave only the specifically owned `.partial` directory; no broad cleanup, arbitrary deletion or overwrite. Retry to a new destination or inspect/recover partial manually. No directory-fsync/power-loss durability guarantee.

New errors: top-level `invalid_coco`, `coco_limit_exceeded`, `coco_unreadable`, `output_exists`, `output_error`, `atomic_finalize_unavailable`, plus standard location/project/storage/payload errors; source binding changes use `category_conflict|external_id_conflict`. Per-image import errors also include `image_dimensions_mismatch`, `source_changed`, `image_unavailable`, `source_version_conflict`, `submission_id_conflict`, standard storage codes. Common operation issues remain in `outcome`. Export mapping exhaustion/invalid ID gives `export_mapping_conflict`; required missing category gives `category_not_found`, malformed saved evidence `invalid_project`. Manifest reasons include `submission_issues`, `image_unavailable`, `source_changed`, and existing `images::source_bytes` availability reasons. The former import-only `unmapped_object` eligibility failure is removed; import-intent provenance guards apply only to writes, never native export eligibility.

Independent verifier: `.tools/bun/bun-windows-x64/bun.exe tests/annotation/verify-coco.js <export-dir> <literal-expectations.json>`. The COCO integration suite invokes it against real output with hand-authored dimensions/IDs/classes/counts/statuses/f64 literals; it imports no production converter/model. Private Bun only; no Python/tool installation.
