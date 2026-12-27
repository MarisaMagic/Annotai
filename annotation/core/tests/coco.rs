use annotai_core::{annotations::Actor, execute, execute_with_actor, Request};
use serde_json::{json, Value};
use std::path::PathBuf;

struct Fixture {
    root: PathBuf,
    id: String,
    images: Vec<Value>,
    category: String,
}
impl Fixture {
    fn new() -> Self {
        Self::new_via(false)
    }
    fn new_via(executable: bool) -> Self {
        let invoke = |op: &str, payload: Value, id: Option<&str>, actor: Actor| {
            if executable {
                executable_call(op, payload, id, actor)
            } else {
                call(op, payload, id, actor)
            }
        };
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "annotai-coco-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir_all(root.join("甲")).unwrap();
        std::fs::create_dir_all(root.join("乙")).unwrap();
        for name in ["甲/same.png", "乙/same.png", "empty.png", "unprocessed.png"] {
            image::RgbImage::from_pixel(10, 20, image::Rgb([1, 2, 3]))
                .save(root.join(name))
                .unwrap();
        }
        let p = ok(invoke(
            "project.create",
            json!({"workspace_root":root}),
            None,
            Actor::Agent,
        ));
        let id = p["project_id"].as_str().unwrap().to_owned();
        let indexed = ok(invoke(
            "images.index",
            json!({"workspace_root":root,"paths":["甲/same.png","乙/same.png","empty.png","unprocessed.png"]}),
            Some(&id),
            Actor::Agent,
        ));
        let c = ok(invoke(
            "categories.apply",
            json!({"workspace_root":root,"operations":[{"op":"create","name":"person"}]}),
            Some(&id),
            Actor::Agent,
        ));
        let category = c["changed"][0]["category_id"].as_str().unwrap().to_owned();
        Self {
            root,
            id,
            images: indexed["entries"].as_array().unwrap().clone(),
            category,
        }
    }
    fn data(&self) -> Value {
        json!({"images":[{"id":17,"file_name":"甲/same.png","width":10,"height":20},{"id":99,"file_name":"乙/same.png","width":10,"height":20},{"id":103,"file_name":"empty.png","width":10,"height":20}],"categories":[{"id":42,"name":"person"}],"annotations":[{"id":501,"image_id":17,"category_id":42,"bbox":[0.125,1.75,2.5,3.25],"iscrowd":0},{"id":509,"image_id":17,"category_id":42,"bbox":[1.0,2.0,3.0,4.0]},{"id":800,"image_id":99,"category_id":42,"bbox":[0.0009222025521668617,0.019131928830934657,0.01,0.01]}]})
    }
    fn import(&self, data: &Value, run: &str) -> Value {
        std::fs::write(
            self.root.join("labels.json"),
            serde_json::to_vec(data).unwrap(),
        )
        .unwrap();
        self.op("coco.import",json!({"path":"labels.json","image_root":self.root,"source_namespace":"survey","submission_id":run,"images":[{"external_id":17,"image_id":self.images[0]["image_id"],"content_version":self.images[0]["content_version"]},{"external_id":99,"image_id":self.images[1]["image_id"],"content_version":self.images[1]["content_version"]},{"external_id":103,"image_id":self.images[2]["image_id"],"content_version":self.images[2]["content_version"]}],"categories":[{"external_id":42,"category_id":self.category}]}),Actor::Agent)
    }
    fn op(&self, op: &str, mut p: Value, actor: Actor) -> Value {
        p["workspace_root"] = json!(self.root);
        call(op, p, Some(&self.id), actor)
    }
    fn export(&self, dest: &str) -> Value {
        self.op("coco.export",json!({"destination":dest,"image_ids":self.images.iter().map(|i|i["image_id"].clone()).collect::<Vec<_>>(),"source_namespace":"survey","path":"labels.json","image_root":self.root}),Actor::Agent)
    }
    fn objects(&self, n: usize) -> Value {
        ok(self.op("annotations.list",json!({"image_id":self.images[n]["image_id"],"content_version":self.images[n]["content_version"]}),Actor::Agent))
    }
    fn revision(&self) -> Value {
        ok(self.op("project.open", json!({}), Actor::Agent))["revision"].clone()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}
fn call(op: &str, payload: Value, id: Option<&str>, actor: Actor) -> Value {
    let req = Request {
        version: 1,
        request_id: "coco-test".into(),
        operation: op.into(),
        project_id: id.map(str::to_owned),
        payload,
    };
    serde_json::to_value(if actor == Actor::Agent {
        execute(req)
    } else {
        execute_with_actor(req, actor)
    })
    .unwrap()
}
fn executable_call(op: &str, payload: Value, id: Option<&str>, actor: Actor) -> Value {
    use std::io::Write;
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_annotai-core"));
    if actor == Actor::Human {
        command.args(["--actor", "human"]);
    } else {
        assert_eq!(actor, Actor::Agent);
    }
    let mut child = command
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let req = json!({"version":1,"request_id":"native-child","operation":op,"project_id":id,"payload":payload});
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&serde_json::to_vec(&req).unwrap())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(out.status.success(), v["ok"] == true, "{v}");
    v
}
fn ok(v: Value) -> Value {
    assert_eq!(v["ok"], true, "{v}");
    v["result"].clone()
}
fn code(v: Value, s: &str) {
    assert_eq!(v["ok"], false, "{v}");
    assert_eq!(v["error"]["code"], s, "{v}");
}

