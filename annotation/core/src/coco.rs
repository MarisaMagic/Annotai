//! Bounded COCO detection adapter. No source copying, implicit indexing or replace-all.
use crate::annotations::{self, Actor, Change, ChangeSet, ObjectRecord, Origin};
use crate::categories::{self, ExternalId};
use crate::geometry::BBox;
use crate::project::{self, error, invalid_payload, ProjectLocation};
use crate::protocol::ProtocolError;
use crate::store::{self, db_error};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

pub const MAX_COCO_BYTES: u64 = 16 * 1024 * 1024;
pub const MAX_IMAGES: usize = 200;
pub const MAX_BOXES_PER_IMAGE: usize = 200;
// COCO IDs are nonnegative integers exactly representable by the JS verifier.
const MAX_ID: u64 = 9_007_199_254_740_991;
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ImageBinding {
    pub external_id: u64,
    pub image_id: String,
    pub content_version: String,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CategoryBinding {
    pub external_id: u64,
    pub category_id: String,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ImportRequest {
    pub workspace_root: String,
    pub management_directory: Option<String>,
    pub path: String,
    pub image_root: String,
    pub source_namespace: String,
    pub submission_id: String,
    pub images: Vec<ImageBinding>,
    pub categories: Vec<CategoryBinding>,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ExportRequest {
    pub workspace_root: String,
    pub management_directory: Option<String>,
    pub path: String,
    pub image_root: String,
    pub source_namespace: String,
    pub image_ids: Vec<String>,
    pub destination: String,
}
#[derive(Debug, Deserialize, Serialize)]
pub struct ImageOutcome {
    pub external_id: u64,
    pub image_id: String,
    pub status: String,
    pub error: Option<String>,
    pub outcome: Option<annotations::ApplyReport>,
}
#[derive(Debug, Deserialize, Serialize)]
pub struct ImportReport {
    pub project_id: String,
    pub source_namespace: String,
    pub source_path: String,
    pub source_digest: String,
    pub image_root: String,
    pub imported: usize,
    pub skipped: usize,
    pub failed: usize,
    pub conflicts: usize,
    pub images: Vec<ImageOutcome>,
    pub unsupported: Vec<String>,
}
#[derive(Debug, Deserialize, Serialize)]
pub struct ExportReport {
    pub project_id: String,
    pub revision: u64,
    pub destination: String,
    pub selected: usize,
    pub exported: usize,
    pub failed: usize,
    pub unprocessed: usize,
    pub annotations: usize,
    pub quality_verified: bool,
}

#[derive(Debug, Deserialize, Serialize)]
struct Dataset {
    images: Vec<CocoImage>,
    categories: Vec<CocoCategory>,
    annotations: Vec<CocoAnnotation>,
    #[serde(flatten)]
    extra: HashMap<String, Value>,
}
#[derive(Debug, Deserialize, Serialize)]
struct CocoImage {
    id: u64,
    file_name: String,
    width: u32,
    height: u32,
    #[serde(flatten)]
    extra: HashMap<String, Value>,
}
#[derive(Debug, Deserialize, Serialize)]
struct CocoCategory {
    id: u64,
    name: String,
    #[serde(flatten)]
    extra: HashMap<String, Value>,
}
#[derive(Debug, Deserialize, Serialize)]
struct CocoAnnotation {
    id: u64,
    image_id: u64,
    category_id: u64,
    bbox: BBox,
    #[serde(flatten)]
    extra: HashMap<String, Value>,
}

fn invalid() -> ProtocolError {
    error(
        "invalid_coco",
        "COCO IDs, references, categories, paths or detection boxes are invalid.",
    )
}
fn limit() -> ProtocolError {
    error("coco_limit_exceeded","COCO limits: 16777216 bytes, 200 images per call, 200 boxes per image; select a subset explicitly.")
}
fn output_error() -> ProtocolError {
    error(
        "output_error",
        "Export could not complete; an owned .partial directory may remain for recovery.",
    )
}
fn location(root: &str, management: &Option<String>) -> ProjectLocation {
    ProjectLocation {
        workspace_root: root.into(),
        management_directory: management.clone(),
    }
}
fn absolute(root: &Path, p: &str) -> Result<PathBuf, ProtocolError> {
    if !project::valid_path(p) {
        return Err(invalid_payload());
    }
    let p = Path::new(p);
    project::resolve_path(&if p.is_absolute() {
        p.to_path_buf()
    } else {
        root.join(p)
    })
}
fn read_file(path: &Path) -> Result<Vec<u8>, ProtocolError> {
    let f = std::fs::File::open(path).map_err(|_| {
        error(
            "coco_unreadable",
            "COCO input must be a readable regular file.",
        )
    })?;
    let m = f.metadata().map_err(|_| invalid())?;
    if !m.is_file() {
        return Err(error(
            "coco_unreadable",
            "COCO input must be a readable regular file.",
        ));
    }
    if m.len() > MAX_COCO_BYTES {
        return Err(limit());
    }
    let mut bytes = Vec::new();
    f.take(MAX_COCO_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| invalid())?;
    if bytes.len() as u64 > MAX_COCO_BYTES {
        return Err(limit());
    }
    Ok(bytes)
}
fn child(root: &Path, name: &str) -> Result<PathBuf, ProtocolError> {
    if !project::valid_path(name) {
        return Err(invalid());
    }
    let input = Path::new(name);
    // Absolute paths are authorized only inside the explicitly selected image root.
    // Relative traversal/drive/UNC syntax is never silently normalized or flattened.
    if !input.is_absolute()
        && (name.contains('\\')
            || name.contains(':')
            || input
                .components()
                .any(|c| !matches!(c, Component::Normal(_) | Component::CurDir)))
    {
        return Err(invalid());
    }
    if input
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        return Err(invalid());
    }
    let p = project::resolve_path(&if input.is_absolute() {
        input.to_path_buf()
    } else {
        root.join(input)
    })?;
    if !p.starts_with(root) {
        return Err(invalid());
    }
    Ok(p)
}
fn same_path(a: &str, b: &str) -> bool {
    if cfg!(windows) {
        a.eq_ignore_ascii_case(b)
    } else {
        a == b
    }
}

fn validate(d: &Dataset, root: &Path) -> Result<Vec<String>, ProtocolError> {
    if d.images.len() > MAX_IMAGES {
        return Err(limit());
    }
    let mut images = HashMap::new();
    let mut paths = HashSet::new();
    let mut cats = HashSet::new();
    let mut names = HashSet::new();
    let mut ids = HashSet::new();
    let mut counts = HashMap::new();
    let mut unsupported = HashSet::new();
    for i in &d.images {
        if i.id > MAX_ID
            || images.insert(i.id, (i.width, i.height)).is_some()
            || i.width == 0
            || i.height == 0
        {
            return Err(invalid());
        }
        let p = project::path_text(&child(root, &i.file_name)?)?;
        let identity = if cfg!(windows) { p.to_lowercase() } else { p };
        if !paths.insert(identity) {
            return Err(invalid());
        }
    }
    for c in &d.categories {
        if c.id > MAX_ID
            || !cats.insert(c.id)
            || !categories::text(&c.name)
            || !names.insert(&c.name)
        {
            return Err(invalid());
        }
    }
    for a in &d.annotations {
        if a.id > MAX_ID || !ids.insert(a.id) || !cats.contains(&a.category_id) {
            return Err(invalid());
        }
        let (w, h) = images.get(&a.image_id).ok_or_else(invalid)?;
        a.bbox.validate(*w, *h).map_err(|_| invalid())?;
        let n = counts.entry(a.image_id).or_insert(0);
        *n += 1;
        if *n > MAX_BOXES_PER_IMAGE {
            return Err(limit());
        }
        for key in [
            "segmentation",
            "keypoints",
            "num_keypoints",
            "iscrowd",
            "ignore",
        ] {
            if a.extra.get(key).is_some_and(|v| match key {
                "iscrowd" | "ignore" | "num_keypoints" => v != &json!(0),
                _ => !v.is_null() && v != &json!([]),
            }) {
                unsupported.insert(key.to_owned());
            }
        }
    }
    let mut unsupported: Vec<_> = unsupported.into_iter().collect();
    unsupported.sort();
    Ok(unsupported)
}

/// Cannot be constructed or selected by JSON or by ordinary annotation callers.
pub(crate) struct ImportIntent {
    namespace: String,
    keys: Vec<String>,
}
impl ImportIntent {
    fn declared(&self, o: &ObjectRecord) -> bool {
        o.origin
            .external
            .as_ref()
            .is_some_and(|e| e.namespace == self.namespace)
    }
    fn trusted(c: &rusqlite::Connection, o: &ObjectRecord) -> Result<bool, ProtocolError> {
        let semantics:Option<String>=c.query_row("SELECT s.semantics_json FROM annotation_history h JOIN annotation_history_links l ON l.revision=h.revision AND l.ordinal=h.ordinal JOIN annotation_submissions s ON s.submission_id=l.submission_id WHERE h.object_id=?1 AND h.before_json IS NULL AND h.actor='import' ORDER BY h.revision,h.ordinal LIMIT 1",[&o.object_id],|r|r.get(0)).optional().map_err(db_error)?;
        let Some(semantics) = semantics else {
            return Ok(false);
        };
        let v: Value = serde_json::from_str(&semantics)
            .map_err(|_| error("invalid_project", "Import provenance is malformed."))?;
        Ok(v["kind"] == "coco_import"
            && o.origin
                .external
                .as_ref()
                .is_some_and(|e| v["namespace"] == e.namespace))
    }
    pub(crate) fn check_update(
        &self,
        c: &rusqlite::Connection,
        index: usize,
        o: &ObjectRecord,
    ) -> Result<(), ProtocolError> {
        if !self.declared(o)
            || o.origin.external.as_ref().map(|e| e.id.as_str())
                != self.keys.get(index).map(String::as_str)
            || !Self::trusted(c, o)?
        {
            return Err(error(
                "external_id_conflict",
                "Import binding lacks trusted immutable provenance.",
            ));
        }
        Ok(())
    }
    pub(crate) fn allows_existing(
        &self,
        c: &rusqlite::Connection,
        r: &ChangeSet,
        b: BBox,
        exclude: Option<&str>,
    ) -> Result<bool, ProtocolError> {
        let overlaps = |o: &ObjectRecord| {
            exclude != Some(o.object_id.as_str())
                && o.bbox.0 < b.0 + b.2
                && b.0 < o.bbox.0 + o.bbox.2
                && o.bbox.1 < b.1 + b.3
                && b.1 < o.bbox.1 + o.bbox.3
        };
        let mut q = c
            .prepare(&format!(
                "{} WHERE o.image_id=?1 AND o.content_version=?2",
                annotations::OBJECT_SELECT
            ))
            .map_err(db_error)?;
        for row in q
            .query_map(
                params![r.image_id, r.content_version],
                annotations::object_row,
            )
            .map_err(db_error)?
        {
            let o = row.map_err(db_error)?;
            if overlaps(&o) && (o.protected || !self.declared(&o) || !Self::trusted(c, &o)?) {
                return Ok(false);
            }
        }
        // Deleted identities never get a geometric import exemption, regardless of actor.
        let mut q=c.prepare("SELECT snapshot_json FROM annotation_tombstones WHERE image_id=?1 AND content_version=?2").map_err(db_error)?;
        for row in q
            .query_map(params![r.image_id, r.content_version], |r| {
                r.get::<_, String>(0)
            })
            .map_err(db_error)?
        {
            let o: ObjectRecord =
                serde_json::from_str(&row.map_err(db_error)?).map_err(|_| invalid())?;
            if overlaps(&o) {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

fn child_submission(submission: &str, namespace: &str, image: u64) -> String {
    format!(
        "coco:{}",
        crate::images::digest(&[
            submission.as_bytes(),
            namespace.as_bytes(),
            &image.to_le_bytes()
        ])
    )
}

fn check_saved_bindings(
    store: &store::Store,
    namespace: &str,
    request: &ImportRequest,
    dataset: &Dataset,
) -> Result<(), ProtocolError> {
    // Called again under EACH writer reservation: concurrent imports must not
    // bind one source ID differently between global preflight and image commit.
    let mut q = store
        .connection
        .prepare("SELECT semantics_json FROM annotation_submissions WHERE actor='import'")
        .map_err(db_error)?;
    for row in q
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(db_error)?
    {
        let v: Value = serde_json::from_str(&row.map_err(db_error)?).map_err(|_| invalid())?;
        if v["kind"] != "coco_import" || v["namespace"] != namespace {
            continue;
        }
        let old: Vec<CategoryBinding> =
            serde_json::from_value(v["category_bindings"].clone()).map_err(|_| invalid())?;
        for b in old {
            if request.categories.iter().any(|n| {
                (n.external_id == b.external_id && n.category_id != b.category_id)
                    || (n.category_id == b.category_id && n.external_id != b.external_id)
            }) {
                return Err(error(
                    "category_conflict",
                    "Source external category binding is immutable.",
                ));
            }
        }
        for b in &request.images {
            if (v["image"]["id"] == b.external_id && v["image_id"] != b.image_id)
                || (v["image_id"] == b.image_id && v["image"]["id"] != b.external_id)
            {
                return Err(error(
                    "external_id_conflict",
                    "Source external image binding is immutable.",
                ));
            }
        }
        let old: Vec<CocoAnnotation> =
            serde_json::from_value(v["annotations"].clone()).map_err(|_| invalid())?;
        for a in old {
            if dataset
                .annotations
                .iter()
                .any(|n| n.id == a.id && n.image_id != a.image_id)
            {
                return Err(error(
                    "external_id_conflict",
                    "Source external object cannot move to a different image.",
                ));
            }
        }
    }
    Ok(())
}

pub fn import(
    request: ImportRequest,
    project_id: Option<&str>,
) -> Result<ImportReport, ProtocolError> {
    if request.images.len() > MAX_IMAGES {
        return Err(limit());
    }
    if !categories::text(&request.source_namespace)
        || !categories::text(&request.submission_id)
        || request.images.iter().any(|b| {
            !categories::text(&b.image_id)
                || b.content_version.len() != 64
                || !b.content_version.bytes().all(|c| c.is_ascii_hexdigit())
        })
        || request
            .categories
            .iter()
            .any(|b| !categories::text(&b.category_id))
    {
        return Err(invalid_payload());
    }
    let loc = location(&request.workspace_root, &request.management_directory);
    let initial = store::open(&loc, project_id, false)?;
    store::require_id(project_id)?;
    store::require_v3(&initial)?;
    let root = Path::new(&initial.info.workspace_root);
    let path = absolute(root, &request.path)?;
    let image_root = absolute(root, &request.image_root)?;
    if !image_root.is_dir() {
        return Err(invalid_payload());
    }
    let bytes = read_file(&path)?;
    let d: Dataset = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
    let unsupported = validate(&d, &image_root)?;
    let namespace = format!(
        "coco:{}",
        crate::images::digest(&[
            b"coco-source-v1",
            request.source_namespace.as_bytes(),
            project::path_text(&path)?.as_bytes(),
            project::path_text(&image_root)?.as_bytes()
        ])
    );
    let image_map: HashMap<_, _> = request.images.iter().map(|i| (i.external_id, i)).collect();
    let category_map: HashMap<_, _> = request
        .categories
        .iter()
        .map(|c| (c.external_id, c))
        .collect();
    if image_map.len() != request.images.len()
        || image_map.len() != d.images.len()
        || category_map.len() != request.categories.len()
        || category_map.len() != d.categories.len()
    {
        return Err(invalid());
    }
    let mut selected = HashSet::new();
    let mut category_ids = HashSet::new();
    // Durable historical replay must not depend on current taxonomy state.
    // Exact semantics are still checked per child before any source/write work.
    let mut all_saved = !d.images.is_empty();
    for image in &d.images {
        let child_id = child_submission(&request.submission_id, &namespace, image.id);
        all_saved &= initial
            .connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM annotation_submissions WHERE submission_id=?1)",
                [child_id],
                |r| r.get::<_, bool>(0),
            )
            .map_err(db_error)?;
    }
    for c in &d.categories {
        let binding = category_map.get(&c.id).ok_or_else(invalid)?;
        if !category_ids.insert(&binding.category_id) {
            return Err(invalid());
        }
        let exists: bool = initial
            .connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM categories WHERE category_id=?1 AND name=?2)",
                params![binding.category_id, c.name],
                |r| r.get(0),
            )
            .map_err(db_error)?;
        if !exists && !all_saved {
            return Err(invalid());
        }
    }
    for i in &d.images {
        let b = image_map.get(&i.id).ok_or_else(invalid)?;
        if !selected.insert(&b.image_id) {
            return Err(invalid());
        }
        let stored:Option<String>=initial.connection.query_row("SELECT s.source_path FROM images i JOIN sources s ON i.source_id=s.source_id WHERE i.image_id=?1",[&b.image_id],|r|r.get(0)).optional().map_err(db_error)?;
        let expected = project::path_text(&child(&image_root, &i.file_name)?)?;
        if !stored.is_some_and(|s| same_path(&s, &expected)) {
            return Err(invalid());
        }
    }
    check_saved_bindings(&initial, &namespace, &request, &d)?;
    let project = initial.info.project_id.clone();
    drop(initial);
    let digest = crate::images::digest(&[b"coco-bytes-v1", &bytes]);
    let mut report = ImportReport {
        project_id: project,
        source_namespace: request.source_namespace.clone(),
        source_path: project::path_text(&path)?,
        source_digest: digest.clone(),
        image_root: project::path_text(&image_root)?,
        imported: 0,
        skipped: 0,
        failed: 0,
        conflicts: 0,
        images: Vec::new(),
        unsupported,
    };
    for image in &d.images {
        let b = image_map[&image.id];
        let submission_id = child_submission(&request.submission_id, &namespace, image.id);
        let attempt = (|| {
            let s = store::open(&loc, project_id, true)?;
            store::require_v3(&s)?;
            let input: Vec<_> = d
                .annotations
                .iter()
                .filter(|a| a.image_id == image.id)
                .collect();
            let context = json!({"kind":"coco_import","project_id":s.info.project_id,"actor":"import","namespace":namespace,"source_namespace":request.source_namespace,"source_path":report.source_path,"source_digest":digest,"image_root":report.image_root,"dataset_metadata":d.extra,"image":image,"content_version":b.content_version,"image_id":b.image_id,"category_bindings":request.categories,"categories":d.categories,"annotations":input,"unsupported":report.unsupported});
            let semantics = serde_json::to_string(&context).map_err(|_| invalid())?;
            if let Some(replay) = crate::history::replay(&s, &submission_id, &semantics)? {
                return Ok(replay);
            }
            check_saved_bindings(&s, &namespace, &request, &d)?;
            for c in &d.categories {
                let exists: bool = s
                    .connection
                    .query_row(
                        "SELECT EXISTS(SELECT 1 FROM categories WHERE category_id=?1 AND name=?2)",
                        params![category_map[&c.id].category_id, c.name],
                        |r| r.get(0),
                    )
                    .map_err(db_error)?;
                if !exists {
                    return Err(error(
                        "category_conflict",
                        "Category changed after COCO preflight.",
                    ));
                }
            }
            let dims: (Option<u32>, Option<u32>) = s
                .connection
                .query_row(
                    "SELECT raw_width,raw_height FROM images WHERE image_id=?1",
                    [&b.image_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .map_err(db_error)?;
            if dims != (Some(image.width), Some(image.height)) {
                return Err(error(
                    "image_dimensions_mismatch",
                    "COCO dimensions do not match the indexed original image.",
                ));
            }
            let mut operations = Vec::new();
            let mut keys = Vec::new();
            for a in input {
                let key = a.id.to_string();
                let existing:Option<(String,u64)>=s.connection.query_row("SELECT object_id,version FROM objects WHERE image_id=?1 AND content_version=?2 AND external_namespace=?3 AND external_id=?4",params![b.image_id,b.content_version,namespace,key],|r|Ok((r.get(0)?,r.get::<_,i64>(1)? as u64))).optional().map_err(db_error)?;
                operations.push(if let Some((object_id, expected_version)) = existing {
                    Change::Update {
                        object_id,
                        expected_version,
                        category_id: category_map[&a.category_id].category_id.clone(),
                        bbox: a.bbox,
                    }
                } else {
                    Change::Create {
                        category_id: category_map[&a.category_id].category_id.clone(),
                        bbox: a.bbox,
                        origin: Some(Origin {
                            external: Some(ExternalId {
                                namespace: namespace.clone(),
                                id: key.clone(),
                            }),
                            source_label: Some("COCO detection import".into()),
                            model_score: None,
                        }),
                    }
                });
                keys.push(key);
            }
            let intent = ImportIntent {
                namespace: namespace.clone(),
                keys,
            };
            let changes = ChangeSet {
                workspace_root: request.workspace_root.clone(),
                management_directory: request.management_directory.clone(),
                submission_id: submission_id.clone(),
                image_id: b.image_id.clone(),
                content_version: b.content_version.clone(),
                operations,
            };
            annotations::submit_in_store(changes, s, Actor::Import, semantics, Some(&intent))
        })();
        match attempt {
            Ok(outcome) => {
                let conflict = !outcome.issues.is_empty();
                if conflict {
                    report.conflicts += 1
                } else if outcome.replayed {
                    report.skipped += 1
                } else {
                    report.imported += 1
                }
                let status = if conflict {
                    "conflict"
                } else if outcome.replayed {
                    "replayed"
                } else if d.annotations.iter().any(|a| a.image_id == image.id) {
                    "processed"
                } else {
                    "processed_empty"
                };
                report.images.push(ImageOutcome {
                    external_id: image.id,
                    image_id: b.image_id.clone(),
                    status: status.into(),
                    error: None,
                    outcome: Some(outcome),
                });
            }
            Err(e) => {
                report.failed += 1;
                report.images.push(ImageOutcome {
                    external_id: image.id,
                    image_id: b.image_id.clone(),
                    status: "failed".into(),
                    error: Some(e.code),
                    outcome: None,
                });
            }
        }
    }
    Ok(report)
}

pub fn export(
    request: ExportRequest,
    project_id: Option<&str>,
) -> Result<ExportReport, ProtocolError> {
    if request.image_ids.len() > MAX_IMAGES
        || !categories::text(&request.source_namespace)
        || request.image_ids.iter().collect::<HashSet<_>>().len() != request.image_ids.len()
    {
        return Err(invalid_payload());
    }
    let loc = location(&request.workspace_root, &request.management_directory);
    let s = store::open(&loc, project_id, false)?;
    store::require_id(project_id)?;
    store::require_v3(&s)?;
    let root = Path::new(&s.info.workspace_root);
    let source_path = absolute(root, &request.path)?;
    let image_root = absolute(root, &request.image_root)?;
    let destination = absolute(root, &request.destination)?;
    if std::fs::symlink_metadata(&destination).is_ok() {
        return Err(error(
            "output_exists",
            "Export destination already exists; choose a new directory.",
        ));
    }
    let parent = destination
        .parent()
        .filter(|p| p.is_dir())
        .ok_or_else(invalid_payload)?;
    let namespace = format!(
        "coco:{}",
        crate::images::digest(&[
            b"coco-source-v1",
            request.source_namespace.as_bytes(),
            project::path_text(&source_path)?.as_bytes(),
            project::path_text(&image_root)?.as_bytes()
        ])
    );
    let mut out_images = Vec::new();
    let mut out_annotations = Vec::new();
    let mut out_categories = std::collections::BTreeMap::new();
    let mut entries = Vec::new();
    let mut checks = Vec::new();
    for id in &request.image_ids {
        let row:Option<(String,Option<String>,String)>=s.connection.query_row("SELECT s.source_path,s.fingerprint,i.status FROM images i JOIN sources s ON i.source_id=s.source_id WHERE i.image_id=?1",[id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional().map_err(db_error)?;
        let Some((path, token, status)) = row else {
            return Err(error("image_not_found", "Selected image does not exist."));
        };
        let mut q=s.connection.prepare("SELECT semantics_json,outcome_json FROM annotation_submissions WHERE image_id=?1 AND content_version=?2 AND actor='import' ORDER BY rowid DESC").map_err(db_error)?;
        let mut found = None;
        for row in q
            .query_map(params![id, token], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })
            .map_err(db_error)?
        {
            let (sem, out) = row.map_err(db_error)?;
            let v: Value = serde_json::from_str(&sem).map_err(|_| invalid())?;
            if v["kind"] == "coco_import" && v["namespace"] == namespace {
                found = Some((
                    v,
                    serde_json::from_str::<annotations::ApplyReport>(&out)
                        .map_err(|_| invalid())?,
                ));
                break;
            }
        }
        let mut entry = json!({"image_id":id,"source_path":path,"content_version":token,"status":"unprocessed","reason":null});
        if let Some((v, outcome)) = found {
            entry["external_id"] = v["image"]["id"].clone();
            entry["source_digest"] = v["source_digest"].clone();
            entry["unsupported"] = v["unsupported"].clone();
            if !outcome.issues.is_empty() {
                entry["status"] = json!("failed");
                entry["reason"] = json!("import_conflicts");
            } else if status != "ready" {
                entry["status"] = json!("failed");
                entry["reason"] = json!("image_unavailable");
            } else {
                let mut objects = Vec::new();
                let mut q = s
                    .connection
                    .prepare(&format!(
                        "{} WHERE o.image_id=?1 AND o.content_version=?2 ORDER BY o.object_id",
                        annotations::OBJECT_SELECT
                    ))
                    .map_err(db_error)?;
                for o in q
                    .query_map(params![id, token], annotations::object_row)
                    .map_err(db_error)?
                {
                    objects.push(o.map_err(db_error)?)
                }
                let bindings: Vec<CategoryBinding> =
                    serde_json::from_value(v["category_bindings"].clone())
                        .map_err(|_| invalid())?;
                let cat_map: HashMap<_, _> = bindings
                    .iter()
                    .map(|b| (&b.category_id, b.external_id))
                    .collect();
                // Do not omit unrelated objects and accidentally publish a negative/partial label.
                let mut unmapped = false;
                for o in &objects {
                    unmapped |= o
                        .origin
                        .external
                        .as_ref()
                        .is_none_or(|e| e.namespace != namespace)
                        || !cat_map.contains_key(&o.category_id)
                        || !ImportIntent::trusted(&s.connection, o)?;
                }
                if unmapped {
                    entry["status"] = json!("failed");
                    entry["reason"] = json!("unmapped_object");
                } else {
                    let index = out_images.len();
                    out_images.push(json!({"id":v["image"]["id"],"file_name":path,"width":v["image"]["width"],"height":v["image"]["height"]}));
                    for b in &bindings {
                        let name: String = s
                            .connection
                            .query_row(
                                "SELECT name FROM categories WHERE category_id=?1",
                                [&b.category_id],
                                |r| r.get(0),
                            )
                            .map_err(db_error)?;
                        if let Some(old) = out_categories.insert(b.external_id, name.clone()) {
                            if old != name {
                                return Err(error(
                                    "category_conflict",
                                    "External category mapping is inconsistent.",
                                ));
                            }
                        }
                    }
                    let empty = objects.is_empty();
                    let start = out_annotations.len();
                    objects.sort_by_key(|o| {
                        o.origin
                            .external
                            .as_ref()
                            .unwrap()
                            .id
                            .parse::<u64>()
                            .unwrap_or(MAX_ID)
                    });
                    for o in objects {
                        let external = o.origin.external.unwrap();
                        let external_id = external.id.parse::<u64>().map_err(|_| invalid())?;
                        out_annotations.push(json!({"id":external_id,"image_id":v["image"]["id"],"category_id":cat_map[&o.category_id],"bbox":o.bbox,"area":o.bbox.2*o.bbox.3,"iscrowd":0}));
                    }
                    entry["status"] = json!(if empty {
                        "processed_empty"
                    } else {
                        "processed"
                    });
                    checks.push((
                        entries.len(),
                        index,
                        start,
                        out_annotations.len(),
                        path.clone(),
                        token.clone(),
                    ));
                }
            }
        }
        // Every selected image, even unprocessed, must respect decode/orientation readiness.
        if entry["status"] == "unprocessed" {
            if status != "ready" {
                entry["status"] = json!("failed");
                entry["reason"] = json!("image_unavailable");
            } else {
                checks.push((entries.len(), usize::MAX, 0, 0, path.clone(), token.clone()));
            }
        }
        entries.push(entry);
    }
    let revision = s.info.revision;
    let project_id = s.info.project_id.clone();
    let stage_id = store::new_id(&s.connection)?;
    drop(s.connection);
    let mut bad_images = HashSet::new();
    let mut bad_annotations = HashSet::new();
    for (entry, index, start, end, path, token) in checks {
        let reason = match crate::images::source_bytes(Path::new(&path)) {
            Err(r) => Some(r),
            Ok(bytes) => {
                if token.as_deref()
                    != Some(crate::images::digest(&[b"content-v1", &bytes]).as_str())
                {
                    Some("source_changed")
                } else {
                    None
                }
            }
        };
        if let Some(reason) = reason {
            entries[entry]["status"] = json!("failed");
            entries[entry]["reason"] = json!(reason);
            bad_images.insert(index);
            bad_annotations.extend(start..end);
        }
    }
    out_images = out_images
        .into_iter()
        .enumerate()
        .filter_map(|(i, v)| (!bad_images.contains(&i)).then_some(v))
        .collect();
    out_annotations = out_annotations
        .into_iter()
        .enumerate()
        .filter_map(|(i, v)| (!bad_annotations.contains(&i)).then_some(v))
        .collect();
    let failed = entries.iter().filter(|e| e["status"] == "failed").count();
    let unprocessed = entries
        .iter()
        .filter(|e| e["status"] == "unprocessed")
        .count();
    let report = ExportReport {
        project_id: project_id.clone(),
        revision,
        destination: project::path_text(&destination)?,
        selected: entries.len(),
        exported: out_images.len(),
        failed,
        unprocessed,
        annotations: out_annotations.len(),
        quality_verified: false,
    };
    let categories: Vec<_> = out_categories
        .into_iter()
        .map(|(id, name)| json!({"id":id,"name":name}))
        .collect();
    let data = json!({"images":out_images,"categories":categories,"annotations":out_annotations});
    let manifest = json!({"format":"annotai-coco-detection-v1","project_id":project_id,"revision":revision,"source_namespace":request.source_namespace,"source_path":project::path_text(&source_path)?,"image_root":project::path_text(&image_root)?,"selected":entries.len(),"exported":report.exported,"failed":failed,"unprocessed":unprocessed,"processed_empty":entries.iter().filter(|e|e["status"]=="processed_empty").count(),"quality_verified":false,"image_layout":"absolute canonical source paths; no images copied; original files remain external and may change","images":entries,"unsupported_semantics":["segmentation","keypoints","crowd","ignore"]});
    let stage = parent.join(format!(".annotai-coco-{stage_id}.partial"));
    std::fs::create_dir(&stage).map_err(|_| output_error())?;
    for (name, value) in [("annotations.json", data), ("manifest.json", manifest)] {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(stage.join(name))
            .map_err(|_| output_error())?;
        let bytes = serde_json::to_vec_pretty(&value).map_err(|_| output_error())?;
        f.write_all(&bytes)
            .and_then(|_| f.sync_all())
            .map_err(|_| output_error())?;
    }
    // Windows rename refuses an existing destination (including an empty dir).
    // Non-Windows rename may replace empty directories: do not offer a weaker guarantee.
    #[cfg(not(windows))]
    {
        return Err(error("atomic_finalize_unavailable","No-clobber directory finalization is only implemented on Windows; staged .partial output retained."));
    }
    #[cfg(windows)]
    {
        std::fs::rename(&stage, &destination).map_err(|_| {
            if destination.exists() {
                error(
                    "output_exists",
                    "Export destination already exists; partial output retained.",
                )
            } else {
                output_error()
            }
        })?;
        Ok(report)
    }
}
