use crate::project::{self, error, invalid_payload, path_text, ProjectLocation};
use crate::protocol::ProtocolError;
use crate::store::{self, db_error};
use image::{ImageDecoder, ImageError, ImageFormat, ImageReader, Limits};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{Cursor, Read};
use std::path::Path;

pub const MAX_BATCH_SIZE: usize = 200;
pub const DEFAULT_PAGE_SIZE: u32 = 100;
pub const MAX_PAGE_SIZE: u32 = 200;
pub const MAX_SOURCE_BYTES: u64 = 33_554_432;
pub const MAX_DECODE_BYTES: u64 = 134_217_728;
pub const MAX_IMAGE_DIMENSION: u32 = 32768;

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct IndexRequest {
    pub workspace_root: String,
    pub management_directory: Option<String>,
    pub paths: Vec<String>,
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
pub struct ImageRecord {
    pub image_id: String,
    pub source_id: String,
    pub source_path: String,
    pub raw_width: Option<u32>,
    pub raw_height: Option<u32>,
    pub display_width: Option<u32>,
    pub display_height: Option<u32>,
    pub orientation: Option<u8>,
    pub coordinate_basis: String,
    pub status: String,
    pub reason: Option<String>,
    #[serde(default)]
    pub content_version: Option<String>,
}
#[derive(Debug, Deserialize, Serialize)]
pub struct IndexResult {
    pub project_id: String,
    pub revision: u64,
    pub entries: Vec<ImageRecord>,
}
#[derive(Debug, Deserialize, Serialize)]
pub struct ImagePage {
    pub project_id: String,
    pub revision: u64,
    pub images: Vec<ImageRecord>,
    pub next_cursor: Option<String>,
}

pub(crate) fn digest(parts: &[&[u8]]) -> String {
    let mut h = Sha256::new();
    for part in parts {
        h.update((part.len() as u64).to_le_bytes());
        h.update(part);
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}
pub(crate) fn source_bytes(path: &Path) -> Result<Vec<u8>, &'static str> {
    if std::fs::metadata(path).is_ok_and(|metadata| !metadata.is_file()) {
        return Err("source_not_file");
    }
    let file = std::fs::File::open(path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            "source_missing"
        } else {
            "source_unreadable"
        }
    })?;
    let metadata = file.metadata().map_err(|_| "source_unreadable")?;
    if !metadata.is_file() {
        return Err("source_not_file");
    }
    if metadata.len() > MAX_SOURCE_BYTES {
        return Err("source_too_large");
    }
    let mut bytes = Vec::new();
    file.take(MAX_SOURCE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "source_unreadable")?;
    if bytes.len() as u64 > MAX_SOURCE_BYTES {
        return Err("source_too_large");
    }
    Ok(bytes)
}
fn unavailable(record: &mut ImageRecord, reason: &str) {
    record.status = "unavailable".into();
    record.reason = Some(reason.into());
}
fn image_error(e: ImageError) -> &'static str {
    match e {
        ImageError::Limits(_) => "decode_limit",
        ImageError::Unsupported(_) => "unsupported_format",
        _ => "decode_failed",
    }
}
fn inspect(record: &mut ImageRecord, bytes: &[u8]) -> Result<(), &'static str> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| "decode_failed")?;
    if !matches!(reader.format(), Some(ImageFormat::Jpeg | ImageFormat::Png)) {
        return Err(
            if Path::new(&record.source_path)
                .extension()
                .and_then(|s| s.to_str())
                .is_some_and(|s| {
                    ["png", "jpg", "jpeg"]
                        .iter()
                        .any(|e| s.eq_ignore_ascii_case(e))
                })
            {
                "decode_failed"
            } else {
                "unsupported_format"
            },
        );
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_DIMENSION);
    limits.max_image_height = Some(MAX_IMAGE_DIMENSION);
    limits.max_alloc = Some(MAX_DECODE_BYTES);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(image_error)?;
    let (w, h) = decoder.dimensions();
    record.raw_width = Some(w);
    record.raw_height = Some(h);
    if decoder.total_bytes() > MAX_DECODE_BYTES {
        return Err("decode_limit");
    }
    let exif = decoder.exif_metadata().map_err(image_error)?;
    // Conservatively reject EXIF chunks with no provable orientation, rather
    // than accepting the decoder's fallback-to-identity for malformed metadata.
    record.orientation = match exif {
        None => Some(1),
        Some(chunk) => image::metadata::Orientation::from_exif_chunk(&chunk).map(|o| o.to_exif()),
    };
    if let Some(o) = record.orientation {
        let swap = o >= 5;
        record.display_width = Some(if swap { h } else { w });
        record.display_height = Some(if swap { w } else { h });
    }
    let _decoded = image::DynamicImage::from_decoder(decoder).map_err(image_error)?;
    match record.orientation {
        None => Err("orientation_unknown"),
        Some(1) => Ok(()),
        Some(_) => Err("orientation_transform_unavailable"),
    }
}

