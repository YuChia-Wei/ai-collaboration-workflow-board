//! Stateless MCP Streamable HTTP. Each call has its own authenticated Access.
mod product;
mod schema;
use crate::{ApiResult, App, Failure, blocking};
use axum::{
    Extension, Json, Router,
    body::Bytes,
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
};
use board_composition::{
    Board, OpenError,
    collaboration::{Access, SCHEMA},
    product_registry,
};
use board_wire::{Fault, parse};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::sync::LazyLock;

pub(super) fn routes() -> Router<App> {
    Router::new().route("/mcp", post(dispatch))
}
struct Tool {
    name: String,
    area: &'static str,
    read: bool,
    operation: String,
    descriptor: Value,
}
impl Tool {
    fn new(
        name: String,
        area: &'static str,
        read: bool,
        operation: &str,
        description: &str,
        schema: Value,
    ) -> Self {
        let descriptor = json!({"name":name,"description":description,"inputSchema":schema,
            "annotations":{"readOnlyHint":read,"idempotentHint":true,"openWorldHint":false}});
        Self {
            name,
            area,
            read,
            operation: operation.into(),
            descriptor,
        }
    }
    fn available(&self, group: &str, access: &Access) -> bool {
        let selected = group.is_empty()
            || group == self.area
            || group == "product" && matches!(self.area, "planning" | "backlog" | "delivery");
        selected
            && access.can("read")
            && (self.read
                || if self.area == "collaboration" {
                    access.command(&self.operation).is_ok()
                } else {
                    access.can("plan")
                })
    }
    fn call(&self, board: &Board, access: &Access, args: Value) -> Result<Value, Fault> {
        if matches!(self.area, "source" | "collaboration") {
            let key = if self.read { "query" } else { "command" };
            if args[key] != self.operation {
                return Err(Fault::invalid("tool_argument_mismatch"));
            }
            return if self.area == "source" {
                board.replica(&args, self.read, access)
            } else if self.read {
                board.query(&args, access)
            } else {
                board.collaborate(args, access)
            }
            .map_err(failure);
        }
        product::invoke(board, access, self, &args)
    }
}
fn dependencies(schema: &Value, defs: &Value, used: &mut Map<String, Value>) {
    match schema {
        Value::Object(obj) => {
            if let Some(key) = schema["$ref"]
                .as_str()
                .and_then(|s| s.strip_prefix("#/$defs/"))
                && !used.contains_key(key)
            {
                used.insert(key.to_owned(), defs[key].clone());
                dependencies(&defs[key], defs, used);
            }
            for sub in obj.values() {
                dependencies(sub, defs, used)
            }
        }
        Value::Array(arr) => {
            for sub in arr {
                dependencies(sub, defs, used)
            }
        }
        _ => {}
    }
}
fn contracts(tools: &mut Vec<Tool>, area: &'static str, prefix: &str, source: &str) {
    let schema: Value = serde_json::from_str(source).expect("embedded schema");
    let defs = &schema["$defs"];
    for kind in ["query", "command"] {
        for variant in defs[kind]["oneOf"].as_array().expect("schema alternatives") {
            let op = variant["properties"][kind]["const"]
                .as_str()
                .expect("named operation");
            let mut input = variant.clone();
            let mut used = Map::new();
            dependencies(&input, defs, &mut used);
            input["$defs"] = Value::Object(used);
            let name = format!("{prefix}_{}", op.replace('.', "_"));
            tools.push(Tool::new(name, area, kind == "query", op, op, input));
        }
    }
}
static TOOLS: LazyLock<Vec<Tool>> = LazyLock::new(|| {
    let mut tools = vec![];
    contracts(&mut tools, "collaboration", "board", SCHEMA);
    contracts(
        &mut tools,
        "source",
        "source",
        board_composition::source_archive::SCHEMA,
    );
    schema::products(&mut tools);
    tools
});

