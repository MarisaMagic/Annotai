# Annotai first annotation milestone implementation plan

> For agentic workers: execute task by task using subagent-driven-development. One implementer at a time, independent task-scoped review after each task, final whole-change review. Subagents inherit the user's current GPT-6.1-Sol selection; do not override their model. Track work in this plan's SDD ledger.

**Goal:** Natural-language delegation produces real vehicle boxes in Annotai's native desktop; manual edits survive reruns/restarts and export to COCO.

**Architecture:** Existing desktop GUI plugin and client MCP connect to an independent Rust operation executable over stdin/stdout. The core owns SQLite persistence, geometry, protection and history; GUI owns transient interactions; model programs produce result files. No new permanent HTTP service and no model-specific desktop logic.

**Spec:** `docs/superpowers/specs/2026-12-27-annotai-first-annotation-design.md`, approved in conversation 2026-12-27. Product roadmap is `docs/product-vision.md` section 16.9. This plan records the ten-task implementation plan approved in conversation, with interfaces refined as tasks establish working code.

## Global constraints

- Preserve installed official OpenCode, persistent PATH, services, settings, credentials, sessions and caches. Use only Annotai-owned instances and verified private binaries. No push, publish, merge or destructive cleanup without authorization.
- Work in the existing dedicated `D:/LLMProjects/Annotai` checkout as recorded in `docs/implementation-ledger.md`; preserve `opencode/` pinned source. The approved external-plugin route does not need source edits unless actual evidence requires a change.
- Add business code to `annotation/`, Rust integration tests to `annotation/core/tests/`, GUI pure-logic tests to `tests/annotation/`. No automated tests inside `opencode/packages/desktop`, whose AGENTS.md forbids them. Desktop work is verified by running the real app, not simulated screenshots.
- Libraries: Rust + serde/serde_json, rusqlite/SQLite, bounded image decoding; CommonJS GUI plugin contract 1.22. Fetch Context7 before using new library APIs. Use project-private toolchain; no system Python/environment changes.
- Do not bundle model weights or deep-learning environments. Reuse authorized compatible resources, otherwise seek needed authorization before security-sensitive/external installation. Run long inference via existing terminal, not a 30-second GUI MCP call.
- Original images/labels/weights are read-only by default. No labels created until explicit project initialization. Management data defaults to `.annotai/`, may be elsewhere. No plugin-global store as authoritative project database.
- All annotation writes share core validation, atomic history, stable IDs, object-version checking, human protection and idempotent submission records. Model confidence remains attached to its prediction, not inferred current quality.
- No hardcoded global annotation prompt, fixed algorithm/model workflow, compulsory skills/reviewers or unrelated management systems. Four vehicle categories belong to the sample project, not product defaults.
- Phase one: flat custom categories and horizontal boxes, initial COCO import/export, basic editor/undo/history and real inference proof. Full SDK, background tasks, rich candidate UI, hierarchy/attributes, other formats and backup remain later milestones.
- Do not claim real inference, UI interaction, crash recovery or quality verified unless actual evidence exists. Keep development samples separate from hidden independent evaluation/reference labels.
- Each task starts with failing focused tests (or an explicit real-UI reproduction where automation cannot test host behavior), then implementation, focused green and applicable regression suite; self-review and scoped commit. Do not dispatch nested subagents.

## Review focus

1. Image A and B have equal filenames or late callbacks after project switch: identity must include project/root, and late results cannot replace current UI (Tasks 3,7,8).
2. A human edits/deletes then an old run and its retry arrive: protect edits/tombstones, apply independent additions once, persist conflict evidence (Tasks 4,5,8).
3. Save process terminates or output path exists: no half-history, no overwritten originals, retry returns recorded outcome without old snapshot repaint (Tasks 2,5,6).
4. Portrait/EXIF image and HiDPI viewport: explicit pixel basis and inverse transform; imported coordinates not silently rotated, unknown mapping rejected (Tasks 3,6,7).
5. Desktop tool can run local processes but context changes/remote server calls it: verify actual endpoint/caller/project and require project authorization; never accept caller-declared human identity (Tasks 1,8).

## Intended paths and interfaces

`annotation/core/` is its own Cargo package with committed Cargo.lock, lib + `annotai-core.exe`. File responsibilities: `protocol.rs`, `project.rs`, `store.rs`, `images.rs`, `annotations.rs`, `geometry.rs`, `categories.rs`, `protection.rs`, `history.rs`, `coco.rs`, migration `migrations/001_initial.sql`. `main.rs` uses stdin and stdout only for the bounded protocol, diagnostics to stderr. Programmatic library entry `execute(request: Request) -> Response`; dependencies threaded behind this entry as implementation requires.