#[test]
fn coco_overlapping_roundtrip_portrait_unicode_external_ids_precision_and_replay() {
    let f = Fixture::new();
    let data = f.data();
    let bytes = std::fs::read(f.root.join("甲/same.png")).unwrap();
    let r = ok(f.import(&data, "first"));
    assert_eq!(r["imported"], 3);
    assert_eq!(r["failed"], 0);
    assert_eq!(r["conflicts"], 0);
    assert_eq!(f.objects(0)["objects"].as_array().unwrap().len(), 2);
    assert_eq!(f.objects(0)["objects"][0]["protected"], false);
    let rev = f.revision();
    let retry = ok(f.import(&data, "first"));
    assert_eq!(retry["images"][0]["outcome"]["replayed"], true);
    assert_eq!(f.revision(), rev);
    let exported = ok(f.export("out"));
    assert_eq!(exported["selected"], 4);
    assert_eq!(exported["exported"], 3);
    let out: Value =
        serde_json::from_slice(&std::fs::read(f.root.join("out/annotations.json")).unwrap())
            .unwrap();
    assert_eq!(out["images"][0]["id"], 17);
    assert_eq!(out["images"][1]["id"], 99);
    assert_eq!(out["categories"], json!([{"id":42,"name":"person"}]));
    assert_eq!(
        out["annotations"][0]["bbox"],
        json!([0.125, 1.75, 2.5, 3.25])
    );
    assert_eq!(
        out["annotations"][2]["bbox"],
        json!([0.0009222025521668617, 0.019131928830934657, 0.01, 0.01])
    );
    assert_eq!(out["annotations"][0]["id"], 501);
    assert_eq!(std::fs::read(f.root.join("甲/same.png")).unwrap(), bytes);
    let expected = json!({"revision":rev,"selected":4,"failed":0,"unprocessed":1,"images":[{"id":17,"width":10,"height":20,"suffix":"/甲/same.png"},{"id":99,"width":10,"height":20,"suffix":"/乙/same.png"},{"id":103,"width":10,"height":20,"suffix":"/empty.png"}],"categories":[{"id":42,"name":"person"}],"annotations":[{"id":501,"image_id":17,"category_id":42,"bbox":[0.125,1.75,2.5,3.25]},{"id":509,"image_id":17,"category_id":42,"bbox":[1.0,2.0,3.0,4.0]},{"id":800,"image_id":99,"category_id":42,"bbox":[0.0009222025521668617,0.019131928830934657,0.01,0.01]}],"statuses":{"processed":2,"processed_empty":1,"unprocessed":1,"failed":0}});
    verify(&f, "out", expected);
    assert_eq!(
        std::fs::read(f.root.join("labels.json")).unwrap(),
        serde_json::to_vec(&data).unwrap()
    );
    code(f.export("out"), "output_exists");
}

fn verify(f: &Fixture, dest: &str, expected: Value) {
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let expected_path = f.root.join("literal-expectations.json");
    std::fs::write(&expected_path, serde_json::to_vec(&expected).unwrap()).unwrap();
    let result = std::process::Command::new(repo.join(".tools/bun/bun-windows-x64/bun.exe"))
        .arg(repo.join("tests/annotation/verify-coco.js"))
        .arg(f.root.join(dest))
        .arg(expected_path)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "independent checker: {} {}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    eprint!("{}", String::from_utf8_lossy(&result.stdout));
}

#[test]
fn coco_malformed_and_limits_reject_before_any_mutation() {
    let f = Fixture::new();
    let rev = f.revision();
    for kind in 0..8 {
        let mut d = f.data();
        match kind {
            0 => {
                d["annotations"][1]["id"] = json!(501);
            }
            1 => {
                d["images"][1]["id"] = json!(17);
            }
            2 => {
                d["categories"] = json!([{"id":42,"name":"person"},{"id":42,"name":"other"}]);
            }
            3 => {
                d["annotations"][2]["category_id"] = json!(404);
            }
            4 => {
                d["annotations"][2]["image_id"] = json!(404);
            }
            5 => {
                d["categories"][0]["name"] = json!("");
            }
            6 => {
                d["annotations"][2]["bbox"] = json!([0, 0, -1, 1]);
            }
            _ => {
                d["images"][0]["file_name"] = json!("../outside.png");
            }
        };
        code(f.import(&d, &format!("bad-{kind}")), "invalid_coco");
        assert_eq!(f.revision(), rev);
    }
    let mut d = f.data();
    d["annotations"] = json!((0..201)
        .map(|i| json!({"id":i,"image_id":17,"category_id":42,"bbox":[0,0,1,1]}))
        .collect::<Vec<_>>());
    code(f.import(&d, "big"), "coco_limit_exceeded");
    assert_eq!(f.revision(), rev);
}

#[test]
fn coco_protected_and_human_deleted_regions_conflict_without_false_human_import() {
    let f = Fixture::new();
    ok(f.import(&f.data(), "one"));
    let objs = f.objects(0)["objects"].as_array().unwrap().clone();
    ok(f.op("annotations.apply",json!({"submission_id":"human","image_id":f.images[0]["image_id"],"content_version":f.images[0]["content_version"],"operations":[{"op":"update","object_id":objs[0]["object_id"],"expected_version":1,"category_id":f.category,"bbox":objs[0]["bbox"]},{"op":"delete","object_id":objs[1]["object_id"],"expected_version":1}]}),Actor::Human));
    // Human identical update is a noop; make a real edit to establish protection.
    let left = f.objects(0)["objects"][0].clone();
    ok(f.op("annotations.apply",json!({"submission_id":"human-edit","image_id":f.images[0]["image_id"],"content_version":f.images[0]["content_version"],"operations":[{"op":"update","object_id":left["object_id"],"expected_version":left["version"],"category_id":f.category,"bbox":[0.25,1.75,2.5,3.25]}]}),Actor::Human));
    let r = ok(f.import(&f.data(), "two"));
    assert!(r["conflicts"].as_u64().unwrap() >= 1);
    assert_eq!(f.objects(0)["objects"].as_array().unwrap().len(), 1);
    assert_eq!(f.objects(0)["objects"][0]["protected"], true);
    let h = ok(f.op(
        "annotations.history",
        json!({"image_id":f.images[1]["image_id"]}),
        Actor::Agent,
    ));
    assert_eq!(h["history"][0]["actor"], "import");
}

