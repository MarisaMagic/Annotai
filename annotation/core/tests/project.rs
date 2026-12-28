mod common;
use annotai_core::{execute, Request};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

struct Sandbox(PathBuf);
impl Sandbox {
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "annotai-project-{}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn root(&self) -> PathBuf {
        let p = self.0.join("图片 workspace");
        std::fs::create_dir_all(&p).unwrap();
        p
    }
}
impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn call(op: &str, payload: Value, id: Option<&str>) -> Value {
    serde_json::to_value(execute(Request {
        version: 1,
        request_id: "project-test".into(),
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
fn create(root: &Path) -> Value {
    ok(call("project.create", json!({"workspace_root":root}), None))
}
fn index(root: &Path, id: &str, paths: Value) -> Value {
    ok(call(
        "images.index",
        json!({"workspace_root":root,"paths":paths}),
        Some(id),
    ))
}
fn list(root: &Path, id: &str) -> Value {
    ok(call(
        "images.list",
        json!({"workspace_root":root}),
        Some(id),
    ))
}
fn png(path: &Path, w: u32, h: u32) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    image::RgbImage::from_pixel(w, h, image::Rgb([12, 34, 56]))
        .save(path)
        .unwrap();
}
fn jpeg_exif(path: &Path, orientation: u16) {
    image::RgbImage::from_pixel(7, 3, image::Rgb([12, 34, 56]))
        .save(path)
        .unwrap();
    let original = std::fs::read(path).unwrap();
    let mut exif = b"Exif\0\0II\x2a\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".to_vec();
    exif.extend_from_slice(&orientation.to_le_bytes());
    exif.extend_from_slice(&[0; 6]);
    let mut bytes = vec![0xff, 0xd8, 0xff, 0xe1];
    bytes.extend_from_slice(&((exif.len() + 2) as u16).to_be_bytes());
    bytes.extend(exif);
    bytes.extend_from_slice(&original[2..]);
    std::fs::write(path, bytes).unwrap();
}

#[test]
fn open_and_list_never_initialize_browsed_or_typo_locations() {
    let s = Sandbox::new();
    let root = s.root();
    code(
        call("project.open", json!({"workspace_root":root}), None),
        "project_not_found",
    );
    code(
        call(
            "images.list",
            json!({"workspace_root":root}),
            Some("unknown"),
        ),
        "project_not_found",
    );
    assert!(!root.join(".annotai").exists());
    code(
        call(
            "project.create",
            json!({"workspace_root":root.join("typo")}),
            None,
        ),
        "invalid_workspace",
    );
    assert!(!root.join("typo").exists());
}
#[test]
fn explicit_create_reopen_custom_location_and_identity_guards() {
    let s = Sandbox::new();
    let root = s.root();
    let management = s.0.join("private 管理");
    let payload = json!({"workspace_root":root,"management_directory":management});
    let p = ok(call("project.create", payload.clone(), None));
    assert_eq!(p["schema_version"], 4);
    assert_eq!(p["revision"], 0);
    assert_eq!(
        p["workspace_root"],
        std::fs::canonicalize(&root).unwrap().to_str().unwrap()
    );
    assert!(management.join("project.sqlite3").is_file());
    assert!(!root.join(".annotai").exists());
    assert_eq!(ok(call("project.open", payload.clone(), None)), p);
    assert_eq!(ok(call("project.create", payload.clone(), None)), p);
    code(
        call("project.open", payload.clone(), Some("wrong")),
        "project_id_mismatch",
    );
    code(
        call("project.create", payload.clone(), Some("wrong")),
        "project_id_mismatch",
    );
    let other = s.0.join("other");
    std::fs::create_dir(&other).unwrap();
    code(
        call(
            "project.open",
            json!({"workspace_root":other,"management_directory":management}),
            None,
        ),
        "workspace_mismatch",
    );
}
#[test]
fn management_conflicts_cannot_overwrite_user_files_or_initialize_on_id_mismatch() {
    let s = Sandbox::new();
    let root = s.root();
    let file = s.0.join("management-file");
    std::fs::write(&file, b"keep").unwrap();
    code(
        call(
            "project.create",
            json!({"workspace_root":root,"management_directory":file}),
            None,
        ),
        "invalid_management_directory",
    );
    assert_eq!(std::fs::read(&file).unwrap(), b"keep");
    let dir = s.0.join("nonempty");
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("user.txt"), b"original").unwrap();
    code(
        call(
            "project.create",
            json!({"workspace_root":root,"management_directory":dir}),
            None,
        ),
        "management_conflict",
    );
    assert!(!dir.join("project.sqlite3").exists());
    code(
        call(
            "project.create",
            json!({"workspace_root":root}),
            Some("caller-supplied"),
        ),
        "project_id_mismatch",
    );
    assert!(!root.join(".annotai").exists());
}
#[test]
fn malformed_future_and_conflicting_storage_is_preserved_byte_for_byte() {
    for kind in ["text", "empty", "future", "malformed"] {
        let s = Sandbox::new();
        let root = s.root();
        let dir = root.join(".annotai");
        std::fs::create_dir(&dir).unwrap();
        let db = dir.join("project.sqlite3");
        match kind {
            "text" => std::fs::write(&db, b"PRIVATE_SENTINEL original").unwrap(),
            "empty" => std::fs::write(&db, b"").unwrap(),
            _ => {
                let c = Connection::open(&db).unwrap();
                c.execute_batch(if kind=="future" {"PRAGMA user_version=99; CREATE TABLE sentinel(value); INSERT INTO sentinel VALUES('keep');"} else {"PRAGMA user_version=1; CREATE TABLE sentinel(value);"}).unwrap();
            }
        }
        let original = std::fs::read(&db).unwrap();
        for op in [
            "project.open",
            "project.create",
            "images.index",
            "images.list",
        ] {
            let payload = if op == "images.index" {
                json!({"workspace_root":root,"paths":[]})
            } else {
                json!({"workspace_root":root})
            };
            let v = call(op, payload, Some("fake"));
            code(
                v,
                if kind == "future" {
                    "unsupported_schema"
                } else {
                    "invalid_project"
                },
            );
            assert_eq!(std::fs::read(&db).unwrap(), original);
        }
        let error = call("project.open", json!({"workspace_root":root}), None);
        code(
            error,
            if kind == "future" {
                "unsupported_schema"
            } else {
                "invalid_project"
            },
        );
        assert_eq!(std::fs::read(&db).unwrap(), original);
    }
}
#[test]
fn generated_images_have_raw_dimensions_stable_ids_and_independent_failures() {
    let s = Sandbox::new();
    let root = s.root();
    png(&root.join("a/same.png"), 3, 8);
    png(&root.join("b/same.png"), 9, 2);
    std::fs::write(root.join("corrupt.png"), b"not a png").unwrap();
    let original = std::fs::read(root.join("a/same.png")).unwrap();
    let p = create(&root);
    let id = p["project_id"].as_str().unwrap();
    let result = index(
        &root,
        id,
        json!(["a/same.png", "b/same.png", "corrupt.png", "missing.png"]),
    );
    let entries = result["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 4);
    assert_eq!(entries[0]["status"], "ready");
    assert_eq!(entries[0]["raw_width"], 3);
    assert_eq!(entries[0]["raw_height"], 8);
    assert_eq!(entries[0]["coordinate_basis"], "raw_pixels");
    assert_eq!(entries[0]["orientation"], 1);
    assert_eq!(entries[0]["display_width"], 3);
    assert_eq!(entries[0]["display_height"], 8);
    assert_ne!(entries[0]["image_id"], entries[1]["image_id"]);
    assert_eq!(entries[2]["status"], "unavailable");
    assert_eq!(entries[2]["reason"], "decode_failed");
    assert_eq!(entries[3]["status"], "unavailable");
    assert_eq!(entries[3]["reason"], "source_missing");
    let again = index(
        &root,
        id,
        json!(["a/../a/same.png", root.join("b/same.png")]),
    );
    assert_eq!(again["entries"][0]["image_id"], entries[0]["image_id"]);
    assert_eq!(again["entries"][1]["image_id"], entries[1]["image_id"]);
    assert_eq!(list(&root, id)["images"].as_array().unwrap().len(), 4);
    assert_eq!(std::fs::read(root.join("a/same.png")).unwrap(), original);
    assert_eq!(
        ok(call("project.open", json!({"workspace_root":root}), None))["project_id"],
        id
    );
}
#[test]
fn exif_transforms_are_explicit_unavailable_and_never_rewrite_originals() {
    let s = Sandbox::new();
    let root = s.root();
    let mut paths = vec![];
    let mut originals = vec![];
    for o in 1..=8 {
        let name = format!("orientation-{o}.jpg");
        jpeg_exif(&root.join(&name), o);
        originals.push(std::fs::read(root.join(&name)).unwrap());
        paths.push(name);
    }
    let p = create(&root);
    let id = p["project_id"].as_str().unwrap();
    let result = index(&root, id, json!(paths));
    for (i, e) in result["entries"].as_array().unwrap().iter().enumerate() {
        assert_eq!(e["orientation"], i + 1);
        assert_eq!(e["raw_width"], 7);
        assert_eq!(e["raw_height"], 3);
        assert_eq!(e["display_width"], if i >= 4 { 3 } else { 7 });
        assert_eq!(e["display_height"], if i >= 4 { 7 } else { 3 });
        assert_eq!(e["status"], if i == 0 { "ready" } else { "unavailable" });
        if i > 0 {
            assert_eq!(e["reason"], "orientation_transform_unavailable");
        }
        assert_eq!(std::fs::read(root.join(&paths[i])).unwrap(), originals[i]);
    }
}
#[test]
fn list_detects_changed_and_missing_sources_without_mutating_database() {
    let s = Sandbox::new();
    let root = s.root();
    png(&root.join("change.png"), 2, 3);
    png(&root.join("gone.png"), 3, 4);
    let p = create(&root);
    let id = p["project_id"].as_str().unwrap();
    let before = index(&root, id, json!(["change.png", "gone.png"]));
    png(&root.join("change.png"), 8, 9);
    std::fs::remove_file(root.join("gone.png")).unwrap();
    let db = root.join(".annotai/project.sqlite3");
    let original = std::fs::read(&db).unwrap();
    let result = list(&root, id);
    let entries = result["images"].as_array().unwrap();
    assert!(entries.iter().any(|e| e["reason"] == "source_changed"));
    assert!(entries.iter().any(|e| e["reason"] == "source_missing"));
    assert!(entries.iter().all(|e| e["status"] == "unavailable"));
    assert_eq!(std::fs::read(&db).unwrap(), original);
    let updated = index(&root, id, json!(["change.png"]));
    assert_eq!(
        updated["entries"][0]["image_id"],
        before["entries"][0]["image_id"]
    );
    assert_eq!(updated["entries"][0]["raw_width"], 8);
}
#[test]
fn same_length_content_changes_are_not_mistaken_for_unchanged_sources() {
    let s = Sandbox::new();
    let root = s.root();
    let path = root.join("same-size.jpg");
    jpeg_exif(&path, 1);
    let p = create(&root);
    let id = p["project_id"].as_str().unwrap();
    index(&root, id, json!(["same-size.jpg"]));
    let mut bytes = std::fs::read(&path).unwrap();
    let n = bytes.len();
    bytes[n - 1] ^= 1;
    std::fs::write(&path, &bytes).unwrap();
    assert_eq!(list(&root, id)["images"][0]["reason"], "source_changed");
}
#[test]
fn default_page_size_is_one_hundred_with_explicit_continuation() {
    let s = Sandbox::new();
    let root = s.root();
    let p = create(&root);
    let id = p["project_id"].as_str().unwrap();
    let paths: Vec<String> = (0..101).map(|i| format!("missing-{i}.png")).collect();
    index(&root, id, json!(paths));
    let first = list(&root, id);
    assert_eq!(first["images"].as_array().unwrap().len(), 100);
    assert!(first["next_cursor"].is_string());
    let second = ok(call(
        "images.list",
        json!({"workspace_root":root,"cursor":first["next_cursor"]}),
        Some(id),
    ));
    assert_eq!(second["images"].as_array().unwrap().len(), 1);
    assert!(second["next_cursor"].is_null());
}
#[test]
fn oversized_source_is_rejected_before_read_or_decode() {
    let s = Sandbox::new();
    let root = s.root();
    let file = std::fs::File::create(root.join("large.png")).unwrap();
    file.set_len(33_554_433).unwrap();
    drop(file);
    let p = create(&root);
    let result = index(
        &root,
        p["project_id"].as_str().unwrap(),
        json!(["large.png"]),
    );
    assert_eq!(result["entries"][0]["reason"], "source_too_large");
}

#[test]
fn large_pixel_allocation_is_rejected_even_within_dimension_bounds() {
    let s = Sandbox::new();
    let root = s.root();
    let path = root.join("expansion.png");
    png(&path, 1, 1);
    let mut bytes = std::fs::read(&path).unwrap();
    // A valid PNG IHDR declaring 147 MB of RGB output, while keeping this
    // adversarial fixture tiny. No pixel allocation is needed to reject it.
    bytes[16..20].copy_from_slice(&7000_u32.to_be_bytes());
    bytes[20..24].copy_from_slice(&7000_u32.to_be_bytes());
    let mut crc = !0_u32;
    for byte in &bytes[12..29] {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & 0_u32.wrapping_sub(crc & 1));
        }
    }
    bytes[29..33].copy_from_slice(&(!crc).to_be_bytes());
    std::fs::write(&path, bytes).unwrap();
    let p = create(&root);
    let result = index(
        &root,
        p["project_id"].as_str().unwrap(),
        json!(["expansion.png"]),
    );
    assert_eq!(result["entries"][0]["reason"], "decode_limit");
}
#[test]
fn missing_path_normalization_and_file_directory_failures_are_per_entry() {
    let s = Sandbox::new();
    let root = s.root();
    png(&root.join("good.png"), 3, 3);
    std::fs::create_dir(root.join("directory.png")).unwrap();
    let p = create(&root);
    let id = p["project_id"].as_str().unwrap();
    let a = index(
        &root,
        id,
        json!(["never-existed/../missing.png", "directory.png", "good.png"]),
    );
    assert_eq!(a["entries"][0]["reason"], "source_missing");
    assert_eq!(a["entries"][1]["reason"], "source_not_file");
    assert_eq!(a["entries"][2]["status"], "ready");
    let b = index(&root, id, json!(["missing.png"]));
    assert_eq!(a["entries"][0]["image_id"], b["entries"][0]["image_id"]);
}
#[test]
fn header_only_png_is_not_a_successful_decode() {
    let s = Sandbox::new();
    let root = s.root();
    let path = root.join("truncated.png");
    png(&path, 3, 8);
    let mut bytes = std::fs::read(&path).unwrap();
    bytes.truncate(41);
    std::fs::write(&path, bytes).unwrap();
    let p = create(&root);
    let result = index(
        &root,
        p["project_id"].as_str().unwrap(),
        json!(["truncated.png"]),
    );
    assert_eq!(result["entries"][0]["status"], "unavailable");
    assert_eq!(result["entries"][0]["reason"], "decode_failed");
}
#[test]
fn schema_tampering_cannot_run_triggers_or_remove_constraints_on_index() {
    let s = Sandbox::new();
    let root = s.root();
    let p = create(&root);
    let id = p["project_id"].as_str().unwrap();
    let db = root.join(".annotai/project.sqlite3");
    let c = Connection::open(&db).unwrap();
    c.execute_batch("CREATE TABLE sentinel(value); INSERT INTO sentinel VALUES('keep'); CREATE TRIGGER bad AFTER INSERT ON sources BEGIN DELETE FROM sentinel; END;").unwrap();
    drop(c);
    let original = std::fs::read(&db).unwrap();
    code(
        call(
            "images.index",
            json!({"workspace_root":root,"paths":["x.png"]}),
            Some(id),
        ),
        "invalid_project",
    );
    assert_eq!(std::fs::read(&db).unwrap(), original);
}
#[test]
fn sqlite_lookalike_objects_cannot_bypass_schema_guard_or_delete_old_images() {
    assert_sqlite_lookalike_rejected("trigger");
}
#[test]
fn sqlite_lookalike_table_cannot_bypass_schema_guard() {
    assert_sqlite_lookalike_rejected("table");
}
fn assert_sqlite_lookalike_rejected(object: &str) {
    let s = Sandbox::new();
    let root = s.root();
    png(&root.join("old.png"), 2, 3);
    png(&root.join("new.png"), 4, 5);
    let p = create(&root);
    let id = p["project_id"].as_str().unwrap();
    let old = index(&root, id, json!(["old.png"]));
    let db = root.join(".annotai/project.sqlite3");
    let c = Connection::open(&db).unwrap();
    c.execute_batch(if object == "trigger" {
        "CREATE TRIGGER sqliteXwipe AFTER INSERT ON sources BEGIN DELETE FROM images; END;"
    } else {
        "CREATE TABLE sqliteXextra(value); INSERT INTO sqliteXextra VALUES('keep');"
    })
    .unwrap();
    drop(c);
    let original = std::fs::read(&db).unwrap();
    let response = call(
        "images.index",
        json!({"workspace_root":root,"paths":["new.png"]}),
        Some(id),
    );
    let c = Connection::open(&db).unwrap();
    let saved: Vec<String> = c
        .prepare("SELECT image_id FROM images")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(
        saved,
        vec![old["entries"][0]["image_id"].as_str().unwrap()],
        "{object} must not remove or add indexed images"
    );
    assert_eq!(
        c.query_row("SELECT count(*) FROM sources", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
    drop(c);
    assert_eq!(
        std::fs::read(&db).unwrap(),
        original,
        "{object} must be rejected before writes"
    );
    code(response, "invalid_project");
}
#[test]
fn failed_multi_entry_sql_write_rolls_back_all_index_and_revision_updates() {
    let s = Sandbox::new();
    let root = s.root();
    let p = create(&root);
    let id = p["project_id"].as_str().unwrap();
    // Exhaust the existing revision's SQLite INTEGER range. The schema remains
    // valid; an index must roll back its earlier source/image inserts on failure.
    let c = Connection::open(root.join(".annotai/project.sqlite3")).unwrap();
    c.execute("UPDATE project SET revision=?1", [i64::MAX])
        .unwrap();
    drop(c);
    code(
        call(
            "images.index",
            json!({"workspace_root":root,"paths":["one.png","two.png"]}),
            Some(id),
        ),
        "storage_error",
    );
    assert_eq!(list(&root, id)["images"], json!([]));
    assert_eq!(
        ok(call("project.open", json!({"workspace_root":root}), None))["revision"],
        json!(i64::MAX)
    );
}
#[cfg(windows)]
#[test]
fn windows_missing_source_case_alias_keeps_index_identity() {
    let s = Sandbox::new();
    let root = s.root();
    png(&root.join("MixedCase.png"), 2, 4);
    let p = create(&root);
    let id = p["project_id"].as_str().unwrap();
    let a = index(&root, id, json!(["MixedCase.png"]));
    std::fs::remove_file(root.join("MixedCase.png")).unwrap();
    let b = index(&root, id, json!(["mixedcase.PNG"]));
    assert_eq!(a["entries"][0]["image_id"], b["entries"][0]["image_id"]);
}
#[test]
fn pages_are_bounded_project_scoped_and_require_correct_identity() {
    let s = Sandbox::new();
    let root = s.root();
    let p = create(&root);
    let id = p["project_id"].as_str().unwrap();
    index(&root, id, json!(["one.png", "two.png", "three.png"]));
    code(
        call(
            "images.index",
            json!({"workspace_root":root,"paths":[]}),
            None,
        ),
        "project_id_required",
    );
    code(
        call("images.list", json!({"workspace_root":root}), Some("wrong")),
        "project_id_mismatch",
    );
    for payload in [
        json!({"workspace_root":root,"limit":0}),
        json!({"workspace_root":root,"limit":201}),
        json!({"workspace_root":root,"cursor":"typo"}),
        json!({"workspace_root":root,"typo":1}),
    ] {
        code(call("images.list", payload, Some(id)), "invalid_payload");
    }
    let page = ok(call(
        "images.list",
        json!({"workspace_root":root,"limit":2}),
        Some(id),
    ));
    assert_eq!(page["images"].as_array().unwrap().len(), 2);
    let cursor = page["next_cursor"].as_str().unwrap();
    let last = ok(call(
        "images.list",
        json!({"workspace_root":root,"limit":2,"cursor":cursor}),
        Some(id),
    ));
    assert_eq!(last["images"].as_array().unwrap().len(), 1);
    assert!(last["next_cursor"].is_null());
    assert!(last["images"]
        .as_array()
        .unwrap()
        .iter()
        .all(|e| !page["images"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["image_id"] == e["image_id"])));
    let excessive = vec!["missing.png"; 201];
    code(
        call(
            "images.index",
            json!({"workspace_root":root,"paths":excessive}),
            Some(id),
        ),
        "invalid_payload",
    );
}
#[test]
fn decoder_rejects_bounded_dimensions_and_unsupported_content() {
    let s = Sandbox::new();
    let root = s.root();
    png(&root.join("wide.png"), 32769, 1);
    std::fs::write(root.join("text.gif"), b"GIF89a").unwrap();
    let p = create(&root);
    let result = index(
        &root,
        p["project_id"].as_str().unwrap(),
        json!(["wide.png", "text.gif"]),
    );
    assert_eq!(result["entries"][0]["reason"], "decode_limit");
    assert_eq!(result["entries"][1]["reason"], "unsupported_format");
}
#[test]
fn invalid_exif_is_unknown_not_identity_and_large_valid_images_are_not_scaled() {
    let s = Sandbox::new();
    let root = s.root();
    jpeg_exif(&root.join("unknown.jpg"), 9);
    png(&root.join("long.png"), 5000, 2);
    let p = create(&root);
    let result = index(
        &root,
        p["project_id"].as_str().unwrap(),
        json!(["unknown.jpg", "long.png"]),
    );
    assert_eq!(result["entries"][0]["reason"], "orientation_unknown");
    assert!(result["entries"][0]["orientation"].is_null());
    assert_eq!(result["entries"][1]["status"], "ready");
    assert_eq!(result["entries"][1]["raw_width"], 5000);
}
#[test]
fn explicit_external_references_are_not_copied_and_other_projects_have_distinct_ids() {
    let s = Sandbox::new();
    let root = s.root();
    let external = s.0.join("authorized other/same.png");
    png(&external, 6, 4);
    let p = create(&root);
    let id = p["project_id"].as_str().unwrap();
    let a = index(&root, id, json!([external]));
    assert_eq!(a["entries"][0]["status"], "ready");
    assert!(!root.join("same.png").exists());
    let other = s.0.join("other project");
    std::fs::create_dir(&other).unwrap();
    let p2 = create(&other);
    let b = index(
        &other,
        p2["project_id"].as_str().unwrap(),
        json!([external]),
    );
    assert_ne!(a["entries"][0]["image_id"], b["entries"][0]["image_id"]);
}
#[test]
fn source_aliases_cannot_change_identity_after_a_file_is_removed() {
    let s = Sandbox::new();
    let root = s.root();
    png(&root.join("alias.png"), 2, 2);
    let p = create(&root);
    let id = p["project_id"].as_str().unwrap();
    let a = index(&root, id, json!(["alias.png"]));
    std::fs::remove_file(root.join("alias.png")).unwrap();
    let b = index(&root, id, json!(["alias.png"]));
    assert_eq!(a["entries"][0]["image_id"], b["entries"][0]["image_id"]);
    assert_eq!(b["entries"][0]["reason"], "source_missing");
    assert_eq!(list(&root, id)["images"].as_array().unwrap().len(), 1);
}
#[test]
fn sqlite_schema_revision_foreign_keys_and_busy_handling_are_real() {
    let s = Sandbox::new();
    let root = s.root();
    let p = create(&root);
    let id = p["project_id"].as_str().unwrap();
    let c = Connection::open(root.join(".annotai/project.sqlite3")).unwrap();
    assert_eq!(
        c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        4
    );
    c.execute_batch("BEGIN EXCLUSIVE").unwrap();
    code(
        call(
            "images.index",
            json!({"workspace_root":root,"paths":["a.png"]}),
            Some(id),
        ),
        "storage_busy",
    );
    c.execute_batch("ROLLBACK").unwrap();
    assert_eq!(list(&root, id)["images"], json!([]));
    index(&root, id, json!(["a.png"]));
    assert_eq!(
        ok(call("project.open", json!({"workspace_root":root}), None))["revision"],
        1
    );
    let n: i64 = c
        .query_row(
            "SELECT count(*) FROM pragma_foreign_key_list('images')",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(n > 0);
}
#[test]
fn executable_persists_across_real_children_and_rejects_typed_typos() {
    let s = Sandbox::new();
    let root = s.root();
    png(&root.join("actual.png"), 5, 11);
    let run = |op: &str, payload: Value, id: Option<&str>| {
        let out=common::run(&serde_json::to_vec(&json!({"version":1,"request_id":"wire-project","operation":op,"project_id":id,"payload":payload})).unwrap(),Some(&s.0));
        assert!(out.stderr.is_empty());
        let v: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(out.status.code(), Some(if v["ok"] == true { 0 } else { 2 }));
        v
    };
    let p = ok(run("project.create", json!({"workspace_root":root}), None));
    let id = p["project_id"].as_str().unwrap();
    let indexed = ok(run(
        "images.index",
        json!({"workspace_root":root,"paths":["actual.png"]}),
        Some(id),
    ));
    let page = ok(run("images.list", json!({"workspace_root":root}), Some(id)));
    assert_eq!(
        indexed["entries"][0]["image_id"],
        page["images"][0]["image_id"]
    );
    assert_eq!(page["images"][0]["raw_height"], 11);
    code(
        run(
            "project.create",
            json!({"workspace_root":root,"management_directroy":"typo"}),
            None,
        ),
        "invalid_payload",
    );
    assert!(!s.0.join("must-not-exist.db").exists());
}
