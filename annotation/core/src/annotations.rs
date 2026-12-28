use crate::categories::{self, ExternalId};
use crate::geometry::BBox;
use crate::project::{error, invalid_payload, ProjectLocation};
use crate::protocol::ProtocolError;
use crate::store::{self, db_error};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;

pub const MAX_OPERATIONS: usize = 200;
/// Supplied by the trusted caller, never deserialized from model input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Actor {
    Human,
    Agent,
    Import,
}
impl Actor {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Human => "human",
            Self::Agent => "agent",
            Self::Import => "import",
        }
    }
}
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Origin {
    pub external: Option<ExternalId>,
    pub source_label: Option<String>,
    pub model_score: Option<f64>,
}
impl Origin {
    fn valid(&self) -> bool {
        self.external.as_ref().is_none_or(ExternalId::valid)
            && self
                .source_label
                .as_ref()
                .is_none_or(|s| categories::text(s))
            && self
                .model_score
                .is_none_or(|s| s.is_finite() && (0.0..=1.0).contains(&s))
    }
}
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct ObjectRecord {
    pub object_id: String,
    pub image_id: String,
    pub content_version: String,
    pub category_id: String,
    pub version: u64,
    pub geometry_type: String,
    pub bbox: BBox,
    pub protected: bool,
    pub origin: Origin,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Change {
    Create {
        category_id: String,
        bbox: BBox,
        origin: Option<Origin>,
    },
    Update {
        object_id: String,
        expected_version: u64,
        category_id: String,
        bbox: BBox,
    },
    Delete {
        object_id: String,
        expected_version: u64,
    },
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeSet {
    pub workspace_root: String,
    pub management_directory: Option<String>,
    pub submission_id: String,
    pub image_id: String,
    pub content_version: String,
    pub operations: Vec<Change>,
}
#[derive(Debug, Deserialize, Serialize)]
pub struct ObjectChange {
    pub object_id: String,
    pub version: u64,
    pub deleted: bool,
}
#[derive(Debug, Deserialize, Serialize)]
pub struct ApplyIssue {
    pub operation_index: usize,
    pub code: String,
}
#[derive(Debug, Deserialize, Serialize)]
pub struct ApplyReport {
    #[serde(default)]
    pub committed_at_utc: Option<String>,
    pub project_id: String,
    pub revision: u64,
    pub current_revision: u64,
    pub submission_id: String,
    pub replayed: bool,
    pub status: String,
    pub changed: Vec<ObjectChange>,
    pub issues: Vec<ApplyIssue>,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ListRequest {
    pub workspace_root: String,
    pub management_directory: Option<String>,
    pub image_id: String,
    pub content_version: String,
    pub cursor: Option<String>,
    pub limit: Option<u32>,
}
#[derive(Debug, Deserialize, Serialize)]
pub struct ObjectPage {
    pub project_id: String,
    pub revision: u64,
    pub image_id: String,
    pub content_version: String,
    pub objects: Vec<ObjectRecord>,
    pub next_cursor: Option<String>,
}

pub(crate) struct Source {
    pub(crate) path: String,
    pub(crate) fingerprint: String,
    pub(crate) width: u32,
    pub(crate) height: u32,
}
type SourceRow = (String, Option<String>, String, Option<u32>, Option<u32>);
pub(crate) fn source(
    store: &store::Store,
    image_id: &str,
    token: &str,
) -> Result<Source, ProtocolError> {
    if !categories::text(image_id)
        || token.len() != 64
        || !token.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(invalid_payload());
    }
    let row: Option<SourceRow> = store.connection.query_row("SELECT s.source_path,s.fingerprint,i.status,i.raw_width,i.raw_height FROM images i JOIN sources s ON s.source_id=i.source_id WHERE i.image_id=?1",[image_id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?))).optional().map_err(db_error)?;
    let (path, fingerprint, status, w, h) =
        row.ok_or_else(|| error("image_not_found", "Image does not exist."))?;
    if fingerprint.as_deref() != Some(token) {
        return Err(error(
            "source_version_conflict",
            "Image content version does not match the indexed source.",
        ));
    }
    if status != "ready" || w.is_none() || h.is_none() {
        return Err(error(
            "image_unavailable",
            "Image is not ready for raw-coordinate annotation.",
        ));
    }
    Ok(Source {
        path,
        fingerprint: token.into(),
        width: w.unwrap(),
        height: h.unwrap(),
    })
}
pub(crate) fn check_source(source: &Source) -> Result<(), ProtocolError> {
    let bytes = crate::images::source_bytes(Path::new(&source.path)).map_err(|_| {
        error(
            "image_unavailable",
            "Image source is missing or unreadable.",
        )
    })?;
    if crate::images::digest(&[b"content-v1", &bytes]) != source.fingerprint {
        return Err(error(
            "source_changed",
            "Image bytes changed; explicitly reindex before annotation.",
        ));
    }
    Ok(())
}
pub(crate) fn object_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<ObjectRecord> {
    let origin: String = r.get(7)?;
    let origin = serde_json::from_str(&origin).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(7, rusqlite::types::Type::Text, Box::new(e))
    })?;
    Ok(ObjectRecord {
        object_id: r.get(0)?,
        image_id: r.get(1)?,
        content_version: r.get(2)?,
        category_id: r.get(3)?,
        version: r.get::<_, i64>(4)? as u64,
        geometry_type: r.get(5)?,
        protected: r.get(6)?,
        origin,
        bbox: BBox(r.get(8)?, r.get(9)?, r.get(10)?, r.get(11)?),
    })
}
pub(crate) const OBJECT_SELECT: &str = "SELECT o.object_id,o.image_id,o.content_version,o.category_id,o.version,o.geometry_type,o.protected,o.origin_json,b.x,b.y,b.width,b.height FROM objects o JOIN box_geometries b ON b.object_id=o.object_id";
pub(crate) fn load(
    c: &rusqlite::Connection,
    id: &str,
) -> Result<Option<ObjectRecord>, ProtocolError> {
    c.query_row(
        &format!("{OBJECT_SELECT} WHERE o.object_id=?1"),
        [id],
        object_row,
    )
    .optional()
    .map_err(db_error)
}

