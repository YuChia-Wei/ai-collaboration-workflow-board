//! Board supports the initialize handshake and per-request MCP discovery.
//! In either case permissions and the tool group belong to this HTTP request.
use super::{call_tool, list_tools};
use crate::{ApiResult, Failure};
use axum::http::{HeaderMap, StatusCode};
use board_composition::{Board, collaboration::Access};
use serde_json::{Value, json};

const HANDSHAKE: [&str; 4] = ["2024-11-05", "2025-03-26", "2025-06-18", "2025-11-25"];
const VERSION: &str = "2026-07-28";
const PROTOCOL: &str = "io.modelcontextprotocol/protocolVersion";
const CAPABILITIES: &str = "io.modelcontextprotocol/clientCapabilities";

pub(super) enum Reply {
    Accepted,
    Event(StatusCode, Value),
}

impl Reply {
    fn rpc(value: Value) -> Self {
        Self::Event(StatusCode::OK, value)
    }
}

pub(super) fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}

fn unsupported(id: &Value, version: &str, supported: &[&str], description: &str) -> Value {
    let mut reply = error(id, -32022, description);
    reply["error"]["data"] = json!({"supported":supported,"requested":version});
    reply
}

fn invalid(message: &str) -> Failure {
    let problem = "Bad Request: The POST body did not contain a valid JSON-RPC message";
    let text = if message.is_empty() {
        format!("{problem}.")
    } else {
        format!("{problem}: {message}")
    };
    Failure(StatusCode::BAD_REQUEST, error(&Value::Null, -32600, &text))
}

fn validate_message(body: &Value) -> ApiResult<()> {
    if body.is_null() {
        return Err(invalid(""));
    }
    if !body.is_object() {
        return Err(invalid("Expected StartObject token"));
    }
    if body.get("jsonrpc").is_none() {
        return Err(invalid("Missing jsonrpc version"));
    }
    if body["jsonrpc"] != "2.0" {
        return Err(invalid("Invalid jsonrpc version"));
    }
    if let Some(id) = body.get("id") {
        if id.is_null() && body["method"].is_string() {
            return Err(invalid(
                "Request id must not be null. Per MCP, a request id must be a non-null string or number; omit the id member entirely to send a notification.",
            ));
        }
        if !id.is_null() && !id.is_string() && !id.is_i64() {
            return Err(invalid("requestId must be a string, integer, or null"));
        }
    }
    if body["method"].is_string() {
        return Ok(());
    }
    if body["id"].is_null() || !body["method"].is_null() {
        return Err(invalid("Invalid JSON-RPC message format"));
    }
    if body.get("result").is_none()
        && (!body["error"]["code"].is_i64() || !body["error"]["message"].is_string())
    {
        return Err(invalid("Response must have either result or error"));
    }
    Ok(())
}

fn server_info() -> Value {
    json!({"name":"workflow-board-rust","version":env!("CARGO_PKG_VERSION")})
}

fn header<'a>(headers: &'a HeaderMap, key: &str) -> Option<&'a str> {
    headers
        .get(key)
        .map(|s| s.to_str().unwrap_or_default().trim())
}

fn match_header(headers: &HeaderMap, id: &Value, name: &str, value: &str) -> ApiResult<()> {
    let message = match header(headers, name) {
        Some(actual) if actual == value && headers.get_all(name).iter().count() == 1 => {
            return Ok(());
        }
        Some(actual) => format!(
            "Header mismatch: {name} header value '{actual}' does not match body value '{value}'."
        ),
        None => format!("Missing required {name} header."),
    };
    Err(Failure(
        StatusCode::BAD_REQUEST,
        error(id, -32020, &message),
    ))
}

