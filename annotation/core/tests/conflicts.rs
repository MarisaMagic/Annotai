mod support;
use annotai_core::annotations::Actor;
use serde_json::json;
use support::*;

#[test]
fn white_car_delete_new_bus_retry_reopen_and_saved_conflicts() {
    let f = Fixture::new();
    let initial = f.apply(
        "run-1",
        json!([
            f.create(json!([1, 1, 20, 20])),
            f.create(json!([30, 1, 10, 10]))
        ]),
        Actor::Agent,
    );
    let car = &initial["changed"][0]["object_id"];
    let false_positive = &initial["changed"][1]["object_id"];
    f.apply("human-1",json!([f.update(car,1,json!([2,2,17,17])),{"op":"delete","object_id":false_positive,"expected_version":1}]),Actor::Human);
    let operations = json!([f.update(car,1,json!([1,1,20,20])),{"op":"delete","object_id":false_positive,"expected_version":1},f.create(json!([70,40,20,20]))]);
    let result = f.apply("run-2", operations.clone(), Actor::Agent);
    assert_eq!(result["status"], "partial");
    assert_eq!(result["changed"].as_array().unwrap().len(), 1);
    assert_eq!(result["issues"].as_array().unwrap().len(), 2);
    let objects = f.objects();
    assert_eq!(objects.as_array().unwrap().len(), 2);
    let car_now = objects
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["object_id"] == *car)
        .unwrap();
    assert_eq!(car_now["bbox"], json!([2., 2., 17., 17.]));
    assert_eq!(car_now["protected"], true);
    let replay = f.apply("run-2", operations.clone(), Actor::Agent);
    assert_eq!(replay["changed"], result["changed"]);
    assert_eq!(replay["replayed"], true);
    ok(f.call("project.open", json!({})));
    assert_eq!(
        f.apply("run-2", operations, Actor::Agent)["changed"],
        result["changed"]
    );
    let next_run = f.apply(
        "run-3",
        json!([f.create(json!([70, 40, 20, 20]))]),
        Actor::Agent,
    );
    assert_eq!(next_run["replayed"], false);
    assert_eq!(next_run["issues"][0]["code"], "ambiguous_identity");
    code(
        f.call("annotations.apply", f.payload("run-2", json!([]))),
        "submission_id_conflict",
    );
    let saved = ok(f.call("annotations.submission", json!({"submission_id":"run-2"})));
    assert_eq!(saved["outcome"]["changed"], result["changed"]);
    let conflicts = ok(f.call(
        "annotations.conflicts",
        json!({"image_id":f.image["image_id"]}),
    ));
    assert_eq!(conflicts["conflicts"].as_array().unwrap().len(), 3);
    assert!(conflicts["conflicts"][0]["candidate"].is_object());
    assert_eq!(
        f.db()
            .query_row("SELECT count(*) FROM annotation_tombstones", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        1
    );
}

#[test]
fn unbound_predictions_quarantine_ambiguous_objects_and_deleted_identity() {
    let f = Fixture::new();
    let a = f.apply(
        "initial",
        json!([
            f.create(json!([1, 1, 10, 10])),
            f.create(json!([12, 1, 10, 10]))
        ]),
        Actor::Human,
    );
    f.apply(
        "delete",
        json!([{"op":"delete","object_id":a["changed"][0]["object_id"],"expected_version":1}]),
        Actor::Human,
    );
    for (submission, bbox) in [
        ("overlap", json!([0, 0, 25, 20])),
        ("unknown", json!([2, 2, 8, 8])),
    ] {
        let r = f.apply(submission, json!([f.create(bbox)]), Actor::Agent);
        assert_eq!(r["status"], "conflict");
        assert_eq!(r["issues"][0]["code"], "ambiguous_identity");
    }
    assert_eq!(f.objects().as_array().unwrap().len(), 1);
    // Omission is not deletion, and a distinct run is not a retry.
    f.apply("empty", json!([]), Actor::Agent);
    let r = f.apply(
        "independent",
        json!([f.create(json!([70, 50, 10, 10]))]),
        Actor::Agent,
    );
    assert_eq!(r["replayed"], false);
    assert_eq!(f.objects().as_array().unwrap().len(), 2);
}