pub fn list(request: ListRequest, project_id: Option<&str>) -> Result<ObjectPage, ProtocolError> {
    let limit = categories::page_limit(request.limit)?;
    let store = store::open(
        &ProjectLocation {
            workspace_root: request.workspace_root,
            management_directory: request.management_directory,
        },
        project_id,
        false,
    )?;
    store::require_id(project_id)?;
    store::require_v2(&store)?;
    let source = source(&store, &request.image_id, &request.content_version)?;
    let prefix = format!(
        "objects-v1:{}:{}:{}:",
        store.info.project_id, request.image_id, request.content_version
    );
    let after = categories::after(request.cursor.as_deref(), &prefix)?;
    if !after.is_empty() && !store.connection.query_row("SELECT EXISTS(SELECT 1 FROM objects WHERE object_id=?1 AND image_id=?2 AND content_version=?3)",params![after,request.image_id,request.content_version],|r|r.get::<_,bool>(0)).map_err(db_error)? { return Err(invalid_payload()); }
    let mut q = store.connection.prepare(&format!("{OBJECT_SELECT} WHERE o.image_id=?1 AND o.content_version=?2 AND o.object_id>?3 ORDER BY o.object_id LIMIT ?4")).map_err(db_error)?;
    let mut objects = q
        .query_map(
            params![request.image_id, request.content_version, after, limit + 1],
            object_row,
        )
        .map_err(db_error)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_error)?;
    let more = objects.len() > limit as usize;
    objects.truncate(limit as usize);
    let next_cursor = if more {
        objects.last().map(|o| format!("{prefix}{}", o.object_id))
    } else {
        None
    };
    drop(q);
    let page = ObjectPage {
        project_id: store.info.project_id,
        revision: store.info.revision,
        image_id: request.image_id,
        content_version: request.content_version,
        objects,
        next_cursor,
    };
    drop(store.connection); // No reader lock while hashing source bytes.
    check_source(&source)?;
    Ok(page)
}

