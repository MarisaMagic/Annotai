mod common;
use annotai_core::{execute, Request};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::path::PathBuf;

struct Fixture {
    root: PathBuf,
    id: String,
    image: Value,
}
impl Fixture {
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "annotai-boxes-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir(&root).unwrap();
        image::RgbImage::from_pixel(10, 8, image::Rgb([1, 2, 3]))
            .save(root.join("one.png"))
            .unwrap();
        let p = ok(call("project.create", json!({"workspace_root":root}), None));
        let id = p["project_id"].as_str().unwrap().to_owned();
        let indexed = ok(call(
            "images.index",
            json!({"workspace_root":root,"paths":["one.png"]}),
            Some(&id),
        ));
        Self {
            root,
            id,
            image: indexed["entries"][0].clone(),
        }
    }
    fn call(&self, op: &str, mut payload: Value) -> Value {
        payload["workspace_root"] = json!(self.root);
        call(op, payload, Some(&self.id))
    }
    fn category(&self, name: &str) -> String {
        ok(self.call(
            "categories.apply",
            json!({"operations":[{"op":"create","name":name}]}),
        ))["changed"][0]["category_id"]
            .as_str()
            .unwrap()
            .into()
    }
    fn apply(&self, operations: Value) -> Value {
        ok(self.call("annotations.apply", json!({"image_id":self.image["image_id"],"content_version":self.image["content_version"],"operations":operations})))
    }
    fn objects(&self, extra: Value) -> Value {
        let mut p = json!({"image_id":self.image["image_id"],"content_version":self.image["content_version"]});
        for (k, v) in extra.as_object().unwrap() {
            p[k] = v.clone();
        }
        ok(self.call("annotations.list", p))
    }
    fn db(&self) -> Connection {
        Connection::open(self.root.join(".annotai/project.sqlite3")).unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}