`annotation/gui/` is a trusted CommonJS GUI plugin: `plugin.toml`, `init.js`, `panel.js`, `canvas.js`, `viewport.js`, `interaction.js`, `gallery.js`, `categories.js`, `bridge.js`, `tools.js`, `locales/{en,zh-CN}.json`. Keep functions/files focused, no arbitrary native-binary discovery or shell strings. GUI plugin loads only via an explicit Annotai launch flag and fixed controlled directory. No new plugin contract/host service merely wrapping the core.

`scripts/annotation.ps1` uses private Rust/Bun env for Build/Test/TestGui; build outputs remain ignored. Launcher `scripts/dev.ps1 -Annotation` and related `Annotai.psm1` helpers compose existing private-server arguments with trusted plugin/core path. Existing default launch remains usable.

Protocol v1 has request_id, operation, project_id where relevant, payload. Response echoes version/request_id and ok/result or error. No credentials/history of private conversation. Start with independent short requests; project revision and submission lookup are durable in SQLite. Message/preview sizes are bounded, malformed/truncated protocol is a visible failure. Tools accept model-facing operation data; trusted bridge supplies actor/context. Core is not an OS sandbox and local scripts with filesystem permissions can still bypass it.

### Task 1: Establish desktop extension feasibility

**Files:** Create `annotation/gui/{plugin.toml,init.js,panel.js,locales/en.json,locales/zh-CN.json}` and only needed viewport/interaction modules; modify `scripts/dev.ps1`, `scripts/Annotai.psm1`; extend outer `tests/isolation.tests.ps1` or `tests/annotation/launcher.tests.ps1`. Evidence under ignored `.runtime/verification/annotation/`.

**Consumes:** existing launch helpers; pinned contract docs `opencode/packages/desktop/crates/opencode-plugin-spec/docs/api.md`, media/file plugins as patterns. **Produces:** opt-in `-Annotation`, trusted `--plugin-dir` load, right-side panel, a read-only client-MCP feasibility tool and saved real-app observations. Temporary rendered geometry must be labeled probe, not model results.

- [ ] Read applicable AGENTS and pinned API; Context7 before any new library API. Reuse current private instance only if verified owned; never disturb official window/process. UI should be exercised in separately isolated Annotai profile if one is already active.
- [ ] Write failing launcher tests for opt-in fixed plugin path, missing plugin failure, original explicit server args unchanged and no override inherited from ambient env; verify RED.
- [ ] Implement opt-in loading with absolute paths, no existing-config overwrites and no model/env installation. Register panel using AddPanel, GPU image/canvas layers and read-only probe tool using AddMcpTool.
- [ ] Exercise a real 4K portrait/landscape image in native app: fit/zoom/pan, pointer coordinates, resize/HiDPI, keyboard focus, theme, dense labeled probe boxes. Use existing authorized images; never fetch huge datasets for this task. Record exact actions, screenshots/runtime evidence and unverified parts. Verify actual client tool catalog and read-only call where authorized model credentials are available; no synthetic claim.
- [ ] Check 2048 canvas-op/16384 complexity budget, 32 MiB image read, 4096 scaled-side and 30-second MCP timeout. Do not silently omit geometry. If pointer, orientation or layering fails, report concrete limitation before native fallback.
- [ ] Run outer launcher/isolation regressions, self-review and commit focused change `feat(annotation): establish desktop annotation panel`. Report any missing live validation explicitly.

### Task 2: Independent Rust core and protocol

**Files:** Create `annotation/core/{Cargo.toml,Cargo.lock,src/main.rs,src/lib.rs,src/protocol.rs,tests/protocol.rs}`, `scripts/annotation.ps1`; ignore build artifacts, not source/lock. **Consumes:** stdin/stdout bridge requirement. **Produces:** `execute(Request)->Response`, Build/Test/TestGui actions and fixed core executable path for GUI.

- [ ] Write protocol tests for valid echo/dispatch, unsupported version/operation, malformed JSON, request identity, finite bounds and oversized/truncated input; verify RED.
- [ ] Implement one bounded JSON request per invocation; JSON response only stdout, redacted diagnostics stderr, explicit process failures. No network listener, arbitrary shell execution or DB initialization on query.
- [ ] Build with private Rust toolchain and committed dependency lock; use Context7 for APIs. Test library plus executable via real child processes.
- [ ] Run focused protocol tests then entire core suite. Commit `feat(core): add annotation operation protocol` and document exact callable request/response types for next tasks.

### Task 3: Projects, storage and image index