pub(crate) struct Planned {
    pub before: Option<ObjectRecord>,
    pub after: Option<ObjectRecord>,
}
fn plan(
    store: &store::Store,
    request: &ChangeSet,
    source: &Source,
    actor: Actor,
    import: Option<&crate::coco::ImportIntent>,
) -> Result<(Vec<Planned>, Vec<ApplyIssue>, bool), ProtocolError> {
    let mut planned = Vec::new();
    let mut issues = Vec::new();
    let mut seen = HashSet::new();
    let mut mappings = HashSet::new();
    let mut conflict = false;
    let overlaps =
        |a: BBox, b: BBox| a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3;
    for (i, op) in request.operations.iter().enumerate() {
        let result = (|| -> Result<Option<Planned>, ProtocolError> {
            let id = match op {
                Change::Update { object_id, .. } | Change::Delete { object_id, .. } => {
                    Some(object_id)
                }
                _ => None,
            };
            if let Some(id) = id {
                if request.operations.iter().filter(|other|matches!(other,Change::Update{object_id,..}|Change::Delete{object_id,..} if object_id==id)).count()>1 {return Err(error("duplicate_object_operation","Competing operations require separate resolution."));}
            }
            if let Change::Create { origin, .. } = op {
                if let Some(e) = origin.as_ref().and_then(|o| o.external.as_ref()) {
                    if request.operations.iter().filter(|other|matches!(other,Change::Create{origin:Some(o),..} if o.external.as_ref()==Some(e))).count()>1 {return Err(error("external_id_conflict","Competing external identity proposals require resolution."));}
                }
            }
            let (category, bbox) = match op {
                Change::Create {
                    category_id, bbox, ..
                }
                | Change::Update {
                    category_id, bbox, ..
                } => (Some(category_id), Some(bbox)),
                _ => (None, None),
            };
            if let Some(b) = bbox {
                b.validate(source.width, source.height)?;
            }
            if let Some(category) = category {
                if !store
                    .connection
                    .query_row(
                        "SELECT EXISTS(SELECT 1 FROM categories WHERE category_id=?1)",
                        [category],
                        |r| r.get::<_, bool>(0),
                    )
                    .map_err(db_error)?
                {
                    return Err(error(
                        "category_not_found",
                        "Category does not exist in this project.",
                    ));
                }
            }
            match op {
                Change::Create {
                    category_id,
                    bbox,
                    origin,
                } => {
                    let origin = origin.clone().unwrap_or(Origin {
                        external: None,
                        source_label: None,
                        model_score: None,
                    });
                    if !origin.valid() {
                        return Err(invalid_payload());
                    }
                    if let Some(e) = &origin.external {
                        if !mappings.insert((e.namespace.clone(),e.id.clone())) || store.connection.query_row("SELECT EXISTS(SELECT 1 FROM objects WHERE image_id=?1 AND content_version=?2 AND external_namespace=?3 AND external_id=?4)",params![request.image_id,request.content_version,e.namespace,e.id],|r|r.get::<_,bool>(0)).map_err(db_error)? { return Err(error("external_id_conflict","External object mapping already exists.")); }
                    }
                    if let Some(e) = &origin.external {
                        if store.connection.query_row("SELECT EXISTS(SELECT 1 FROM annotation_tombstones WHERE image_id=?1 AND content_version=?2 AND external_namespace=?3 AND external_id=?4)",params![request.image_id,request.content_version,e.namespace,e.id],|r|r.get::<_,bool>(0)).map_err(db_error)? { return Err(error("tombstone_conflict","Deleted external identity cannot be recreated.")); }
                    }
                    if actor != Actor::Human && ambiguous_for(store, request, import, *bbox, None)?
                    {
                        return Err(error(
                            "ambiguous_identity",
                            "Unbound prediction overlaps an existing or deleted object.",
                        ));
                    }
                    Ok(Some(Planned {
                        before: None,
                        after: Some(ObjectRecord {
                            object_id: store::new_id(&store.connection)?,
                            image_id: request.image_id.clone(),
                            content_version: request.content_version.clone(),
                            category_id: category_id.clone(),
                            version: 1,
                            geometry_type: "box".into(),
                            bbox: *bbox,
                            protected: actor == Actor::Human,
                            origin,
                        }),
                    }))
                }
                Change::Update {
                    object_id,
                    expected_version,
                    ..
                }
                | Change::Delete {
                    object_id,
                    expected_version,
                } => {
                    if !seen.insert(object_id) {
                        return Err(error(
                            "duplicate_object_operation",
                            "One operation per existing object is allowed in a batch.",
                        ));
                    }
                    let before = match load(&store.connection, object_id)? {
                        Some(o) => o,
                        None => {
                            if let Some((o, _, _)) =
                                crate::protection::tombstone(&store.connection, object_id)?
                            {
                                if o.image_id != request.image_id {
                                    return Err(error(
                                        "object_image_mismatch",
                                        "Object belongs to another image.",
                                    ));
                                }
                                if o.content_version != request.content_version {
                                    return Err(error(
                                        "object_source_conflict",
                                        "Object belongs to another source content version.",
                                    ));
                                }
                                return Err(error("tombstone_conflict", "Object was deleted."));
                            }
                            return Err(error("object_not_found", "Object does not exist."));
                        }
                    };
                    if before.image_id != request.image_id {
                        return Err(error(
                            "object_image_mismatch",
                            "Object belongs to another image.",
                        ));
                    }
                    if before.content_version != request.content_version {
                        return Err(error(
                            "object_source_conflict",
                            "Object belongs to another source content version.",
                        ));
                    }
                    if before.version != *expected_version {
                        return Err(error("version_conflict", "Object version does not match."));
                    }
                    if before.version >= i64::MAX as u64 {
                        return Err(error("version_exhausted", "Object version is exhausted."));
                    }
                    if before.protected && actor != Actor::Human {
                        return Err(error(
                            "protected_object",
                            "Only a trusted human may modify a protected object.",
                        ));
                    }
                    if let Some(intent) = import {
                        intent.check_update(&store.connection, i, &before)?;
                    }
                    let after = match op {
                        Change::Update {
                            category_id, bbox, ..
                        } => {
                            if actor != Actor::Human
                                && ambiguous_for(store, request, import, *bbox, Some(object_id))?
                            {
                                return Err(error("ambiguous_identity","Changed geometry overlaps another existing or deleted identity."));
                            }
                            if before.category_id == *category_id && before.bbox == *bbox {
                                return Ok(None);
                            }
                            let mut after = before.clone();
                            after.category_id = category_id.clone();
                            after.bbox = *bbox;
                            after.version = after
                                .version
                                .checked_add(1)
                                .filter(|n| *n <= i64::MAX as u64)
                                .ok_or_else(invalid_payload)?;
                            after.protected |= actor == Actor::Human;
                            Some(after)
                        }
                        _ => None,
                    };
                    Ok(Some(Planned {
                        before: Some(before),
                        after,
                    }))
                }
            }
        })();
        match result {
            Ok(Some(p)) => planned.push((i, p)),
            Ok(None) => {}
            Err(e) if e.code == "storage_error" || e.code == "storage_busy" => return Err(e),
            Err(e) => {
                conflict |= matches!(
                    e.code.as_str(),
                    "version_conflict"
                        | "protected_object"
                        | "external_id_conflict"
                        | "object_source_conflict"
                        | "tombstone_conflict"
                        | "ambiguous_identity"
                );
                issues.push(ApplyIssue {
                    operation_index: i,
                    code: e.code,
                });
            }
        }
    }
    // Compare the complete proposed final pair set, never the growing prefix.
    // Mark every competitor before filtering so input order cannot pick a winner.
    let mut competing = HashSet::new();
    if actor != Actor::Human {
        for (i, (left_index, left)) in planned.iter().enumerate() {
            for (right_index, right) in planned.iter().skip(i + 1) {
                if let (Some(a), Some(b)) = (&left.after, &right.after) {
                    if overlaps(a.bbox, b.bbox) && import.is_none() {
                        competing.insert(*left_index);
                        competing.insert(*right_index);
                    }
                }
            }
        }
    }
    if !competing.is_empty() {
        conflict = true;
    }
    let planned = planned
        .into_iter()
        .filter_map(|(index, p)| {
            if competing.contains(&index) {
                issues.push(ApplyIssue {
                    operation_index: index,
                    code: "ambiguous_identity".into(),
                });
                None
            } else {
                Some(p)
            }
        })
        .collect();
    issues.sort_by_key(|issue| issue.operation_index);
    Ok((planned, issues, conflict))
}