#[test]
fn coco_edited_values_missing_changed_sources_and_true_empty_have_distinct_coverage() {
    let f = Fixture::new();
    ok(f.import(&f.data(), "one"));
    let o = f.objects(1)["objects"][0].clone();
    let edit=ok(f.op("annotations.apply",json!({"submission_id":"edit","image_id":f.images[1]["image_id"],"content_version":f.images[1]["content_version"],"operations":[{"op":"update","object_id":o["object_id"],"expected_version":1,"category_id":f.category,"bbox":[2.25,3.5,4.125,5.75]}]}),Actor::Human));
    assert_eq!(edit["status"], "changed");
    ok(f.export("edited"));
    let d: Value =
        serde_json::from_slice(&std::fs::read(f.root.join("edited/annotations.json")).unwrap())
            .unwrap();
    assert_eq!(d["annotations"][2]["bbox"], json!([2.25, 3.5, 4.125, 5.75]));
    verify(
        &f,
        "edited",
        json!({"revision":edit["revision"],"selected":4,"failed":0,"unprocessed":1,"images":[{"id":17,"width":10,"height":20,"suffix":"/甲/same.png"},{"id":99,"width":10,"height":20,"suffix":"/乙/same.png"},{"id":103,"width":10,"height":20,"suffix":"/empty.png"}],"categories":[{"id":42,"name":"person"}],"annotations":[{"id":501,"image_id":17,"category_id":42,"bbox":[0.125,1.75,2.5,3.25]},{"id":509,"image_id":17,"category_id":42,"bbox":[1.0,2.0,3.0,4.0]},{"id":800,"image_id":99,"category_id":42,"bbox":[2.25,3.5,4.125,5.75]}],"statuses":{"processed":2,"processed_empty":1,"unprocessed":1,"failed":0}}),
    );
    let original = std::fs::read(f.root.join("甲/same.png")).unwrap();
    std::fs::write(f.root.join("甲/same.png"), b"not original").unwrap();
    std::fs::remove_file(f.root.join("乙/same.png")).unwrap();
    let r = ok(f.export("unavailable"));
    assert_eq!(r["failed"], 2);
    assert_eq!(r["exported"], 1);
    assert_eq!(r["annotations"], 0);
    assert_eq!(r["unprocessed"], 1);
    let manifest: Value =
        serde_json::from_slice(&std::fs::read(f.root.join("unavailable/manifest.json")).unwrap())
            .unwrap();
    assert_eq!(manifest["images"][0]["reason"], "source_changed");
    assert_eq!(manifest["images"][1]["reason"], "source_missing");
    assert_eq!(manifest["images"][2]["status"], "processed_empty");
    std::fs::write(f.root.join("甲/same.png"), original).unwrap();
}

#[test]
fn coco_dimensions_path_association_unsupported_and_reimport_conflicts_are_explicit() {
    let f = Fixture::new();
    let mut d = f.data();
    d["images"][0]["width"] = json!(11);
    let r = ok(f.import(&d, "wrong-size"));
    assert_eq!(r["images"][0]["error"], "image_dimensions_mismatch");
    assert!(f.objects(0)["objects"].as_array().unwrap().is_empty());
    d = f.data();
    d["images"][0]["file_name"] = json!("乙/same.png");
    code(f.import(&d, "wrong-path"), "invalid_coco");
    d = f.data();
    d["annotations"][0]["segmentation"] = json!([[0, 0, 1, 0, 1, 1]]);
    d["annotations"][0]["iscrowd"] = json!(1);
    let r = ok(f.import(&d, "unsupported"));
    assert_eq!(r["unsupported"], json!(["iscrowd", "segmentation"]));
    let r = ok(f.import(&d, "same-source-new-run"));
    assert_eq!(r["conflicts"], 0);
    assert_eq!(f.objects(0)["objects"].as_array().unwrap().len(), 2);
    d["annotations"][0]["bbox"] = json!([0.5, 1.75, 2.5, 3.25]);
    let r = ok(f.import(&d, "changed-source"));
    assert_eq!(r["conflicts"], 0);
    assert!(f.objects(0)["objects"]
        .as_array()
        .unwrap()
        .iter()
        .any(|o| o["bbox"] == json!([0.5, 1.75, 2.5, 3.25])));
    let r = ok(f.import(&d, "unsupported"));
    assert_eq!(r["failed"], 3);
    assert_eq!(r["images"][0]["error"], "submission_id_conflict");
}

