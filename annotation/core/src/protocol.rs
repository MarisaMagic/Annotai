use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::Read;

pub const PROTOCOL_VERSION: u32 = 1;
pub const MAX_REQUEST_BYTES: usize = 1_048_576;
pub const MAX_REQUEST_ID_BYTES: usize = 128;

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub version: u32,
    pub request_id: String,
    pub operation: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    pub payload: Value,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Response {
    pub version: u32,
    pub request_id: Option<String>,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ProtocolError>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct ProtocolError {
    pub code: String,
    pub message: String,
}

impl Response {
    fn failure(request_id: Option<String>, code: &str, message: &str) -> Self {
        Self {
            version: PROTOCOL_VERSION,
            request_id,
            ok: false,
            result: None,
            error: Some(ProtocolError {
                code: code.into(),
                message: message.into(),
            }),
        }
    }
}

fn valid_request_id(id: &str) -> bool {
    !id.trim().is_empty() && id.len() <= MAX_REQUEST_ID_BYTES && !id.chars().any(char::is_control)
}

fn invalid_id() -> Response {
    Response::failure(None, "invalid_request_id", "Request ID must be nonempty, contain no control characters, and fit within 128 UTF-8 bytes.")
}

// Preserve top-level duplicate information instead of letting Value's map
// overwrite an ambiguous request identity before validation.
struct Envelope {
    fields: serde_json::Map<String, Value>,
    duplicate: bool,
    duplicate_id: bool,
}

impl<'de> Deserialize<'de> for Envelope {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct EnvelopeVisitor;
        impl<'de> serde::de::Visitor<'de> for EnvelopeVisitor {
            type Value = Envelope;

            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a protocol object")
            }

            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> Result<Envelope, A::Error> {
                let mut envelope = Envelope {
                    fields: serde_json::Map::new(),
                    duplicate: false,
                    duplicate_id: false,
                };
                while let Some((key, value)) = map.next_entry::<String, Value>()? {
                    if envelope.fields.contains_key(&key) {
                        envelope.duplicate = true;
                        envelope.duplicate_id |= key == "request_id";
                    }
                    envelope.fields.insert(key, value);
                }
                Ok(envelope)
            }
        }
        deserializer.deserialize_map(EnvelopeVisitor)
    }
}

/// Validate the envelope, then dispatch an operation with its typed payload.
/// Byte-level ingress limits are enforced by `read_request`, not this typed API.
pub fn execute(request: Request) -> Response {
    execute_with_actor(request, crate::annotations::Actor::Agent)
}