**Files:** `annotation/core/src/{project,store,images}.rs`, initial SQL migration, `tests/project.rs`. **Consumes:** Request/Response. **Produces:** typed project create/open/index/query operations, stable project/image IDs, SQLite schema version and image records.

- [ ] Write failing integration tests for browse-without-write, explicit initialize, reopen, custom management location, same basenames under different roots, Unicode/spaces, corrupt/missing image and version newer than supported.
- [ ] Implement project SQLite transactions independent from user/session databases. Query never silently creates project; create operation checks root and writable management directory. Files indexed by identity/root, not basename.
- [ ] Read actual dimensions/orientation with bounded decoder; agree raw coordinate basis with COCO/preview pipeline. Unknown EXIF mapping must be explicit, not silently modified. Original files stay unchanged.
- [ ] Verify IDs stable after reopen, unrelated images unaffected by one decode failure, migration errors preserve original file. Full core suite then commit `feat(core): persist projects and image indexes`.

### Task 4: Objects, categories and box changes

**Files:** `annotation/core/src/{annotations,geometry,categories}.rs`, `tests/annotations.rs`. **Consumes:** project/image/store types. **Produces:** typed `BBox`, ChangeSet/ApplyReport, query pages; core operations used by GUI/agent.

- [ ] Write failing tests: valid fractional box, each invalid/nonfinite/outside/zero geometry, category or image mismatch, stable object ID across edits, limited pagination.
- [ ] Implement flat project categories (not hardcoded vehicles), object/geometric association, original/source ID mapping and version. Support add/update/delete through single common entry, bounded file-batch ingestion.
- [ ] Validate changes before save, persist successful per-image changes and associated history atomically; expose conflicts separately. Do not introduce protection bypass while Task 5 finalizes merge rules.
- [ ] Full core suite; commit `feat(core): support validated bounding box operations`, record exact data structures for Tasks 5-8.

### Task 5: Human protection, retry and recovery

**Files:** `annotation/core/src/{protection,history}.rs`, integrate annotations/store, `tests/{conflicts,recovery}.rs`. **Consumes:** object versions and changes from Task 4. **Produces:** human tombstones/protection, submission replay, conflict records and safe undo/history operations.

- [ ] Write failing white-car/delete-false-positive/new-bus test: stale predictions cannot reset human box or resurrect deletion; independent bus added once. Same submission/same content replays outcome; same ID/different content fails. Reopen/retry preserves behavior.
- [ ] Test ambiguous new prediction identity conservatively retains existing objects, new run differs from retry, and unknown matches cannot bypass tombstone. Trusted GUI/agent actors are supplied outside model data; do not claim OS sandboxing.
- [ ] Implement atomic annotation/history/submission transaction, compare object versions, persist unresolved changes and sources. No full-image replacement on rerun. Undo appends compensating change and preserves unrelated later work; dependent edits return conflict.
- [ ] Real-process abrupt termination around write/commit, concurrent-writer and disk/write failure verification: either full old or full committed state, no half-history. Use subprocess tests outside desktop workspace.
- [ ] Full core suite; commit `feat(core): protect human edits and recover committed changes`.

### Task 6: COCO import/export

**Files:** `annotation/core/src/coco.rs`, `tests/coco.rs`, `tests/annotation/verify-coco.py`. **Consumes:** validated image/category/object mapping. **Produces:** import/export reports and snapshot-consistent COCO output.

- [ ] RED tests on independent tiny COCO samples: portrait, Unicode paths, duplicate basenames, fractional boxes, external IDs, unknown categories, image mismatch, already-existing output and truncation.
- [ ] Import by explicit source/image-root identity; preserve external IDs and origin. Do not silently flatten paths to basenames or mutate original labels. Export reads one consistent revision and uses a new destination with no-clobber/atomic completion.
- [ ] Distinguish known zero-box processed image, unprocessed image and failed image. Report coverage/failures; export alone never proves quality. Same-format unedited floats survive round trip, edited values export correctly.
- [ ] Independent verifier reads actual output and checks images/classes/counts/floats; no using production converter as oracle. Full core tests then commit `feat(core): import and export COCO detection annotations`.

### Task 7: Production box editor

**Files:** `annotation/gui/{canvas,viewport,interaction,gallery,categories,bridge,panel}.js`, `tests/annotation/{viewport,interaction,bridge}.test.js`. **Consumes:** Task 1 host probe and Tasks 2-6 verified core contract. **Produces:** real editor actions, persistent core bridge, no-model workflow.