#[test]
fn coco_byte_image_limits_truncated_json_no_init_and_existing_dest_are_safe() {
    let f = Fixture::new();
    let rev = f.revision();
    std::fs::write(f.root.join("large.json"), vec![b' '; 16 * 1024 * 1024 + 1]).unwrap();
    let p = json!({"path":"large.json","image_root":f.root,"source_namespace":"survey","submission_id":"oversize","images":[],"categories":[]});
    code(f.op("coco.import", p, Actor::Agent), "coco_limit_exceeded");
    let mut d = f.data();
    d["images"] = json!((0..201)
        .map(|id| json!({"id":id,"file_name":format!("{id}.png"),"width":10,"height":20}))
        .collect::<Vec<_>>());
    code(f.import(&d, "too-many-images"), "coco_limit_exceeded");
    std::fs::write(f.root.join("truncated.json"), b"{\"images\":[").unwrap();
    code(f.op("coco.import",json!({"path":"truncated.json","image_root":f.root,"source_namespace":"survey","submission_id":"truncated","images":[],"categories":[]}),Actor::Agent),"invalid_coco");
    assert_eq!(f.revision(), rev);
    std::fs::create_dir(f.root.join("occupied")).unwrap();
    std::fs::write(f.root.join("occupied/keep"), b"KEEP").unwrap();
    code(f.export("occupied"), "output_exists");
    assert_eq!(
        std::fs::read(f.root.join("occupied/keep")).unwrap(),
        b"KEEP"
    );
    let other = f.root.join("no-project");
    std::fs::create_dir(&other).unwrap();
    let r = call(
        "coco.import",
        json!({"workspace_root":other,"path":"none.json","image_root":other,"source_namespace":"s","submission_id":"s","images":[],"categories":[]}),
        Some(&f.id),
        Actor::Agent,
    );
    code(r, "project_not_found");
    assert!(!other.join(".annotai").exists());
}

#[test]
fn coco_model_origin_cannot_select_import_overlap_authority() {
    let f = Fixture::new();
    ok(f.import(&f.data(), "one"));
    let origin = f.objects(0)["objects"][0]["origin"].clone();
    let mut forged = origin.clone();
    forged["external"]["id"] = json!("forged");
    let r=ok(f.op("annotations.apply",json!({"submission_id":"forged","image_id":f.images[0]["image_id"],"content_version":f.images[0]["content_version"],"operations":[{"op":"create","category_id":f.category,"bbox":[1,2,1,1],"origin":forged}]}),Actor::Agent));
    assert_eq!(r["status"], "conflict");
    assert_eq!(r["issues"][0]["code"], "ambiguous_identity");
    let r=ok(f.op("annotations.apply",json!({"submission_id":"rust-import-not-coco","image_id":f.images[0]["image_id"],"content_version":f.images[0]["content_version"],"operations":[{"op":"create","category_id":f.category,"bbox":[1,2,1,1],"origin":origin}]}),Actor::Import));
    assert_eq!(r["status"], "conflict");
}

#[test]
fn coco_source_namespace_does_not_merge_and_human_deleted_region_blocks_new_external_id() {
    let f = Fixture::new();
    ok(f.import(&f.data(), "one"));
    let objects = f.objects(0)["objects"].as_array().unwrap().clone();
    ok(f.op("annotations.apply",json!({"submission_id":"delete","image_id":f.images[0]["image_id"],"content_version":f.images[0]["content_version"],"operations":[{"op":"delete","object_id":objects[0]["object_id"],"expected_version":1}]}),Actor::Human));
    let mut d = f.data();
    d["annotations"][0]["id"] = json!(999);
    let r = ok(f.import(&d, "new-id"));
    assert_eq!(r["images"][0]["status"], "conflict");
    assert_eq!(f.objects(0)["objects"].as_array().unwrap().len(), 1);
    let mut p = json!({"path":"labels.json","image_root":f.root,"source_namespace":"another-file-namespace","submission_id":"other-source","images":[{"external_id":17,"image_id":f.images[0]["image_id"],"content_version":f.images[0]["content_version"]},{"external_id":99,"image_id":f.images[1]["image_id"],"content_version":f.images[1]["content_version"]},{"external_id":103,"image_id":f.images[2]["image_id"],"content_version":f.images[2]["content_version"]}],"categories":[{"external_id":42,"category_id":f.category}]});
    let r = ok(f.op("coco.import", p.clone(), Actor::Agent));
    assert!(r["conflicts"].as_u64().unwrap() >= 2);
    assert_eq!(f.objects(1)["objects"].as_array().unwrap().len(), 1);
    p["actor"] = json!("human");
    code(f.op("coco.import", p, Actor::Agent), "invalid_payload");
}

#[test]
fn coco_import_storage_failure_rolls_back_shared_history_conflict_outcome_transaction() {
    let f = Fixture::new();
    let rev = f.revision();
    let db = rusqlite::Connection::open(f.root.join(".annotai/project.sqlite3")).unwrap();
    db.execute_batch("BEGIN").unwrap();
    let _: i64 = db
        .query_row("SELECT revision FROM project", [], |r| r.get(0))
        .unwrap();
    let r = ok(f.import(&f.data(), "blocked-commit"));
    assert_eq!(r["failed"], 3);
    assert_eq!(r["images"][0]["error"], "storage_busy");
    db.execute_batch("ROLLBACK").unwrap();
    assert_eq!(f.revision(), rev);
    for table in [
        "objects",
        "annotation_history",
        "annotation_submissions",
        "annotation_conflicts",
        "annotation_history_links",
    ] {
        let n: i64 = db
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0, "{table}");
    }
    let r = ok(f.import(&f.data(), "blocked-commit"));
    assert_eq!(r["imported"], 3);
    assert_eq!(r["failed"], 0);
}

#[test]
fn coco_export_racing_same_destination_is_no_clobber_and_leaves_only_owned_partial() {
    let f = Fixture::new();
    ok(f.import(&f.data(), "one"));
    let payload = json!({"workspace_root":f.root,"destination":"race","image_ids":f.images.iter().map(|i|i["image_id"].clone()).collect::<Vec<_>>(),"source_namespace":"survey","path":"labels.json","image_root":f.root});
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
    let mut workers = Vec::new();
    for _ in 0..2 {
        let p = payload.clone();
        let id = f.id.clone();
        let barrier = barrier.clone();
        workers.push(std::thread::spawn(move || {
            barrier.wait();
            call("coco.export", p, Some(&id), Actor::Agent)
        }));
    }
    let results: Vec<_> = workers.into_iter().map(|w| w.join().unwrap()).collect();
    assert_eq!(
        results.iter().filter(|v| v["ok"] == true).count(),
        1,
        "{results:?}"
    );
    assert_eq!(
        results
            .iter()
            .filter(|v| v["error"]["code"] == "output_exists")
            .count(),
        1,
        "{results:?}"
    );
    let d: Value =
        serde_json::from_slice(&std::fs::read(f.root.join("race/annotations.json")).unwrap())
            .unwrap();
    assert_eq!(d["annotations"].as_array().unwrap().len(), 3);
}

