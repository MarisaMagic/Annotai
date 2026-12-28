# Desktop box editor

**2026-12-28:** native workbench rebuilt against approved A design. Current
controls, examples and boundaries: [workbench trial](../../docs/annotation-workbench.md).
Technical persistence/authority contracts below remain applicable; engineering
buttons now live under the project menu rather than always-on rows.

Opt in with `scripts/dev.ps1 -Annotation`. Build the private core first with
`scripts/annotation.ps1 -Action Build`; the launcher refuses a missing core
before starting a backend. Default desktop startup remains unchanged.
The only executable selected by the GUI is the controlled absolute
`--annotai-core` launch argument, accessed through the pinned host's `App.Arg`.
Do not take the executable, process arguments or actor from model data.

Use the native **Add/Open project** flow. The draft page's **Start annotating this
project** creates an empty same-directory session without submitting a prompt or
calling a model; nonempty draft text is retained and refused. Existing sessions
use **Annotation: Open box editor** or the side-panel launcher. The panel opens
only its real session workspace: existing data auto-loads; missing data requires
explicit **Enable annotations in this project**. No independent root/management
prompts. Alternate management is an explicit advanced setting shared with Agent
bindings and persisted per server/workspace; it never changes workspace root.
No labels, categories or images are guessed. Native **Add images…** selects an
explicit batch ≤200; **Paths…** accepts explicit newline-separated paths.
Only the eight-image window has decoded thumbnails. Continuous previous/next
changes that window; metadata is bounded to200 records per segment, sorted
within each segment. Stable identity and full paths live in tooltip/details.

Create/select/rename a category. Select **draw**, drag and release once to save;
**select** hits a box, drags to move, or uses constant-screen corner handles to
resize. **Apply class to box**, **Delete box**, **History / undo**, and the
explicit one-target history chooser use the same core. **pan**, wheel zoom,
Fit and **1:1 raw** affect only the viewport. 1:1 raw is a coordinate scale,
not a guarantee of original-resolution preview detail.

While the canvas is focused: Delete removes the selected box, Escape cancels,
Home/0 fits, Left/Right selects an adjacent image across windows. V/H/R/E and
mod+Z are canvas-scoped; no global save/undo or Space capture. Text fields,
composer and terminal retain their keys. **Cancel draft** is also explicit.
Native canvas Escape/focus-loss cancellation requires the included narrow
host forwarding fix (`Drag::cancelled()` on canvas pointer-up); an older
unpatched desktop must not be represented as cancellation-safe.

Save states are idle/submitting/resolving/saved/error. Pending/failed saves block image
switch and further mutations. Failure retains its draft, exact payload and
submission ID. Retry queries `annotations.submission` before any resend;
recorded outcomes trigger a fresh current objects query, never old geometry
replacement. Canceling an uncertain draft first queries the durable outcome
and attempts to reload current objects. Resolution exclusively owns lookup and
reload: retry, repeated cancel, navigation, mutations and session eviction cannot
overtake it. If lookup fails, the outcome remains unknown and the draft stays
tracked. If lookup returns null or a recorded outcome but reload fails (changed,
missing or reindexed source), explicit Cancel resolves the draft and marks the
image unavailable, retaining the known outcome and reload error. Navigation and
explicit reindex are then allowed. A confirmed successful save remains saved even
if current-image reload fails; it is not falsely presented as an unknown commit.
Manual/targeted refresh uses request ownership and an editing epoch at completion;
new gestures/saves invalidate old reads without locking editing while reads run.
Same-image refresh preserves transform, selection, pointer draft and history.
In-memory drafts are **not durable across app
exit**; committed records remain queryable in core history. Conflicted saved
outcomes replay as conflicts; cancel and refresh before a deliberate new edit.

**Export visible COCO** exports the explicitly displayed image page to a NEW
directory. It exports saved native/manual objects without reference labels,
reports unprocessed/failed selections and does not assert quality or review.
COCO label import UI is not duplicated under the controller's scope ruling.
The Agent dataset route now provides explicit bindings and was exercised through
actual native callbacks/core/import/export with an independent reader. This does
not close the shipped-backend registry or authorized natural-language LLM gate;
see the [trial acceptance matrix](../../docs/annotation-first-trial.md). Import
was not removed from the milestone or accepted solely from core unit tests.

## Boundaries

