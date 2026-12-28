//! Conservative identity quarantine, not an object-recognition/matching engine.
use crate::annotations::ObjectRecord;
use crate::geometry::BBox;
use crate::project::{error, invalid_payload};
use crate::protocol::ProtocolError;
use crate::store::db_error;
use rusqlite::{params, Connection, OptionalExtension};

pub(crate) fn save_tombstone(
    c: &Connection,
    before: &ObjectRecord,
    actor: &str,
) -> Result<(), ProtocolError> {
    let version = before
        .version
        .checked_add(1)
        .filter(|v| *v <= i64::MAX as u64)
        .ok_or_else(|| error("version_exhausted", "Object version is exhausted."))?;
    let e = before.origin.external.as_ref();
    c.execute("INSERT INTO annotation_tombstones VALUES(?1,?2,?3,?4,?5,?6,?7,?8) ON CONFLICT(object_id) DO UPDATE SET version=excluded.version,actor=excluded.actor,snapshot_json=excluded.snapshot_json",params![before.object_id,before.image_id,before.content_version,version as i64,actor,serde_json::to_string(before).map_err(|_|invalid_payload())?,e.map(|v|&v.namespace),e.map(|v|&v.id)]).map_err(db_error)?;
    Ok(())
}
pub(crate) fn tombstone(
    c: &Connection,
    id: &str,
) -> Result<Option<(ObjectRecord, u64, String)>, ProtocolError> {
    let row: Option<(String, i64, String)> = c
        .query_row(
            "SELECT snapshot_json,version,actor FROM annotation_tombstones WHERE object_id=?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(db_error)?;
    row.map(|(s, v, a)| {
        Ok((
            serde_json::from_str(&s)
                .map_err(|_| error("invalid_project", "Tombstone record is malformed."))?,
            v as u64,
            a,
        ))
    })
    .transpose()
}
fn overlaps(a: BBox, b: BBox) -> bool {
    a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
}
pub(crate) fn ambiguous(
    c: &Connection,
    image: &str,
    token: &str,
    bbox: BBox,
    exclude: Option<&str>,
) -> Result<bool, ProtocolError> {
    let mut q = c
        .prepare(&format!(
            "{} WHERE o.image_id=?1 AND o.content_version=?2",
            crate::annotations::OBJECT_SELECT
        ))
        .map_err(db_error)?;
    let existing = q
        .query_map(params![image, token], crate::annotations::object_row)
        .map_err(db_error)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_error)?;
    if existing
        .iter()
        .any(|o| exclude != Some(o.object_id.as_str()) && overlaps(o.bbox, bbox))
    {
        return Ok(true);
    }
    let mut q=c.prepare("SELECT snapshot_json FROM annotation_tombstones WHERE image_id=?1 AND content_version=?2").map_err(db_error)?;
    for s in q
        .query_map(params![image, token], |r| r.get::<_, String>(0))
        .map_err(db_error)?
    {
        let o: ObjectRecord = serde_json::from_str(&s.map_err(db_error)?)
            .map_err(|_| error("invalid_project", "Tombstone record is malformed."))?;
        if exclude != Some(o.object_id.as_str()) && overlaps(o.bbox, bbox) {
            return Ok(true);
        }
    }
    Ok(false)
}
