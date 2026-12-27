#![allow(dead_code)]
use annotai_core::{
    annotations::{self, Actor},
    execute, Request,
};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::path::PathBuf;

pub struct Fixture {
    pub root: PathBuf,
    pub id: String,
    pub image: Value,
    pub category: String,
}
impl Fixture {
    pub fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "annotai-protection-{}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        image::RgbImage::from_pixel(100, 80, image::Rgb([1, 2, 3]))
            .save(root.join("one.png"))
            .unwrap();
        let id = ok(call("project.create", json!({"workspace_root":root}), None))["project_id"]
            .as_str()
            .unwrap()
            .to_owned();
        let image = ok(call(
            "images.index",
            json!({"workspace_root":root,"paths":["one.png"]}),
            Some(&id),
        ))["entries"][0]
            .clone();
        let category = ok(call(
            "categories.apply",
            json!({"workspace_root":root,"operations":[{"op":"create","name":"vehicle"}]}),
            Some(&id),
        ))["changed"][0]["category_id"]
            .as_str()
            .unwrap()
            .to_owned();
        Self {
            root,
            id,
            image,
            category,
        }
    }
    pub fn payload(&self, submission: &str, operations: Value) -> Value {
        json!({"workspace_root":self.root,"image_id":self.image["image_id"],"content_version":self.image["content_version"],"submission_id":submission,"operations":operations})
    }
    pub fn apply(&self, submission: &str, operations: Value, actor: Actor) -> Value {
        let request = serde_json::from_value(self.payload(submission, operations)).unwrap();
        serde_json::to_value(annotations::apply_changes(request, Some(&self.id), actor).unwrap())
            .unwrap()
    }
    pub fn call(&self, op: &str, mut payload: Value) -> Value {
        payload["workspace_root"] = json!(self.root);
        call(op, payload, Some(&self.id))
    }
    pub fn objects(&self) -> Value {
        ok(self.call("annotations.list",json!({"image_id":self.image["image_id"],"content_version":self.image["content_version"]})))["objects"].clone()
    }
    pub fn db(&self) -> Connection {
        Connection::open(self.root.join(".annotai/project.sqlite3")).unwrap()
    }
    pub fn create(&self, bbox: Value) -> Value {
        json!({"op":"create","category_id":self.category,"bbox":bbox})
    }
    pub fn update(&self, id: &Value, version: u64, bbox: Value) -> Value {
        json!({"op":"update","object_id":id,"expected_version":version,"category_id":self.category,"bbox":bbox})
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}
pub fn call(op: &str, payload: Value, id: Option<&str>) -> Value {
    serde_json::to_value(execute(Request {
        version: 1,
        request_id: "protection-test".into(),
        operation: op.into(),
        project_id: id.map(str::to_owned),
        payload,
    }))
    .unwrap()
}
pub fn ok(v: Value) -> Value {
    assert_eq!(v["ok"], true, "{v}");
    v["result"].clone()
}
pub fn code(v: Value, c: &str) {
    assert_eq!(v["ok"], false, "{v}");
    assert_eq!(v["error"]["code"], c, "{v}");
}