#[test]
fn targeted_undo_preserves_unrelated_work_and_refuses_dependent_human_edits() {
    let f = Fixture::new();
    let a = f.apply(
        "create",
        json!([f.create(json!([1, 1, 10, 10]))]),
        Actor::Agent,
    );
    let id = &a["changed"][0]["object_id"];
    let b = f.apply(
        "edit",
        json!([f.update(id, 1, json!([2, 2, 9, 9]))]),
        Actor::Agent,
    );
    let unrelated = f.apply(
        "human-other",
        json!([f.create(json!([70, 50, 10, 10]))]),
        Actor::Human,
    );
    let undo = json!({"submission_id":"undo-edit","image_id":f.image["image_id"],"content_version":f.image["content_version"],"revision":b["revision"],"ordinal":0});
    let u = ok(f.call("annotations.undo", undo.clone()));
    assert_eq!(u["status"], "changed");
    assert_eq!(u["changed"][0]["version"], 3);
    assert!(f
        .objects()
        .as_array()
        .unwrap()
        .iter()
        .any(|o| o["object_id"] == unrelated["changed"][0]["object_id"]));
    assert_eq!(ok(f.call("annotations.undo", undo))["replayed"], true);
    f.apply(
        "human-touch",
        json!([f.update(id, 3, json!([3, 3, 8, 8]))]),
        Actor::Human,
    );
    let r=ok(f.call("annotations.undo",json!({"submission_id":"undo-create","image_id":f.image["image_id"],"content_version":f.image["content_version"],"revision":a["revision"],"ordinal":0})));
    assert_eq!(r["status"], "conflict");
    assert_eq!(r["issues"][0]["code"], "undo_dependency_conflict");
    assert_eq!(f.objects().as_array().unwrap().len(), 2);
}

#[test]
fn human_taxonomy_changes_survive_agent_rename_and_targeted_object_undo() {
    use annotai_core::{execute_with_actor, Request};
    let f = Fixture::new();
    let a = f.apply(
        "create",
        json!([f.create(json!([1, 1, 10, 10]))]),
        Actor::Agent,
    );
    let id = &a["changed"][0]["object_id"];
    let edit = f.apply(
        "edit",
        json!([f.update(id, 1, json!([2, 2, 8, 8]))]),
        Actor::Agent,
    );
    let response = execute_with_actor(
        Request {
            version: 1,
            request_id: "human".into(),
            operation: "categories.apply".into(),
            project_id: Some(f.id.clone()),
            payload: json!({"workspace_root":f.root,"operations":[{"op":"rename","category_id":f.category,"expected_version":1,"name":"human name"}]}),
        },
        Actor::Human,
    );
    assert!(response.ok);
    code(f.call("categories.apply",json!({"operations":[{"op":"rename","category_id":f.category,"expected_version":2,"name":"agent reset"}]})),"protected_category");
    let u=ok(f.call("annotations.undo",json!({"submission_id":"undo","image_id":f.image["image_id"],"content_version":f.image["content_version"],"revision":edit["revision"],"ordinal":0})));
    assert_eq!(u["issues"][0]["code"], "undo_category_conflict");
    assert_eq!(
        ok(f.call("categories.list", json!({})))["categories"][0]["name"],
        "human name"
    );
}

#[test]
fn competing_operations_are_all_quarantined_not_first_writer_wins() {
    let f = Fixture::new();
    let a = f.apply(
        "create",
        json!([f.create(json!([1, 1, 10, 10]))]),
        Actor::Agent,
    );
    let id = &a["changed"][0]["object_id"];
    let r=f.apply("duplicate",json!([f.update(id,1,json!([2,2,8,8])),{"op":"delete","object_id":id,"expected_version":1},f.create(json!([70,50,10,10]))]),Actor::Agent);
    assert_eq!(r["issues"].as_array().unwrap().len(), 2);
    assert_eq!(r["changed"].as_array().unwrap().len(), 1);
    let objects = f.objects();
    assert_eq!(
        objects
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["object_id"] == *id)
            .unwrap()["version"],
        1
    );
    let r = f.apply(
        "ambiguous-new",
        json!([
            f.create(json!([30, 30, 10, 10])),
            f.create(json!([32, 32, 10, 10])),
            f.create(json!([90, 70, 5, 5]))
        ]),
        Actor::Agent,
    );
    assert_eq!(r["issues"].as_array().unwrap().len(), 2);
    assert_eq!(r["changed"].as_array().unwrap().len(), 1);
}

#[test]
fn replay_matches_actor_and_semantics_and_never_rebinds_reindexed_content() {
    let mut f = Fixture::new();
    let ops = json!([f.create(json!([1, 1, 10, 10]))]);
    let saved = f.apply("run", ops.clone(), Actor::Agent);
    let replay_payload = f.payload("run", ops.clone());
    let request = serde_json::from_value(f.payload("run", ops.clone())).unwrap();
    assert_eq!(
        annotai_core::annotations::apply_changes(request, Some(&f.id), Actor::Human)
            .unwrap_err()
            .code,
        "submission_id_conflict"
    );
    let old = f.payload("stale", ops.clone());
    image::RgbImage::from_pixel(100, 80, image::Rgb([9, 9, 9]))
        .save(f.root.join("one.png"))
        .unwrap();
    code(f.call("annotations.apply", old.clone()), "source_changed");
    f.image = ok(f.call("images.index", json!({"paths":["one.png"]})))["entries"][0].clone();
    code(f.call("annotations.apply", old), "source_version_conflict");
    code(
        f.call("annotations.apply", f.payload("run", ops)),
        "submission_id_conflict",
    );
    assert_eq!(f.objects(), json!([]));
    assert_eq!(
        ok(f.call("annotations.apply", replay_payload))["replayed"],
        true
    );
    let outcome = ok(f.call("annotations.submission", json!({"submission_id":"run"})));
    assert_eq!(outcome["outcome"]["changed"], saved["changed"]);
}

