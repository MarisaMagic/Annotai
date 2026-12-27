use annotai_core::{execute, Request, Response};
use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Output, Stdio};

fn request() -> Request {
    Request {
        version: 1,
        request_id: "probe-1".into(),
        operation: "system.info".into(),
        project_id: None,
        payload: json!({}),
    }
}

fn wire() -> Value {
    serde_json::to_value(request()).unwrap()
}

fn run(input: &[u8]) -> (Output, Value) {
    run_in(input, None)
}

fn run_in(input: &[u8], cwd: Option<&std::path::Path>) -> (Output, Value) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_annotai-core"));
    if let Some(cwd) = cwd {
        command
            .current_dir(cwd)
            .env("OPENCODE_DB", cwd.join("must-not-exist.db"));
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    // Write concurrently: a bounded reader may close before consuming an oversized stream.
    let bytes = input.to_vec();
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(&bytes);
    });
    let output = child.wait_with_output().unwrap();
    writer.join().unwrap();
    assert_eq!(
        output.stdout.last(),
        Some(&b'\n'),
        "stdout must end in newline"
    );
    assert_eq!(output.stdout.iter().filter(|&&b| b == b'\n').count(), 1);
    assert!(output.stdout.len() <= 4096, "response must stay bounded");
    let response = serde_json::from_slice(&output.stdout).expect("exactly one JSON response");
    (output, response)
}

fn error(input: &[u8], code: &str, id: Value) {
    let (output, response) = run(input);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(response["version"], 1);
    assert_eq!(response["ok"], false);
    assert_eq!(response["error"]["code"], code);
    assert_eq!(response["request_id"], id);
    assert!(response.get("result").is_none());
    assert!(output.stderr.len() <= 256);
    assert!(!String::from_utf8_lossy(&output.stdout).contains("PRIVATE_SENTINEL"));
    assert!(!String::from_utf8_lossy(&output.stderr).contains("PRIVATE_SENTINEL"));
}

#[test]
fn library_dispatches_system_info_and_preserves_identity() {
    let response = execute(request());
    assert!(response.ok);
    assert_eq!(response.version, 1);
    assert_eq!(response.request_id.as_deref(), Some("probe-1"));
    assert_eq!(
        response.result,
        Some(json!({"protocol_version": 1, "package_version": env!("CARGO_PKG_VERSION")}))
    );
    assert!(response.error.is_none());
}

