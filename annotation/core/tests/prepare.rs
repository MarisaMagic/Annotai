use annotai_core::{execute, Request};
use serde_json::{json, Value};
fn call(op: &str, payload: Value, id: Option<&str>) -> Value {
    serde_json::to_value(execute(Request {
        version: 1,
        request_id: "prepare".into(),
        operation: op.into(),
        project_id: id.map(str::to_owned),
        payload,
    }))
    .unwrap()
}
#[test]
fn canonical_location_and_coco_manifest_are_readonly_and_prepare_ordinary_bindings() {
    let root = std::env::temp_dir().join(format!("annotai-prepare-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    image::RgbImage::from_pixel(40, 20, image::Rgb([1u8, 2, 3]))
        .save(root.join("source.png"))
        .unwrap();
    let coco = json!({"images":[{"id":17,"file_name":"source.png","width":40,"height":20}],"categories":[{"id":42,"name":"bus"}],"annotations":[{"id":91,"image_id":17,"category_id":42,"bbox":[2,3,5,6]}]});
    std::fs::write(
        root.join("selected.json"),
        serde_json::to_vec(&coco).unwrap(),
    )
    .unwrap();
    let loc = call("project.resolve", json!({"workspace_root":root}), None);
    assert_eq!(loc["ok"], true, "{loc}");
    assert!(!root.join(".annotai").exists());
    let p = call("project.create", json!({"workspace_root":root}), None);
    let id = p["result"]["project_id"].as_str().unwrap();
    let manifest = call(
        "coco.inspect",
        json!({"workspace_root":root,"path":"selected.json","image_root":"."}),
        Some(id),
    );
    assert_eq!(manifest["ok"], true, "{manifest}");
    let m = &manifest["result"];
    assert_eq!(m["images"][0]["external_id"], 17);
    assert_eq!(m["categories"][0], json!({"external_id":42,"name":"bus"}));
    assert!(m.get("annotations").is_none());
    assert_eq!(
        call("images.list", json!({"workspace_root":root}), Some(id))["result"]["images"],
        json!([])
    );
    let indexed = call(
        "images.index",
        json!({"workspace_root":root,"paths":[m["images"][0]["path"]]}),
        Some(id),
    );
    let image = &indexed["result"]["entries"][0];
    let cat = call(
        "categories.apply",
        json!({"workspace_root":root,"operations":[{"op":"create","name":"bus"}]}),
        Some(id),
    );
    let imported = call(
        "coco.import",
        json!({"workspace_root":root,"path":"selected.json","image_root":".","source_namespace":"selected","submission_id":"import-once","images":[{"external_id":17,"image_id":image["image_id"],"content_version":image["content_version"]}],"categories":[{"external_id":42,"category_id":cat["result"]["changed"][0]["category_id"]}]}),
        Some(id),
    );
    assert_eq!(imported["result"]["imported"], 1, "{imported}");
    let objects = call(
        "annotations.list",
        json!({"workspace_root":root,"image_id":image["image_id"],"content_version":image["content_version"]}),
        Some(id),
    );
    assert_eq!(
        objects["result"]["objects"][0]["bbox"],
        json!([2.0, 3.0, 5.0, 6.0])
    );
    assert_eq!(objects["result"]["objects"][0]["protected"], false);
    std::fs::write(root.join("batch.json"),serde_json::to_vec(&json!({"submission_id":"file-1","image_id":image["image_id"],"content_version":image["content_version"],"operations":[]})).unwrap()).unwrap();
    let file = call(
        "annotations.apply_file",
        json!({"workspace_root":root,"path":"batch.json"}),
        Some(id),
    );
    assert_eq!(file["result"]["image_id"], image["image_id"]);
    assert_eq!(file["result"]["content_version"], image["content_version"]);
    let mut injected = json!({"submission_id":"file-inject","image_id":image["image_id"],"content_version":image["content_version"],"operations":[],"actor":"human"});
    std::fs::write(
        root.join("batch.json"),
        serde_json::to_vec(&injected).unwrap(),
    )
    .unwrap();
    assert_eq!(
        call(
            "annotations.apply_file",
            json!({"workspace_root":root,"path":"batch.json"}),
            Some(id)
        )["error"]["code"],
        "invalid_payload"
    );
    injected.as_object_mut().unwrap().remove("actor");
    injected["operations"] = json!([{"op":"create","category_id":cat["result"]["changed"][0]["category_id"],"bbox":[20,2,2,2],"protected":false}]);
    std::fs::write(
        root.join("batch.json"),
        serde_json::to_vec(&injected).unwrap(),
    )
    .unwrap();
    assert_eq!(
        call(
            "annotations.apply_file",
            json!({"workspace_root":root,"path":"batch.json"}),
            Some(id)
        )["error"]["code"],
        "invalid_payload"
    );
    std::fs::remove_dir_all(root).unwrap();
}
