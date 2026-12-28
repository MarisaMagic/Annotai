mod common;
mod support;
use annotai_core::annotations::Actor;
use rusqlite::Connection;
use serde_json::{json, Value};
use std::io::Write;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use support::*;

fn request(f: &Fixture, id: &str, ops: Value) -> Vec<u8> {
    serde_json::to_vec(&json!({"version":1,"request_id":id,"operation":"annotations.apply","project_id":f.id,"payload":f.payload(id,ops)})).unwrap()
}
fn spawn(f: &Fixture, input: &[u8], args: &[&str]) -> Child {
    let mut child = Command::new(env!("CARGO_BIN_EXE_annotai-core"))
        .args(args)
        .current_dir(&f.root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    child
}
fn until(mut predicate: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !predicate() {
        assert!(Instant::now() < deadline, "condition was not reached");
        std::thread::sleep(Duration::from_millis(2));
    }
}
fn counts(f: &Fixture) -> Vec<i64> {
    let c = f.db();
    [
        "objects",
        "box_geometries",
        "annotation_history",
        "annotation_tombstones",
        "annotation_submissions",
        "annotation_conflicts",
        "annotation_history_links",
    ]
    .iter()
    .map(|t| {
        c.query_row(&format!("SELECT count(*) FROM {t}"), [], |r| r.get(0))
            .unwrap()
    })
    .collect()
}

fn hot_fixture(kind: &str) -> (Fixture, Vec<i64>) {
    let f = Fixture::new();
    f.apply(
        "before-crash",
        json!([f.create(json!([1, 1, 10, 10]))]),
        Actor::Human,
    );
    let before = counts(&f);
    if kind == "future" {
        f.db().execute_batch("PRAGMA user_version=99").unwrap();
    }
    if kind == "modified" {
        f.db()
            .execute_batch(
                "CREATE TRIGGER foreign_trigger AFTER UPDATE ON project BEGIN SELECT 1; END",
            )
            .unwrap();
    }
    let db_path = f.root.join(".annotai/project.sqlite3");
    let old_bytes = std::fs::read(&db_path).unwrap();
    // A legal bounded COCO payload makes the production submission exceed the
    // default pager cache. No reader prevents spill and no fault hook is used.
    let coco = json!({"info":{"description":"x".repeat(12*1024*1024)},"images":[{"id":1,"file_name":"one.png","width":100,"height":80}],"categories":[{"id":1,"name":"vehicle"}],"annotations":[]});
    std::fs::write(
        f.root.join("large.json"),
        serde_json::to_vec(&coco).unwrap(),
    )
    .unwrap();
    // Unknown-format preservation uses an independent real SQLite writer. The
    // principal regression uses the actual production executable exclusively.
    let input=serde_json::to_vec(&json!({"version":1,"request_id":"hot","operation":"coco.import","project_id":f.id,"payload":{"workspace_root":f.root,"path":"large.json","image_root":f.root,"source_namespace":"hot-fixture","submission_id":"crash-large","images":[{"external_id":1,"image_id":f.image["image_id"],"content_version":f.image["content_version"]}],"categories":[{"external_id":1,"category_id":f.category}]}})).unwrap();
    let mut child = if kind == "known" {
        spawn(&f, &input, &[])
    } else {
        Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "unknown_hot_writer_child", "--nocapture"])
            .env("ANNOTAI_TEST_HOT_DB", &db_path)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap()
    };
    let journal = f.root.join(".annotai/project.sqlite3-journal");
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut hot = false;
    while Instant::now() < deadline {
        if let Ok(bytes) = std::fs::read(&journal) {
            if bytes.len() > 512
                && bytes[..8] == [0xd9, 0xd5, 0x05, 0xf9, 0x20, 0xa1, 0x63, 0xd7]
                && db_path.metadata().unwrap().len() > old_bytes.len() as u64
            {
                hot = true;
                break;
            }
        }
        if child.try_wait().unwrap().is_some() {
            break;
        }
        std::thread::yield_now();
    }
    let _ = child.kill();
    common::wait(&mut child, Duration::from_secs(10));
    assert!(
        hot,
        "production writer must spill a real hot journal before termination"
    );
    assert!(
        db_path.metadata().unwrap().len() > old_bytes.len() as u64,
        "database pages actually spilled"
    );
    (f, before)
}
#[test]
fn unknown_hot_writer_child() {
    let Some(path) = std::env::var_os("ANNOTAI_TEST_HOT_DB") else {
        return;
    };
    let c = Connection::open(path).unwrap();
    c.execute_batch(
        "PRAGMA cache_size=10; BEGIN IMMEDIATE; UPDATE project SET revision=revision+1",
    )
    .unwrap();
    c.execute("INSERT INTO annotation_submissions(submission_id,image_id,content_version,actor,semantics_json,outcome_json) SELECT 'unknown-hot',image_id,'token','agent',?1,'{}' FROM images LIMIT 1",["x".repeat(12*1024*1024)]).unwrap();
    std::thread::sleep(Duration::from_secs(30)); // Parent kills only this retained child.
}
#[test]
fn migration_disruption_child() {
    let Some(path) = std::env::var_os("ANNOTAI_TEST_MIGRATION_DB") else {
        return;
    };
    let c = Connection::open(&path).unwrap();
    c.execute_batch("BEGIN IMMEDIATE").unwrap();
    c.execute_batch(include_str!("../migrations/004_commit_time.sql"))
        .unwrap();
    std::fs::write(
        std::path::Path::new(&path).with_extension("ready"),
        b"migration-uncommitted",
    )
    .unwrap();
    std::thread::sleep(Duration::from_secs(30));
}
#[test]
fn unknown_hot_formats_are_refused_without_database_or_journal_mutation() {
    for (kind, expected) in [
        ("future", "unsupported_schema"),
        ("modified", "invalid_project"),
    ] {
        let (f, _) = hot_fixture(kind);
        let db = f.root.join(".annotai/project.sqlite3");
        let journal = f.root.join(".annotai/project.sqlite3-journal");
        let before = std::fs::read(&db).unwrap();
        let before_journal = std::fs::read(&journal).unwrap();
        code(f.call("project.open", json!({})), expected);
        assert!(std::fs::read(&db).unwrap() == before);
        assert!(std::fs::read(&journal).unwrap() == before_journal);
    }
}
#[test]
fn normal_open_first_consumer_recovers_real_spilled_hot_journal() {
    let (f, before) = hot_fixture("known");
    // FIRST SQLite consumer after the kill is the ordinary production open.
    // In particular, no Fixture::db/counts/writable pre-recovery is permitted here.
    let open=serde_json::to_vec(&json!({"version":1,"request_id":"first-open","operation":"project.open","project_id":f.id,"payload":{"workspace_root":f.root}})).unwrap();
    let result = common::run(&open, Some(&f.root));
    let response: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert!(
        result.status.success(),
        "normal first open failed: {response}"
    );
    assert_eq!(ok(response)["project_id"], f.id);
    assert_eq!(counts(&f), before);
    assert_eq!(f.objects()[0]["protected"], true);
    assert_eq!(
        ok(f.call(
            "annotations.submission",
            json!({"submission_id":"crash-large"})
        ))["outcome"],
        Value::Null
    );
}

