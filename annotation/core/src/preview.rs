//! Read-only preview of one indexed identity. Never accepts an arbitrary path.
use crate::project::{error, invalid_payload, ProjectLocation};
use crate::protocol::ProtocolError;
use image::{ImageDecoder, ImageFormat, ImageReader, Limits};
use serde::{Deserialize, Serialize};
use std::io::{Cursor, Seek, SeekFrom, Write};

pub const MAX_PREVIEW_BYTES: usize = 450_000;
struct BoundedOutput(Cursor<Vec<u8>>);
impl Write for BoundedOutput {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if self.0.position().saturating_add(bytes.len() as u64) > MAX_PREVIEW_BYTES as u64 {
            return Err(std::io::Error::other("preview output limit"));
        }
        self.0.write(bytes)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
impl Seek for BoundedOutput {
    fn seek(&mut self, position: SeekFrom) -> std::io::Result<u64> {
        self.0.seek(position)
    }
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PreviewRequest {
    pub workspace_root: String,
    pub management_directory: Option<String>,
    pub image_id: String,
    pub content_version: String,
    pub max_side: Option<u32>,
}
#[derive(Debug, Deserialize, Serialize)]
pub struct Preview {
    pub project_id: String,
    pub revision: u64,
    pub image_id: String,
    pub content_version: String,
    pub raw_width: u32,
    pub raw_height: u32,
    pub width: u32,
    pub height: u32,
    /// Full-frame preview; raw point = preview point * raw_size / decoded_size.
    pub raw_per_preview: [f64; 2],
    pub format: String,
    pub encoded: Vec<u8>,
}
pub fn preview(
    request: PreviewRequest,
    project_id: Option<&str>,
) -> Result<Preview, ProtocolError> {
    let side = request.max_side.unwrap_or(2048);
    if !(1..=4096).contains(&side) {
        return Err(invalid_payload());
    }
    let store = crate::store::open(
        &ProjectLocation {
            workspace_root: request.workspace_root,
            management_directory: request.management_directory,
        },
        project_id,
        false,
    )?;
    if project_id.is_none() {
        return Err(error(
            "project_id_required",
            "This operation requires a project ID.",
        ));
    }
    let source = crate::annotations::source(&store, &request.image_id, &request.content_version)?;
    let id = store.info.project_id.clone();
    let revision = store.info.revision;
    drop(store);
    let bytes = crate::images::source_bytes(std::path::Path::new(&source.path))
        .map_err(|_| error("image_unavailable", "Image source is unavailable."))?;
    if crate::images::digest(&[b"content-v1", &bytes]) != source.fingerprint {
        return Err(error(
            "source_changed",
            "Source changed; explicitly reindex before editing.",
        ));
    }
    let mut reader = ImageReader::new(Cursor::new(&bytes))
        .with_guessed_format()
        .map_err(|_| invalid_payload())?;
    if !matches!(reader.format(), Some(ImageFormat::Png | ImageFormat::Jpeg)) {
        return Err(invalid_payload());
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(crate::images::MAX_IMAGE_DIMENSION);
    limits.max_image_height = Some(crate::images::MAX_IMAGE_DIMENSION);
    limits.max_alloc = Some(crate::images::MAX_DECODE_BYTES);
    reader.limits(limits);
    let decoder = reader
        .into_decoder()
        .map_err(|_| error("decode_failed", "Preview decode failed."))?;
    if decoder.total_bytes() > crate::images::MAX_DECODE_BYTES
        || decoder.dimensions() != (source.width, source.height)
    {
        return Err(error("decode_limit", "Preview decode exceeds limits."));
    }
    let decoded = image::DynamicImage::from_decoder(decoder)
        .map_err(|_| error("decode_failed", "Preview decode failed."))?;
    let mut size = side;
    loop {
        let preview = decoded.thumbnail(size.min(source.width), size.min(source.height));
        let mut output = BoundedOutput(Cursor::new(Vec::new()));
        let format = if decoded.has_alpha() {
            ImageFormat::Png
        } else {
            ImageFormat::Jpeg
        };
        let encoded_result = preview.write_to(&mut output, format);
        let encoded = output.0.into_inner();
        if encoded_result.is_ok() {
            return Ok(Preview {
                project_id: id,
                revision,
                image_id: request.image_id,
                content_version: request.content_version,
                raw_width: source.width,
                raw_height: source.height,
                width: preview.width(),
                height: preview.height(),
                raw_per_preview: [
                    source.width as f64 / preview.width() as f64,
                    source.height as f64 / preview.height() as f64,
                ],
                format: if format == ImageFormat::Png {
                    "png"
                } else {
                    "jpeg"
                }
                .into(),
                encoded,
            });
        }
        if size <= 64 {
            return Err(error(
                "preview_limit",
                "Preview output exceeds the bounded response budget.",
            ));
        }
        size = (size / 2).max(64);
    }
}
