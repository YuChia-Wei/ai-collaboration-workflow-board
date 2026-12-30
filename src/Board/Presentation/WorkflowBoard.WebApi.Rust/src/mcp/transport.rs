//! Streamable HTTP, one response event per request. Invalid transport input
//! never reaches a Board tool. There is no server-side session to resume.
use super::protocol::{self, Reply, error};
use crate::{ApiResult, App, Failure, binding::Parameters, blocking};
use axum::{
    Extension, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, State, rejection::BytesRejection},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::post,
};
use board_composition::collaboration::Access;
use board_wire::Strict;
use serde_json::{Value, value::RawValue};
use std::collections::HashMap;

const MAX_BYTES: usize = 1_048_576;
const MAX_ARGUMENTS: usize = 300_000;

pub(crate) fn routes() -> Router<App> {
    Router::new()
        .route("/mcp", post(dispatch))
        .layer(DefaultBodyLimit::max(MAX_BYTES))
}

fn media(value: &str) -> &str {
    value.split(';').next().unwrap_or("").trim()
}

fn json_content(headers: &HeaderMap) -> bool {
    headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| {
            let ty = media(v).to_ascii_lowercase();
            ty == "application/json" || ty.starts_with("application/") && ty.ends_with("+json")
        })
}

fn accepts_both(headers: &HeaderMap) -> bool {
    let (mut json, mut events) = (false, false);
    for item in headers
        .get_all(header::ACCEPT)
        .iter()
        .filter_map(|h| h.to_str().ok())
        .flat_map(|s| s.split(','))
    {
        match media(item).to_ascii_lowercase().as_str() {
            "*/*" => return true,
            "application/json" | "application/*" => json = true,
            "text/event-stream" | "text/*" => events = true,
            _ => {}
        }
    }
    json && events
}

fn too_deep(value: &Value, depth: u8) -> bool {
    match value {
        Value::Array(values) => depth == 64 || values.iter().any(|v| too_deep(v, depth + 1)),
        Value::Object(values) => depth == 64 || values.values().any(|v| too_deep(v, depth + 1)),
        _ => false,
    }
}

fn bad_json(status: StatusCode) -> Failure {
    Failure(status, error(&Value::Null, -32700, "Invalid Board JSON"))
}

fn decode(raw: &[u8]) -> ApiResult<Value> {
    let invalid = || bad_json(StatusCode::BAD_REQUEST);
    // Validate duplicate keys throughout the envelope. Only the arguments
    // follow Board's portable integer rules. JSON-RPC IDs may span the full
    // signed 64-bit range and transport metadata may include other numbers.
    let Strict(mut message) =
        serde_json::from_slice::<Strict<false>>(raw).map_err(|_| invalid())?;
    if too_deep(&message, 0) {
        return Err(invalid());
    }
    if message.get("jsonrpc").is_none() {
        board_wire::parse(raw, MAX_BYTES).map_err(|_| invalid())?;
    }
    let has_args = message["params"].get("arguments").is_some();
    let maybe_zero = message["id"].is_f64() && message["id"] == 0.0;
    if has_args || maybe_zero {
        // Preserve whitespace, number syntax and escape sequences for the byte
        // budget. Re-serializing a Value here can turn an oversized call into
        // a small, apparently valid one.
        type RawFields<'a> = HashMap<String, &'a RawValue>;
        let fields: RawFields<'_> = serde_json::from_slice(raw).map_err(|_| invalid())?;
        if maybe_zero && fields["id"].get() == "-0" {
            message["id"] = 0.into();
        }
        if has_args {
            let params: RawFields<'_> =
                serde_json::from_str(fields["params"].get()).map_err(|_| invalid())?;
            let input = params["arguments"].get();
            if input.len() > MAX_ARGUMENTS {
                return Err(bad_json(StatusCode::PAYLOAD_TOO_LARGE));
            }
            board_wire::parse(input.as_bytes(), MAX_ARGUMENTS).map_err(|_| invalid())?;
        }
    }
    Ok(message)
}

fn one_header<'a>(headers: &'a HeaderMap, key: &str) -> Option<&'a str> {
    let mut values = headers.get_all(key).iter();
    let first = values.next()?.to_str().ok()?;
    values.next().is_none().then_some(first)
}

fn check_origin(headers: &HeaderMap) -> ApiResult<()> {
    if !headers.contains_key(header::ORIGIN) {
        return Ok(());
    }
    let denied = || Failure::empty(StatusCode::FORBIDDEN);
    let origin = one_header(headers, "origin")
        .and_then(|value| value.strip_prefix("http://"))
        .and_then(|authority| authority.parse::<axum::http::uri::Authority>().ok())
        .ok_or_else(denied)?;
    if origin.as_str().contains('@')
        || !matches!(
            origin.host().to_ascii_lowercase().as_str(),
            "127.0.0.1" | "localhost" | "[::1]"
        )
    {
        return Err(denied());
    }
    // Gateway credentials have already been checked. YARP replaces Host
    // with the private backend address and supplies the public host separately.
    let host = if headers.contains_key("x-forwarded-host") {
        if one_header(headers, "x-forwarded-proto") != Some("http") {
            return Err(denied());
        }
        one_header(headers, "x-forwarded-host")
    } else {
        one_header(headers, "host")
    };
    if !host.is_some_and(|host| host.eq_ignore_ascii_case(origin.as_str())) {
        return Err(denied());
    }
    Ok(())
}

fn response(reply: Reply) -> Response {
    match reply {
        Reply::Accepted => StatusCode::ACCEPTED.into_response(),
        Reply::Event(status, event) => (
            status,
            [
                ("content-type", "text/event-stream"),
                ("cache-control", "no-cache,no-store"),
                ("content-encoding", "identity"),
                ("x-accel-buffering", "no"),
            ],
            format!("event: message\ndata: {event}\n\n"),
        )
            .into_response(),
    }
}
async fn dispatch(
    State(app): State<App>,
    Extension(access): Extension<Access>,
    query: Parameters,
    headers: HeaderMap,
    raw: Result<Bytes, BytesRejection>,
) -> ApiResult<Response> {
    check_origin(&headers)?;
    let raw = raw.map_err(|e| Failure::empty(e.status()))?;
    if (!raw.is_empty() || headers.contains_key(header::CONTENT_TYPE)) && !json_content(&headers) {
        return Err(Failure::empty(StatusCode::UNSUPPORTED_MEDIA_TYPE));
    }
    let group = query.value("group").unwrap_or_default();
    const ACCEPT_BOTH: &str =
        "Not Acceptable: Client must accept both application/json and text/event-stream";
    blocking(move || {
        let message = decode(&raw)?;
        if !accepts_both(&headers) {
            return Err(Failure(
                StatusCode::NOT_ACCEPTABLE,
                error(&Value::Null, -32000, ACCEPT_BOTH),
            ));
        }
        let reply = protocol::handle(&app.board, &access, &group, &headers, &message)?;
        Ok(response(reply))
    })
    .await
}