#[test]
fn coco_external_image_category_and_annotation_bindings_cannot_be_reassigned() {
    let f = Fixture::new();
    ok(f.import(&f.data(), "one"));
    let rev = f.revision();
    let mut d = f.data();
    d["annotations"][0]["image_id"] = json!(99);
    code(f.import(&d, "move-object"), "external_id_conflict");
    assert_eq!(f.revision(), rev);
    d = f.data();
    d["images"][0]["id"] = json!(99);
    d["images"][1]["id"] = json!(17);
    code(f.import(&d, "move-image"), "invalid_coco");
    assert_eq!(f.revision(), rev);
}

#[test]
fn coco_two_hundred_boxes_boundary_touch_omissions_and_changed_source_remain_safe() {
    let f = Fixture::new();
    let mut d = f.data();
    d["annotations"] = json!((0..200).map(|i|json!({"id":i,"image_id":17,"category_id":42,"bbox":if i==199{json!([2.5,1.75,2.5,3.25])}else{json!([0.0,1.75,2.5,3.25])}})).collect::<Vec<_>>());
    let r = ok(f.import(&d, "at-limit"));
    assert_eq!(r["imported"], 3);
    assert_eq!(r["conflicts"], 0);
    let objects=ok(f.op("annotations.list",json!({"image_id":f.images[0]["image_id"],"content_version":f.images[0]["content_version"],"limit":200}),Actor::Agent));
    assert_eq!(objects["objects"].as_array().unwrap().len(), 200);
    d["annotations"] = json!([]);
    let r = ok(f.import(&d, "omissions"));
    assert_eq!(r["conflicts"], 0);
    let exported = ok(f.export("no-delete"));
    assert_eq!(exported["annotations"], 200);
    assert_eq!(exported["exported"], 3);
    let data: Value =
        serde_json::from_slice(&std::fs::read(f.root.join("no-delete/manifest.json")).unwrap())
            .unwrap();
    assert_eq!(data["images"][0]["status"], "processed");
    std::fs::write(f.root.join("甲/same.png"), b"changed").unwrap();
    let r = ok(f.import(&d, "source-changed"));
    assert_eq!(r["images"][0]["status"], "failed");
    assert_eq!(r["images"][0]["error"], "source_changed");
}

