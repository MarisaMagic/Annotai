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
#[derive(Debug, Deserialize, Serialize, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub struct Crop {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ViewRequest {
    pub workspace_root: String,
    pub management_directory: Option<String>,
    pub image_id: String,
    pub content_version: String,
    pub max_side: Option<u32>,
    pub crop: Option<Crop>,
    #[serde(default)]
    pub overlay: bool,
}
#[derive(Debug, Deserialize, Serialize)]
pub struct View {
    #[serde(flatten)]
    pub preview: Preview,
    pub raw_origin: [u32; 2],
    pub raw_extent: [u32; 2],
    pub coordinate_basis: String,
    pub overlay: bool,
    pub overlay_objects: usize,
}
pub fn preview(
    request: PreviewRequest,
    project_id: Option<&str>,
) -> Result<Preview, ProtocolError> {
    Ok(render(request, project_id, None, false)?.preview)
}
pub fn view(request: ViewRequest, project_id: Option<&str>) -> Result<View, ProtocolError> {
    render(
        PreviewRequest {
            workspace_root: request.workspace_root,
            management_directory: request.management_directory,
            image_id: request.image_id,
            content_version: request.content_version,
            max_side: request.max_side,
        },
        project_id,
        request.crop,
        request.overlay,
    )
}
fn render(
    request: PreviewRequest,
    project_id: Option<&str>,
    crop: Option<Crop>,
    overlay: bool,
) -> Result<View, ProtocolError> {
    let side = request.max_side.unwrap_or(2048);
    if !(1..=4096).contains(&side) {
        return Err(invalid_payload());
    }
    let store = crate::store::open(
        &ProjectLocation {
            workspace_root: request.workspace_root.clone(),
            management_directory: request.management_directory.clone(),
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
    let region = crop.unwrap_or(Crop {
        x: 0,
        y: 0,
        width: source.width,
        height: source.height,
    });
    if region.width == 0
        || region.height == 0
        || region
            .x
            .checked_add(region.width)
            .is_none_or(|end| end > source.width)
        || region
            .y
            .checked_add(region.height)
            .is_none_or(|end| end > source.height)
    {
        return Err(invalid_payload());
    }
    // Ordinary core queries, checked revision across pages; never GUI-supplied geometry.
    let mut objects = Vec::new();
    if overlay {
        let mut cursor = None;
        loop {
            let page = crate::annotations::list(
                crate::annotations::ListRequest {
                    workspace_root: request.workspace_root.clone(),
                    management_directory: request.management_directory.clone(),
                    image_id: request.image_id.clone(),
                    content_version: request.content_version.clone(),
                    cursor,
                    limit: Some(200),
                },
                project_id,
            )?;
            if page.revision != revision {
                return Err(error(
                    "view_changed",
                    "Project changed during view; request a fresh view.",
                ));
            }
            objects.extend(page.objects);
            if objects.len() > 1000 || (objects.len() == 1000 && page.next_cursor.is_some()) {
                return Err(error(
                    "preview_limit",
                    "Overlay exceeds 1000 objects; use paged queries or an unoverlaid view.",
                ));
            }
            cursor = page.next_cursor;
            if cursor.is_none() {
                break;
            }
        }
    }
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
    let decoded = if crop.is_some() {
        decoded.crop_imm(region.x, region.y, region.width, region.height)
    } else {
        decoded
    };
    let mut size = side;
    loop {
        let mut preview = decoded.thumbnail(size.min(region.width), size.min(region.height));
        if overlay {
            paint_boxes(&mut preview, &objects, region);
        }
        let mut output = BoundedOutput(Cursor::new(Vec::new()));
        let format = if decoded.has_alpha() {
            ImageFormat::Png
        } else {
            ImageFormat::Jpeg
        };
        let encoded_result = preview.write_to(&mut output, format);
        let encoded = output.0.into_inner();
        if encoded_result.is_ok() {
            return Ok(View {
                raw_origin: [region.x, region.y],
                raw_extent: [region.width, region.height],
                coordinate_basis: "raw_pixels".into(),
                overlay,
                overlay_objects: objects.len(),
                preview: Preview {
                    project_id: id,
                    revision,
                    image_id: request.image_id,
                    content_version: request.content_version,
                    raw_width: source.width,
                    raw_height: source.height,
                    width: preview.width(),
                    height: preview.height(),
                    raw_per_preview: [
                        region.width as f64 / preview.width() as f64,
                        region.height as f64 / preview.height() as f64,
                    ],
                    format: if format == ImageFormat::Png {
                        "png"
                    } else {
                        "jpeg"
                    }
                    .into(),
                    encoded,
                },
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
fn paint_boxes(
    preview: &mut image::DynamicImage,
    objects: &[crate::annotations::ObjectRecord],
    region: Crop,
) {
    use image::GenericImage;
    let sx = preview.width() as f64 / region.width as f64;
    let sy = preview.height() as f64 / region.height as f64;
    for object in objects {
        let crate::geometry::BBox(x, y, w, h) = object.bbox;
        // Draw only real box edges, not fabricated edges along crop boundaries.
        let left = ((x - region.x as f64) * sx).floor() as i64;
        let top = ((y - region.y as f64) * sy).floor() as i64;
        let right = ((x + w - region.x as f64) * sx).ceil() as i64 - 1;
        let bottom = ((y + h - region.y as f64) * sy).ceil() as i64 - 1;
        let color = image::Rgba(if object.protected {
            [255, 180, 0, 255]
        } else {
            [0, 255, 80, 255]
        });
        for px in left.max(0)..=right.min(preview.width() as i64 - 1) {
            for py in [top, bottom] {
                if py >= 0 && py < preview.height() as i64 {
                    preview.put_pixel(px as u32, py as u32, color);
                }
            }
        }
        for py in top.max(0)..=bottom.min(preview.height() as i64 - 1) {
            for px in [left, right] {
                if px >= 0 && px < preview.width() as i64 {
                    preview.put_pixel(px as u32, py as u32, color);
                }
            }
        }
    }
}