pub fn index(
    request: IndexRequest,
    project_id: Option<&str>,
) -> Result<IndexResult, ProtocolError> {
    if request.paths.len() > MAX_BATCH_SIZE || request.paths.iter().any(|s| !project::valid_path(s))
    {
        return Err(invalid_payload());
    }
    let location = ProjectLocation {
        workspace_root: request.workspace_root,
        management_directory: request.management_directory,
    };
    let store = store::open(&location, project_id, true)?;
    store::require_v4(&store)?;
    if project_id.is_none() {
        return Err(error(
            "project_id_required",
            "This operation requires a project ID.",
        ));
    }
    let root = Path::new(&store.info.workspace_root);
    // Resolve/validate the full batch before the transaction writes anything.
    let paths: Vec<String> = request
        .paths
        .iter()
        .map(|s| {
            let p = Path::new(s);
            let path = if p.is_absolute() {
                p.to_path_buf()
            } else {
                root.join(p)
            };
            path_text(&project::resolve_path(&path)?)
        })
        .collect::<Result<_, _>>()?;
    // store::open holds the immediate transaction; connection drop rolls back
    // every pending insert on any error before the explicit commit below.
    let tx = &store.connection;
    let mut entries = Vec::new();
    for path in paths {
        // Windows paths are case insensitive in the supported workspace mode.
        // Never case-fold paths on platforms with case-sensitive identities.
        #[cfg(windows)]
        let identity = path.to_lowercase();
        #[cfg(not(windows))]
        let identity = path.clone();
        let source_id = digest(&[
            b"source-v1",
            store.info.project_id.as_bytes(),
            identity.as_bytes(),
        ]);
        let image_id = digest(&[
            b"image-v1",
            store.info.project_id.as_bytes(),
            identity.as_bytes(),
        ]);
        let mut record = ImageRecord {
            image_id,
            source_id,
            source_path: path,
            raw_width: None,
            raw_height: None,
            display_width: None,
            display_height: None,
            orientation: None,
            coordinate_basis: "raw_pixels".into(),
            status: "ready".into(),
            reason: None,
            content_version: None,
        };
        let fingerprint = match source_bytes(Path::new(&record.source_path)) {
            Ok(bytes) => {
                if let Err(reason) = inspect(&mut record, &bytes) {
                    unavailable(&mut record, reason);
                }
                Some(digest(&[b"content-v1", &bytes]))
            }
            Err(reason) => {
                unavailable(&mut record, reason);
                None
            }
        };
        record.content_version = fingerprint.clone();
        tx.execute("INSERT INTO sources(source_id,project_id,source_path,fingerprint) VALUES(?1,?2,?3,?4) ON CONFLICT(source_id) DO UPDATE SET fingerprint=excluded.fingerprint",params![record.source_id,store.info.project_id,record.source_path,fingerprint]).map_err(db_error)?;
        tx.execute("INSERT INTO images(image_id,source_id,raw_width,raw_height,orientation,status,reason) VALUES(?1,?2,?3,?4,?5,?6,?7) ON CONFLICT(image_id) DO UPDATE SET raw_width=excluded.raw_width,raw_height=excluded.raw_height,orientation=excluded.orientation,status=excluded.status,reason=excluded.reason",params![record.image_id,record.source_id,record.raw_width,record.raw_height,record.orientation,record.status,record.reason]).map_err(db_error)?;
        entries.push(record);
    }
    if !entries.is_empty() {
        tx.execute(
            "UPDATE project SET revision=revision+1 WHERE singleton=1",
            [],
        )
        .map_err(db_error)?;
    }
    let revision: i64 = tx
        .query_row("SELECT revision FROM project WHERE singleton=1", [], |r| {
            r.get(0)
        })
        .map_err(db_error)?;
    tx.execute_batch("COMMIT").map_err(db_error)?;
    Ok(IndexResult {
        project_id: store.info.project_id,
        revision: revision as u64,
        entries,
    })
}