fn check_version(headers: &HeaderMap, body: &Value) -> ApiResult<Option<&'static str>> {
    let Some(version) = header(headers, "mcp-protocol-version").filter(|v| !v.is_empty()) else {
        return Ok(None);
    };
    let id = &body["id"];
    if version != VERSION && !HANDSHAKE.contains(&version) {
        let message = format!(
            "Bad Request: The MCP-Protocol-Version header value '{version}' is not supported."
        );
        return Err(Failure(
            StatusCode::BAD_REQUEST,
            unsupported(id, version, &[VERSION], &message),
        ));
    }
    let params = &body["params"];
    let check = |key: &str, value: &Value| {
        if let Some(specified) = value.as_str().filter(|s| !s.is_empty() && *s != version) {
            let message = format!(
                "Bad Request: The MCP-Protocol-Version header value '{version}' does not match body {key} value '{specified}'."
            );
            return Err(Failure(
                StatusCode::BAD_REQUEST,
                error(id, -32020, &message),
            ));
        }
        Ok(())
    };
    if body["method"] == "initialize" {
        check("params.protocolVersion", &params["protocolVersion"])?;
    }
    if version == VERSION {
        check(&format!("_meta/{PROTOCOL}"), &params["_meta"][PROTOCOL])?;
        Ok(Some(VERSION))
    } else {
        Ok(HANDSHAKE.iter().copied().find(|s| *s == version))
    }
}

fn per_request_headers(headers: &HeaderMap, body: &Value) -> ApiResult<()> {
    let id = &body["id"];
    let method = body["method"].as_str().unwrap_or_default();
    let params = &body["params"];
    let meta = &params["_meta"];
    if !id.is_null() && meta[PROTOCOL] != VERSION {
        let message =
            format!("Requests using protocol version '{VERSION}' must include '_meta/{PROTOCOL}'.");
        return Err(Failure(
            StatusCode::BAD_REQUEST,
            error(id, -32602, &message),
        ));
    }
    match_header(headers, id, "Mcp-Method", method)?;
    let target = match method {
        "tools/call" | "prompts/get" => Some("name"),
        "resources/read" => Some("uri"),
        _ => None,
    };
    if let Some(key) = target {
        match_header(
            headers,
            id,
            "Mcp-Name",
            params[key].as_str().unwrap_or_default(),
        )?;
    }
    if !id.is_null() && !meta[CAPABILITIES].is_object() {
        let message = format!(
            "Requests using protocol version '{VERSION}' must include '_meta/{CAPABILITIES}' as a JSON object."
        );
        return Err(Failure(
            StatusCode::BAD_REQUEST,
            error(id, -32602, &message),
        ));
    }
    if matches!(method, "ping" | "initialize" | "logging/setLevel") {
        let message =
            format!("Method '{method}' is not available on protocol version '{VERSION}'.");
        return Err(Failure(StatusCode::NOT_FOUND, error(id, -32601, &message)));
    }
    Ok(())
}

fn optional_string(v: &Value) -> bool {
    v.is_null() || v.is_string()
}

fn client_info(v: &Value) -> bool {
    v.is_null()
        || v.is_object()
            && ["name", "version"]
                .iter()
                .all(|field| v.get(field).is_some_and(optional_string))
}

fn capabilities(v: &Value) -> bool {
    v.is_null()
        || v.is_object()
            && ["roots", "sampling", "elicitation", "experimental", "tasks"]
                .iter()
                .all(|field| v[*field].is_null() || v[*field].is_object())
}

// Preserve the reference SDK's empty 500 for an unbindable initialize
// parameter object, without panicking or exposing exception information.
fn initialize(id: &Value, params: &Value) -> ApiResult<Reply> {
    if !params.is_null()
        && !(params.get("protocolVersion").is_some_and(optional_string)
            && params.get("capabilities").is_some_and(capabilities)
            && params.get("clientInfo").is_some_and(client_info))
    {
        return Err(Failure::empty(StatusCode::INTERNAL_SERVER_ERROR));
    }
    let version = params["protocolVersion"]
        .as_str()
        .filter(|v| !v.is_empty())
        .unwrap_or("2025-11-25");
    if !HANDSHAKE.contains(&version) {
        let message = format!(
            "Protocol version '{version}' is not available through the initialize handshake."
        );
        return Ok(Reply::rpc(unsupported(id, version, &HANDSHAKE, &message)));
    }
    let result = json!({"protocolVersion":version,"capabilities":{"tools":{},"logging":{}},"serverInfo":server_info()});
    Ok(Reply::rpc(json!({"jsonrpc":"2.0","id":id,"result":result})))
}

