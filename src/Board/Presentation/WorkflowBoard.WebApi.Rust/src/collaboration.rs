use crate::binding::{Guid, Path};
use crate::{ApiResult, App, blocking, category_status};
use axum::{
    Extension, Json, Router,
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode},
    routing::{get, post, put},
};
use board_composition::{PlanningSnapshot, ProductOverview, collaboration::Access};
use board_wire::{Fault, parse};
use serde::Serialize;
use serde_json::Value;

pub(super) fn workflows() -> Router<App> {
    Router::new()
        .route("/{id}/planning", get(planning))
        .route("/{id}/overview", get(overview))
        .route("/{id}/workflows", get(list))
        .route("/{id}/workflows/{workflow}/operations/{op}", put(plan))
}
pub(super) fn routes() -> Router<App> {
    Router::new()
        .route("/api/local/collaboration/commands", post(command))
        .route("/api/local/collaboration/queries", post(query))
}
async fn planning(
    State(app): State<App>,
    Extension(access): Extension<Access>,
    Path(Guid(id)): Path<Guid>,
) -> ApiResult<Json<PlanningSnapshot>> {
    blocking(move || Ok(Json(app.board.snapshot(id, &access)?))).await
}
async fn overview(
    State(app): State<App>,
    Extension(access): Extension<Access>,
    Path(Guid(id)): Path<Guid>,
) -> ApiResult<Json<ProductOverview>> {
    blocking(move || Ok(Json(app.board.overview(id, &access)?))).await
}
#[derive(Serialize)]
struct Workflows {
    items: Vec<Value>,
}

async fn list(State(app): State<App>, Path(Guid(id)): Path<Guid>) -> ApiResult<Json<Workflows>> {
    blocking(move || {
        Ok(Json(Workflows {
            items: app.board.workflows(id)?,
        }))
    })
    .await
}
pub(super) fn body(headers: &HeaderMap, bytes: Bytes) -> ApiResult<Value> {
    if !headers
        .get("content-type")
        .and_then(|s| s.to_str().ok())
        .and_then(|s| s.split(';').next())
        .is_some_and(|v| v.eq_ignore_ascii_case("application/json") || v.ends_with("+json"))
    {
        return Err(Fault::invalid("invalid_json").into());
    }
    let request = parse(&bytes, 300_000)?;
    if !request.is_object() {
        return Err(Fault::invalid("invalid_command").into());
    }
    Ok(request)
}
pub(super) fn response(r: Value) -> (StatusCode, Json<Value>) {
    let status = if r["accepted"] == true {
        StatusCode::OK
    } else if let Some(category) = r["failure"]["category"].as_str() {
        category_status(category)
    } else if r["error"] == "project_not_found" {
        StatusCode::NOT_FOUND
    } else {
        StatusCode::CONFLICT
    };
    (status, Json(r))
}
type Reply = ApiResult<(StatusCode, Json<Value>)>;
async fn plan(
    State(app): State<App>,
    Extension(access): Extension<Access>,
    Path((Guid(id), workflow, op)): Path<(Guid, String, String)>,
    headers: HeaderMap,
    bytes: Bytes,
) -> Reply {
    blocking(move || {
        Ok(response(app.board.link(
            id,
            &workflow,
            &op,
            body(&headers, bytes)?,
            &access,
        )?))
    })
    .await
}
async fn command(
    State(app): State<App>,
    Extension(access): Extension<Access>,
    headers: HeaderMap,
    bytes: Bytes,
) -> Reply {
    blocking(move || {
        Ok(response(
            app.board.collaborate(body(&headers, bytes)?, &access)?,
        ))
    })
    .await
}
async fn query(
    State(app): State<App>,
    Extension(access): Extension<Access>,
    headers: HeaderMap,
    bytes: Bytes,
) -> ApiResult<Json<Value>> {
    blocking(move || Ok(Json(app.board.query(&body(&headers, bytes)?, &access)?))).await
}
