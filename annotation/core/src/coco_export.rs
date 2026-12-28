//! Read-only project-native COCO mapping and work-evidence materialization.
//! Export IDs represent records; they confer no import-write authority.
use crate::annotations::{self, ApplyReport, ObjectRecord};
use crate::coco::CategoryBinding;
use crate::project::error;
use crate::protocol::ProtocolError;
use crate::store::{db_error, Store};
use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

const MAX_ID: u64 = 9_007_199_254_740_991;
type SourceCheck = (usize, usize, usize, usize, String, Option<String>);
pub(crate) struct Snapshot {
    pub images: Vec<Value>,
    pub annotations: Vec<Value>,
    pub categories: Vec<Value>,
    pub entries: Vec<Value>,
    pub checks: Vec<SourceCheck>,
    pub mappings: Value,
}
struct Image {
    id: String,
    path: String,
    token: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    objects: Vec<ObjectRecord>,
    entry: Value,
    include: bool,
}
#[derive(Default)]
struct Ids {
    reserved: HashSet<u64>,
    claims: BTreeMap<String, BTreeSet<u64>>,
}
impl Ids {
    fn claim(&mut self, core: &str, external: u64) -> Result<(), ProtocolError> {
        if external > MAX_ID {
            return Err(mapping_error());
        }
        self.reserved.insert(external);
        self.claims.entry(core.into()).or_default().insert(external);
        Ok(())
    }
    fn allocate(&self, cores: BTreeSet<String>) -> Result<BTreeMap<String, u64>, ProtocolError> {
        let mut owners: HashMap<u64, usize> = HashMap::new();
        for core in &cores {
            if let Some(claims) = self.claims.get(core) {
                for id in claims {
                    *owners.entry(*id).or_default() += 1;
                }
            }
        }
        let mut used = self.reserved.clone();
        let mut next = 1;
        let mut result = BTreeMap::new();
        for core in cores {
            let preferred = self
                .claims
                .get(&core)
                .filter(|v| v.len() == 1)
                .and_then(|v| v.first())
                .filter(|id| owners.get(id) == Some(&1))
                .copied();
            let id = if let Some(id) = preferred {
                id
            } else {
                while used.contains(&next) {
                    next += 1;
                }
                if next > MAX_ID {
                    return Err(mapping_error());
                }
                used.insert(next);
                next
            };
            result.insert(core, id);
        }
        Ok(result)
    }
}
fn mapping_error() -> ProtocolError {
    error(
        "export_mapping_conflict",
        "Current project records cannot be mapped to valid COCO IDs.",
    )
}
fn saved_error() -> ProtocolError {
    error(
        "invalid_project",
        "Saved annotation export evidence is malformed.",
    )
}