fn call(op: &str, mut payload: Value, id: Option<&str>) -> Value {
    // Legacy Task4 callers now explicitly identify each independent test submission.
    if op == "annotations.apply" {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        payload["submission_id"] = json!(format!(
            "legacy-test-{}",
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
    }
    serde_json::to_value(execute(Request {
        version: 1,
        request_id: "annotations-test".into(),
        operation: op.into(),
        project_id: id.map(str::to_owned),
        payload,
    }))
    .unwrap()
}
fn ok(v: Value) -> Value {
    assert_eq!(v["ok"], true, "{v}");
    v["result"].clone()
}
fn code(v: Value, expected: &str) {
    assert_eq!(v["ok"], false, "{v}");
    assert_eq!(v["error"]["code"], expected, "{v}");
}
fn add(category: &str, bbox: Value) -> Value {
    json!({"op":"create","category_id":category,"bbox":bbox})
}
fn bbox() -> Value {
    json!([0.25, 0.5, 9.75, 7.5])
}

#[test]
fn fractional_box_stable_identity_versions_noop_and_atomic_history() {
    let f = Fixture::new();
    let c = f.category("leaf");
    let a = f.apply(json!([add(&c, bbox())]));
    assert_eq!(a["status"], "changed");
    assert_eq!(a["revision"], 3);
    let id = a["changed"][0]["object_id"].clone();
    let page = f.objects(json!({}));
    assert_eq!(page["objects"][0]["bbox"], bbox());
    assert_eq!(page["objects"][0]["version"], 1);
    let n = f.apply(
        json!([{"op":"update","object_id":id,"expected_version":1,"category_id":c,"bbox":bbox()}]),
    );
    assert_eq!(n["status"], "noop");
    assert_eq!(n["revision"], 3);
    let changed = f.apply(json!([{"op":"update","object_id":id,"expected_version":1,"category_id":c,"bbox":[1.5,1.5,2.25,3.25]}]));
    assert_eq!(changed["changed"][0]["object_id"], id);
    assert_eq!(changed["changed"][0]["version"], 2);
    assert_eq!(
        f.db()
            .query_row("SELECT count(*) FROM annotation_history", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        2
    );
    assert_eq!(
        f.apply(json!([{"op":"delete","object_id":id,"expected_version":2}]))["status"],
        "changed"
    );
    assert_eq!(f.objects(json!({}))["objects"], json!([]));
}

#[test]
fn invalid_geometry_categories_versions_and_wrong_image_preserve_safe_subset() {
    let f = Fixture::new();
    let c = f.category("cell");
    for b in [
        json!([-0.1, 0, 1, 1]),
        json!([0, -1, 1, 1]),
        json!([0, 0, 0, 1]),
        json!([0, 0, 1, -1]),
        json!([9, 0, 2, 1]),
        json!([0, 7, 1, 2]),
        json!([1e308, 0, 1e308, 1]),
    ] {
        let r = f.apply(json!([add(&c, b)]));
        assert_eq!(r["status"], "rejected", "{r}");
        assert_eq!(r["issues"][0]["code"], "invalid_geometry");
    }
    assert_eq!(
        f.apply(json!([add("unknown", bbox())]))["issues"][0]["code"],
        "category_not_found"
    );
    assert_eq!(f.objects(json!({}))["objects"], json!([]));
    assert_eq!(
        f.db()
            .query_row("SELECT count(*) FROM annotation_history", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        0
    );
    let id = f.apply(json!([add(&c, bbox())]))["changed"][0]["object_id"].clone();
    let r = f.apply(json!([{"op":"delete","object_id":id,"expected_version":99}]));
    assert_eq!(r["status"], "conflict");
    assert_eq!(r["issues"][0]["code"], "version_conflict");
    image::RgbImage::from_pixel(10, 8, image::Rgb([3, 2, 1]))
        .save(f.root.join("two.png"))
        .unwrap();
    let other = ok(f.call("images.index", json!({"paths":["two.png"]})))["entries"][0].clone();
    let r = ok(f.call("annotations.apply",json!({"image_id":other["image_id"],"content_version":other["content_version"],"operations":[{"op":"delete","object_id":id,"expected_version":1}]})));
    assert_eq!(r["issues"][0]["code"], "object_image_mismatch");
}

#[test]
fn flat_categories_stable_rename_mapping_conflict_referenced_delete_and_pages() {
    let f = Fixture::new();
    let c = ok(f.call("categories.apply",json!({"operations":[{"op":"create","name":"a","external":{"namespace":"dataset","id":"7"}}]})))["changed"][0].clone();
    let id = c["category_id"].as_str().unwrap();
    code(f.call("categories.apply",json!({"operations":[{"op":"create","name":"b","external":{"namespace":"dataset","id":"7"}}]})),"category_conflict");
    let r = ok(f.call("categories.apply",json!({"operations":[{"op":"rename","category_id":id,"expected_version":1,"name":"petal"}]})));
    assert_eq!(r["changed"][0]["category_id"], id);
    assert_eq!(r["changed"][0]["version"], 2);
    f.apply(json!([add(id, bbox())]));
    code(
        f.call(
            "categories.apply",
            json!({"operations":[{"op":"delete","category_id":id,"expected_version":2}]}),
        ),
        "category_in_use",
    );
    f.category("second");
    let p = ok(f.call("categories.list", json!({"limit":1})));
    assert_eq!(p["categories"].as_array().unwrap().len(), 1);
    assert!(p["next_cursor"].is_string());
    let next = ok(f.call(
        "categories.list",
        json!({"limit":1,"cursor":p["next_cursor"]}),
    ));
    assert_eq!(next["categories"].as_array().unwrap().len(), 1);
    assert!(next["next_cursor"].is_null());
}

#[test]
fn bounded_pages_batches_and_strict_actor_payload() {
    let f = Fixture::new();
    let c = f.category("thing");
    f.apply(json!([
        add(&c, json!([0, 0, 1, 1])),
        add(&c, json!([2, 0, 1, 1])),
        add(&c, json!([4, 0, 1, 1]))
    ]));
    let p = f.objects(json!({"limit":2}));
    assert_eq!(p["objects"].as_array().unwrap().len(), 2);
    let next = f.objects(json!({"limit":2,"cursor":p["next_cursor"]}));
    assert_eq!(next["objects"].as_array().unwrap().len(), 1);
    assert!(next["next_cursor"].is_null());
    for limit in [0, 201] {
        code(f.call("annotations.list",json!({"image_id":f.image["image_id"],"content_version":f.image["content_version"],"limit":limit})),"invalid_payload");
    }
    code(f.call("annotations.apply",json!({"image_id":f.image["image_id"],"content_version":f.image["content_version"],"operations":vec![add(&c,bbox());201]})),"invalid_payload");
    code(f.call("annotations.apply",json!({"image_id":f.image["image_id"],"content_version":f.image["content_version"],"operations":[],"actor":"human"})),"invalid_payload");
}

#[test]
fn source_token_rejects_replacement_before_and_after_reindex_same_size() {
    let f = Fixture::new();
    let c = f.category("thing");
    let old = f.image["content_version"].clone();
    assert!(old.is_string());
    image::RgbImage::from_pixel(10, 8, image::Rgb([9, 9, 9]))
        .save(f.root.join("one.png"))
        .unwrap();
    code(f.call("annotations.apply",json!({"image_id":f.image["image_id"],"content_version":old,"operations":[add(&c,bbox())]})),"source_changed");
    let new = ok(f.call("images.index", json!({"paths":["one.png"]})))["entries"][0].clone();
    assert_eq!(new["image_id"], f.image["image_id"]);
    assert_ne!(new["content_version"], old);
    code(
        f.call(
            "annotations.apply",
            json!({"image_id":new["image_id"],"content_version":old,"operations":[add(&c,bbox())]}),
        ),
        "source_version_conflict",
    );
    code(
        f.call(
            "annotations.list",
            json!({"image_id":new["image_id"],"content_version":old}),
        ),
        "source_version_conflict",
    );
    assert_eq!(ok(f.call("annotations.apply",json!({"image_id":new["image_id"],"content_version":new["content_version"],"operations":[add(&c,bbox())]})))["status"],"changed");
}

#[test]
fn storage_failure_rolls_back_objects_geometry_history_and_revision() {
    let f = Fixture::new();
    let c = f.category("thing");
    f.db()
        .execute("UPDATE project SET revision=9223372036854775807", [])
        .unwrap();
    code(f.call("annotations.apply",json!({"image_id":f.image["image_id"],"content_version":f.image["content_version"],"operations":[add(&c,bbox())]})),"storage_error");
    for table in ["objects", "box_geometries", "annotation_history"] {
        assert_eq!(
            f.db()
                .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            0
        );
    }
}

#[test]
fn explicit_v1_upgrade_preserves_identity_index_revision_and_reopens() {
    let f = Fixture::new();
    let legacy = f.root.join("legacy");
    std::fs::create_dir(&legacy).unwrap();
    let db = legacy.join("project.sqlite3");
    let c = Connection::open(&db).unwrap();
    c.execute_batch(include_str!("../migrations/001_initial.sql"))
        .unwrap();
    c.execute(
        "INSERT INTO project VALUES(1,?1,?2,17)",
        rusqlite::params![
            f.id,
            std::fs::canonicalize(&f.root).unwrap().to_str().unwrap()
        ],
    )
    .unwrap();
    c.execute(
        "INSERT INTO sources VALUES('source',?1,'original','fingerprint')",
        [&f.id],
    )
    .unwrap();
    c.execute(
        "INSERT INTO images VALUES('image','source',10,8,1,'ready',NULL)",
        [],
    )
    .unwrap();
    drop(c);
    let loc = json!({"workspace_root":f.root,"management_directory":legacy});
    assert_eq!(
        ok(call("project.open", loc.clone(), Some(&f.id)))["schema_version"],
        1
    );
    let mut write = loc.clone();
    write["operations"] = json!([]);
    code(
        call("categories.apply", write, Some(&f.id)),
        "upgrade_required",
    );
    code(
        call("project.upgrade", loc.clone(), None),
        "project_id_required",
    );
    code(
        call("project.upgrade", loc.clone(), Some("wrong")),
        "project_id_mismatch",
    );
    assert_eq!(
        Connection::open(&db)
            .unwrap()
            .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
    let p = ok(call("project.upgrade", loc.clone(), Some(&f.id)));
    assert_eq!(p["schema_version"], 4);
    assert_eq!(p["revision"], 17);
    assert_eq!(p["project_id"], f.id);
    assert_eq!(ok(call("project.open", loc.clone(), Some(&f.id))), p);
    assert_eq!(ok(call("project.upgrade", loc, Some(&f.id))), p);
    assert_eq!(
        Connection::open(&db)
            .unwrap()
            .query_row(
                "SELECT fingerprint FROM sources WHERE source_id='source'",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
        "fingerprint"
    );
}

#[test]
fn trusted_human_protection_origin_and_external_mapping_cannot_be_forged() {
    use annotai_core::annotations::{apply_changes, Actor, ChangeSet};
    let f = Fixture::new();
    let c = f.category("leaf");
    let c2 = f.category("flower");
    let mut op = add(&c, bbox());
    op["origin"] = json!({"external":{"namespace":"run-1","id":"box-7"},"source_label":"leaf-v0","model_score":0.8});
    let r = f.apply(json!([op.clone()]));
    let id = r["changed"][0]["object_id"].clone();
    assert_eq!(
        f.apply(json!([op]))["issues"][0]["code"],
        "external_id_conflict"
    );
    let changes:ChangeSet=serde_json::from_value(json!({"submission_id":"human-edit","workspace_root":f.root,"image_id":f.image["image_id"],"content_version":f.image["content_version"],"operations":[{"op":"update","object_id":id,"expected_version":1,"category_id":c2,"bbox":[0,0,3,3]}]})).unwrap();
    apply_changes(changes, Some(&f.id), Actor::Human).unwrap();
    let page = f.objects(json!({}));
    let o = &page["objects"][0];
    assert_eq!(o["protected"], true);
    assert_eq!(o["category_id"], c2);
    assert_eq!(o["origin"]["model_score"], 0.8);
    assert_eq!(o["origin"]["source_label"], "leaf-v0");
    code(f.call("categories.apply",json!({"operations":[{"op":"rename","category_id":c2,"expected_version":1,"name":"overwritten"}]})),"protected_object");
    let blocked = f.apply(json!([{"op":"delete","object_id":id,"expected_version":2}]));
    assert_eq!(blocked["status"], "conflict");
    assert_eq!(blocked["issues"][0]["code"], "protected_object");
    let mut forged = add(&c, bbox());
    forged["protected"] = json!(false);
    code(f.call("annotations.apply",json!({"image_id":f.image["image_id"],"content_version":f.image["content_version"],"operations":[forged]})),"invalid_payload");
    let actor: String = f
        .db()
        .query_row(
            "SELECT actor FROM annotation_history WHERE revision=5",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(actor, "human");
}

#[test]
fn nonfinite_geometry_typed_api_is_rejected_without_writes() {
    use annotai_core::{
        annotations::{apply_changes, Actor, Change, ChangeSet},
        geometry::BBox,
    };
    let f = Fixture::new();
    let c = f.category("point");
    for b in [
        BBox(f64::NAN, 0., 1., 1.),
        BBox(0., f64::INFINITY, 1., 1.),
        BBox(0., 0., f64::NEG_INFINITY, 1.),
        BBox(0., 0., 1., f64::NAN),
        BBox(f64::MAX, 0., f64::MAX, 1.),
    ] {
        let r = apply_changes(
            ChangeSet {
                submission_id: format!(
                    "nonfinite-{}",
                    b.0.to_bits()
                        .wrapping_add(b.1.to_bits())
                        .wrapping_add(b.2.to_bits())
                        .wrapping_add(b.3.to_bits())
                ),
                workspace_root: f.root.to_str().unwrap().into(),
                management_directory: None,
                image_id: f.image["image_id"].as_str().unwrap().into(),
                content_version: f.image["content_version"].as_str().unwrap().into(),
                operations: vec![Change::Create {
                    category_id: c.clone(),
                    bbox: b,
                    origin: None,
                }],
            },
            Some(&f.id),
            Actor::Agent,
        );
        if [b.0, b.1, b.2, b.3].iter().all(|v| v.is_finite()) {
            let r = r.unwrap();
            assert_eq!(r.status, "rejected");
            assert_eq!(r.issues[0].code, "invalid_geometry");
        } else {
            assert_eq!(r.unwrap_err().code, "invalid_payload");
        }
    }
    assert_eq!(f.objects(json!({}))["objects"], json!([]));
}

#[test]
fn nonfinite_typed_payloads_cannot_alias_in_submission_semantics() {
    use annotai_core::{
        annotations::{apply_changes, Actor, Change, ChangeSet},
        geometry::BBox,
    };
    let f = Fixture::new();
    let category = f.category("point");
    for value in [f64::NAN, f64::INFINITY] {
        let result = apply_changes(
            ChangeSet {
                workspace_root: f.root.to_str().unwrap().into(),
                management_directory: None,
                submission_id: "nonfinite".into(),
                image_id: f.image["image_id"].as_str().unwrap().into(),
                content_version: f.image["content_version"].as_str().unwrap().into(),
                operations: vec![Change::Create {
                    category_id: category.clone(),
                    bbox: BBox(value, 0., 1., 1.),
                    origin: None,
                }],
            },
            Some(&f.id),
            Actor::Agent,
        );
        assert_eq!(result.unwrap_err().code, "invalid_payload");
    }
    assert_eq!(
        f.db()
            .query_row("SELECT count(*) FROM annotation_submissions", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        0
    );
}

#[test]
fn positive_width_at_right_or_bottom_edge_cannot_hide_in_float_roundoff() {
    let f = Fixture::new();
    let c = f.category("thing");
    for b in [
        json!([10.0, 0.0, 1e-100, 1.0]),
        json!([0.0, 8.0, 1.0, 1e-100]),
    ] {
        let r = f.apply(json!([add(&c, b)]));
        assert_eq!(r["status"], "rejected");
        assert_eq!(r["issues"][0]["code"], "invalid_geometry");
    }
}

#[test]
fn category_batch_rollback_and_future_upgrade_refusal_preserve_database() {
    let f = Fixture::new();
    f.category("existing");
    code(
        f.call(
            "categories.apply",
            json!({"operations":[{"op":"create","name":"new"},{"op":"create","name":"existing"}]}),
        ),
        "category_conflict",
    );
    assert_eq!(
        ok(f.call("categories.list", json!({})))["categories"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    f.db().execute_batch("PRAGMA user_version=99").unwrap();
    let path = f.root.join(".annotai/project.sqlite3");
    let bytes = std::fs::read(&path).unwrap();
    code(f.call("project.upgrade", json!({})), "unsupported_schema");
    assert_eq!(std::fs::read(path).unwrap(), bytes);
}

#[test]
fn old_content_objects_are_not_rebound_to_new_image_bytes() {
    let f = Fixture::new();
    let c = f.category("thing");
    let id = f.apply(json!([add(&c, bbox())]))["changed"][0]["object_id"].clone();
    image::RgbImage::from_pixel(10, 8, image::Rgb([8, 7, 6]))
        .save(f.root.join("one.png"))
        .unwrap();
    let new = ok(f.call("images.index", json!({"paths":["one.png"]})))["entries"][0].clone();
    assert_eq!(
        ok(f.call(
            "annotations.list",
            json!({"image_id":new["image_id"],"content_version":new["content_version"]})
        ))["objects"],
        json!([])
    );
    let r=ok(f.call("annotations.apply",json!({"image_id":new["image_id"],"content_version":new["content_version"],"operations":[{"op":"delete","object_id":id,"expected_version":1}]})));
    assert_eq!(r["issues"][0]["code"], "object_source_conflict");
    assert_eq!(
        f.db()
            .query_row("SELECT count(*) FROM objects", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
}

#[test]
fn deletion_at_exhausted_object_version_is_rejected_not_wrapped() {
    let f = Fixture::new();
    let c = f.category("thing");
    let id = f.apply(json!([add(&c, bbox())]))["changed"][0]["object_id"].clone();
    f.db()
        .execute("UPDATE objects SET version=9223372036854775807", [])
        .unwrap();
    let r =
        f.apply(json!([{"op":"delete","object_id":id,"expected_version":9223372036854775807u64}]));
    assert_eq!(r["status"], "rejected");
    assert_eq!(f.objects(json!({}))["objects"].as_array().unwrap().len(), 1);
}

#[test]
fn history_insert_failure_rolls_back_already_written_object_and_geometry() {
    let f = Fixture::new();
    let c = f.category("thing");
    f.db()
        .execute(
            "INSERT INTO annotation_history(revision,ordinal,image_id,object_id,actor,before_json,after_json) VALUES(3,0,?1,'sentinel','import',NULL,NULL)",
            [f.image["image_id"].as_str().unwrap()],
        )
        .unwrap();
    code(f.call("annotations.apply",json!({"image_id":f.image["image_id"],"content_version":f.image["content_version"],"operations":[add(&c,bbox())]})),"storage_error");
    let db = f.db();
    for table in ["objects", "box_geometries"] {
        assert_eq!(
            db.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            0
        );
    }
    assert_eq!(
        db.query_row("SELECT revision FROM project", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        2
    );
    assert_eq!(
        db.query_row("SELECT object_id FROM annotation_history", [], |r| r
            .get::<_, String>(0))
            .unwrap(),
        "sentinel"
    );
}

#[test]
fn missing_unready_and_wrong_project_sources_cannot_receive_changes() {
    let f = Fixture::new();
    let c = f.category("thing");
    let other = Fixture::new();
    code(
        call(
            "annotations.apply",
            json!({"workspace_root":f.root,"image_id":f.image["image_id"],"content_version":f.image["content_version"],"operations":[add(&c,bbox())]}),
            Some(&other.id),
        ),
        "project_id_mismatch",
    );
    assert_eq!(
        f.apply(json!([add(&other.category("other"), bbox())]))["issues"][0]["code"],
        "category_not_found"
    );
    std::fs::remove_file(f.root.join("one.png")).unwrap();
    code(f.call("annotations.apply",json!({"image_id":f.image["image_id"],"content_version":f.image["content_version"],"operations":[add(&c,bbox())]})),"image_unavailable");
    std::fs::write(f.root.join("bad.png"), b"not an image").unwrap();
    let bad = ok(f.call("images.index", json!({"paths":["bad.png"]})))["entries"][0].clone();
    code(f.call("annotations.apply",json!({"image_id":bad["image_id"],"content_version":bad["content_version"],"operations":[add(&c,bbox())]})),"image_unavailable");
}

#[test]
fn upgrade_commit_busy_rolls_back_partial_migration_and_can_retry() {
    let f = Fixture::new();
    let dir = f.root.join("v1-busy");
    std::fs::create_dir(&dir).unwrap();
    let db = dir.join("project.sqlite3");
    let c = Connection::open(&db).unwrap();
    c.execute_batch(include_str!("../migrations/001_initial.sql"))
        .unwrap();
    c.execute(
        "INSERT INTO project VALUES(1,?1,?2,7)",
        rusqlite::params![
            f.id,
            std::fs::canonicalize(&f.root).unwrap().to_str().unwrap()
        ],
    )
    .unwrap();
    c.execute_batch("BEGIN").unwrap();
    assert_eq!(
        c.query_row("SELECT revision FROM project", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        7
    );
    let loc = json!({"workspace_root":f.root,"management_directory":dir});
    code(
        call("project.upgrade", loc.clone(), Some(&f.id)),
        "storage_busy",
    );
    c.execute_batch("ROLLBACK").unwrap();
    assert_eq!(
        c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
    assert_eq!(
        c.query_row(
            "SELECT count(*) FROM sqlite_schema WHERE name='categories'",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        0
    );
    assert_eq!(
        ok(call("project.upgrade", loc, Some(&f.id)))["schema_version"],
        4
    );
    assert_eq!(
        c.query_row("SELECT revision FROM project", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        7
    );
}

#[test]
fn bounded_explicit_file_ingestion_uses_same_validation_and_cannot_select_actor() {
    let f = Fixture::new();
    let c = f.category("thing");
    let path = f.root.join("batch.json");
    let batch = json!({"submission_id":"file-1","image_id":f.image["image_id"],"content_version":f.image["content_version"],"operations":[add(&c,bbox())]});
    std::fs::write(&path, serde_json::to_vec(&batch).unwrap()).unwrap();
    let r = ok(f.call("annotations.apply_file", json!({"path":"batch.json"})));
    assert_eq!(r["status"], "changed");
    assert_eq!(f.objects(json!({}))["objects"][0]["protected"], false);
    let mut invalid = batch.clone();
    invalid["actor"] = json!("human");
    std::fs::write(&path, serde_json::to_vec(&invalid).unwrap()).unwrap();
    code(
        f.call("annotations.apply_file", json!({"path":"batch.json"})),
        "invalid_payload",
    );
    invalid = batch;
    invalid["operations"] = json!(vec![add(&c, bbox()); 201]);
    std::fs::write(&path, serde_json::to_vec(&invalid).unwrap()).unwrap();
    code(
        f.call("annotations.apply_file", json!({"path":"batch.json"})),
        "invalid_payload",
    );
    std::fs::write(&path, vec![b' '; 1_048_577]).unwrap();
    code(
        f.call("annotations.apply_file", json!({"path":"batch.json"})),
        "batch_file_too_large",
    );
    code(
        f.call("annotations.apply_file", json!({"path":"missing.json"})),
        "batch_file_unreadable",
    );
    assert_eq!(f.objects(json!({}))["objects"].as_array().unwrap().len(), 1);
}

#[test]
fn executable_annotation_changes_survive_restart_and_fix_actor_to_agent() {
    let f = Fixture::new();
    let c = f.category("thing");
    let payload = json!({"version":1,"request_id":"child-box","operation":"annotations.apply","project_id":f.id,"payload":{"submission_id":"child-box","workspace_root":f.root,"image_id":f.image["image_id"],"content_version":f.image["content_version"],"operations":[add(&c,bbox())]}});
    let out = common::run(&serde_json::to_vec(&payload).unwrap(), Some(&f.root));
    assert!(out.status.success());
    assert!(out.stderr.is_empty());
    assert_eq!(
        ok(serde_json::from_slice(&out.stdout).unwrap())["status"],
        "changed"
    );
    let mut query = payload;
    query["operation"] = json!("annotations.list");
    query["payload"]
        .as_object_mut()
        .unwrap()
        .remove("operations");
    query["payload"]
        .as_object_mut()
        .unwrap()
        .remove("submission_id");
    let out = common::run(&serde_json::to_vec(&query).unwrap(), Some(&f.root));
    assert!(out.status.success());
    let p = ok(serde_json::from_slice(&out.stdout).unwrap());
    assert_eq!(p["objects"].as_array().unwrap().len(), 1);
    assert_eq!(p["objects"][0]["protected"], false);
    assert_eq!(
        f.db()
            .query_row("SELECT actor FROM annotation_history", [], |r| r
                .get::<_, String>(0))
            .unwrap(),
        "agent"
    );
}