struct PageSnapshot {
    project_id: String,
    revision: u64,
    items: Vec<(ImageRecord, Option<String>)>,
    next_cursor: Option<String>,
}

fn materialize_page(
    request: ListRequest,
    project_id: Option<&str>,
) -> Result<PageSnapshot, ProtocolError> {
    let limit = request.limit.unwrap_or(DEFAULT_PAGE_SIZE);
    if limit == 0 || limit > MAX_PAGE_SIZE {
        return Err(invalid_payload());
    }
    let location = ProjectLocation {
        workspace_root: request.workspace_root,
        management_directory: request.management_directory,
    };
    let store = store::open(&location, project_id, false)?;
    if project_id.is_none() {
        return Err(error(
            "project_id_required",
            "This operation requires a project ID.",
        ));
    }
    let prefix = format!("v1:{}:", store.info.project_id);
    let after = match request.cursor {
        None => String::new(),
        Some(cursor) => {
            let id = cursor
                .strip_prefix(&prefix)
                .filter(|id| id.len() == 64 && id.bytes().all(|b| b.is_ascii_hexdigit()))
                .ok_or_else(invalid_payload)?;
            let exists: bool = store
                .connection
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM images WHERE image_id=?1)",
                    [id],
                    |r| r.get(0),
                )
                .map_err(db_error)?;
            if !exists {
                return Err(invalid_payload());
            }
            id.to_owned()
        }
    };
    let mut query=store.connection.prepare("SELECT i.image_id,i.source_id,s.source_path,i.raw_width,i.raw_height,i.orientation,i.status,i.reason,s.fingerprint FROM images i JOIN sources s ON s.source_id=i.source_id WHERE s.project_id=?1 AND i.image_id>?2 ORDER BY i.image_id LIMIT ?3").map_err(db_error)?;
    let rows = query
        .query_map(params![store.info.project_id, after, limit + 1], |r| {
            let w: Option<u32> = r.get(3)?;
            let h: Option<u32> = r.get(4)?;
            let o: Option<u8> = r.get(5)?;
            Ok((
                ImageRecord {
                    image_id: r.get(0)?,
                    source_id: r.get(1)?,
                    source_path: r.get(2)?,
                    raw_width: w,
                    raw_height: h,
                    orientation: o,
                    display_width: o.and_then(|o| if o >= 5 { h } else { w }),
                    display_height: o.and_then(|o| if o >= 5 { w } else { h }),
                    coordinate_basis: "raw_pixels".into(),
                    status: r.get(6)?,
                    reason: r.get(7)?,
                    content_version: r.get(8)?,
                },
                r.get::<_, Option<String>>(8)?,
            ))
        })
        .map_err(db_error)?;
    let mut items = rows.collect::<Result<Vec<_>, _>>().map_err(db_error)?;
    let more = items.len() > limit as usize;
    items.truncate(limit as usize);
    let next_cursor = if more {
        items.last().map(|(r, _)| format!("{prefix}{}", r.image_id))
    } else {
        None
    };
    drop(query);
    let project_id = store.info.project_id;
    let revision = store.info.revision;
    // The read-only transaction and connection end here. Source hashing must
    // not retain a rollback-journal reader lock or block writer commits.
    drop(store.connection);
    Ok(PageSnapshot {
        project_id,
        revision,
        items,
        next_cursor,
    })
}