#[test]
fn hot_readonly_project_reports_actionable_recovery_then_normal_open_recovers() {
    let (f, before) = hot_fixture("known");
    let path = f.root.join(".annotai/project.sqlite3");
    let original = std::fs::metadata(&path).unwrap().permissions();
    let mut readonly = original.clone();
    readonly.set_readonly(true);
    std::fs::set_permissions(&path, readonly).unwrap();
    let response = f.call("project.open", json!({}));
    std::fs::set_permissions(&path, original).unwrap();
    code(response, "recovery_required");
    ok(f.call("project.open", json!({})));
    assert_eq!(counts(&f), before);
}

#[test]
fn explicit_v3_upgrade_preserves_legacy_json_and_unknown_times_and_rolls_back_busy() {
    let f = Fixture::new();
    f.apply(
        "legacy",
        json!([f.create(json!([1, 1, 10, 10]))]),
        Actor::Agent,
    );
    let dir = f.root.join("v3-legacy");
    std::fs::create_dir(&dir).unwrap();
    let c = Connection::open(dir.join("project.sqlite3")).unwrap();
    c.execute_batch(include_str!("../migrations/001_initial.sql"))
        .unwrap();
    c.execute_batch(include_str!("../migrations/002_annotations.sql"))
        .unwrap();
    c.execute_batch(include_str!("../migrations/003_protection.sql"))
        .unwrap();
    c.execute(
        "ATTACH DATABASE ?1 AS original",
        [f.root.join(".annotai/project.sqlite3").to_str().unwrap()],
    )
    .unwrap();
    for t in [
        "project",
        "sources",
        "images",
        "categories",
        "objects",
        "box_geometries",
        "annotation_history",
        "annotation_submissions",
        "annotation_conflicts",
        "annotation_history_links",
        "category_history",
        "category_protection",
    ] {
        let columns = match t {
            "annotation_history" => {
                "revision,ordinal,image_id,object_id,actor,before_json,after_json"
            }
            "annotation_submissions" => {
                "submission_id,image_id,content_version,actor,semantics_json,outcome_json"
            }
            "category_history" => "revision,ordinal,category_id,actor,before_json,after_json",
            _ => "*",
        };
        c.execute_batch(&format!(
            "INSERT INTO {t} SELECT {columns} FROM original.{t}"
        ))
        .unwrap();
    }
    c.execute_batch("DETACH DATABASE original").unwrap();
    let outcome: String = c
        .query_row("SELECT outcome_json FROM annotation_submissions", [], |r| {
            r.get(0)
        })
        .unwrap();
    let mut legacy: Value = serde_json::from_str(&outcome).unwrap();
    legacy.as_object_mut().unwrap().remove("committed_at_utc");
    let outcome = serde_json::to_string(&legacy).unwrap();
    c.execute(
        "UPDATE annotation_submissions SET outcome_json=?1",
        [&outcome],
    )
    .unwrap();
    let loc = json!({"management_directory":dir});
    let history_before: String = c
        .query_row("SELECT after_json FROM annotation_history", [], |r| {
            r.get(0)
        })
        .unwrap();
    let bytes = std::fs::read(dir.join("project.sqlite3")).unwrap();
    assert_eq!(ok(f.call("project.open", loc.clone()))["schema_version"], 3);
    let mut query = loc.clone();
    query["image_id"] = f.image["image_id"].clone();
    assert_eq!(
        ok(f.call("annotations.history", query.clone()))["history"][0]["committed_at_utc"],
        Value::Null
    );
    assert_eq!(std::fs::read(dir.join("project.sqlite3")).unwrap(), bytes);
    c.execute_batch("BEGIN; SELECT * FROM project").unwrap();
    code(f.call("project.upgrade", loc.clone()), "storage_busy");
    c.execute_batch("ROLLBACK").unwrap();
    assert_eq!(
        c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        3
    );
    let db = dir.join("project.sqlite3");
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "migration_disruption_child", "--nocapture"])
        .env("ANNOTAI_TEST_MIGRATION_DB", &db)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    until(|| db.with_extension("ready").exists());
    child.kill().unwrap();
    common::wait(&mut child, Duration::from_secs(10));
    // Ordinary project.open is again first DB consumer after interruption.
    assert_eq!(ok(f.call("project.open", loc.clone()))["schema_version"], 3);
    ok(f.call("project.upgrade", loc));
    assert_eq!(
        c.query_row("SELECT outcome_json FROM annotation_submissions", [], |r| r
            .get::<_, String>(0))
            .unwrap(),
        outcome
    );
    assert_eq!(
        c.query_row("SELECT after_json FROM annotation_history", [], |r| r
            .get::<_, String>(0))
            .unwrap(),
        history_before
    );
    for t in [
        "annotation_history",
        "annotation_submissions",
        "category_history",
    ] {
        assert_eq!(
            c.query_row(
                &format!("SELECT count(*) FROM {t} WHERE committed_at_utc IS NOT NULL"),
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            0
        );
    }
    assert_eq!(
        ok(f.call("annotations.history", query))["history"][0]["committed_at_utc"],
        Value::Null
    );
    let mut retry = f.payload("legacy", json!([f.create(json!([1, 1, 10, 10]))]));
    retry["management_directory"] = json!(dir);
    let replay = ok(f.call("annotations.apply", retry));
    assert_eq!(replay["replayed"], true);
    assert_eq!(replay["committed_at_utc"], Value::Null);
}