#[test]
fn binary_dispatches_once_without_stderr_or_project_side_effects() {
    let sandbox = std::env::temp_dir().join(format!(
        "annotai-core-probe-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&sandbox).unwrap();
    let (output, response) = run_in(&serde_json::to_vec(&wire()).unwrap(), Some(&sandbox));
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    assert_eq!(
        response,
        json!({"version":1,"request_id":"probe-1","ok":true,"result":{"protocol_version":1,"package_version":env!("CARGO_PKG_VERSION")}})
    );
    let _: Response = serde_json::from_value(response).unwrap();
    assert_eq!(
        std::fs::read_dir(&sandbox).unwrap().count(),
        0,
        "system.info must not initialize a project, DB, or runtime files"
    );
    std::fs::remove_dir(sandbox).unwrap();
}

#[test]
fn library_rejects_unsupported_version_and_operation() {
    let mut req = request();
    req.version = 2;
    let response = execute(req);
    assert_eq!(response.error.unwrap().code, "unsupported_version");
    assert_eq!(response.request_id.as_deref(), Some("probe-1"));
    let mut req = request();
    req.operation = "echo PRIVATE_SENTINEL".into();
    assert_eq!(execute(req).error.unwrap().code, "unknown_operation");
}

#[test]
fn binary_rejects_unsupported_version_and_unknown_operation() {
    let mut value = wire();
    value["version"] = json!(0);
    error(
        &serde_json::to_vec(&value).unwrap(),
        "unsupported_version",
        json!("probe-1"),
    );
    value["version"] = json!(1);
    value["operation"] = json!("echo PRIVATE_SENTINEL");
    error(
        &serde_json::to_vec(&value).unwrap(),
        "unknown_operation",
        json!("probe-1"),
    );
}

#[test]
fn binary_rejects_invalid_json_truncation_utf8_and_extra_documents() {
    for bytes in [
        b"".as_slice(),
        b"{PRIVATE_SENTINEL",
        b"{\"request_id\":\"probe-1\",",
        b"\xff",
        b"NaN",
        b"1e999",
    ] {
        error(bytes, "invalid_json", Value::Null);
    }
    let mut bytes = serde_json::to_vec(&wire()).unwrap();
    bytes.extend_from_slice(b"\n{}");
    error(&bytes, "invalid_json", Value::Null);
}

#[test]
fn binary_rejects_invalid_shapes_and_keeps_safely_parsed_identity() {
    for value in [
        json!([]),
        json!(null),
        json!(true),
        json!(42),
        json!({"request_id":"probe-1"}),
        json!({"version":1,"request_id":"probe-1","operation":"system.info"}),
    ] {
        let id = value.get("request_id").cloned().unwrap_or(Value::Null);
        error(&serde_json::to_vec(&value).unwrap(), "invalid_request", id);
    }
    for (field, bad) in [
        ("version", json!(-1)),
        ("version", json!(4294967296_u64)),
        ("version", json!(1.5)),
        ("operation", json!(null)),
        ("project_id", json!(42)),
    ] {
        let mut value = wire();
        value[field] = bad;
        error(
            &serde_json::to_vec(&value).unwrap(),
            "invalid_request",
            json!("probe-1"),
        );
    }
    let mut value = wire();
    value["PRIVATE_SENTINEL"] = json!(true);
    error(
        &serde_json::to_vec(&value).unwrap(),
        "invalid_request",
        json!("probe-1"),
    );
}

#[test]
fn ids_are_nonempty_printable_and_bounded_in_bytes_for_library_and_binary() {
    for id in [
        "".to_string(),
        " ".into(),
        "bad\nid".into(),
        "x".repeat(129),
        "é".repeat(65),
    ] {
        let mut req = request();
        req.request_id = id.clone();
        let response = execute(req);
        assert_eq!(response.error.unwrap().code, "invalid_request_id");
        assert!(response.request_id.is_none());
        let mut value = wire();
        value["request_id"] = json!(id);
        error(
            &serde_json::to_vec(&value).unwrap(),
            "invalid_request_id",
            Value::Null,
        );
    }
    for id in [json!(null), json!(123)] {
        let mut value = wire();
        value["request_id"] = id;
        error(
            &serde_json::to_vec(&value).unwrap(),
            "invalid_request_id",
            Value::Null,
        );
    }
    let mut value = wire();
    value.as_object_mut().unwrap().remove("request_id");
    error(
        &serde_json::to_vec(&value).unwrap(),
        "invalid_request_id",
        Value::Null,
    );
    for id in ["x".repeat(128), "é".repeat(64)] {
        let mut value = wire();
        value["request_id"] = json!(id);
        let (output, response) = run(&serde_json::to_vec(&value).unwrap());
        assert!(output.status.success());
        assert_eq!(response["request_id"], id);
    }
}

#[test]
fn binary_enforces_exact_one_mib_ingress_boundary_including_whitespace() {
    let mut input = serde_json::to_vec(&wire()).unwrap();
    input.resize(1_048_576, b' ');
    assert!(run(&input).0.status.success());
    input.push(b' ');
    error(&input, "request_too_large", Value::Null);
    let mut prefix = serde_json::to_vec(&wire()).unwrap();
    prefix.resize(2_097_152, b' ');
    error(&prefix, "request_too_large", Value::Null);
}

#[test]
fn binary_rejects_deep_and_nonfinite_payloads_without_echoing_input() {
    let nested = format!("{{\"version\":1,\"request_id\":\"probe-1\",\"operation\":\"system.info\",\"payload\":{}0{}}}", "[".repeat(200), "]".repeat(200));
    error(nested.as_bytes(), "invalid_json", Value::Null);
    let nonfinite =
        br#"{"version":1,"request_id":"probe-1","operation":"system.info","payload":1e999}"#;
    error(nonfinite, "invalid_json", Value::Null);
}

#[test]
fn read_failures_become_redacted_operational_errors() {
    struct FailingReader;
    impl std::io::Read for FailingReader {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("PRIVATE_SENTINEL"))
        }
    }
    let response = annotai_core::protocol::read_request(FailingReader).unwrap_err();
    assert_eq!(response.error.as_ref().unwrap().code, "input_io_error");
    assert!(response.request_id.is_none());
    assert!(!serde_json::to_string(&response)
        .unwrap()
        .contains("PRIVATE_SENTINEL"));
}

#[test]
fn binary_rejects_duplicate_envelope_fields_and_ambiguous_identity() {
    error(br#"{"version":1,"request_id":"first","request_id":"second","operation":"system.info","payload":{}}"#, "invalid_request_id", Value::Null);
    for duplicate in [
        r#""version":1,"version":1"#,
        r#""operation":"system.info","operation":"system.info""#,
        r#""payload":{},"payload":{}"#,
    ] {
        let base = format!(
            r#"{{"version":1,"request_id":"probe-1","operation":"system.info","payload":{{}},{duplicate}}}"#
        );
        error(base.as_bytes(), "invalid_request", json!("probe-1"));
    }
}
