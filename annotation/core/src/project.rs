use crate::protocol::ProtocolError;
use crate::store;
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};

pub const SCHEMA_VERSION: u32 = 3;
pub const MAX_PATH_BYTES: usize = 4096;

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectLocation {
    pub workspace_root: String,
    pub management_directory: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct ProjectInfo {
    pub project_id: String,
    pub workspace_root: String,
    pub management_directory: String,
    pub schema_version: u32,
    pub revision: u64,
}
/// Canonical identities only; never opens or initializes project storage.
pub fn resolve(location: ProjectLocation) -> Result<ProjectLocation, ProtocolError> {
    let (root, management) = locations(&location)?;
    Ok(ProjectLocation {
        workspace_root: path_text(&root)?,
        management_directory: Some(path_text(&management)?),
    })
}

pub(crate) fn error(code: &str, message: &str) -> ProtocolError {
    ProtocolError {
        code: code.into(),
        message: message.into(),
    }
}
pub(crate) fn invalid_payload() -> ProtocolError {
    error(
        "invalid_payload",
        "Operation payload does not match the supported schema or limits.",
    )
}
pub(crate) fn valid_path(value: &str) -> bool {
    !value.is_empty() && value.len() <= MAX_PATH_BYTES && !value.chars().any(char::is_control)
}
pub(crate) fn path_text(path: &Path) -> Result<String, ProtocolError> {
    path.to_str()
        .filter(|s| valid_path(s))
        .map(str::to_owned)
        .ok_or_else(invalid_payload)
}

// Canonicalize the existing prefix, then normalize missing suffixes. This keeps
// a source's path identity stable when the file later disappears.
pub(crate) fn resolve_path(path: &Path) -> Result<PathBuf, ProtocolError> {
    if let Ok(canonical) = std::fs::canonicalize(path) {
        return Ok(canonical);
    }
    let mut prefix = path;
    let mut suffix = Vec::new();
    while !prefix.exists() {
        let last = prefix
            .components()
            .next_back()
            .ok_or_else(invalid_payload)?;
        suffix.push(last.as_os_str().to_os_string());
        prefix = prefix.parent().ok_or_else(invalid_payload)?;
    }
    let mut result = std::fs::canonicalize(prefix).map_err(|_| invalid_payload())?;
    for name in suffix.into_iter().rev() {
        result.push(name);
    }
    let mut normalized = PathBuf::new();
    for part in result.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            _ => normalized.push(part.as_os_str()),
        }
    }
    Ok(normalized)
}

pub(crate) fn locations(location: &ProjectLocation) -> Result<(PathBuf, PathBuf), ProtocolError> {
    if !valid_path(&location.workspace_root) {
        return Err(invalid_payload());
    }
    let root = std::fs::canonicalize(&location.workspace_root)
        .ok()
        .filter(|p| p.is_dir())
        .ok_or_else(|| {
            error(
                "invalid_workspace",
                "Workspace root must be an existing directory.",
            )
        })?;
    path_text(&root)?;
    let management = match &location.management_directory {
        None => root.join(".annotai"),
        Some(value) => {
            if !valid_path(value) {
                return Err(invalid_payload());
            }
            let p = Path::new(value);
            if p.is_absolute() {
                p.to_path_buf()
            } else {
                root.join(p)
            }
        }
    };
    let management = resolve_path(&management)?;
    path_text(&management)?;
    if management.exists() && !management.is_dir() {
        return Err(error(
            "invalid_management_directory",
            "Management location must be a directory.",
        ));
    }
    Ok((root, management))
}

pub fn create(
    location: ProjectLocation,
    expected_id: Option<&str>,
) -> Result<ProjectInfo, ProtocolError> {
    store::create(&location, expected_id)
}
pub fn open(
    location: ProjectLocation,
    expected_id: Option<&str>,
) -> Result<ProjectInfo, ProtocolError> {
    Ok(store::open(&location, expected_id, false)?.info)
}

pub fn upgrade(
    location: ProjectLocation,
    expected_id: Option<&str>,
) -> Result<ProjectInfo, ProtocolError> {
    store::upgrade(&location, expected_id)
}
