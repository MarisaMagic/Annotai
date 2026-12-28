use annotai_core::{execute, Request};
use serde_json::{json, Value};
fn call(op: &str, payload: Value, id: Option<&str>) -> Value {
    serde_json::to_value(execute(Request {
        version: 1,
        request_id: "view-test".into(),
        operation: op.into(),
        project_id: id.map(str::to_owned),
        payload,
    }))
    .unwrap()
}
#[test]
fn view_crops_real_raw_pixels_and_reports_exact_transform_without_writes() {
    let root = std::env::temp_dir().join(format!("annotai-view-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let source = root.join("pixels.png");
    image::RgbaImage::from_fn(80, 40, |x, y| image::Rgba([x as u8, y as u8, 17, 255]))
        .save(&source)
        .unwrap();
    let original = std::fs::read(&source).unwrap();
    let p = call("project.create", json!({"workspace_root":root}), None);
    let id = p["result"]["project_id"].as_str().unwrap();
    let indexed = call(
        "images.index",
        json!({"workspace_root":root,"paths":[source]}),
        Some(id),
    );
    let r = &indexed["result"]["entries"][0];
    let payload = json!({"workspace_root":root,"image_id":r["image_id"],"content_version":r["content_version"],"crop":{"x":13,"y":7,"width":20,"height":10},"max_side":20});
    let view = call("images.view", payload.clone(), Some(id));
    assert_eq!(view["ok"], true, "{view}");
    let v = &view["result"];
    assert_eq!(v["raw_origin"], json!([13, 7]));
    assert_eq!(v["raw_extent"], json!([20, 10]));
    assert_eq!(v["raw_per_preview"], json!([1.0, 1.0]));
    assert_eq!(v["coordinate_basis"], "raw_pixels");
    assert_eq!(v["overlay"], false);
    let bytes: Vec<u8> = serde_json::from_value(v["encoded"].clone()).unwrap();
    let pixels = image::load_from_memory(&bytes).unwrap().to_rgba8();
    assert_eq!(pixels.dimensions(), (20, 10));
    assert_eq!(pixels.get_pixel(0, 0).0, [13, 7, 17, 255]);
    assert_eq!(pixels.get_pixel(19, 9).0, [32, 16, 17, 255]);
    let mut small = payload.clone();
    small["max_side"] = json!(10);
    let resized = call("images.view", small, Some(id));
    assert_eq!(resized["result"]["width"], 10);
    assert_eq!(resized["result"]["height"], 5);
    assert_eq!(resized["result"]["raw_per_preview"], json!([2.0, 2.0]));
    for crop in [
        json!({"x":79,"y":0,"width":2,"height":1}),
        json!({"x":0,"y":0,"width":0,"height":1}),
        json!({"x":-1,"y":0,"width":1,"height":1}),
    ] {
        let mut bad = payload.clone();
        bad["crop"] = crop;
        assert_eq!(
            call("images.view", bad, Some(id))["error"]["code"],
            "invalid_payload"
        );
    }
    let mut bad = payload.clone();
    bad["path"] = json!(source);
    assert_eq!(
        call("images.view", bad, Some(id))["error"]["code"],
        "invalid_payload"
    );
    assert_eq!(std::fs::read(&source).unwrap(), original);
    assert_eq!(
        call("project.open", json!({"workspace_root":root}), Some(id))["result"]["revision"],
        1
    );
    let cat = call(
        "categories.apply",
        json!({"workspace_root":root,"operations":[{"op":"create","name":"bus"}]}),
        Some(id),
    );
    let applied = call(
        "annotations.apply",
        json!({"workspace_root":root,"submission_id":"overlay-1","image_id":r["image_id"],"content_version":r["content_version"],"operations":[{"op":"create","category_id":cat["result"]["changed"][0]["category_id"],"bbox":[15,9,8,4]}]}),
        Some(id),
    );
    assert_eq!(applied["ok"], true, "{applied}");
    let mut over = payload.clone();
    over["overlay"] = json!(true);
    let painted = call("images.view", over, Some(id));
    assert_eq!(painted["result"]["overlay_objects"], 1);
    let bytes: Vec<u8> = serde_json::from_value(painted["result"]["encoded"].clone()).unwrap();
    let pixels = image::load_from_memory(&bytes).unwrap().to_rgba8();
    assert_eq!(pixels.get_pixel(2, 2).0, [0, 255, 80, 255]);
    assert_eq!(pixels.get_pixel(3, 3).0, [16, 10, 17, 255]);
    image::RgbaImage::from_pixel(80, 40, image::Rgba([0u8, 0, 0, 255]))
        .save(&source)
        .unwrap();
    assert_eq!(
        call("images.view", payload.clone(), Some(id))["error"]["code"],
        "source_changed"
    );
    call(
        "images.index",
        json!({"workspace_root":root,"paths":[source]}),
        Some(id),
    );
    assert_eq!(
        call("images.view", payload, Some(id))["error"]["code"],
        "source_version_conflict"
    );
    std::fs::remove_dir_all(root).unwrap();
}