fn ambiguous_for(
    store: &store::Store,
    request: &ChangeSet,
    import: Option<&crate::coco::ImportIntent>,
    bbox: BBox,
    exclude: Option<&str>,
) -> Result<bool, ProtocolError> {
    if let Some(intent) = import {
        // Propagate storage errors: never convert a failed guard into a saved conflict.
        Ok(!intent.allows_existing(&store.connection, request, bbox, exclude)?)
    } else {
        crate::protection::ambiguous(
            &store.connection,
            &request.image_id,
            &request.content_version,
            bbox,
            exclude,
        )
    }
}

/// Common per-image atomic entry for trusted GUI, agent and import callers.
pub fn apply_changes(
    request: ChangeSet,
    project_id: Option<&str>,
    actor: Actor,
) -> Result<ApplyReport, ProtocolError> {
    if request.operations.len() > MAX_OPERATIONS || !categories::text(&request.submission_id) {
        return Err(invalid_payload());
    }
    // Nonfinite Rust floats have no JSON semantics (serde_json writes null).
    // Reject before replay so NaN/Inf cannot alias one submission identity.
    for op in &request.operations {
        let (bbox, score) = match op {
            Change::Create { bbox, origin, .. } => {
                (Some(bbox), origin.as_ref().and_then(|o| o.model_score))
            }
            Change::Update { bbox, .. } => (Some(bbox), None),
            _ => (None, None),
        };
        if bbox.is_some_and(|b| ![b.0, b.1, b.2, b.3].iter().all(|v| v.is_finite()))
            || score.is_some_and(|v| !v.is_finite())
        {
            return Err(invalid_payload());
        }
    }
    let store = store::open(
        &ProjectLocation {
            workspace_root: request.workspace_root.clone(),
            management_directory: request.management_directory.clone(),
        },
        project_id,
        true,
    )?;
    store::require_id(project_id)?;
    store::require_v3(&store)?;
    apply_in_store(request, store, actor)
}

