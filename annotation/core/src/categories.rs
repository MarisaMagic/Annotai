use crate::project::{error, invalid_payload, ProjectLocation};
use crate::protocol::ProtocolError;
use crate::store::{self, db_error};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const MAX_OPERATIONS: usize = 200;
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ExternalId {
    pub namespace: String,
    pub id: String,
}
impl ExternalId {
    pub(crate) fn valid(&self) -> bool {
        text(&self.namespace) && text(&self.id)
    }
}
pub(crate) fn text(s: &str) -> bool {
    !s.trim().is_empty() && s.len() <= 256 && !s.chars().any(char::is_control)
}
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Category {
    pub category_id: String,
    pub name: String,
    pub version: u64,
    pub external: Option<ExternalId>,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum CategoryOperation {
    Create {
        name: String,
        external: Option<ExternalId>,
    },
    Rename {
        category_id: String,
        expected_version: u64,
        name: String,
    },
    Delete {
        category_id: String,
        expected_version: u64,
    },
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ApplyRequest {
    pub workspace_root: String,
    pub management_directory: Option<String>,
    pub operations: Vec<CategoryOperation>,
}
#[derive(Debug, Deserialize, Serialize)]
pub struct CategoryChange {
    pub category_id: String,
    pub version: u64,
    pub deleted: bool,
}
#[derive(Debug, Deserialize, Serialize)]
pub struct ApplyReport {
    pub project_id: String,
    pub revision: u64,
    pub status: String,
    pub changed: Vec<CategoryChange>,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ListRequest {
    pub workspace_root: String,
    pub management_directory: Option<String>,
    pub cursor: Option<String>,
    pub limit: Option<u32>,
}
#[derive(Debug, Deserialize, Serialize)]
pub struct CategoryPage {
    pub project_id: String,
    pub revision: u64,
    pub categories: Vec<Category>,
    pub next_cursor: Option<String>,
}

pub(crate) fn page_limit(limit: Option<u32>) -> Result<u32, ProtocolError> {
    let n = limit.unwrap_or(100);
    if n == 0 || n > 200 {
        Err(invalid_payload())
    } else {
        Ok(n)
    }
}
pub(crate) fn after(cursor: Option<&str>, prefix: &str) -> Result<String, ProtocolError> {
    match cursor {
        None => Ok(String::new()),
        Some(c) => c
            .strip_prefix(prefix)
            .filter(|s| s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            .map(str::to_owned)
            .ok_or_else(invalid_payload),
    }
}
fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Category> {
    let ns: Option<String> = r.get(3)?;
    Ok(Category {
        category_id: r.get(0)?,
        name: r.get(1)?,
        version: r.get::<_, i64>(2)? as u64,
        external: ns
            .map(|namespace| -> rusqlite::Result<ExternalId> {
                Ok(ExternalId {
                    namespace,
                    id: r.get(4)?,
                })
            })
            .transpose()?,
    })
}
pub fn list(request: ListRequest, project_id: Option<&str>) -> Result<CategoryPage, ProtocolError> {
    let limit = page_limit(request.limit)?;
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
    let prefix = format!("categories-v1:{}:", store.info.project_id);
    let after = after(request.cursor.as_deref(), &prefix)?;
    if !after.is_empty()
        && !store
            .connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM categories WHERE category_id=?1)",
                [&after],
                |r| r.get::<_, bool>(0),
            )
            .map_err(db_error)?
    {
        return Err(invalid_payload());
    }
    let mut q = store.connection.prepare("SELECT category_id,name,version,external_namespace,external_id FROM categories WHERE category_id>?1 ORDER BY category_id LIMIT ?2").map_err(db_error)?;
    let mut categories = q
        .query_map(params![after, limit + 1], row)
        .map_err(db_error)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_error)?;
    let more = categories.len() > limit as usize;
    categories.truncate(limit as usize);
    let next_cursor = if more {
        categories
            .last()
            .map(|c| format!("{prefix}{}", c.category_id))
    } else {
        None
    };
    Ok(CategoryPage {
        project_id: store.info.project_id,
        revision: store.info.revision,
        categories,
        next_cursor,
    })
}
pub fn apply(
    request: ApplyRequest,
    project_id: Option<&str>,
    actor: crate::annotations::Actor,
) -> Result<ApplyReport, ProtocolError> {
    if request.operations.len() > MAX_OPERATIONS {
        return Err(invalid_payload());
    }
    let store = store::open(
        &ProjectLocation {
            workspace_root: request.workspace_root,
            management_directory: request.management_directory,
        },
        project_id,
        true,
    )?;
    store::require_id(project_id)?;
    store::require_v4(&store)?;
    let c = &store.connection;
    let mut history: Vec<(String, Option<Category>, Option<Category>)> = Vec::new();
    let mut changed = Vec::new();
    let mut seen = HashSet::new();
    for operation in request.operations {
        match operation {
            CategoryOperation::Create { name, external } => {
                if !text(&name) || external.as_ref().is_some_and(|e| !e.valid()) {
                    return Err(invalid_payload());
                }
                let (ns, id) = (
                    external.as_ref().map(|e| &e.namespace),
                    external.as_ref().map(|e| &e.id),
                );
                if c.query_row("SELECT EXISTS(SELECT 1 FROM categories WHERE name=?1 OR (external_namespace=?2 AND external_id=?3))",params![name,ns,id],|r|r.get::<_,bool>(0)).map_err(db_error)? { return Err(error("category_conflict","Category name or external mapping already exists.")); }
                let category_id = store::new_id(c)?;
                c.execute(
                    "INSERT INTO categories VALUES(?1,?2,1,?3,?4)",
                    params![category_id, name, ns, id],
                )
                .map_err(db_error)?;
                history.push((
                    category_id.clone(),
                    None,
                    Some(Category {
                        category_id: category_id.clone(),
                        name,
                        version: 1,
                        external,
                    }),
                ));
                changed.push(CategoryChange {
                    category_id,
                    version: 1,
                    deleted: false,
                });
            }
            op => {
                let (id, version, name) = match op {
                    CategoryOperation::Rename {
                        category_id,
                        expected_version,
                        name,
                    } => (category_id, expected_version, Some(name)),
                    CategoryOperation::Delete {
                        category_id,
                        expected_version,
                    } => (category_id, expected_version, None),
                    _ => unreachable!(),
                };
                if !text(&id)
                    || !seen.insert(id.clone())
                    || version == 0
                    || version >= i64::MAX as u64
                {
                    return Err(invalid_payload());
                }
                let old = c.query_row("SELECT category_id,name,version,external_namespace,external_id FROM categories WHERE category_id=?1",[&id],row).optional().map_err(db_error)?.ok_or_else(||error("category_not_found","Category does not exist."))?;
                if old.version != version {
                    return Err(error(
                        "version_conflict",
                        "Category version does not match.",
                    ));
                }
                if actor != crate::annotations::Actor::Human
                    && c.query_row(
                        "SELECT EXISTS(SELECT 1 FROM category_protection WHERE category_id=?1)",
                        [&id],
                        |r| r.get::<_, bool>(0),
                    )
                    .map_err(db_error)?
                {
                    return Err(error(
                        "protected_category",
                        "Only a trusted human may change a human-edited category.",
                    ));
                }
                if let Some(name) = name {
                    if !text(&name) {
                        return Err(invalid_payload());
                    }
                    if old.name == name {
                        continue;
                    }
                    if actor != crate::annotations::Actor::Human && c.query_row("SELECT EXISTS(SELECT 1 FROM objects WHERE category_id=?1 AND protected=1)",[&id],|r|r.get::<_,bool>(0)).map_err(db_error)? {
                        return Err(error("protected_object", "Only a trusted human may rename a category used by protected objects."));
                    }
                    if c.query_row(
                        "SELECT EXISTS(SELECT 1 FROM categories WHERE name=?1)",
                        [&name],
                        |r| r.get::<_, bool>(0),
                    )
                    .map_err(db_error)?
                    {
                        return Err(error("category_conflict", "Category name already exists."));
                    }
                    c.execute(
                        "UPDATE categories SET name=?1,version=version+1 WHERE category_id=?2",
                        params![name, id],
                    )
                    .map_err(db_error)?;
                    let mut after = old.clone();
                    after.name = name;
                    after.version = version + 1;
                    history.push((id.clone(), Some(old), Some(after)));
                    changed.push(CategoryChange {
                        category_id: id,
                        version: version + 1,
                        deleted: false,
                    });
                } else {
                    if c.query_row(
                        "SELECT EXISTS(SELECT 1 FROM objects WHERE category_id=?1)",
                        [&id],
                        |r| r.get::<_, bool>(0),
                    )
                    .map_err(db_error)?
                    {
                        return Err(error(
                            "category_in_use",
                            "Referenced categories cannot be deleted.",
                        ));
                    }
                    c.execute("DELETE FROM categories WHERE category_id=?1", [&id])
                        .map_err(db_error)?;
                    history.push((id.clone(), Some(old), None));
                    changed.push(CategoryChange {
                        category_id: id,
                        version: version + 1,
                        deleted: true,
                    });
                }
            }
        }
    }
    let revision = if changed.is_empty() {
        store.info.revision
    } else {
        store::next_revision(&store)?
    };
    let committed_at_utc = store::commit_time(c)?;
    for (ordinal, (id, before, after)) in history.iter().enumerate() {
        let encode = |v: &Option<Category>| {
            v.as_ref()
                .map(serde_json::to_string)
                .transpose()
                .map_err(|_| invalid_payload())
        };
        c.execute(
            "INSERT INTO category_history VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![
                revision as i64,
                ordinal as i64,
                id,
                actor.label(),
                encode(before)?,
                encode(after)?,
                committed_at_utc
            ],
        )
        .map_err(db_error)?;
        if actor == crate::annotations::Actor::Human {
            c.execute("INSERT OR IGNORE INTO category_protection VALUES(?1)", [id])
                .map_err(db_error)?;
        }
    }
    c.execute_batch("COMMIT").map_err(db_error)?;
    Ok(ApplyReport {
        project_id: store.info.project_id,
        revision,
        status: if changed.is_empty() {
            "noop"
        } else {
            "changed"
        }
        .into(),
        changed,
    })
}
