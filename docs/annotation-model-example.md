# Real, local detector example (opt-in)

`annotation/examples/detect.py` is a **reference terminal workflow**, not a platform
default model, an annotation prompt, an accuracy benchmark, or a replacement for
Human review. It runs an explicitly supplied trusted local Ultralytics detection
checkpoint on explicitly selected original images. It never invokes core, submits
annotations, installs packages, downloads weights, scans a directory, reads COCO
labels, deletes missing predictions, or selects a provider. No weights/data/output
are bundled. Obtain authorization and check the model/data licenses before use.

## Prepare identities using existing tools

Start the opt-in editor (`scripts/dev.ps1 -Annotation`). In the authorized image
workspace, use actual native tools (exact schemas in
[`annotation/gui/README.md`](../annotation/gui/README.md#agent-tools-opt-in-annotation-launch)):

1. `annotai_dataset {action:"create"}` for a new project, or `action:"open"` for an
   existing one. Keep the returned `project_id`; do not initialize over user data.
2. `annotai_dataset {action:"index",project_id,options:{paths:[<explicit paths>]}}`.
   Match results by input order. Only select ready identity-orientation images with
   a current non-null `content_version` and authoritative raw dimensions. Paginate
   queries, not just the first gallery page.
3. Query classes and explicitly create/select the intended project categories.
   For example map model names `car`, `bus`, `truck`, `motorcycle` to chosen core
   category IDs. Exact case-sensitive names are used; do not infer COCO integer
   offsets or force a vehicle class when no vehicle was detected.
4. Write an explicit UTF-8 JSON image manifest from the returned values:

   ```json
   {"project_id":"<32 lowercase hex>","images":[{"path":"D:/authorized/00027.jpg","image_id":"<64 lowercase hex>","content_version":"<64 lowercase hex>","raw_width":3840,"raw_height":2160}]}
   ```

   The manifest has exactly those keys; 1–200 unique local files/IDs. Paths must
   be absolute (Windows canonical `\\?\` paths are supported). No references,
   labels or precomputed detections belong in it. Separate category file:

   ```json
   {"car":"<32 lowercase hex project category ID>","bus":"<another chosen ID>"}
   ```

5. Supply a model-source JSON containing at least `source`, `license_notice` and
   the local file's `sha256` (hex, case-insensitive). Preserve publisher/release,
   acquisition date and license URL when available. A locally recorded checksum
   is **not** an upstream-authenticated digest. Only load a trusted checkpoint;
   local Python/model execution is not sandboxed.

## Run with an explicitly authorized environment

Reuse an already authorized compatible environment; the example was exercised on
Python 3.12.13, torch 2.5.1+cu121, Ultralytics 8.4.57, Pillow 12.2.0 and
opencv-python 4.13.0.92, with **CPU** inference. No installation is performed or
implied by this guide. The interpreter flag verifies the executable already
running; it does not launch/reconfigure another environment. Example, replacing
every path with the actual authorized local resource:

```powershell
& 'D:/authorized/env/python.exe' -I -B annotation/examples/detect.py `
  --interpreter 'D:/authorized/env/python.exe' `
  --weights 'D:/authorized/models/trusted-detector.pt' `
  --model-source 'D:/authorized/models/SOURCE.json' `
  --images 'D:/authorized/project/images.json' `
  --categories 'D:/authorized/project/categories.json' `
  --output 'D:/authorized/project/new-run-1' `
  --device cpu --run-id 'intentional-run-1' `
  --imgsz 3840 --conf 0.05 --iou 0.7 --max-det 10000
```

Those explicit proof parameters are **not recommended accuracy settings**. The
small general detector missed many aerial vehicles and produced unrelated classes;
0.05 deliberately retains weak predictions for workflow inspection. `imgsz` is
the model's preprocessing size, never the source coordinate frame. Memory/cost and
quality should be evaluated separately. No assertion follows that all detections
are correct, that the sample is complete, or that two images represent a dataset.

The script creates its configured cache directories **before imports**, redirects
YOLO/MPL/torch/Hugging Face caches there, disables package autoinstall/offline
checks/Ultralytics sync, and refuses Python socket connections in this child.
This is defense in depth, **not an OS firewall or hostile-code sandbox**. Run via
an approved child environment (the launcher uses `New-AnnotaiEnvironment`) to
exclude unrelated inherited credentials and redirect HOME/TEMP as well; do not
modify global environment/PATH, drivers, official credentials or user settings.
The first import may print the creation of the owned Ultralytics settings file.

## Outputs and failure semantics

- `--output` must be a **new directory under an existing parent**. Atomic directory
  reservation refuses existing output, including empty directories. Existing
  outputs are never overwritten. An interrupted/failed reserved directory is
  retained for inspection; choose a fresh output location to retry generation.
  Multi-file generation is not an atomic transaction or crash-durable journal.
- `report.json` records model/source/script/manifest/mapping SHA256 identities,
  exact interpreter/Python/package versions, explicit prediction parameters,
  invocation/run ID, model class names, timestamps, durations, per-image original
  hashes/dimensions/tokens, processed/empty/unmapped/failed/not-started counts and
  per-image errors. `submission_performed:false`, `quality_verified:false`.
- `image-NNN.raw.json` contains **actual model** original-pixel `xyxy`, scores,
  class IDs/names and timing. It is evidence, **not** a FileBatch. Unknown names
  are recorded by raw detection index, not remapped to a convenient category.
- `image-NNN.batch-NNN.json` contains exactly
  `{submission_id,image_id,content_version,operations}`. Operations use raw
  `[x1,y1,x2-x1,y2-y1]`, explicit mapped category, originating score and model hash
  source label. No clamp/rounding/EXIF transformation or GUI-preview conversion.
  Source bytes are token-checked before inference and SHA256-checked afterwards.
  Core revalidates them again on actual submission.
- More than 200 mapped predictions produce **all** ordered chunks, each ≤200
  operations and ≤1 MiB. There is no silent first-200 selection. Chunks are
  separate core transactions: cross-chunk overlaps may yield different safe
  subsets than one hypothetical unbounded batch; retain every conflict.
- `max_det` is an explicit model-side cap, separate from core's 200-operation cap.
  Hitting it retains raw evidence but marks the image failed and emits no batch.
  Confidence/NMS settings and any model implementation limits still affect what
  the detector returns; these are not all possible pre-NMS proposals.
- Zero raw detections -> `processed_empty` and an explicit zero-operation batch.
  Unknown-only detections -> `unmapped`, **no empty-negative batch**. Mixed results
  -> `processed_unmapped` plus every mapped proposal and unresolved indices.
  Failure/unstarted is never an empty negative. Only submit batches listed for
  successfully processed records; never scan leftover files after an interruption.
- Exit **0** = all selected images processed without unknown classes; **1** = a
  recorded inference failure or unresolved mapping (inspect report, not just code);
  **2** = CLI/preflight refusal before inference/output creation. Duplicate JSON
  keys, NaN/Infinity, invalid geometry/scores/identities/parameters are refused.

Submission IDs deterministically cover run ID, weights/script/environment/config,
original manifest/mapping/source identities, image content and the **entire ordered
proposal**, plus chunk index. A fresh output directory with unchanged inputs and
same run ID produces the same semantic IDs; a deliberate new inference run uses a
new run ID. Preserve generated batch files for exact retry; do not regenerate or
edit an already-submitted ID's content.

## Submit, inspect, edit, rerun and export

1. Independently check the raw-to-batch accounting first:
   `& '<authorized-python>' -I -B tests/annotation/verify-detect.py '<run-directory>'`.
   The checker does not import the example converter; it checks literal arithmetic,
   raw dimensions, source hashes/tokens, mapped/unmapped counts and every chunk.
   It reconciles records against the **entire ordered image manifest**, rejects
   duplicate/unexpected/missing identities or changed metadata, checks raw image IDs
   and the batch origin's weights-hash source label, and recomputes every status
   count and overall status. Only an explicitly counted **unstarted suffix** with
   a structured run error and overall `failed` status may omit records. Explicit
   per-image failures with error records remain consistency-valid, not processed
   negatives. Its summary retains the selected denominator, all status counts and
   overall status even when consistency passes with failed/unstarted work.
   It verifies consistency, **not successful completion, accuracy or trusted model
   execution**. A self-consistent report is not independent authentication of its
   manifest or weights. Do not use Python's `-O`/`-OO`, which disable assertions.
2. For each listed batch, use
   `annotai_apply {mode:"file",project_id,path:"<selected batch path>"}`.
   Raw/report JSON must **not** be submitted. Capture actual `changed`, `issues`,
   `status`, `image_id`, `content_version`, `replayed` and submission ID. A batch
   with 18 proposals is not “18 accepted” if only 8 commit and 10 conflict.
3. Timeout is unknown outcome: query
   `annotai_query {kind:"submission",submission_id}`. Only if absent resend the
   unchanged semantics. Exact saved retry replays historical results; it is not
   current geometry. Refresh objects with the current source token and paginate.
4. Open the indexed image in the native box editor. Inspect raw-size metadata and
   full-frame/crop scale, select a saved prediction, move/resize/reclassify it and
   release once to save. Its stable ID remains; version increases and protection
   becomes true. A GUI/manual save, model suggestion and actual Human review are
   different claims. Harness-driven native pointer input is not physical-user proof.
5. Run actual inference again with a **new run ID/output directory**. This example
   emits conservative creates, not guessed object matching: overlapping proposals
   conflict, including over the edited Human box. A disjoint proposal may create a
   new object; do not pretend rerun is replace-all/idempotent matching. An explicit
   Agent update of the protected stable ID is refused `protected_object`. Never
   route model output through `--actor human`, clear protection, or use COCO import
   to evade ordinary Agent overlap guards.
6. Reopen, query objects/history/conflicts and compare the edited stable ID/version/
   category/bbox/protection. Export explicit selected IDs via
   `annotai_dataset {action:"export_coco",project_id,options:{image_ids:[...],destination:"<new directory>"}}`.
   No reference file is needed. Preserve `manifest.json` coverage/work evidence and
   `quality_verified:false`; failed/conflicted latest attempts may be flagged even
   while their current saved boxes are included. Compare original hashes again.

## Evidence level and remaining acceptance gate

The development proof used the authorized local official YOLO11n v8.3.0 asset
(5,613,764 bytes, local SHA256
`0ebbc80d4a7680d14987a577cd21342b65ecfd94632bd9a8da63ae6417644ee1`;
Ultralytics AGPL-3.0 / alternative commercial terms), original Songdo Vision v2
development JPGs `00027.jpg` and portrait `05282.jpg` (CC BY 4.0; attribution:
Robert Fonod, Haechan Cho, Hwasoo Yeo, Nikolas Geroliminis;
DOI `10.5281/zenodo.21728430`). No reference labels were retrieved/read. These
development samples/near-duplicates are excluded from independent evaluation.

Actual local CPU inference and isolated authenticated **native production
callbacks -> Agent core -> canvas Human edit -> rerun/protection -> reopen/native
COCO export** were exercised. The isolated peer is **not** the shipped backend
registry and **not** an LLM. Private shipped backend inspection found zero
connected integrations; no provider/model request was made and no official keys
were copied. Therefore **the full natural-language Agent acceptance remains
BLOCKED**, not passed: an explicitly authorized private model connection and real
session that selects/runs the script, calls the tools and receives image content
are still required. Independent non-LLM acceptance may proceed without relabeling
this gap. Keep large assets/results/captures in ignored `.runtime`, not Git.

Focused helper/error-CLI tests (stdlib only, no fake heavyweight integration):

```powershell
& '<authorized-python>' -I -B tests/annotation/detect_test.py
& '<authorized-python>' -I -B tests/annotation/verify_detect_test.py
```

Both test commands create their project-owned temporary parent if missing; no
unrelated runtime initialization is required. Authored tiny checker fixtures are
consistency regressions only, never evidence of model inference.