- SQLite/schema/source tokens/versions/protection/history/undo/export authority
  remain in `annotation/core`; no direct DB or arbitrary file reader in GUI.
- Fixed `--actor human` is an out-of-payload controlled GUI invocation, **not an OS
  authentication or sandbox boundary**. MCP uses a separate `agent_bridge.js` with
  **no CLI arguments**, never this Human bridge.
- Project identity includes canonical root, management directory and project ID.
  Window state is isolated by server/session/workspace; image async completions
  additionally require generation/image/content identity. Background refresh
  preserves transform, image and focus (`actions.refreshImage(identity)`).
- Ready image editing waits for both preview and complete bounded object load.
  Raw dimensions are authoritative, decoded preview dimensions are separately
  displayed. Unknown/nonidentity EXIF is unavailable, never fake editable axes.
- Preview is read-only `images.preview` for indexed identities, max encoded
  450000 bytes; default max side2048/GUI thumbnail160, adaptive reduction permitted.
  Original file read32MiB/decode128MiB limits remain. No original-resolution
  quality guarantee, network fetch, or broader workspace permission helper.
- Selected decoded cache16MiB + thumbnails1MiB per retained session, ≤3 sessions
  (51MiB explicit decoded cache budget, below64MiB). Nonvisible handles released;
  identical handles are not released while retained. Host/GPU/process/VM overhead
  is additional, not covered by this cache accounting or a measured OS ceiling.
  Eight160×160 RGBA thumbnails require at most819200 bytes, so all visible
  thumbnails fit. Loading, unavailable, error and evicted placeholders are distinct;
  a missing/evicted/failed handle is never labeled permanently loading.
- 1000 complete boxes (≤1005 canvas operations/4020 complexity with handles),
  ≤2000 categories/history entries; exceeding a budget refuses, never truncates
geometry. Gallery windows8, core indexing200. Labels are collision-aware and
bounded to80, selected first; all bounded box geometry remains present.
- Tests: `scripts/annotation.ps1 -Action TestGui` runs the real pure modules with
  private Bun, missing modules/runtime fail explicitly. No desktop test harness
  or mock GPU/OS-input claims; native captures are separate evidence.

## Agent tools (opt-in Annotation launch)

Explicit unique catalog names: **annotai_query**, **annotai_view**, **annotai_apply**,
**annotai_dataset**. Host catalog preserves these names; `/api/mcp` does not enumerate
desktop attached tools. Configured backend may expose them through its `rune` namespace;
do not infer a plugin prefix. Standard platform MCP permission/data-flow approval still
applies; `CanWrite` is not user authorization for arbitrary paths or model fees.

The caller's actual SDK session and routed target are independently resolved from
`Sessions.List({server:'*'})`; ambiguous/missing sessions refuse. Both must share the
same server and workspace, actual endpoint must equal the explicit private `--server`
launch target, sameMachine/live/can-write required. Canonical identities come from
read-only core `project.resolve`; there is no active-image/project fallback. Tools bind
per **caller** session, including a subagent routed to an ancestor, by explicit dataset
open/create. Root is fixed to that caller workspace; alternate management directory is
explicit. At most3 bindings. Every later call validates the binding and captures fixed
root/management/project/caller/target/server/generation through all awaits. Rebinding
does not redirect an in-flight call or repaint an unrelated GUI.

Tool arguments (unknown/authority fields rejected; core typed payloads authoritative):

- `annotai_query {kind:project|images|classes|objects|history|conflicts|submission,
  image_id?,content_version?,submission_id?,cursor?,limit?}`. Objects require image+token;
  history/conflicts image; submission stable ID. Default page50, range1–200. No all-project
  label snapshot. Ordinary text results capped250000 characters.
- `annotai_view {image_id,content_version,max_side?,crop?:{x,y,width,height},overlay?}`.
  **Explicit image input to the configured model**, not passive UI display. Indexed
  identity only; no path/URL. Returns actual base64 MCP image plus truthful raw origin,
  extent, returned dimensions, scale/token/revision/overlay metadata. Crop uses integer
  raw pixels; max side1–4096; encoded450000-byte adaptive cap. Raw = origin + returned
  pixel × raw_per_preview. Overlay uses saved core objects≤1000. Full-frame downsample
  is not original-detail proof; inspect small crops and read actual scale.