/// Controlled local-call labeling, not authentication or filesystem isolation.
pub fn execute_with_actor(request: Request, actor: crate::annotations::Actor) -> Response {
    if !valid_request_id(&request.request_id) {
        return invalid_id();
    }
    let id = Some(request.request_id);
    if request.version != PROTOCOL_VERSION {
        return Response::failure(
            id,
            "unsupported_version",
            "Only protocol version 1 is supported.",
        );
    }
    match request.operation.as_str() {
        "system.info" => Response {
            version: PROTOCOL_VERSION,
            request_id: id,
            ok: true,
            result: Some(serde_json::json!({
                "protocol_version": PROTOCOL_VERSION,
                "package_version": env!("CARGO_PKG_VERSION"),
            })),
            error: None,
        },
        "project.create"
        | "project.resolve"
        | "project.open"
        | "project.upgrade"
        | "images.index"
        | "images.list"
        | "images.preview"
        | "images.view"
        | "categories.list"
        | "categories.apply"
        | "annotations.list"
        | "annotations.apply"
        | "annotations.submission"
        | "annotations.conflicts"
        | "annotations.history"
        | "annotations.undo"
        | "annotations.apply_file"
        | "coco.import"
        | "coco.inspect"
        | "coco.export" => {
            let result = match request.operation.as_str() {
                "project.resolve" => typed(request.payload, crate::project::resolve),
                "coco.inspect" => typed(request.payload, |p| {
                    crate::coco::inspect(p, request.project_id.as_deref())
                }),
                "images.view" => typed(request.payload, |p| {
                    crate::preview::view(p, request.project_id.as_deref())
                }),
                "images.preview" => typed(request.payload, |p| {
                    crate::preview::preview(p, request.project_id.as_deref())
                }),
                "coco.import" => typed(request.payload, |p| {
                    crate::coco::import(p, request.project_id.as_deref())
                }),
                "coco.export" => typed(request.payload, |p| {
                    crate::coco::export(p, request.project_id.as_deref())
                }),
                "project.create" => serde_json::from_value(request.payload)
                    .map_err(|_| crate::project::invalid_payload())
                    .and_then(|p| crate::project::create(p, request.project_id.as_deref()))
                    .map(|v| serde_json::to_value(v).expect("serializable project")),
                "project.open" => serde_json::from_value(request.payload)
                    .map_err(|_| crate::project::invalid_payload())
                    .and_then(|p| crate::project::open(p, request.project_id.as_deref()))
                    .map(|v| serde_json::to_value(v).expect("serializable project")),
                "images.index" => serde_json::from_value(request.payload)
                    .map_err(|_| crate::project::invalid_payload())
                    .and_then(|p| crate::images::index(p, request.project_id.as_deref()))
                    .map(|v| serde_json::to_value(v).expect("serializable index")),
                "project.upgrade" => typed(request.payload, |p| {
                    crate::project::upgrade(p, request.project_id.as_deref())
                }),
                "categories.list" => typed(request.payload, |p| {
                    crate::categories::list(p, request.project_id.as_deref())
                }),
                "categories.apply" => typed(request.payload, |p| {
                    crate::categories::apply(p, request.project_id.as_deref(), actor)
                }),
                "annotations.apply_file" => typed(request.payload, |p| {
                    crate::annotation_files::apply_file(p, request.project_id.as_deref(), actor)
                }),
                "annotations.list" => typed(request.payload, |p| {
                    crate::annotations::list(p, request.project_id.as_deref())
                }),
                "annotations.submission" => typed(request.payload, |p| {
                    crate::history::submission(p, request.project_id.as_deref())
                }),
                "annotations.conflicts" => typed(request.payload, |p| {
                    crate::history::conflicts(p, request.project_id.as_deref())
                }),
                "annotations.history" => typed(request.payload, |p| {
                    crate::history::list(p, request.project_id.as_deref())
                }),
                "annotations.undo" => typed(request.payload, |p| {
                    crate::history::undo(p, request.project_id.as_deref(), actor)
                }),
                "annotations.apply" => typed(request.payload, |p| {
                    crate::annotations::apply_changes(p, request.project_id.as_deref(), actor)
                }),
                _ => serde_json::from_value(request.payload)
                    .map_err(|_| crate::project::invalid_payload())
                    .and_then(|p| crate::images::list(p, request.project_id.as_deref()))
                    .map(|v| serde_json::to_value(v).expect("serializable page")),
            };
            match result {
                Ok(value) => Response {
                    version: PROTOCOL_VERSION,
                    request_id: id,
                    ok: true,
                    result: Some(value),
                    error: None,
                },
                Err(error) => Response {
                    version: PROTOCOL_VERSION,
                    request_id: id,
                    ok: false,
                    result: None,
                    error: Some(error),
                },
            }
        }
        _ => Response::failure(id, "unknown_operation", "Operation is not supported."),
    }
}

fn typed<P: serde::de::DeserializeOwned, R: Serialize>(
    payload: Value,
    operation: impl FnOnce(P) -> Result<R, ProtocolError>,
) -> Result<Value, ProtocolError> {
    serde_json::from_value(payload)
        .map_err(|_| crate::project::invalid_payload())
        .and_then(operation)
        .and_then(|v| serde_json::to_value(v).map_err(|_| crate::project::invalid_payload()))
}

/// Read at most the ingress limit plus one sentinel byte; reject incomplete or
/// trailing JSON rather than accepting a valid prefix. Never include input in errors.
pub fn read_request(input: impl Read) -> Result<Request, Response> {
    let mut bytes = Vec::new();
    input
        .take((MAX_REQUEST_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| Response::failure(None, "input_io_error", "Unable to read request."))?;
    if bytes.len() > MAX_REQUEST_BYTES {
        return Err(Response::failure(
            None,
            "request_too_large",
            "Request exceeds the 1 MiB ingress limit.",
        ));
    }
    let value: Value = serde_json::from_slice(&bytes).map_err(|_| {
        Response::failure(
            None,
            "invalid_json",
            "Request must be one complete, finite JSON value within the nesting limit.",
        )
    })?;
    if !value.is_object() {
        return Err(Response::failure(
            None,
            "invalid_request",
            "Request must be a protocol object.",
        ));
    }
    let envelope: Envelope = serde_json::from_slice(&bytes).map_err(|_| {
        Response::failure(
            None,
            "invalid_request",
            "Request must be a protocol object.",
        )
    })?;
    if envelope.duplicate_id {
        return Err(invalid_id());
    }
    let object = &envelope.fields;
    let id = object
        .get("request_id")
        .and_then(Value::as_str)
        .filter(|id| valid_request_id(id))
        .ok_or_else(invalid_id)?
        .to_owned();
    if envelope.duplicate || !object.contains_key("payload") {
        return Err(Response::failure(
            Some(id),
            "invalid_request",
            "Request fields do not match the protocol schema.",
        ));
    }
    serde_json::from_value(value).map_err(|_| {
        Response::failure(
            Some(id),
            "invalid_request",
            "Request fields do not match the protocol schema.",
        )
    })
}
