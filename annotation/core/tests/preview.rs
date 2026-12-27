use annotai_core::{execute, Request};
use serde_json::{json, Value};
fn call(op: &str, payload: Value, id: Option<&str>) -> Value {
    serde_json::to_value(execute(Request {
        version: 1,
        request_id: "preview-test".into(),
        operation: op.into(),
        project_id: id.map(str::to_owned),
        payload,
    }))
    .unwrap()
}
#[test]
fn preview_is_indexed_bounded_readonly_and_validates_source_token() {
    let root = std::env::temp_dir().join(format!(
        "annotai-preview-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&root).unwrap();
    let source = root.join("wide.png");
    image::RgbImage::from_pixel(600, 400, image::Rgb([12, 34, 56]))
        .save(&source)
        .unwrap();
    let original = std::fs::read(&source).unwrap();
    let workspace = root.join("workspace");
    std::fs::create_dir(&workspace).unwrap();
    let p = call("project.create", json!({"workspace_root":workspace}), None);
    let id = p["result"]["project_id"].as_str().unwrap();
    let index = call(
        "images.index",
        json!({"workspace_root":workspace,"paths":[source]}),
        Some(id),
    );
    let image = &index["result"]["entries"][0];
    let payload = json!({"workspace_root":workspace,"image_id":image["image_id"],"content_version":image["content_version"],"max_side":256});
    let result = call("images.preview", payload.clone(), Some(id));
    assert_eq!(result["ok"], true, "{result}");
    assert_eq!(result["result"]["raw_width"], 600);
    assert_eq!(result["result"]["width"], 256);
    assert_eq!(result["result"]["height"], 171);
    let bytes: Vec<u8> = serde_json::from_value(result["result"]["encoded"].clone()).unwrap();
    let decoded = image::load_from_memory(&bytes).unwrap();
    assert_eq!((decoded.width(), decoded.height()), (256, 171));
    assert!(serde_json::to_vec(&result).unwrap().len() < 2_000_000);
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_annotai-core"))
        .args(["--actor", "human"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    use std::io::Write;
    child.stdin.take().unwrap().write_all(serde_json::to_string(&json!({"version":1,"request_id":"preview-child","operation":"images.preview","project_id":id,"payload":payload})).unwrap().as_bytes()).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    assert!(output.stdout.len() < 2_000_000);
    let response: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(response["result"]["width"], 256);
    assert_eq!(std::fs::read(&source).unwrap(), original);
    let mut excessive = payload.clone();
    excessive["max_side"] = json!(4097);
    assert_eq!(
        call("images.preview", excessive, Some(id))["error"]["code"],
        "invalid_payload"
    );
    image::RgbImage::from_pixel(600, 400, image::Rgb([1, 2, 3]))
        .save(&source)
        .unwrap();
    assert_eq!(
        call("images.preview", payload, Some(id))["error"]["code"],
        "source_changed"
    );
    assert_eq!(
        call(
            "project.open",
            json!({"workspace_root":workspace}),
            Some(id)
        )["result"]["revision"],
        1
    );
    std::fs::remove_dir_all(root).unwrap();
}
#[test]
fn preview_refuses_arbitrary_paths_and_unproven_orientation() {
    let root = std::env::temp_dir().join(format!(
        "annotai-preview-orientation-{}",
        std::process::id()
    ));
    std::fs::create_dir(&root).unwrap();
    let source = root.join("rotated.jpg");
    image::RgbImage::from_pixel(7, 3, image::Rgb([1, 2, 3]))
        .save(&source)
        .unwrap();
    let original = std::fs::read(&source).unwrap();
    let mut exif = b"Exif\0\0II\x2a\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".to_vec();
    exif.extend_from_slice(&6_u16.to_le_bytes());
    exif.extend_from_slice(&[0; 6]);
    let mut bytes = vec![0xff, 0xd8, 0xff, 0xe1];
    bytes.extend_from_slice(&((exif.len() + 2) as u16).to_be_bytes());
    bytes.extend(exif);
    bytes.extend_from_slice(&original[2..]);
    std::fs::write(&source, bytes).unwrap();
    let p = call("project.create", json!({"workspace_root":root}), None);
    let id = p["result"]["project_id"].as_str().unwrap();
    let indexed = call(
        "images.index",
        json!({"workspace_root":root,"paths":[source]}),
        Some(id),
    );
    let record = &indexed["result"]["entries"][0];
    let payload = json!({"workspace_root":root,"image_id":record["image_id"],"content_version":record["content_version"]});
    assert_eq!(
        call("images.preview", payload.clone(), Some(id))["error"]["code"],
        "image_unavailable"
    );
    assert_eq!(
        call("images.view", payload.clone(), Some(id))["error"]["code"],
        "image_unavailable"
    );
    let mut arbitrary = payload;
    arbitrary["path"] = json!(source);
    assert_eq!(
        call("images.preview", arbitrary, Some(id))["error"]["code"],
        "invalid_payload"
    );
    std::fs::remove_dir_all(root).unwrap();
}
#[test]
fn preview_noisy_alpha_output_adapts_instead_of_exceeding_response_budget() {
    let root = std::env::temp_dir().join(format!("annotai-preview-noise-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let source = root.join("alpha.png");
    let mut n = 17_u32;
    let pixels = image::RgbaImage::from_fn(700, 700, |_, _| {
        let mut p = [0; 4];
        for b in &mut p {
            n ^= n << 13;
            n ^= n >> 17;
            n ^= n << 5;
            *b = n as u8;
        }
        image::Rgba(p)
    });
    pixels.save(&source).unwrap();
    let original = std::fs::read(&source).unwrap();
    let p = call("project.create", json!({"workspace_root":root}), None);
    let id = p["result"]["project_id"].as_str().unwrap();
    let index = call(
        "images.index",
        json!({"workspace_root":root,"paths":[source]}),
        Some(id),
    );
    let record = &index["result"]["entries"][0];
    let result = call(
        "images.preview",
        json!({"workspace_root":root,"image_id":record["image_id"],"content_version":record["content_version"],"max_side":2048}),
        Some(id),
    );
    assert_eq!(result["ok"], true, "{result}");
    assert_eq!(result["result"]["format"], "png");
    let encoded: Vec<u8> = serde_json::from_value(result["result"]["encoded"].clone()).unwrap();
    assert!(encoded.len() <= annotai_core::preview::MAX_PREVIEW_BYTES);
    assert!(result["result"]["width"].as_u64().unwrap() < 700);
    assert!(serde_json::to_vec(&result).unwrap().len() < 2_000_000);
    assert!(image::load_from_memory(&encoded).unwrap().has_alpha());
    assert_eq!(std::fs::read(&source).unwrap(), original);
    std::fs::remove_dir_all(root).unwrap();
}