- [ ] RED pure production-module tests for inverse coordinates at multiple scales/DPI, cursor-centered zoom, limits and image switch; explicit state/event/effects reducer for draw/move/resize/pan/save/fail/cancel, no boolean-mode combinations.
- [ ] Compose image and canvas using exactly same transform and clipped viewport; control handles constant in screen units. Cancel drag has no write; pointer up one write; save failure retains retryable edit. Frame callbacks synchronous, I/O async with project/image/generation identities.
- [ ] Implement explicit initialize/open, thumbnails with bounded visible cache, navigation, create/select/move/resize/delete/change-class, focused shortcuts, fit/1:1, save state, history and safe undo. No false claim of image review from edit.
- [ ] GUI passes trusted actor separately; response to old/retried request may update status but not replace newer canvas snapshot. Preserve editing image/focus on unrelated result.
- [ ] Run all outer GUI tests + core suite and actual app interactions including Chinese input in composer, fast flip, portrait/HiDPI, theme, reopen, offline manual editing. Commit `feat(annotation): edit and persist boxes on the desktop canvas`.

### Task 8: Agent tools and guarded context

**Files:** `annotation/gui/tools.js`, bridge integration, `tests/annotation/tools.test.js`. **Consumes:** core/GUI contracts. **Produces:** minimal query/view/apply/dataset tool operations; names confirmed from actual catalog.

- [ ] RED tests on real exported pure context-validation functions: caller project/root/server mismatch, remote endpoint, missing initialization, nonhuman origin, stale generation, response bounds. Do not emulate a successful host call and call it native verification.
- [ ] Verify private actual endpoint equals explicit launch target, resolve actual caller/target session from SDK context, canonical workspace and explicit project binding. Host-origin values override any actor fields in model payload. Avoid relying on global active image/session.
- [ ] Register small bounded tools: query (incl history), view (actual image/crop/overlay), apply (small direct edits or result file), dataset (explicit create/import/export/check). Return summaries/IDs/pages, not all labels or raw full-image data unnecessarily.
- [ ] View is explicit image input to configured model and follows existing permissions; display-only never sends it. Native can-write is not proof of user authorization for arbitrary file access or fees.
- [ ] After commits refresh only affected visible project/image. No long inference under 30-second call. Timeout outcome unknown requires submission lookup, not duplicate retry.
- [ ] Real client-MCP catalog and call verification with dedicated private session/authorized model; core/GUI suite. Commit `feat(agent): connect annotation tools to the Rune client`.

### Task 9: Real inference example

**Files:** `annotation/examples/detect.py`, `docs/annotation-model-example.md`. **Consumes:** selected image manifest, category mapping, apply/result-file interface. **Produces:** actual prediction file + provenance, not copied reference labels.

- [ ] Select few authorized Songdo development samples including portrait/dense image. References outside execution directory and inaccessible to execution-agent task. Keep dataset/weights/generated results ignored.
- [ ] Inspect existing explicitly accessible environment/resources; reuse if compatible. If absent, obtain permission before installing Python/deep-learning dependencies or downloading model weights. No system env/driver changes. Default candidate is a small general detector for workflow proof, never hardcoded platform model.
- [ ] Reference script accepts explicit weights/interpreter/image manifest/categories/output; local inference on real images and original dimensions, unknown class mapping recorded. Record model/script/environment identities, parameters, processed/empty/failed images. Validate independent output before core submission.
- [ ] Real natural-language run through Annotai, manual edit, rerun/conflict, reopen and export. If model or credentials unavailable, stop this task as BLOCKED with exact resources needed; never claim mocked/reference boxes as inference.
- [ ] Commit script/docs only `feat(annotation): demonstrate real vehicle detection workflow`.

### Task 10: Milestone acceptance and delivery

**Files:** `tests/annotation/acceptance.ps1`, `docs/annotation-first-trial.md`, README and build/launcher refinements. **Consumes:** all prior tasks. **Produces:** runnable opt-in trial with seven spec scenarios and measured evidence.

- [ ] Run complete core and GUI suites, launcher/isolation tests. Never run destructive/fresh-profile-only checks (`tests/runtime-acceptance.ps1`) against established Annotai sessions; lifecycle suite requires Annotai stopped and must not stop user work.
- [ ] Verify all seven spec scenarios with actual UI/model evidence where applicable, record exact counts and remaining limits. No-model browse/edit/export must pass. Scope-specific performance measurements report hardware and memory.
- [ ] Verify normal existing launch, no unwanted official data/PATH/service changes, core path missing fails closed. Existing official service remains running. No credentials/artifacts in Git.
- [ ] Update build docs, evidence pointers and trial instructions. Commit `feat(annotation): deliver first usable annotation milestone`.
- [ ] Whole-change review with all deferred findings; final independent verification. No push/merge/release without user direction. Mark incomplete tasks explicitly if blocked.
