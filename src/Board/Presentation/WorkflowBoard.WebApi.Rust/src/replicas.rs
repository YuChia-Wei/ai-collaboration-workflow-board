use crate::{ApiResult, App, Failure, blocking};
use axum::{
    Extension, Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, State, rejection::BytesRejection},
    http::{HeaderMap, StatusCode},
    routing::post,
};
use board_composition::{collaboration::Access, source_archive::MAX_REQUEST};
use board_wire::{Fault, parse};
use serde_json::Value;

pub(super) fn routes() -> Router<App> {
    Router::new()
        .route(
            "/api/local/source-replica/commands",
            post(dispatch::<false>),
        )
        .route("/api/local/source-replica/queries", post(dispatch::<true>))
        .layer(DefaultBodyLimit::max(MAX_REQUEST))
}
async fn dispatch<const READ: bool>(
    State(app): State<App>,
    Extension(access): Extension<Access>,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    blocking(move || {
        if !headers
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.split(';').next())
            .is_some_and(|s| s.eq_ignore_ascii_case("application/json") || s.ends_with("+json"))
        {
            return Err(Fault::invalid("invalid_content_type").into());
        }
        let bytes = body.map_err(|e| {
            if e.status() == StatusCode::PAYLOAD_TOO_LARGE {
                Fault::limit()
            } else {
                Fault::invalid("invalid_json")
            }
        })?;
        let data = app
            .board
            .replica(&parse(&bytes, MAX_REQUEST)?, READ, &access)?;
        let status = if data["accepted"] == false {
            StatusCode::CONFLICT
        } else {
            StatusCode::OK
        };
        Ok((status, Json(data)))
    })
    .await
    .map_err(|mut e: Failure| {
        if e.1["category"] == "invalid" {
            e.0 = StatusCode::BAD_REQUEST
        }
        if e.1["category"] == "internal" {
            e.0 = StatusCode::INTERNAL_SERVER_ERROR;
            e.1["category"] = "invalid".into()
        }
        e
    })
}