#[test]
fn atomic_commit_history_submission_and_category_times_are_utc_and_replay_stable() {
    let f = Fixture::new();
    let report = f.apply(
        "timed",
        json!([
            f.create(json!([1, 1, 5, 5])),
            f.create(json!([20, 1, 5, 5]))
        ]),
        Actor::Human,
    );
    let timestamp = report["committed_at_utc"]
        .as_str()
        .expect("commits expose a UTC timestamp");
    assert_eq!(timestamp.len(), 24);
    assert!(timestamp.ends_with('Z'));
    assert_eq!(&timestamp[10..11], "T");
    let history = ok(f.call(
        "annotations.history",
        json!({"image_id":f.image["image_id"]}),
    ));
    assert_eq!(history["history"].as_array().unwrap().len(), 2);
    for record in history["history"].as_array().unwrap() {
        assert_eq!(record["committed_at_utc"], timestamp);
    }
    let replay = f.apply(
        "timed",
        json!([
            f.create(json!([1, 1, 5, 5])),
            f.create(json!([20, 1, 5, 5]))
        ]),
        Actor::Human,
    );
    assert_eq!(replay["committed_at_utc"], timestamp);
    assert_eq!(
        ok(f.call("annotations.submission", json!({"submission_id":"timed"})))["outcome"]
            ["committed_at_utc"],
        timestamp
    );
    let noop = f.apply("empty-timed", json!([]), Actor::Agent);
    assert!(noop["committed_at_utc"].is_string());
    let c = f.db();
    assert!(c
        .query_row("SELECT committed_at_utc FROM category_history", [], |r| {
            r.get::<_, Option<String>>(0)
        })
        .unwrap()
        .is_some());
    assert_eq!(ok(f.call("project.open", json!({})))["schema_version"], 4);
}