fn check_source(image: &mut ImageRecord, fingerprint: Option<&str>) {
    match source_bytes(Path::new(&image.source_path)) {
        Err(reason) => unavailable(image, reason),
        Ok(bytes) => {
            if fingerprint != Some(digest(&[b"content-v1", &bytes]).as_str()) {
                unavailable(image, "source_changed");
            }
        }
    }
}

pub fn list(request: ListRequest, project_id: Option<&str>) -> Result<ImagePage, ProtocolError> {
    let snapshot = materialize_page(request, project_id)?;
    let mut images = Vec::new();
    for (mut image, fingerprint) in snapshot.items {
        check_source(&mut image, fingerprint.as_deref());
        images.push(image);
    }
    Ok(ImagePage {
        project_id: snapshot.project_id,
        revision: snapshot.revision,
        images,
        next_cursor: snapshot.next_cursor,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    #[test]
    fn writer_commits_during_page_source_checks_without_waiting_for_them() {
        let started = Instant::now();
        let root = std::env::temp_dir().join(format!(
            "annotai-page-lock-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        struct Cleanup(std::path::PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(root.clone());
        for name in ["one.png", "two.png"] {
            image::RgbImage::from_pixel(2, 3, image::Rgb([1, 2, 3]))
                .save(root.join(name))
                .unwrap();
        }
        let workspace_root = root.to_str().unwrap().to_owned();
        let info = project::create(
            ProjectLocation {
                workspace_root: workspace_root.clone(),
                management_directory: None,
            },
            None,
        )
        .unwrap();
        index(
            IndexRequest {
                workspace_root: workspace_root.clone(),
                management_directory: None,
                paths: vec!["one.png".into(), "two.png".into()],
            },
            Some(&info.project_id),
        )
        .unwrap();
        let mut snapshot = materialize_page(
            ListRequest {
                workspace_root,
                management_directory: None,
                cursor: None,
                limit: Some(1),
            },
            Some(&info.project_id),
        )
        .unwrap();
        assert_eq!(snapshot.revision, 1);
        assert!(snapshot.next_cursor.is_some());
        let (record, fingerprint) = &mut snapshot.items[0];
        check_source(record, fingerprint.as_deref());
        assert_eq!(record.status, "ready");
        // Pause the actual production source-check phase after one check. A
        // separate rollback-journal writer must commit before it resumes.
        let db = root.join(".annotai/project.sqlite3");
        let writer = std::thread::spawn(move || {
            let c = rusqlite::Connection::open(db).unwrap();
            assert_eq!(
                c.query_row("PRAGMA journal_mode", [], |r| r.get::<_, String>(0))
                    .unwrap(),
                "delete"
            );
            c.busy_timeout(Duration::from_millis(200)).unwrap();
            c.execute_batch("BEGIN IMMEDIATE; UPDATE project SET revision=revision+1; COMMIT")?;
            c.query_row("SELECT revision FROM project", [], |r| r.get::<_, i64>(0))
        });
        let committed = writer.join().unwrap();
        assert!(
            committed.is_ok(),
            "writer commit must not wait for source checks: {committed:?}"
        );
        assert_eq!(committed.unwrap(), 2);
        std::fs::write(&record.source_path, b"changed during page verification").unwrap();
        check_source(record, fingerprint.as_deref());
        assert_eq!(record.reason.as_deref(), Some("source_changed"));
        assert_eq!(
            snapshot.revision, 1,
            "page revision remains its materialized snapshot"
        );
        eprintln!(
            "page-source concurrency regression elapsed: {:?}",
            started.elapsed()
        );
    }
}