fn failure(e: OpenError) -> Fault {
    match e {
        OpenError::Refused(f) => f,
        OpenError::Invalid(msg) => Fault::invalid(msg),
        OpenError::Missing(msg) => Fault::missing(msg),
        OpenError::Conflict(msg) => Fault::conflict(msg),
        _ => Fault::new("storage_unavailable", "unavailable"),
    }
}
fn planning_failure(e: product_registry::Error) -> Fault {
    use product_registry::Error::*;
    match e {
        NotFound => Fault::missing("product_not_found"),
        Invalid(msg) => Fault::invalid(msg),
        PayloadConflict => Fault::conflict("operation_payload_conflict"),
        Busy | Storage => Fault::new("storage_unavailable", "unavailable"),
    }
}

#[derive(Default, Deserialize)]
struct Filter {
    #[serde(default)]
    group: String,
}
fn rpc_error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}
fn invoke(board: &Board, access: &Access, group: &str, request: &Value) -> Value {
    let id = &request["id"];
    let p = &request["params"];
    let tools = || TOOLS.iter().filter(|tool| tool.available(group, access));
    let result = match request["method"].as_str() {
        Some("initialize") => {
            let version = p["protocolVersion"]
                .as_str()
                .filter(|v| matches!(*v, "2025-11-25" | "2025-06-18" | "2025-03-26"))
                .unwrap_or("2025-11-25");
            json!({"protocolVersion":version,"capabilities":{"tools":{"listChanged":false}},
                "serverInfo":{"name":"workflow-board-rust","version":env!("CARGO_PKG_VERSION")}})
        }
        Some("ping") => json!({}),
        Some("tools/list") => json!({"tools":tools().map(|t|&t.descriptor).collect::<Vec<_>>()}),
        Some("tools/call") => {
            let call = tools()
                .find(|t| p["name"] == t.name)
                .ok_or(Fault::forbidden("forbidden"))
                .and_then(|t| t.call(board, access, p["arguments"].clone()));
            let (failed, value) = match call {
                Ok(v) => (v["accepted"] == false, v),
                Err(f) => (true, json!(f)),
            };
            json!({"isError":failed,"structuredContent":value,"content":[{"type":"text","text":value.to_string()}]})
        }
        _ => return rpc_error(id, -32601, "Method not found"),
    };
    json!({"jsonrpc":"2.0","id":id,"result":result})
}

async fn dispatch(
    State(app): State<App>,
    Extension(access): Extension<Access>,
    Query(filter): Query<Filter>,
    headers: HeaderMap,
    raw: Bytes,
) -> ApiResult<Response> {
    if let Some(origin) = headers.get("origin") {
        let host = headers
            .get("host")
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default();
        if origin.as_bytes() != format!("http://{host}").as_bytes() {
            return Ok(StatusCode::FORBIDDEN.into_response());
        }
    }
    if !headers
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|s| {
            s.split(';')
                .next()
                .is_some_and(|t| t.trim().eq_ignore_ascii_case("application/json"))
        })
    {
        return Ok(StatusCode::UNSUPPORTED_MEDIA_TYPE.into_response());
    }
    let bad = |limit: bool| {
        Failure(
            if limit {
                StatusCode::PAYLOAD_TOO_LARGE
            } else {
                StatusCode::BAD_REQUEST
            },
            rpc_error(&Value::Null, -32700, "Invalid Board JSON"),
        )
    };
    let request = parse(&raw, 1_048_576).map_err(|e| bad(e.category == "limit_exceeded"))?;
    if request["jsonrpc"] != "2.0" || !request["method"].is_string() {
        return Err(Failure(
            StatusCode::BAD_REQUEST,
            rpc_error(&Value::Null, -32600, "Invalid request"),
        ));
    }
    if request["params"]["arguments"].to_string().len() > 300_000 {
        return Err(bad(true));
    }
    if request.get("id").is_none() {
        return Ok(StatusCode::ACCEPTED.into_response());
    }
    blocking(move || Ok(Json(invoke(&app.board, &access, &filter.group, &request))))
        .await
        .map(IntoResponse::into_response)
}