fn apply_in_store(
    request: ChangeSet,
    store: store::Store,
    actor: Actor,
) -> Result<ApplyReport, ProtocolError> {
    let semantics=serde_json::to_string(&serde_json::json!({"kind":"apply","project_id":store.info.project_id,"actor":actor.label(),"image_id":request.image_id,"content_version":request.content_version,"operations":request.operations})).map_err(|_|invalid_payload())?;
    submit_in_store(request, store, actor, semantics, None)
}

pub(crate) fn submit_in_store(
    request: ChangeSet,
    store: store::Store,
    actor: Actor,
    semantics: String,
    import: Option<&crate::coco::ImportIntent>,
) -> Result<ApplyReport, ProtocolError> {
    store::require_v4(&store)?;
    if let Some(report) = crate::history::replay(&store, &request.submission_id, &semantics)? {
        return Ok(report);
    }
    let source = source(&store, &request.image_id, &request.content_version)?;
    check_source(&source)?;
    let (planned, issues, conflict) = plan(&store, &request, &source, actor, import)?;
    let revision = if planned.is_empty() {
        store.info.revision
    } else {
        store::next_revision(&store)?
    };
    let changed = persist(&store, &planned, revision, &request.image_id, actor)?;
    let report = ApplyReport {
        committed_at_utc: Some(store::commit_time(&store.connection)?),
        project_id: store.info.project_id.clone(),
        revision,
        current_revision: revision,
        submission_id: request.submission_id.clone(),
        replayed: false,
        status: if !changed.is_empty() {
            if issues.is_empty() {
                "changed"
            } else {
                "partial"
            }
        } else if !issues.is_empty() {
            if conflict {
                "conflict"
            } else {
                "rejected"
            }
        } else {
            "noop"
        }
        .into(),
        changed,
        issues,
    };
    crate::history::save(
        &store,
        &request.submission_id,
        &request.image_id,
        &request.content_version,
        actor,
        &semantics,
        &report,
        &request.operations,
        None,
    )?;
    store.connection.execute_batch("COMMIT").map_err(db_error)?;
    Ok(report)
}