- `annotai_apply {mode:changes|file|undo,project_id,...}`. Changes additionally require
  `{submission_id,image_id,content_version,operations}` (≤200 common core changes).
  Undo instead uses `{submission_id,image_id,content_version,revision,ordinal}`.
  File accepts only `{path}` in addition to mode/project, one selected≤1MiB JSON
  **FileBatch**, no scanner/envelope/location/actor fields:
  `{"submission_id":"run-1","image_id":"<id>","content_version":"<token>","operations":[{"op":"create","category_id":"<class>","bbox":[700,500,120,80]}]}`.
  File response identifies the actual affected image/token from parsed core input.
  Human protection/conflicts/source validation remain unchanged. No retry loop:
  timeout means unknown; query submission ID, then resend exact semantics only if absent.
- `annotai_dataset {action,project_id?,management_directory?,options?}`. Create/open
  canonical caller workspace, optional explicit management directory, returns project ID.
  Optional fields may be **omitted**, but supplied project/management IDs must be
  nonempty strings; `null`, `false`, `0`, empty strings and arrays are refused before
  any host/core call. `options` must be an object when supplied (`{}` only for
  create/open), never a falsy alias for defaults. Omitted management selects `.annotai`.
  Other actions require that exact project ID; options are:
  `check {}`, `index {paths}`, `classes {operations}`, `inspect_coco {path,image_root}`,
  `import_coco {path,image_root,source_namespace,submission_id,images,categories}`,
  `export_coco {image_ids,destination,path?,image_root?,source_namespace?}`. Existing core
  explicit mappings/export-new-directory rules apply. No direct DB access or bypass.

### Import recipe

1. Dataset create/open in the session image workspace (no manual internal-ID file needed).
2. `inspect_coco` with the authorized original COCO path and image root. It returns
   bounded external image/category IDs, exact canonical paths/names and dimensions.
3. `index` the returned selected paths. Match returned entries by **input order**, not
   basename; inspect ready status/current token/dimensions. Query classes; explicitly
   select existing exact-name classes or create missing classes (returned category IDs).
4. `import_coco` with image mappings `{external_id,image_id,content_version}` and category
   mappings `{external_id,category_id}`. Preserve the original COCO. Import rereads it;
   never reconstruct annotations from the inspection summary or write SQL. Inspect
   per-image outcomes/issues/child submission IDs; do not equate partial with all imported.
5. Query objects/history/conflicts or export selected IDs to a new destination. Conversion
   and recorded work do not assert visual quality/review. Caps remain selected subsets,
   not full-dataset ingestion. Long inference belongs in terminal workflows, not callbacks.

Matching visible image refresh uses the Task7 completion/edit-epoch/save-owner guards;
Agent updates cannot clear submitting/error/resolving Human drafts, change selection,
focus or viewport. Conflict-only outcomes are signaled even without revision advance.
Pending Human drafts remain in-memory only, not crash-durable. Actual native transport,
backend registry and authorized multimodal model verification are distinct evidence levels.

Reindex notifications match stable image IDs **even when the token becomes different
or null**. The gallery refresh is independent of old-token object loads. An idle
selected image releases old pixels/geometry and loads the actual indexed record/token,
dimensions, bounded preview and current objects, or becomes explicitly unavailable.
Viewport is preserved. Active Human gestures/submitting/error/resolving saves retain
their exact old request/identity/draft and expose a pending source-change warning;
new annotation writes/pointer commits are blocked. Explicit Cancel (and the existing
durable outcome lookup when uncertain), or a successful in-flight save completion,
releases ownership before guarded new-source reconciliation. It never rebinds a Human
request to the new token or bypasses core source-version validation.

The GUI's own **Paths… / Add images…** completion uses the same source reconciliation,
captured project/image generation and token guards as Agent indexing. External viewport
changes (wheel/buttons, Fit, 1:1, Home, layout resize) cancel active gestures without
an implicit write; their eventual pointer-up is a no-op. A pan gesture's own transform
effects do not cancel itself. Agent annotation notifications retain one coalesced pending
refresh per current identity while Human gestures/saves own the image. Cancel/no-op-up
or save resolution consumes it once safely idle; reads invalidated by a newer gesture
remain pending. Source reconciliation has priority; old-token events never follow it.
No polling, focus/selection/viewport follow, or Human request rebinding is introduced.
History target labels show saved RFC3339 UTC commit-attempt time, or **Unknown time**
for legacy records. Existing projects need explicit `project.upgrade` to format4 before
writing; opens/queries never upgrade them.