fn log_level(params: &Value) -> bool {
    params.is_null()
        || matches!(
            params["level"].as_str(),
            Some(
                "debug"
                    | "info"
                    | "notice"
                    | "warning"
                    | "error"
                    | "critical"
                    | "alert"
                    | "emergency"
            )
        )
}
pub(super) fn handle(
    board: &Board,
    access: &Access,
    group: &str,
    headers: &HeaderMap,
    body: &Value,
) -> ApiResult<Reply> {
    validate_message(body)?;
    let id = &body["id"];
    let declared = check_version(headers, body)?;
    if declared == Some(VERSION) {
        per_request_headers(headers, body)?;
    } else if header(headers, "mcp-session-id").is_some_and(|s| !s.is_empty()) {
        return Err(Failure(
            StatusCode::BAD_REQUEST,
            error(
                id,
                -32000,
                "Bad Request: The Mcp-Session-Id header is not supported in stateless mode",
            ),
        ));
    }
    // Never execute a tool in a notification or JSON-RPC response.
    let Some(method) = body["method"].as_str() else {
        return Ok(Reply::Accepted);
    };
    if body.get("id").is_none() {
        return Ok(Reply::Accepted);
    }
    let params = &body["params"];
    if method == "initialize" {
        return initialize(id, params);
    }
    let meta = &params["_meta"];
    let version = declared.or_else(|| meta[PROTOCOL].as_str());
    if let Some(v) = version
        && v != VERSION
        && !HANDSHAKE.contains(&v)
    {
        return Ok(Reply::rpc(unsupported(
            id,
            v,
            &[VERSION],
            &format!("Unsupported protocol version '{v}'."),
        )));
    }
    let modern = version == Some(VERSION);
    if modern && !meta[CAPABILITIES].is_object() {
        let message = format!(
            "Requests using protocol version '{VERSION}' must include '_meta/{CAPABILITIES}'."
        );
        return Ok(Reply::rpc(error(id, -32602, &message)));
    }
    let internal = || Reply::rpc(error(id, -32603, "An error occurred."));
    let mut result = match method {
        "server/discover" if modern => {
            json!({"supportedVersions":[VERSION],"capabilities":{"tools":{}}})
        }
        "server/discover" => {
            return Ok(Reply::rpc(error(
                id,
                -32602,
                "The 'server/discover' request requires per-request metadata declaring a supported protocol version.",
            )));
        }
        "ping" if !modern => json!({}),
        "logging/setLevel" if !modern => {
            // The level applies only within this stateless request.
            if !log_level(params) {
                return Ok(internal());
            }
            json!({})
        }
        "ping" | "logging/setLevel" => {
            let mut text =
                format!("The method '{method}' is not available on protocol version '{VERSION}'.");
            if method == "logging/setLevel" {
                text.push_str(
                    " Use the per-request '_meta/io.modelcontextprotocol/logLevel' field instead.",
                );
            }
            return Ok(Reply::rpc(error(id, -32601, &text)));
        }
        "tools/list" => {
            if !(params.is_null() || params.is_object() && optional_string(&params["cursor"])) {
                return Ok(internal());
            }
            list_tools(access, group)
        }
        "tools/call" if params.is_null() => {
            json!({"content":[{"type":"text","text":"An error occurred invoking ''."}],"isError":true})
        }
        "tools/call" => {
            let name = params.get("name");
            let args = &params["arguments"];
            if !name.is_some_and(optional_string) || !(args.is_object() || args.is_null()) {
                return Ok(internal());
            }
            call_tool(board, access, group, params)
        }
        _ => {
            let status = if declared == Some(VERSION) {
                StatusCode::NOT_FOUND
            } else {
                StatusCode::OK
            };
            return Ok(Reply::Event(
                status,
                error(id, -32601, &format!("Method '{method}' is not available.")),
            ));
        }
    };
    if modern {
        if matches!(method, "tools/list" | "server/discover") {
            result["ttlMs"] = 0.into();
            result["cacheScope"] = "private".into();
        }
        result["resultType"] = "complete".into();
        result["_meta"] = json!({"io.modelcontextprotocol/serverInfo":server_info()});
    }
    Ok(Reply::rpc(json!({"jsonrpc":"2.0","id":id,"result":result})))
}