pub(crate) fn persist(
    store: &store::Store,
    planned: &[Planned],
    revision: u64,
    image_id: &str,
    actor: Actor,
) -> Result<Vec<ObjectChange>, ProtocolError> {
    let c = &store.connection;
    let mut changed = Vec::new();
    for (ordinal, p) in planned.iter().enumerate() {
        if let Some(after) = &p.after {
            c.execute(
                "DELETE FROM annotation_tombstones WHERE object_id=?1",
                [&after.object_id],
            )
            .map_err(db_error)?;
            let e = after.origin.external.as_ref();
            let origin = serde_json::to_string(&after.origin).map_err(|_| invalid_payload())?;
            c.execute("INSERT INTO objects VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10) ON CONFLICT(object_id) DO UPDATE SET category_id=excluded.category_id,version=excluded.version,protected=excluded.protected",params![after.object_id,after.image_id,after.content_version,after.category_id,after.version as i64,after.geometry_type,after.protected,origin,e.map(|e|&e.namespace),e.map(|e|&e.id)]).map_err(db_error)?;
            let BBox(x, y, w, h) = after.bbox;
            c.execute("INSERT INTO box_geometries VALUES(?1,?2,?3,?4,?5) ON CONFLICT(object_id) DO UPDATE SET x=excluded.x,y=excluded.y,width=excluded.width,height=excluded.height",params![after.object_id,x,y,w,h]).map_err(db_error)?;
            changed.push(ObjectChange {
                object_id: after.object_id.clone(),
                version: after.version,
                deleted: false,
            });
        } else if let Some(before) = &p.before {
            crate::protection::save_tombstone(c, before, actor.label())?;
            c.execute(
                "DELETE FROM objects WHERE object_id=?1",
                [&before.object_id],
            )
            .map_err(db_error)?;
            changed.push(ObjectChange {
                object_id: before.object_id.clone(),
                version: before.version + 1,
                deleted: true,
            });
        }
        let id = &changed.last().expect("planned mutation").object_id;
        let before = p
            .before
            .as_ref()
            .map(serde_json::to_string)
            .transpose()
            .map_err(|_| invalid_payload())?;
        let after = p
            .after
            .as_ref()
            .map(serde_json::to_string)
            .transpose()
            .map_err(|_| invalid_payload())?;
        c.execute(
            "INSERT INTO annotation_history(revision,ordinal,image_id,object_id,actor,before_json,after_json) VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![
                revision as i64,
                ordinal as i64,
                image_id,
                id,
                actor.label(),
                before,
                after
            ],
        )
        .map_err(db_error)?;
    }
    Ok(changed)
}

#[cfg(test)]
mod recovery_tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn actual_sqlite_full_rolls_back_annotation_history_and_outcome() {
        let root = std::env::temp_dir().join(format!(
            "annotai-write-full-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        image::RgbImage::from_pixel(100, 80, image::Rgb([1, 2, 3]))
            .save(root.join("one.png"))
            .unwrap();
        let location = || ProjectLocation {
            workspace_root: root.to_str().unwrap().into(),
            management_directory: None,
        };
        let p = crate::project::create(location(), None).unwrap();
        let image = crate::images::index(
            crate::images::IndexRequest {
                workspace_root: root.to_str().unwrap().into(),
                management_directory: None,
                paths: vec!["one.png".into()],
            },
            Some(&p.project_id),
        )
        .unwrap()
        .entries
        .remove(0);
        let cat: crate::categories::ApplyRequest = serde_json::from_value(
            json!({"workspace_root":root,"operations":[{"op":"create","name":"thing"}]}),
        )
        .unwrap();
        let cat = crate::categories::apply(cat, Some(&p.project_id), Actor::Agent)
            .unwrap()
            .changed
            .remove(0)
            .category_id;
        let s = store::open(&location(), Some(&p.project_id), true).unwrap();
        let pages: i64 = s
            .connection
            .query_row("PRAGMA page_count", [], |r| r.get(0))
            .unwrap();
        s.connection
            .execute_batch(&format!("PRAGMA max_page_count={pages}"))
            .unwrap();
        let operations:Vec<_>=(0..200).map(|i|json!({"op":"create","category_id":cat,"bbox":[(i%20)*5,(i/20)*5,1,1],"origin":{"source_label":"x".repeat(256)}})).collect();
        let request:ChangeSet=serde_json::from_value(json!({"workspace_root":root,"submission_id":"full","image_id":image.image_id,"content_version":image.content_version,"operations":operations})).unwrap();
        assert_eq!(
            apply_in_store(request, s, Actor::Agent).unwrap_err().code,
            "storage_error"
        );
        let s = store::open(&location(), Some(&p.project_id), false).unwrap();
        assert_eq!(s.info.revision, 2);
        for t in [
            "objects",
            "box_geometries",
            "annotation_history",
            "annotation_tombstones",
            "annotation_submissions",
            "annotation_conflicts",
            "annotation_history_links",
        ] {
            assert_eq!(
                s.connection
                    .query_row(&format!("SELECT count(*) FROM {t}"), [], |r| r
                        .get::<_, i64>(0))
                    .unwrap(),
                0,
                "{t}"
            );
        }
        drop(s);
        std::fs::remove_dir_all(root).unwrap();
    }
}