#[test]
fn undo_delete_restores_stable_id_and_monotonic_versions_with_history_links() {
    let f = Fixture::new();
    let a = f.apply(
        "initial",
        json!([f.create(json!([1, 1, 10, 10]))]),
        Actor::Agent,
    );
    let id = &a["changed"][0]["object_id"];
    let d = f.apply(
        "delete",
        json!([{"op":"delete","object_id":id,"expected_version":1}]),
        Actor::Agent,
    );
    let u=ok(f.call("annotations.undo",json!({"submission_id":"restore","image_id":f.image["image_id"],"content_version":f.image["content_version"],"revision":d["revision"],"ordinal":0})));
    assert_eq!(u["changed"][0]["object_id"], *id);
    assert_eq!(u["changed"][0]["version"], 3);
    let h = ok(f.call(
        "annotations.history",
        json!({"image_id":f.image["image_id"],"limit":2}),
    ));
    assert_eq!(h["history"].as_array().unwrap().len(), 2);
    let tail = ok(f.call(
        "annotations.history",
        json!({"image_id":f.image["image_id"],"cursor":h["next_cursor"]}),
    ));
    assert_eq!(tail["history"][0]["undo_revision"], d["revision"]);
    assert_eq!(tail["history"][0]["submission_id"], "restore");
    assert_eq!(
        f.db()
            .query_row("SELECT count(*) FROM annotation_tombstones", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        0
    );
}

#[test]
fn explicit_unprotected_id_cannot_be_used_to_move_into_a_human_deletion() {
    let f = Fixture::new();
    let a = f.apply(
        "initial",
        json!([
            f.create(json!([1, 1, 10, 10])),
            f.create(json!([40, 40, 10, 10]))
        ]),
        Actor::Agent,
    );
    f.apply(
        "delete",
        json!([{"op":"delete","object_id":a["changed"][0]["object_id"],"expected_version":1}]),
        Actor::Human,
    );
    let r = f.apply(
        "move",
        json!([f.update(&a["changed"][1]["object_id"], 1, json!([2, 2, 8, 8]))]),
        Actor::Agent,
    );
    assert_eq!(r["issues"][0]["code"], "ambiguous_identity");
    assert_eq!(f.objects()[0]["bbox"], json!([40., 40., 10., 10.]));
}

#[test]
fn deleted_external_mapping_and_unknown_namespace_cannot_resurrect_human_deletion() {
    let f = Fixture::new();
    let mut create = f.create(json!([1, 1, 10, 10]));
    create["origin"] = json!({"external":{"namespace":"run-1","id":"false-positive"}});
    let a = f.apply("initial", json!([create]), Actor::Agent);
    f.apply(
        "delete",
        json!([{"op":"delete","object_id":a["changed"][0]["object_id"],"expected_version":1}]),
        Actor::Human,
    );
    let mut far = f.create(json!([70, 50, 10, 10]));
    far["origin"] = json!({"external":{"namespace":"run-1","id":"false-positive"}});
    assert_eq!(
        f.apply("same-map", json!([far]), Actor::Agent)["issues"][0]["code"],
        "tombstone_conflict"
    );
    let mut near = f.create(json!([2, 2, 8, 8]));
    near["origin"] = json!({"external":{"namespace":"run-new","id":"unknown"}});
    assert_eq!(
        f.apply("new-map", json!([near]), Actor::Agent)["issues"][0]["code"],
        "ambiguous_identity"
    );
    assert_eq!(f.objects(), json!([]));
}

#[test]
fn undo_cannot_restore_prediction_over_new_human_identity() {
    let f = Fixture::new();
    let a = f.apply(
        "initial",
        json!([f.create(json!([1, 1, 10, 10]))]),
        Actor::Agent,
    );
    let d = f.apply(
        "delete",
        json!([{"op":"delete","object_id":a["changed"][0]["object_id"],"expected_version":1}]),
        Actor::Agent,
    );
    f.apply(
        "human-new",
        json!([f.create(json!([2, 2, 8, 8]))]),
        Actor::Human,
    );
    let u=ok(f.call("annotations.undo",json!({"submission_id":"undo","image_id":f.image["image_id"],"content_version":f.image["content_version"],"revision":d["revision"],"ordinal":0})));
    assert_eq!(u["status"], "conflict");
    assert_eq!(f.objects().as_array().unwrap().len(), 1);
}