#[test]
fn real_process_termination_during_commit_recovers_old_state_then_retry_commits_once() {
    let f = Fixture::new();
    let initial = f.apply(
        "initial",
        json!([
            f.create(json!([1, 1, 10, 10])),
            f.create(json!([30, 1, 10, 10]))
        ]),
        Actor::Agent,
    );
    let car = &initial["changed"][0]["object_id"];
    let deleted = &initial["changed"][1]["object_id"];
    f.apply(
        "human",
        json!([f.update(car, 1, json!([2, 2, 8, 8]))]),
        Actor::Human,
    );
    let old = counts(&f);
    let reader = f.db();
    reader
        .execute_batch("BEGIN; SELECT * FROM project")
        .unwrap();
    let input = request(
        &f,
        "crash",
        json!([f.update(car,1,json!([1,1,10,10])),{"op":"delete","object_id":deleted,"expected_version":1},f.create(json!([70,50,10,10]))]),
    );
    let mut child = spawn(&f, &input, &[]);
    // A real rollback journal proves the process has reached SQLite writes;
    // our reader prevents COMMIT from succeeding, without a runtime fault hook.
    until(|| {
        f.root
            .join(".annotai/project.sqlite3-journal")
            .metadata()
            .is_ok_and(|m| m.len() > 512)
    });
    child.kill().unwrap();
    common::wait(&mut child, Duration::from_secs(10));
    reader.execute_batch("ROLLBACK").unwrap();
    drop(reader);
    ok(f.call("project.open", json!({})));
    assert_eq!(counts(&f), old);
    let result = common::run(&input, Some(&f.root));
    assert!(result.status.success());
    let result = ok(serde_json::from_slice(&result.stdout).unwrap());
    assert_eq!(result["replayed"], false);
    assert_eq!(counts(&f), vec![2, 2, 5, 1, 3, 1, 5]);
    let retry = common::run(&input, Some(&f.root));
    assert_eq!(
        ok(serde_json::from_slice(&retry.stdout).unwrap())["replayed"],
        true
    );
    assert_eq!(counts(&f), vec![2, 2, 5, 1, 3, 1, 5]);
}

