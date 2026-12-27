//! Durable submission outcomes and targeted compensating mutations.
use crate::annotations::{self, Actor, ApplyIssue, ApplyReport, ObjectRecord, Planned};
use crate::project::{error, invalid_payload, ProjectLocation};
use crate::protocol::ProtocolError;
use crate::store::{self, db_error};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SubmissionRequest {
    pub workspace_root: String,
    pub management_directory: Option<String>,
    pub submission_id: String,
}
#[derive(Debug, Deserialize, Serialize)]
pub struct SubmissionResult {
    pub project_id: String,
    pub current_revision: u64,
    pub outcome: Option<ApplyReport>,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct QueryRequest {
    pub workspace_root: String,
    pub management_directory: Option<String>,
    pub image_id: String,
    pub cursor: Option<String>,
    pub limit: Option<u32>,
}
#[derive(Debug, Deserialize, Serialize)]
pub struct ConflictRecord {
    pub submission_id: String,
    pub operation_index: usize,
    pub image_id: String,
    pub content_version: String,
    pub code: String,
    pub candidate: Value,
}
#[derive(Debug, Deserialize, Serialize)]
pub struct ConflictPage {
    pub project_id: String,
    pub current_revision: u64,
    pub conflicts: Vec<ConflictRecord>,
    pub next_cursor: Option<String>,
}
#[derive(Debug, Deserialize, Serialize)]
pub struct HistoryRecord {
    pub committed_at_utc: Option<String>,
    pub revision: u64,
    pub ordinal: u32,
    pub image_id: String,
    pub object_id: String,
    pub actor: String,
    pub before: Option<ObjectRecord>,
    pub after: Option<ObjectRecord>,
    pub submission_id: Option<String>,
    pub undo_revision: Option<u64>,
    pub undo_ordinal: Option<u32>,
}
#[derive(Debug, Deserialize, Serialize)]
pub struct HistoryPage {
    pub project_id: String,
    pub current_revision: u64,
    pub history: Vec<HistoryRecord>,
    pub next_cursor: Option<String>,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct UndoRequest {
    pub workspace_root: String,
    pub management_directory: Option<String>,
    pub submission_id: String,
    pub image_id: String,
    pub content_version: String,
    pub revision: u64,
    pub ordinal: u32,
}

pub(crate) fn replay(
    store: &store::Store,
    id: &str,
    semantics: &str,
) -> Result<Option<ApplyReport>, ProtocolError> {
    let row: Option<(String, String)> = store
        .connection
        .query_row(
            "SELECT semantics_json,outcome_json FROM annotation_submissions WHERE submission_id=?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(db_error)?;
    row.map(|(saved, outcome)| {
        if saved != semantics {
            return Err(error(
                "submission_id_conflict",
                "Submission ID was already used with different semantics or actor.",
            ));
        }
        let mut report: ApplyReport = serde_json::from_str(&outcome)
            .map_err(|_| error("invalid_project", "Saved outcome is malformed."))?;
        report.current_revision = store.info.revision;
        report.replayed = true;
        Ok(report)
    })
    .transpose()
}
#[allow(clippy::too_many_arguments)]
pub(crate) fn save<T: Serialize>(
    store: &store::Store,
    id: &str,
    image: &str,
    token: &str,
    actor: Actor,
    semantics: &str,
    report: &ApplyReport,
    candidates: &[T],
    undo: Option<(u64, u32)>,
) -> Result<(), ProtocolError> {
    let c = &store.connection;
    c.execute(
        "INSERT INTO annotation_submissions VALUES(?1,?2,?3,?4,?5,?6,?7)",
        params![
            id,
            image,
            token,
            actor.label(),
            semantics,
            serde_json::to_string(report).map_err(|_| invalid_payload())?,
            report.committed_at_utc
        ],
    )
    .map_err(db_error)?;
    for issue in &report.issues {
        let candidate = candidates
            .get(issue.operation_index)
            .ok_or_else(invalid_payload)?;
        c.execute(
            "INSERT INTO annotation_conflicts VALUES(?1,?2,?3,?4,?5,?6)",
            params![
                id,
                issue.operation_index as i64,
                image,
                token,
                issue.code,
                serde_json::to_string(candidate).map_err(|_| invalid_payload())?
            ],
        )
        .map_err(db_error)?;
    }
    for (ordinal, _) in report.changed.iter().enumerate() {
        c.execute(
            "UPDATE annotation_history SET committed_at_utc=?1 WHERE revision=?2 AND ordinal=?3",
            params![
                report.committed_at_utc,
                report.revision as i64,
                ordinal as i64
            ],
        )
        .map_err(db_error)?;
        c.execute(
            "INSERT INTO annotation_history_links VALUES(?1,?2,?3,?4,?5)",
            params![
                report.revision as i64,
                ordinal as i64,
                id,
                undo.map(|v| v.0 as i64),
                undo.map(|v| v.1)
            ],
        )
        .map_err(db_error)?;
    }
    Ok(())
}
pub fn submission(
    request: SubmissionRequest,
    project_id: Option<&str>,
) -> Result<SubmissionResult, ProtocolError> {
    if !crate::categories::text(&request.submission_id) {
        return Err(invalid_payload());
    }
    store::require_id(project_id)?;
    let s = store::open(
        &ProjectLocation {
            workspace_root: request.workspace_root,
            management_directory: request.management_directory,
        },
        project_id,
        false,
    )?;
    store::require_v3(&s)?;
    let raw: Option<String> = s
        .connection
        .query_row(
            "SELECT outcome_json FROM annotation_submissions WHERE submission_id=?1",
            [request.submission_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(db_error)?;
    let outcome = raw
        .map(|v| {
            serde_json::from_str(&v)
                .map_err(|_| error("invalid_project", "Saved outcome is malformed."))
        })
        .transpose()?;
    Ok(SubmissionResult {
        project_id: s.info.project_id,
        current_revision: s.info.revision,
        outcome,
    })
}
fn query_store(
    request: &QueryRequest,
    project_id: Option<&str>,
) -> Result<store::Store, ProtocolError> {
    store::require_id(project_id)?;
    if !crate::categories::text(&request.image_id) {
        return Err(invalid_payload());
    }
    let s = store::open(
        &ProjectLocation {
            workspace_root: request.workspace_root.clone(),
            management_directory: request.management_directory.clone(),
        },
        project_id,
        false,
    )?;
    store::require_v3(&s)?;
    Ok(s)
}
pub fn conflicts(
    request: QueryRequest,
    project_id: Option<&str>,
) -> Result<ConflictPage, ProtocolError> {
    let limit = crate::categories::page_limit(request.limit)? as usize;
    let s = query_store(&request, project_id)?;
    let prefix = format!("conflicts-v1:{}:{}:", s.info.project_id, request.image_id);
    // Cursor encodes the exact prior (submission ID, operation index), not a SQL fragment.
    let (after, index): (String, i64) = match request.cursor {
        None => (String::new(), -1),
        Some(v) => serde_json::from_str(v.strip_prefix(&prefix).ok_or_else(invalid_payload)?)
            .map_err(|_| invalid_payload())?,
    };
    let mut q=s.connection.prepare("SELECT submission_id,operation_index,image_id,content_version,code,candidate_json FROM annotation_conflicts WHERE image_id=?1 AND (submission_id>?2 OR (submission_id=?2 AND operation_index>?3)) ORDER BY submission_id,operation_index LIMIT ?4").map_err(db_error)?;
    let rows = q
        .query_map(
            params![request.image_id, after, index, (limit + 1) as i64],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                ))
            },
        )
        .map_err(db_error)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_error)?;
    let more = rows.len() > limit;
    let mut conflicts = Vec::new();
    for (submission_id, i, image_id, content_version, code, candidate) in
        rows.into_iter().take(limit)
    {
        conflicts.push(ConflictRecord {
            submission_id,
            operation_index: i as usize,
            image_id,
            content_version,
            code,
            candidate: serde_json::from_str(&candidate)
                .map_err(|_| error("invalid_project", "Conflict record is malformed."))?,
        });
    }
    let next_cursor = if more {
        conflicts.last().map(|r| {
            format!(
                "{prefix}{}",
                serde_json::to_string(&(&r.submission_id, r.operation_index)).expect("cursor")
            )
        })
    } else {
        None
    };
    Ok(ConflictPage {
        project_id: s.info.project_id,
        current_revision: s.info.revision,
        conflicts,
        next_cursor,
    })
}
pub fn list(request: QueryRequest, project_id: Option<&str>) -> Result<HistoryPage, ProtocolError> {
    let limit = crate::categories::page_limit(request.limit)? as usize;
    let s = query_store(&request, project_id)?;
    let prefix = format!("history-v1:{}:{}:", s.info.project_id, request.image_id);
    let (rev, ord): (i64, i64) = match request.cursor {
        None => (-1, -1),
        Some(v) => serde_json::from_str(v.strip_prefix(&prefix).ok_or_else(invalid_payload)?)
            .map_err(|_| invalid_payload())?,
    };
    let time = if s.info.schema_version >= 4 {
        "h.committed_at_utc"
    } else {
        "NULL"
    };
    let mut q=s.connection.prepare(&format!("SELECT h.revision,h.ordinal,h.image_id,h.object_id,h.actor,h.before_json,h.after_json,l.submission_id,l.undo_revision,l.undo_ordinal,{time} FROM annotation_history h LEFT JOIN annotation_history_links l USING(revision,ordinal) WHERE h.image_id=?1 AND (h.revision>?2 OR (h.revision=?2 AND h.ordinal>?3)) ORDER BY h.revision,h.ordinal LIMIT ?4")).map_err(db_error)?;
    let mut history = q
        .query_map(
            params![request.image_id, rev, ord, (limit + 1) as i64],
            |r| {
                let parse = |i| -> rusqlite::Result<Option<ObjectRecord>> {
                    let raw: Option<String> = r.get(i)?;
                    raw.map(|v| {
                        serde_json::from_str(&v).map_err(|e| {
                            rusqlite::Error::FromSqlConversionFailure(
                                i,
                                rusqlite::types::Type::Text,
                                Box::new(e),
                            )
                        })
                    })
                    .transpose()
                };
                Ok(HistoryRecord {
                    committed_at_utc: r.get(10)?,
                    revision: r.get::<_, i64>(0)? as u64,
                    ordinal: r.get::<_, u32>(1)?,
                    image_id: r.get(2)?,
                    object_id: r.get(3)?,
                    actor: r.get(4)?,
                    before: parse(5)?,
                    after: parse(6)?,
                    submission_id: r.get(7)?,
                    undo_revision: r.get::<_, Option<i64>>(8)?.map(|v| v as u64),
                    undo_ordinal: r.get(9)?,
                })
            },
        )
        .map_err(db_error)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_error)?;
    let more = history.len() > limit;
    history.truncate(limit);
    let next_cursor = if more {
        history
            .last()
            .map(|r| format!("{prefix}[{},{}]", r.revision, r.ordinal))
    } else {
        None
    };
    Ok(HistoryPage {
        project_id: s.info.project_id,
        current_revision: s.info.revision,
        history,
        next_cursor,
    })
}
pub fn undo(
    request: UndoRequest,
    project_id: Option<&str>,
    actor: Actor,
) -> Result<ApplyReport, ProtocolError> {
    if !crate::categories::text(&request.submission_id) || request.revision > i64::MAX as u64 {
        return Err(invalid_payload());
    }
    store::require_id(project_id)?;
    let s = store::open(
        &ProjectLocation {
            workspace_root: request.workspace_root.clone(),
            management_directory: request.management_directory.clone(),
        },
        project_id,
        true,
    )?;
    store::require_v3(&s)?;
    let semantics=serde_json::to_string(&serde_json::json!({"kind":"undo","project_id":s.info.project_id,"actor":actor.label(),"image_id":request.image_id,"content_version":request.content_version,"revision":request.revision,"ordinal":request.ordinal})).map_err(|_|invalid_payload())?;
    store::require_v4(&s)?;
    if let Some(r) = replay(&s, &request.submission_id, &semantics)? {
        return Ok(r);
    }
    annotations::check_source(&annotations::source(
        &s,
        &request.image_id,
        &request.content_version,
    )?)?;
    let row:Option<(String,Option<String>,Option<String>)>=s.connection.query_row("SELECT object_id,before_json,after_json FROM annotation_history WHERE revision=?1 AND ordinal=?2 AND image_id=?3",params![request.revision as i64,request.ordinal,request.image_id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional().map_err(db_error)?;
    let (id, before, after) = row.ok_or_else(|| {
        error(
            "history_not_found",
            "Target change does not exist for this image.",
        )
    })?;
    let parse = |s: Option<String>| -> Result<Option<ObjectRecord>, ProtocolError> {
        s.map(|v| {
            serde_json::from_str(&v)
                .map_err(|_| error("invalid_project", "Historical record is malformed."))
        })
        .transpose()
    };
    let before = parse(before)?;
    let after = parse(after)?;
    let current = annotations::load(&s.connection, &id)?;
    let mut issue = None;
    let snapshot = after
        .as_ref()
        .or(before.as_ref())
        .ok_or_else(|| error("invalid_project", "History has no object state."))?;
    if snapshot.content_version != request.content_version {
        issue = Some("object_source_conflict");
    }
    // Detect ABA and later compensations too: matching geometry alone is never enough.
    let later:bool=s.connection.query_row("SELECT EXISTS(SELECT 1 FROM annotation_history WHERE object_id=?1 AND (revision>?2 OR (revision=?2 AND ordinal>?3)))",params![id,request.revision as i64,request.ordinal],|r|r.get(0)).map_err(db_error)?;
    if later || current != after {
        issue = Some("undo_dependency_conflict");
    }
    let version = if let Some(o) = &current {
        o.version.checked_add(1)
    } else {
        crate::protection::tombstone(&s.connection, &id)?
            .map(|(_, v, _)| v)
            .and_then(|v| v.checked_add(1))
    };
    let version = version.filter(|v| *v <= i64::MAX as u64);
    if version.is_none() {
        issue = Some("undo_dependency_conflict");
    }
    if actor != Actor::Human
        && (snapshot.protected
            || current.as_ref().is_some_and(|o| o.protected)
            || crate::protection::tombstone(&s.connection, &id)?
                .is_some_and(|(_, _, a)| a == "human"))
    {
        issue = Some("undo_dependency_conflict");
    }
    let mut restored = before.clone();
    if let Some(o) = restored.as_mut() {
        o.version = version.unwrap_or(1);
        o.protected |= actor == Actor::Human;
        if actor != Actor::Human
            && crate::protection::ambiguous(
                &s.connection,
                &request.image_id,
                &request.content_version,
                o.bbox,
                Some(&id),
            )?
        {
            issue = Some("ambiguous_identity");
        }
        if !s
            .connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM categories WHERE category_id=?1)",
                [&o.category_id],
                |r| r.get::<_, bool>(0),
            )
            .map_err(db_error)?
        {
            issue = Some("undo_category_conflict");
        }
        let category_changed:bool=s.connection.query_row("SELECT EXISTS(SELECT 1 FROM category_history WHERE category_id=?1 AND revision>?2)",params![o.category_id,request.revision as i64],|r|r.get(0)).map_err(db_error)?;
        // v2 targets have no submission/history link and no category tracking
        // boundary. Migration protection marks prior category state as uncertain,
        // not proof that it was unchanged since the target. A proven v3 target
        // has a link and all later category mutations have history.
        let legacy_category_uncertain:bool=s.connection.query_row("SELECT EXISTS(SELECT 1 FROM category_protection WHERE category_id=?1) AND NOT EXISTS(SELECT 1 FROM annotation_history_links WHERE revision=?2 AND ordinal=?3)",params![o.category_id,request.revision as i64,request.ordinal],|r|r.get(0)).map_err(db_error)?;
        if category_changed || (actor != Actor::Human && legacy_category_uncertain) {
            issue = Some("undo_category_conflict");
        }
    }
    let (revision, changed) = if issue.is_none() {
        let rev = store::next_revision(&s)?;
        let changed = annotations::persist(
            &s,
            &[Planned {
                before: current,
                after: restored,
            }],
            rev,
            &request.image_id,
            actor,
        )?;
        (rev, changed)
    } else {
        (s.info.revision, Vec::new())
    };
    let report = ApplyReport {
        committed_at_utc: Some(store::commit_time(&s.connection)?),
        project_id: s.info.project_id.clone(),
        revision,
        current_revision: revision,
        submission_id: request.submission_id.clone(),
        replayed: false,
        status: if issue.is_some() {
            "conflict"
        } else {
            "changed"
        }
        .into(),
        changed,
        issues: issue
            .map(|code| {
                vec![ApplyIssue {
                    operation_index: 0,
                    code: code.into(),
                }]
            })
            .unwrap_or_default(),
    };
    save(
        &s,
        &request.submission_id,
        &request.image_id,
        &request.content_version,
        actor,
        &semantics,
        &report,
        &[&request],
        Some((request.revision, request.ordinal)),
    )?;
    s.connection.execute_batch("COMMIT").map_err(db_error)?;
    Ok(report)
}