pub(crate) fn materialize(
    store: &Store,
    selected: &[String],
    namespace: Option<&str>,
) -> Result<Snapshot, ProtocolError> {
    let c = &store.connection;
    let mut images = Vec::new();
    let mut image_ids = Ids::default();
    let mut object_ids = Ids::default();
    let mut category_ids = Ids::default();
    for id in selected {
        let row = c.query_row("SELECT s.source_path,s.fingerprint,i.status,i.raw_width,i.raw_height FROM images i JOIN sources s ON i.source_id=s.source_id WHERE i.image_id=?1", [id], |r| Ok((r.get::<_,String>(0)?,r.get::<_,Option<String>>(1)?,r.get::<_,String>(2)?,r.get::<_,Option<u32>>(3)?,r.get::<_,Option<u32>>(4)?))).optional().map_err(db_error)?;
        let Some((path, token, ready, width, height)) = row else {
            return Err(error("image_not_found", "Selected image does not exist."));
        };
        let mut q = c
            .prepare(&format!(
                "{} WHERE o.image_id=?1 AND o.content_version=?2 ORDER BY o.object_id",
                annotations::OBJECT_SELECT
            ))
            .map_err(db_error)?;
        let objects = q
            .query_map(params![id, token], annotations::object_row)
            .map_err(db_error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error)?;
        let mut work = Vec::new();
        let mut successful_work = false;
        let mut latest_issues = false;
        let mut source_metadata = None;
        let mut q = c.prepare("SELECT actor,semantics_json,outcome_json FROM annotation_submissions WHERE image_id=?1 AND content_version=?2 ORDER BY rowid DESC").map_err(db_error)?;
        for row in q
            .query_map(params![id, token], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })
            .map_err(db_error)?
        {
            let (actor, semantics, outcome) = row.map_err(db_error)?;
            let outcome: ApplyReport = serde_json::from_str(&outcome).map_err(|_| saved_error())?;
            if work.is_empty() {
                latest_issues = !outcome.issues.is_empty();
            }
            successful_work |=
                outcome.issues.is_empty() && matches!(outcome.status.as_str(), "changed" | "noop");
            work.push(json!({"submission_id":outcome.submission_id,"actor":actor,"status":outcome.status,"revision":outcome.revision,"issues":outcome.issues}));
            if namespace.is_some() {
                let v: Value = serde_json::from_str(&semantics).map_err(|_| saved_error())?;
                if v["kind"] == "coco_import" && v["namespace"].as_str() == namespace {
                    let external = v["image"]["id"].as_u64().ok_or_else(saved_error)?;
                    image_ids.claim(id, external)?;
                    let bindings: Vec<CategoryBinding> =
                        serde_json::from_value(v["category_bindings"].clone())
                            .map_err(|_| saved_error())?;
                    for b in bindings {
                        category_ids.claim(&b.category_id, b.external_id)?;
                    }
                    let originals = v["annotations"].as_array().ok_or_else(saved_error)?;
                    let original_ids: HashSet<u64> = originals
                        .iter()
                        .map(|a| a["id"].as_u64().ok_or_else(saved_error))
                        .collect::<Result<_, _>>()?;
                    object_ids.reserved.extend(&original_ids);
                    for o in &objects {
                        if let Some(e) = &o.origin.external {
                            if Some(e.namespace.as_str()) == namespace {
                                if let Ok(external) = e.id.parse::<u64>() {
                                    if original_ids.contains(&external) {
                                        object_ids.claim(&o.object_id, external)?;
                                    }
                                }
                            }
                        }
                    }
                    if source_metadata.is_none() {
                        source_metadata = Some(v);
                    }
                }
            }
        }
        let mut entry = json!({"image_id":id,"source_path":path,"content_version":token,"status":"unprocessed","reason":null,"work_evidence":work});
        if let Some(v) = source_metadata {
            entry["source_digest"] = v["source_digest"].clone();
            entry["unsupported"] = v["unsupported"].clone();
        }
        let processed = !objects.is_empty() || successful_work;
        let include = ready == "ready"
            && width.is_some()
            && height.is_some()
            && (!objects.is_empty() || (successful_work && !latest_issues));
        entry["included"] = json!(include);
        if ready != "ready" || width.is_none() || height.is_none() {
            entry["status"] = json!("failed");
            entry["reason"] = json!("image_unavailable");
        } else if latest_issues {
            // Preserve current live data, but never claim a conflicted attempt complete.
            entry["status"] = json!("failed");
            entry["reason"] = json!("submission_issues");
        } else if processed {
            entry["status"] = json!(if objects.is_empty() {
                "processed_empty"
            } else {
                "processed"
            });
        }
        images.push(Image {
            id: id.clone(),
            path,
            token,
            width,
            height,
            objects,
            entry,
            include,
        });
    }
    let imap = image_ids.allocate(
        images
            .iter()
            .filter(|i| i.include)
            .map(|i| i.id.clone())
            .collect(),
    )?;
    let omap = object_ids.allocate(
        images
            .iter()
            .filter(|i| i.include)
            .flat_map(|i| i.objects.iter().map(|o| o.object_id.clone()))
            .collect(),
    )?;
    let cmap = category_ids.allocate(
        images
            .iter()
            .filter(|i| i.include)
            .flat_map(|i| i.objects.iter().map(|o| o.category_id.clone()))
            .collect(),
    )?;
    let mut categories = Vec::new();
    // Only categories referenced by CURRENT exported objects are needed. Historical
    // deleted unused categories reserve IDs, but are never queried as live records.
    for (core, id) in &cmap {
        let name: Option<String> = c
            .query_row(
                "SELECT name FROM categories WHERE category_id=?1",
                [core],
                |r| r.get(0),
            )
            .optional()
            .map_err(db_error)?;
        let name = name.ok_or_else(|| {
            error(
                "category_not_found",
                "Current exported object references a missing category.",
            )
        })?;
        categories.push(json!({"id":id,"name":name}));
    }
    categories.sort_by_key(|v| v["id"].as_u64());
    let mut out = Snapshot {
        images: Vec::new(),
        annotations: Vec::new(),
        categories,
        entries: Vec::new(),
        checks: Vec::new(),
        mappings: json!({"images":imap,"objects":omap,"categories":cmap}),
    };
    for mut i in images {
        let entry = out.entries.len();
        if i.include {
            let index = out.images.len();
            let start = out.annotations.len();
            i.entry["external_id"] = json!(imap[&i.id]);
            out.images.push(
                json!({"id":imap[&i.id],"file_name":i.path,"width":i.width,"height":i.height}),
            );
            i.objects.sort_by_key(|o| omap[&o.object_id]);
            for o in i.objects {
                out.annotations.push(json!({"id":omap[&o.object_id],"image_id":imap[&i.id],"category_id":cmap[&o.category_id],"bbox":o.bbox,"area":o.bbox.2*o.bbox.3,"iscrowd":0}));
            }
            out.checks
                .push((entry, index, start, out.annotations.len(), i.path, i.token));
        } else {
            out.checks.push((entry, usize::MAX, 0, 0, i.path, i.token));
        }
        out.entries.push(i.entry);
    }
    Ok(out)
}