#[test]
fn lost_response_after_real_commit_replays_without_repainting_human_changes() {
    let f = Fixture::new();
    // Large response fills a pipe when the parent intentionally does not consume it.
    let operations: Vec<_> = (0..200)
        .map(|i| f.create(json!([(i % 20) * 5, (i / 20) * 5, 1, 1])))
        .collect();
    let input = request(&f, "committed", json!(operations));
    let mut child = spawn(&f, &input, &[]);
    until(|| {
        f.db()
            .query_row("SELECT count(*) FROM annotation_submissions", [], |r| {
                r.get::<_, i64>(0)
            })
            .is_ok_and(|n| n == 1)
    });
    child
        .kill()
        .expect("committed child must still be blocked writing its unconsumed response");
    common::wait(&mut child, Duration::from_secs(10));
    let objects = f.objects(); // first page is intentionally bounded to100
    let object = &objects[0];
    f.apply(
        "human-after",
        json!([f.update(&object["object_id"], 1, json!([1, 60, 2, 2]))]),
        Actor::Human,
    );
    let retry = common::run(&input, Some(&f.root));
    assert!(retry.status.success());
    let result = ok(serde_json::from_slice(&retry.stdout).unwrap());
    assert_eq!(result["replayed"], true);
    assert!(result["current_revision"].as_u64() > result["revision"].as_u64());
    let saved = f
        .db()
        .query_row(
            "SELECT protected FROM objects WHERE object_id=?1",
            [object["object_id"].as_str().unwrap()],
            |r| r.get::<_, bool>(0),
        )
        .unwrap();
    assert!(saved);
    assert_eq!(counts(&f), vec![200, 200, 201, 0, 2, 0, 201]);
}

