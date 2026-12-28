//! Explicit, bounded single-image change files; no scanner or format inference.
use crate::annotations::{self, Actor, ApplyReport, Change, ChangeSet};
use crate::project::{self, error, invalid_payload, ProjectLocation};
use crate::protocol::ProtocolError;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::Path;

pub const MAX_BATCH_FILE_BYTES: u64 = 1_048_576;
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FileRequest {
    pub workspace_root: String,
    pub management_directory: Option<String>,
    pub path: String,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FileBatch {
    pub submission_id: String,
    pub image_id: String,
    pub content_version: String,
    pub operations: Vec<Change>,
}

pub fn apply_file(
    request: FileRequest,
    project_id: Option<&str>,
    actor: Actor,
) -> Result<FileReport, ProtocolError> {
    crate::store::require_id(project_id)?;
    if !project::valid_path(&request.path) {
        return Err(invalid_payload());
    }
    let location = ProjectLocation {
        workspace_root: request.workspace_root,
        management_directory: request.management_directory,
    };
    // Validate project identity before accessing the explicitly authorized file.
    let info = project::open(
        ProjectLocation {
            workspace_root: location.workspace_root.clone(),
            management_directory: location.management_directory.clone(),
        },
        project_id,
    )?;
    if info.schema_version < 3 {
        return Err(error(
            "upgrade_required",
            "Explicit project.upgrade is required for this operation.",
        ));
    }
    let path = Path::new(&request.path);
    let path = if path.is_absolute() {
        path.to_path_buf()
    } else {
        Path::new(&info.workspace_root).join(path)
    };
    let unreadable = || {
        error(
            "batch_file_unreadable",
            "Unable to read the specified batch file.",
        )
    };
    if !std::fs::metadata(&path)
        .map_err(|_| unreadable())?
        .is_file()
    {
        return Err(unreadable());
    }
    let file = std::fs::File::open(path).map_err(|_| unreadable())?;
    let metadata = file.metadata().map_err(|_| unreadable())?;
    if !metadata.is_file() {
        return Err(unreadable());
    }
    let too_large = || {
        error(
            "batch_file_too_large",
            "Batch file exceeds the 1 MiB limit.",
        )
    };
    if metadata.len() > MAX_BATCH_FILE_BYTES {
        return Err(too_large());
    }
    let mut bytes = Vec::new();
    file.take(MAX_BATCH_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| unreadable())?;
    if bytes.len() as u64 > MAX_BATCH_FILE_BYTES {
        return Err(too_large());
    }
    let batch: FileBatch = serde_json::from_slice(&bytes).map_err(|_| invalid_payload())?;
    let image_id = batch.image_id.clone();
    let content_version = batch.content_version.clone();
    let outcome = annotations::apply_changes(
        ChangeSet {
            submission_id: batch.submission_id,
            workspace_root: location.workspace_root,
            management_directory: location.management_directory,
            image_id: batch.image_id,
            content_version: batch.content_version,
            operations: batch.operations,
        },
        project_id,
        actor,
    )?;
    Ok(FileReport {
        outcome,
        image_id,
        content_version,
    })
}
#[derive(Debug, Deserialize, Serialize)]
pub struct FileReport {
    #[serde(flatten)]
    pub outcome: ApplyReport,
    pub image_id: String,
    pub content_version: String,
}