#[test]
fn coco_absolute_paths_inside_explicit_root_work_and_unavailable_orientation_is_never_empty() {
    let f = Fixture::new();
    let mut d = f.data();
    d["images"][0]["file_name"] = json!(std::fs::canonicalize(f.root.join("甲/same.png")).unwrap());
    ok(f.import(&d, "absolute"));
    // Reindex an undecodable original, keeping the source identity but invalidating readiness.
    std::fs::write(f.root.join("empty.png"), b"not png").unwrap();
    ok(f.op("images.index", json!({"paths":["empty.png"]}), Actor::Agent));
    let r = ok(f.export("unavailable-decode"));
    assert_eq!(r["failed"], 1);
    assert_eq!(r["exported"], 2);
    assert_eq!(r["unprocessed"], 1);
    let m: Value = serde_json::from_slice(
        &std::fs::read(f.root.join("unavailable-decode/manifest.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(m["images"][2]["status"], "failed");
    assert_eq!(m["images"][2]["reason"], "image_unavailable");
}

#[test]
fn coco_exact_retry_after_human_taxonomy_edit_replays_historical_outcome() {
    let f = Fixture::new();
    ok(f.import(&f.data(), "one"));
    ok(f.op("categories.apply",json!({"operations":[{"op":"rename","category_id":f.category,"expected_version":1,"name":"human renamed"}]}),Actor::Human));
    let revision = f.revision();
    let r = ok(f.import(&f.data(), "one"));
    assert_eq!(r["skipped"], 3);
    assert_eq!(r["failed"], 0);
    assert_eq!(f.revision(), revision);
}

#[test]
fn coco_nonidentity_and_unknown_exif_imports_fail_without_processing_markers() {
    let f = Fixture::new();
    for orientation in [6u16, 9] {
        let name = format!("orientation-{orientation}.jpg");
        let path = f.root.join(&name);
        image::RgbImage::from_pixel(10, 20, image::Rgb([1, 2, 3]))
            .save(&path)
            .unwrap();
        let original = std::fs::read(&path).unwrap();
        let mut exif = b"Exif\0\0II\x2a\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".to_vec();
        exif.extend_from_slice(&orientation.to_le_bytes());
        exif.extend_from_slice(&[0; 6]);
        let mut bytes = vec![0xff, 0xd8, 0xff, 0xe1];
        bytes.extend_from_slice(&((exif.len() + 2) as u16).to_be_bytes());
        bytes.extend(exif);
        bytes.extend_from_slice(&original[2..]);
        std::fs::write(&path, &bytes).unwrap();
        let indexed = ok(f.op("images.index", json!({"paths":[name]}), Actor::Agent));
        let image = &indexed["entries"][0];
        assert_eq!(image["status"], "unavailable");
        let labels = json!({"images":[{"id":1,"file_name":name,"width":10,"height":20}],"categories":[],"annotations":[]});
        std::fs::write(
            f.root.join("orientation.json"),
            serde_json::to_vec(&labels).unwrap(),
        )
        .unwrap();
        let r=ok(f.op("coco.import",json!({"path":"orientation.json","image_root":f.root,"source_namespace":"orientation","submission_id":format!("o-{orientation}"),"images":[{"external_id":1,"image_id":image["image_id"],"content_version":image["content_version"]}],"categories":[]}),Actor::Agent));
        assert_eq!(r["failed"], 1);
        assert_eq!(r["images"][0]["error"], "image_unavailable");
        assert_eq!(std::fs::read(path).unwrap(), bytes);
    }
}

#[test]
fn coco_export_observes_one_revision_under_concurrent_writer() {
    let f = Fixture::new();
    ok(f.import(&f.data(), "one"));
    let base = f.revision().as_u64().unwrap();
    let object = f.objects(1)["objects"][0]["object_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stop_writer = stop.clone();
    let db = f.root.join(".annotai/project.sqlite3");
    let category = f.category.clone();
    // Independent test writer mutates name/geometry/revision atomically to make
    // mixed-snapshot exports observable. No runtime fault/test API or SQL importer.
    let writer = std::thread::spawn(move || {
        let c = rusqlite::Connection::open(db).unwrap();
        c.busy_timeout(std::time::Duration::from_secs(2)).unwrap();
        let mut n = 0u32;
        while !stop_writer.load(std::sync::atomic::Ordering::SeqCst) {
            c.execute_batch("BEGIN IMMEDIATE").unwrap();
            n += 1;
            c.execute(
                "UPDATE categories SET name=?1 WHERE category_id=?2",
                rusqlite::params![format!("snapshot-{n}"), category],
            )
            .unwrap();
            c.execute(
                "UPDATE box_geometries SET x=?1 WHERE object_id=?2",
                rusqlite::params![(n % 100) as f64 / 100.0, object],
            )
            .unwrap();
            c.execute("UPDATE project SET revision=revision+1", [])
                .unwrap();
            c.execute_batch("COMMIT").unwrap();
        }
    });
    let outcomes = || {
        for i in 0..8 {
            let dest = format!("snapshot-{i}");
            let r = ok(f.export(&dest));
            let n = r["revision"].as_u64().unwrap() - base;
            let out: Value = serde_json::from_slice(
                &std::fs::read(f.root.join(format!("{dest}/annotations.json"))).unwrap(),
            )
            .unwrap();
            if n == 0 {
                assert_eq!(out["categories"][0]["name"], "person");
            } else {
                assert_eq!(out["categories"][0]["name"], format!("snapshot-{n}"));
                assert_eq!(
                    out["annotations"][2]["bbox"][0],
                    json!((n % 100) as f64 / 100.0)
                );
            }
        }
    };
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(outcomes));
    stop.store(true, std::sync::atomic::Ordering::SeqCst);
    writer.join().unwrap();
    result.unwrap();
}

#[test]
fn coco_duplicate_known_json_fields_and_native_additions_export_completely() {
    let f = Fixture::new();
    let rev = f.revision();
    let file = serde_json::to_string(&f.data())
        .unwrap()
        .replace("\"id\":501", "\"id\":501,\"id\":502");
    std::fs::write(f.root.join("duplicate.json"), file).unwrap();
    code(f.op("coco.import",json!({"path":"duplicate.json","image_root":f.root,"source_namespace":"survey","submission_id":"duplicate","images":[],"categories":[]}),Actor::Agent),"invalid_coco");
    assert_eq!(f.revision(), rev);
    ok(f.import(&f.data(), "one"));
    ok(f.op("annotations.apply",json!({"submission_id":"native","image_id":f.images[2]["image_id"],"content_version":f.images[2]["content_version"],"operations":[{"op":"create","category_id":f.category,"bbox":[7,15,1,1]}]}),Actor::Agent));
    let r = ok(f.export("unmapped"));
    assert_eq!(r["failed"], 0);
    assert_eq!(r["exported"], 3);
    assert_eq!(r["annotations"], 4);
    let m: Value =
        serde_json::from_slice(&std::fs::read(f.root.join("unmapped/manifest.json")).unwrap())
            .unwrap();
    assert_eq!(m["images"][2]["status"], "processed");
}

fn native_export(f: &Fixture, destination: &str) -> Value {
    f.op("coco.export",json!({"destination":destination,"image_ids":f.images.iter().map(|i|i["image_id"].clone()).collect::<Vec<_>>()}),Actor::Agent)
}
fn output(f: &Fixture, destination: &str, file: &str) -> Value {
    serde_json::from_slice(&std::fs::read(f.root.join(destination).join(file)).unwrap()).unwrap()
}

#[test]
fn coco_fix1_fresh_agent_native_boxes_empty_work_and_untouched_export_without_import() {
    let f = Fixture::new();
    let a=ok(f.op("annotations.apply",json!({"submission_id":"new-detection","image_id":f.images[0]["image_id"],"content_version":f.images[0]["content_version"],"operations":[{"op":"create","category_id":f.category,"bbox":[0.125,1.75,2.5,3.25]}]}),Actor::Agent));
    ok(f.op("annotations.apply",json!({"submission_id":"known-empty","image_id":f.images[2]["image_id"],"content_version":f.images[2]["content_version"],"operations":[]}),Actor::Agent));
    let r = ok(native_export(&f, "native"));
    assert_eq!(r["exported"], 2);
    assert_eq!(r["unprocessed"], 2);
    assert_eq!(r["annotations"], 1);
    assert_eq!(r["failed"], 0);
    let m = output(&f, "native", "manifest.json");
    assert_eq!(m["images"][2]["status"], "processed_empty");
    assert_eq!(m["images"][3]["status"], "unprocessed");
    assert_eq!(m["images"][0]["work_evidence"][0]["actor"], "agent");
    let d = output(&f, "native", "annotations.json");
    let first_id = if f.images[0]["image_id"].as_str() < f.images[2]["image_id"].as_str() {
        1
    } else {
        2
    };
    let empty_id = 3 - first_id;
    verify(
        &f,
        "native",
        json!({"revision":a["revision"],"selected":4,"failed":0,"unprocessed":2,"images":[{"id":first_id,"width":10,"height":20,"suffix":"/甲/same.png"},{"id":empty_id,"width":10,"height":20,"suffix":"/empty.png"}],"categories":[{"id":1,"name":"person"}],"annotations":[{"id":1,"image_id":first_id,"category_id":1,"bbox":[0.125,1.75,2.5,3.25]}],"statuses":{"processed":1,"processed_empty":1,"unprocessed":2,"failed":0}}),
    );
    ok(native_export(&f, "native-again"));
    assert_eq!(d, output(&f, "native-again", "annotations.json"));
    assert_eq!(
        m["id_mappings"],
        output(&f, "native-again", "manifest.json")["id_mappings"]
    );
    ok(f.op("coco.export",json!({"destination":"native-reordered","image_ids":f.images.iter().rev().map(|i|i["image_id"].clone()).collect::<Vec<_>>()}),Actor::Agent));
    assert_eq!(
        m["id_mappings"],
        output(&f, "native-reordered", "manifest.json")["id_mappings"]
    );
    assert_eq!(
        f.objects(0)["objects"][0]["origin"]["external"],
        Value::Null
    );
    assert_eq!(f.objects(0)["objects"][0]["protected"], false);
}

#[test]
fn coco_fix1_imported_then_manual_extra_box_new_class_and_deleted_unused_category() {
    let f = Fixture::new();
    let extra = ok(f.op(
        "categories.apply",
        json!({"operations":[{"op":"create","name":"bicycle"},{"op":"create","name":"unused"}]}),
        Actor::Human,
    ));
    let bicycle = extra["changed"][0]["category_id"].clone();
    let unused = extra["changed"][1]["category_id"].clone();
    let mut data = f.data();
    data["categories"] = json!([{"id":42,"name":"person"},{"id":1,"name":"unused"}]);
    std::fs::write(
        f.root.join("labels.json"),
        serde_json::to_vec(&data).unwrap(),
    )
    .unwrap();
    ok(f.op("coco.import",json!({"path":"labels.json","image_root":f.root,"source_namespace":"survey","submission_id":"import","images":[{"external_id":17,"image_id":f.images[0]["image_id"],"content_version":f.images[0]["content_version"]},{"external_id":99,"image_id":f.images[1]["image_id"],"content_version":f.images[1]["content_version"]},{"external_id":103,"image_id":f.images[2]["image_id"],"content_version":f.images[2]["content_version"]}],"categories":[{"external_id":42,"category_id":f.category},{"external_id":1,"category_id":unused}]}),Actor::Agent));
    ok(f.op(
        "categories.apply",
        json!({"operations":[{"op":"delete","category_id":unused,"expected_version":1}]}),
        Actor::Human,
    ));
    let r = ok(f.export("deleted-unused"));
    assert_eq!(r["exported"], 3);
    assert_eq!(
        output(&f, "deleted-unused", "annotations.json")["categories"],
        json!([{"id":42,"name":"person"}])
    );
    let edit=ok(f.op("annotations.apply",json!({"submission_id":"manual-extra","image_id":f.images[0]["image_id"],"content_version":f.images[0]["content_version"],"operations":[{"op":"create","category_id":bicycle,"bbox":[6.25,10.5,2.125,3.75]}]}),Actor::Human));
    let r = ok(f.export("mixed"));
    assert_eq!(r["exported"], 3);
    assert_eq!(r["annotations"], 4);
    assert_eq!(r["failed"], 0);
    // ID 1 remains reserved by the historical source category, so native bicycle gets 2.
    verify(
        &f,
        "mixed",
        json!({"revision":edit["revision"],"selected":4,"failed":0,"unprocessed":1,"images":[{"id":17,"width":10,"height":20,"suffix":"/甲/same.png"},{"id":99,"width":10,"height":20,"suffix":"/乙/same.png"},{"id":103,"width":10,"height":20,"suffix":"/empty.png"}],"categories":[{"id":2,"name":"bicycle"},{"id":42,"name":"person"}],"annotations":[{"id":501,"image_id":17,"category_id":42,"bbox":[0.125,1.75,2.5,3.25]},{"id":509,"image_id":17,"category_id":42,"bbox":[1.0,2.0,3.0,4.0]},{"id":800,"image_id":99,"category_id":42,"bbox":[0.0009222025521668617,0.019131928830934657,0.01,0.01]},{"id":1,"image_id":17,"category_id":2,"bbox":[6.25,10.5,2.125,3.75]}],"statuses":{"processed":2,"processed_empty":1,"unprocessed":1,"failed":0}}),
    );
    let before = output(&f, "mixed", "annotations.json");
    ok(f.export("mixed-repeat"));
    assert_eq!(before, output(&f, "mixed-repeat", "annotations.json"));
}

#[test]
fn coco_fix1_native_human_executable_full_workflow() {
    for actor in [Actor::Agent, Actor::Human] {
        // Every project creation, image index, class creation, box submission and
        // export is a real executable call, with no reference labels/import.
        let f = Fixture::new_via(true);
        let p = ok(executable_call(
            "annotations.apply",
            json!({"workspace_root":f.root,"submission_id":"native-child","image_id":f.images[0]["image_id"],"content_version":f.images[0]["content_version"],"operations":[{"op":"create","category_id":f.category,"bbox":[0.25,2.5,3.75,4.125]}]}),
            Some(&f.id),
            actor,
        ));
        assert_eq!(p["status"], "changed");
        let r = ok(executable_call(
            "coco.export",
            json!({"workspace_root":f.root,"image_ids":[f.images[0]["image_id"]],"destination":"executable-native"}),
            Some(&f.id),
            Actor::Agent,
        ));
        assert_eq!(r["exported"], 1);
        assert_eq!(r["annotations"], 1);
        verify(
            &f,
            "executable-native",
            json!({"revision":p["revision"],"selected":1,"failed":0,"unprocessed":0,"images":[{"id":1,"width":10,"height":20,"suffix":"/甲/same.png"}],"categories":[{"id":1,"name":"person"}],"annotations":[{"id":1,"image_id":1,"category_id":1,"bbox":[0.25,2.5,3.75,4.125]}],"statuses":{"processed":1}}),
        );
        assert_eq!(
            f.objects(0)["objects"][0]["protected"],
            actor == Actor::Human
        );
    }
}

#[test]
fn coco_fix1_source_ids_survive_omitted_labels_and_native_allocation_avoids_collisions() {
    let f = Fixture::new();
    let mut d = f.data();
    d["annotations"][0]["id"] = json!(1);
    ok(f.import(&d, "first"));
    let imported = f.objects(0)["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["origin"]["external"]["id"] == "1")
        .unwrap()["object_id"]
        .clone();
    let new=ok(f.op("annotations.apply",json!({"submission_id":"extra","image_id":f.images[0]["image_id"],"content_version":f.images[0]["content_version"],"operations":[{"op":"create","category_id":f.category,"bbox":[7,15,1,1]}]}),Actor::Human));
    let native = new["changed"][0]["object_id"].as_str().unwrap();
    d["annotations"] = json!([]);
    ok(f.import(&d, "omitted"));
    ok(f.export("reserved"));
    let m = output(&f, "reserved", "manifest.json");
    assert_eq!(m["id_mappings"]["objects"][imported.as_str().unwrap()], 1);
    assert_eq!(m["id_mappings"]["objects"][native], 2);
    let d = output(&f, "reserved", "annotations.json");
    assert_eq!(d["annotations"].as_array().unwrap().len(), 4);
    assert_eq!(d["annotations"][0]["bbox"], json!([0.125, 1.75, 2.5, 3.25]));
}

#[test]
fn coco_fix1_failed_work_visible_without_empty_inference_and_live_objects_still_export() {
    let f = Fixture::new();
    let r=ok(f.op("annotations.apply",json!({"submission_id":"invalid","image_id":f.images[1]["image_id"],"content_version":f.images[1]["content_version"],"operations":[{"op":"create","category_id":f.category,"bbox":[0,0,-1,1]}]}),Actor::Agent));
    assert_eq!(r["status"], "rejected");
    let r=ok(f.op("annotations.apply",json!({"submission_id":"human","image_id":f.images[0]["image_id"],"content_version":f.images[0]["content_version"],"operations":[{"op":"create","category_id":f.category,"bbox":[1,2,3,4]}]}),Actor::Human));
    let id = r["changed"][0]["object_id"].clone();
    let r=ok(f.op("annotations.apply",json!({"submission_id":"conflict","image_id":f.images[0]["image_id"],"content_version":f.images[0]["content_version"],"operations":[{"op":"update","object_id":id,"expected_version":1,"category_id":f.category,"bbox":[2,3,3,4]}]}),Actor::Agent));
    assert_eq!(r["status"], "conflict");
    let r = ok(native_export(&f, "work"));
    assert_eq!(r["failed"], 2);
    assert_eq!(r["exported"], 1);
    assert_eq!(r["annotations"], 1);
    assert_eq!(r["unprocessed"], 2);
    let m = output(&f, "work", "manifest.json");
    assert_eq!(m["images"][0]["status"], "failed");
    assert_eq!(
        m["images"][0]["work_evidence"][0]["issues"][0]["code"],
        "protected_object"
    );
    assert_eq!(m["images"][1]["work_evidence"][0]["status"], "rejected");
    assert_eq!(m["quality_verified"], false);
    assert_eq!(
        output(&f, "work", "annotations.json")["annotations"][0]["bbox"],
        json!([1.0, 2.0, 3.0, 4.0])
    );
    code(
        f.op(
            "coco.export",
            json!({"destination":"incomplete","image_ids":[],"source_namespace":"survey"}),
            Actor::Agent,
        ),
        "invalid_payload",
    );
}

#[test]
fn coco_fix1_latest_failed_attempt_cannot_publish_previous_empty_as_complete() {
    let f = Fixture::new();
    ok(f.op("annotations.apply",json!({"submission_id":"empty","image_id":f.images[0]["image_id"],"content_version":f.images[0]["content_version"],"operations":[]}),Actor::Human));
    ok(f.op("annotations.apply",json!({"submission_id":"bad","image_id":f.images[0]["image_id"],"content_version":f.images[0]["content_version"],"operations":[{"op":"create","category_id":f.category,"bbox":[0,0,-1,1]}]}),Actor::Agent));
    let r = ok(native_export(&f, "no-false-negative"));
    assert_eq!(r["exported"], 0);
    assert_eq!(r["failed"], 1);
    assert_eq!(r["unprocessed"], 3);
    let m = output(&f, "no-false-negative", "manifest.json");
    assert_eq!(m["images"][0]["included"], false);
    assert_eq!(m["images"][0]["work_evidence"].as_array().unwrap().len(), 2);
}