#[test]
fn writer_contention_and_failed_commit_leave_no_outcome_and_retry_safely() {
    let f = Fixture::new();
    let lock = f.db();
    let payload = f.payload("busy", json!([f.create(json!([1, 1, 10, 10]))]));
    lock.execute_batch("BEGIN IMMEDIATE").unwrap();
    code(f.call("annotations.apply", payload.clone()), "storage_busy");
    lock.execute_batch("ROLLBACK; BEGIN; SELECT * FROM project")
        .unwrap();
    // BEGIN IMMEDIATE can succeed, but COMMIT cannot get the reader's lock.
    code(f.call("annotations.apply", payload.clone()), "storage_busy");
    lock.execute_batch("ROLLBACK").unwrap();
    assert_eq!(counts(&f), vec![0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(
        ok(f.call("annotations.submission", json!({"submission_id":"busy"})))["outcome"],
        Value::Null
    );
    assert_eq!(
        ok(f.call("annotations.apply", payload))["status"],
        "changed"
    );
    assert_eq!(counts(&f), vec![1, 1, 1, 0, 1, 0, 1]);
}

#[test]
fn v2_read_only_open_explicit_additive_upgrade_preserves_records_and_deleted_identity() {
    let f = Fixture::new();
    let a = f.apply(
        "old-create",
        json!([
            f.create(json!([1, 1, 10, 10])),
            f.create(json!([40, 1, 10, 10]))
        ]),
        Actor::Agent,
    );
    f.apply("old-human",json!([f.update(&a["changed"][0]["object_id"],1,json!([2,2,8,8])),{"op":"delete","object_id":a["changed"][1]["object_id"],"expected_version":1}]),Actor::Human);
    let dir = f.root.join("v2");
    std::fs::create_dir(&dir).unwrap();
    let c = Connection::open(dir.join("project.sqlite3")).unwrap();
    c.execute_batch(include_str!("../migrations/001_initial.sql"))
        .unwrap();
    c.execute_batch(include_str!("../migrations/002_annotations.sql"))
        .unwrap();
    c.execute(
        "ATTACH DATABASE ?1 AS original",
        [f.root.join(".annotai/project.sqlite3").to_str().unwrap()],
    )
    .unwrap();
    for t in [
        "project",
        "sources",
        "images",
        "categories",
        "objects",
        "box_geometries",
        "annotation_history",
    ] {
        let columns = if t == "annotation_history" {
            "revision,ordinal,image_id,object_id,actor,before_json,after_json"
        } else {
            "*"
        };
        c.execute_batch(&format!(
            "INSERT INTO {t} SELECT {columns} FROM original.{t}"
        ))
        .unwrap();
    }
    c.execute_batch("DETACH DATABASE original").unwrap();
    let history:Vec<String>=c.prepare("SELECT coalesce(before_json,'')||coalesce(after_json,'') FROM annotation_history ORDER BY revision,ordinal").unwrap().query_map([],|r|r.get(0)).unwrap().collect::<Result<_,_>>().unwrap();
    let loc = json!({"management_directory":dir});
    assert_eq!(ok(f.call("project.open", loc.clone()))["schema_version"], 2);
    let mut list = loc.clone();
    list["image_id"] = f.image["image_id"].clone();
    list["content_version"] = f.image["content_version"].clone();
    assert_eq!(
        ok(f.call("annotations.list", list))["objects"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let mut write = f.payload("new", json!([]));
    write["management_directory"] = json!(dir);
    code(f.call("annotations.apply", write), "upgrade_required");
    assert_eq!(
        c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        2
    );
    assert_eq!(
        ok(f.call("project.upgrade", loc.clone()))["schema_version"],
        4
    );
    assert_eq!(ok(f.call("project.open", loc))["project_id"], f.id);
    let after:Vec<String>=c.prepare("SELECT coalesce(before_json,'')||coalesce(after_json,'') FROM annotation_history ORDER BY revision,ordinal").unwrap().query_map([],|r|r.get(0)).unwrap().collect::<Result<_,_>>().unwrap();
    assert_eq!(after, history);
    assert_eq!(
        c.query_row("SELECT count(*) FROM annotation_tombstones", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        1
    );
    assert!(c
        .query_row("SELECT protected FROM objects", [], |r| r.get::<_, bool>(0))
        .unwrap());
    assert_eq!(
        c.query_row(
            "SELECT count(*) FROM category_protection WHERE category_id=?1",
            [&f.category],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        1,
        "v2 lacks category authorship: preserve unknown prior user work conservatively"
    );
}

#[test]
fn legacy_category_restore_uncertainty_refuses_agent_undo_after_real_v2_upgrade() {
    let f = Fixture::new();
    let b = ok(f.call(
        "categories.apply",
        json!({"operations":[{"op":"create","name":"B"}]}),
    ))["changed"][0]["category_id"]
        .clone();
    let created = f.apply(
        "create-A",
        json!([f.create(json!([1., 1., 10., 10.]))]),
        Actor::Agent,
    );
    let id = &created["changed"][0]["object_id"];
    let reclass=f.apply("reclass-B",json!([{"op":"update","object_id":id,"expected_version":1,"category_id":b,"bbox":[1.,1.,10.,10.]}]),Actor::Agent);
    let dir = f.root.join("v2-category");
    std::fs::create_dir(&dir).unwrap();
    let c = Connection::open(dir.join("project.sqlite3")).unwrap();
    c.execute_batch(include_str!("../migrations/001_initial.sql"))
        .unwrap();
    c.execute_batch(include_str!("../migrations/002_annotations.sql"))
        .unwrap();
    c.execute(
        "ATTACH DATABASE ?1 AS original",
        [f.root.join(".annotai/project.sqlite3").to_str().unwrap()],
    )
    .unwrap();
    for t in [
        "project",
        "sources",
        "images",
        "categories",
        "objects",
        "box_geometries",
        "annotation_history",
    ] {
        let columns = if t == "annotation_history" {
            "revision,ordinal,image_id,object_id,actor,before_json,after_json"
        } else {
            "*"
        };
        c.execute_batch(&format!(
            "INSERT INTO {t} SELECT {columns} FROM original.{t}"
        ))
        .unwrap();
    }
    c.execute_batch("DETACH DATABASE original").unwrap();
    // The real v2 format has no category history/actor column. A v2 Human rename
    // persists only this new name/version and revision, exactly as Task4 did.
    c.execute(
        "UPDATE categories SET name='Human renamed A',version=version+1 WHERE category_id=?1",
        [&f.category],
    )
    .unwrap();
    c.execute("UPDATE project SET revision=revision+1", [])
        .unwrap();
    let history_before: Vec<(Option<String>, Option<String>)> = c
        .prepare("SELECT before_json,after_json FROM annotation_history ORDER BY revision,ordinal")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(
        ok(f.call("project.open", json!({"management_directory":dir})))["schema_version"],
        2
    );
    ok(f.call("project.upgrade", json!({"management_directory":dir})));
    assert_eq!(
        c.query_row("SELECT count(*) FROM category_history", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        0
    );
    assert_eq!(
        c.query_row(
            "SELECT count(*) FROM category_protection WHERE category_id=?1",
            [&f.category],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        1
    );
    let u=ok(f.call("annotations.undo",json!({"management_directory":dir,"submission_id":"undo-legacy","image_id":f.image["image_id"],"content_version":f.image["content_version"],"revision":reclass["revision"],"ordinal":0})));
    assert_eq!(u["status"], "conflict", "{u}");
    assert_eq!(u["issues"][0]["code"], "undo_category_conflict");
    assert_eq!(
        c.query_row(
            "SELECT category_id FROM objects WHERE object_id=?1",
            [id.as_str().unwrap()],
            |r| r.get::<_, String>(0)
        )
        .unwrap(),
        b.as_str().unwrap()
    );
    let history_after: Vec<(Option<String>, Option<String>)> = c
        .prepare("SELECT before_json,after_json FROM annotation_history ORDER BY revision,ordinal")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(history_after, history_before);
    // A new v3 change has an actual tracking boundary even for legacy categories.
    let mut p=f.payload("proven-v3",json!([{"op":"update","object_id":id,"expected_version":2,"category_id":b,"bbox":[2.,2.,8.,8.]}]));
    p["management_directory"] = json!(dir);
    let edit = ok(f.call("annotations.apply", p));
    let undo=ok(f.call("annotations.undo",json!({"management_directory":dir,"submission_id":"undo-proven","image_id":f.image["image_id"],"content_version":f.image["content_version"],"revision":edit["revision"],"ordinal":0})));
    assert_eq!(undo["status"], "changed", "{undo}");
}

#[test]
fn fixed_human_process_route_and_payload_override_rejection() {
    let f = Fixture::new();
    let input = request(&f, "human", json!([f.create(json!([1, 1, 10, 10]))]));
    let mut child = spawn(&f, &input, &["--actor", "human"]);
    assert!(common::wait(&mut child, Duration::from_secs(10)).success());
    assert_eq!(f.objects()[0]["protected"], true);
    assert_eq!(
        f.db()
            .query_row("SELECT actor FROM annotation_history", [], |r| r
                .get::<_, String>(0))
            .unwrap(),
        "human"
    );
    for args in [
        &["--actor", "agent"][..],
        &["--actor", "human", "extra"][..],
        &["--script", "x"][..],
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_annotai-core"))
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2));
    }
    for key in ["actor", "protected", "origin"] {
        let mut p = f.payload("forge", json!([]));
        p[key] = json!("human");
        code(f.call("annotations.apply", p), "invalid_payload");
    }
}

#[test]
fn v3_upgrade_commit_failure_preserves_v2_until_explicit_retry() {
    let f = Fixture::new();
    let dir = f.root.join("v2-busy");
    std::fs::create_dir(&dir).unwrap();
    let c = Connection::open(dir.join("project.sqlite3")).unwrap();
    c.execute_batch(include_str!("../migrations/001_initial.sql"))
        .unwrap();
    c.execute_batch(include_str!("../migrations/002_annotations.sql"))
        .unwrap();
    c.execute(
        "INSERT INTO project VALUES(1,?1,?2,17)",
        rusqlite::params![
            f.id,
            std::fs::canonicalize(&f.root).unwrap().to_str().unwrap()
        ],
    )
    .unwrap();
    c.execute_batch("BEGIN; SELECT * FROM project").unwrap();
    code(
        f.call("project.upgrade", json!({"management_directory":dir})),
        "storage_busy",
    );
    c.execute_batch("ROLLBACK").unwrap();
    assert_eq!(
        c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        2
    );
    assert_eq!(
        c.query_row(
            "SELECT count(*) FROM sqlite_schema WHERE name='annotation_submissions'",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        0
    );
    assert_eq!(
        ok(f.call("project.upgrade", json!({"management_directory":dir})))["schema_version"],
        4
    );
}

#[test]
fn inline_and_file_retry_share_outcome_and_malformed_batches_never_save_one() {
    let f = Fixture::new();
    let operations = json!([f.create(json!([1, 1, 10, 10]))]);
    let original = f.apply("shared", operations.clone(), Actor::Agent);
    std::fs::write(f.root.join("batch.json"),serde_json::to_vec(&json!({"submission_id":"shared","image_id":f.image["image_id"],"content_version":f.image["content_version"],"operations":operations})).unwrap()).unwrap();
    let replay = ok(f.call("annotations.apply_file", json!({"path":"batch.json"})));
    assert_eq!(replay["replayed"], true);
    assert_eq!(replay["changed"], original["changed"]);
    let mut p = f.payload("bad", json!([]));
    p.as_object_mut().unwrap().remove("submission_id");
    code(f.call("annotations.apply", p), "invalid_payload");
    let mut p = f.payload("bad", json!([]));
    p["operations"] =
        json!([{"op":"create","category_id":f.category,"bbox":[1,1,10,10],"protected":false}]);
    code(f.call("annotations.apply", p), "invalid_payload");
    assert_eq!(
        ok(f.call("annotations.submission", json!({"submission_id":"bad"})))["outcome"],
        Value::Null
    );
    assert_eq!(counts(&f), vec![1, 1, 1, 0, 1, 0, 1]);
}

#[test]
fn failed_mixed_commit_rolls_back_deletion_tombstone_conflicts_history_and_outcome() {
    let f = Fixture::new();
    let a = f.apply(
        "initial",
        json!([
            f.create(json!([1, 1, 10, 10])),
            f.create(json!([30, 1, 10, 10]))
        ]),
        Actor::Agent,
    );
    f.apply(
        "human",
        json!([f.update(&a["changed"][0]["object_id"], 1, json!([2, 2, 8, 8]))]),
        Actor::Human,
    );
    let payload=f.payload("mixed",json!([f.update(&a["changed"][0]["object_id"],1,json!([1,1,10,10])),{"op":"delete","object_id":a["changed"][1]["object_id"],"expected_version":1},f.create(json!([70,50,10,10]))]));
    let before = counts(&f);
    let reader = f.db();
    reader
        .execute_batch("BEGIN; SELECT * FROM project")
        .unwrap();
    code(f.call("annotations.apply", payload.clone()), "storage_busy");
    reader.execute_batch("ROLLBACK").unwrap();
    drop(reader);
    assert_eq!(counts(&f), before);
    assert_eq!(
        ok(f.call("annotations.submission", json!({"submission_id":"mixed"})))["outcome"],
        Value::Null
    );
    let r = ok(f.call("annotations.apply", payload));
    assert_eq!(r["status"], "partial");
    assert_eq!(counts(&f), vec![2, 2, 5, 1, 3, 1, 5]);
}
