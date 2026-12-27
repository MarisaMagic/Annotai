# Desktop box editor

Opt in with `scripts/dev.ps1 -Annotation`. Build the private core first with
`scripts/annotation.ps1 -Action Build`; the launcher refuses a missing core
before starting a backend. Default desktop startup remains unchanged.
The only executable selected by the GUI is the controlled absolute
`--annotai-core` launch argument, accessed through the pinned host's `App.Arg`.
Do not take the executable, process arguments or actor from model data.

Open **Annotation: Open box editor** from the command palette. **Initialize**
explicitly creates a project in an existing image root; **Open project** never
initializes a browsed location. The second prompt selects the management
directory (blank `.annotai`, relative or absolute alternate supported).
No labels, categories or images are guessed. Native **Add images…** selects an
explicit batch ≤200; **Paths…** accepts explicit newline-separated paths.
Only the eight-image gallery page has thumbnails. Next/First change that page.
Each thumbnail has the stable ID prefix; selected source's full path is shown.

Create/select/rename a category. Select **draw**, drag and release once to save;
**select** hits a box, drags to move, or uses constant-screen corner handles to
resize. **Apply class to box**, **Delete box**, **History / undo**, and the
explicit one-target history chooser use the same core. **pan**, wheel zoom,
Fit and **1:1 raw** affect only the viewport. 1:1 raw is a coordinate scale,
not a guarantee of original-resolution preview detail.

While the canvas is focused: Delete removes the selected box, Escape cancels,
Home fits, Left/Right selects an adjacent visible image. No global save/undo
bindings, letter shortcuts or Space capture are registered. Text fields,
composer and terminal retain their keys. **Cancel draft** is also explicit.
Native canvas Escape/focus-loss cancellation requires the included narrow
host forwarding fix (`Drag::cancelled()` on canvas pointer-up); an older
unpatched desktop must not be represented as cancellation-safe.

Save states are idle/submitting/saved/error. Pending/failed saves block image
switch and further mutations. Failure retains its draft, exact payload and
submission ID. Retry queries `annotations.submission` before any resend;
recorded outcomes trigger a fresh current objects query, never old geometry
replacement. Canceling an uncertain draft first queries the durable outcome
and reloads current objects. In-memory drafts are **not durable across app
exit**; committed records remain queryable in core history. Conflicted saved
outcomes replay as conflicts; cancel and refresh before a deliberate new edit.

**Export visible COCO** exports the explicitly displayed image page to a NEW
directory. It exports saved native/manual objects without reference labels,
reports unprocessed/failed selections and does not assert quality or review.
COCO label import is outside this editor's Task7 scope.

## Boundaries

- SQLite/schema/source tokens/versions/protection/history/undo/export authority
  remain in `annotation/core`; no direct DB or arbitrary file reader in GUI.
- Fixed `--actor human` is an out-of-payload controlled invocation, **not an OS
  authentication or sandbox boundary**. No model integration/MCP mutation tools.
- Project identity includes canonical root, management directory and project ID.
  Window state is isolated by server/session/workspace; image async completions
  additionally require generation/image/content identity. Background refresh
  preserves transform, image and focus (`actions.refreshImage(identity)`).
- Ready image editing waits for both preview and complete bounded object load.
  Raw dimensions are authoritative, decoded preview dimensions are separately
  displayed. Unknown/nonidentity EXIF is unavailable, never fake editable axes.
- Preview is read-only `images.preview` for indexed identities, max encoded
  450000 bytes; default max side2048/thumbnail256, adaptive reduction permitted.
  Original file read32MiB/decode128MiB limits remain. No original-resolution
  quality guarantee, network fetch, or broader workspace permission helper.
- Selected decoded cache16MiB + thumbnails1MiB per retained session, ≤3 sessions
  (51MiB explicit decoded cache budget, below64MiB). Nonvisible handles released;
  identical handles are not released while retained. Host/GPU/process/VM overhead
  is additional, not covered by this cache accounting or a measured OS ceiling.
- 1000 complete boxes (≤1005 canvas operations/4020 complexity with handles),
  ≤2000 categories/history entries; exceeding a budget refuses, never truncates
  geometry. Gallery pages8, core indexing200. Native labels are not painted over
  every box to avoid unbounded text/layout cost.
- Tests: `scripts/annotation.ps1 -Action TestGui` runs the real pure modules with
  private Bun, missing modules/runtime fail explicitly. No desktop test harness
  or mock GPU/OS-input claims; native captures are separate evidence.
