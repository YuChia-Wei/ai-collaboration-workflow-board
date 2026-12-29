use crate::{ApiResult, App, Failure, blocking};
use axum::{
    Json, Router,
    extract::{Path, Query, State, rejection::JsonRejection},
    http::StatusCode,
    routing::get,
};
use board_composition::{
    Operation, Receipt,
    delivery::{Change, Delivery, ItemDelivery, Milestones},
};
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

pub(super) fn routes() -> Router<App> {
    Router::new()
        .route("/{id}/delivery", get(read))
        .route("/{id}/delivery/", get(read))
        .route("/{id}/delivery/milestones", get(milestones))
        .route("/{id}/delivery/items/{item}", get(item))
        .route("/{id}/delivery/operations/{op}", get(receipt).put(execute))
}

async fn read(State(app): State<App>, Path(id): Path<Uuid>) -> ApiResult<Json<Delivery>> {
    blocking(move || Ok(Json(app.board.delivery(id)?))).await
}
#[derive(Deserialize)]
struct Filters {
    recipient: Option<String>,
    environment: Option<String>,
}
async fn milestones(
    State(app): State<App>,
    Path(id): Path<Uuid>,
    Query(q): Query<Filters>,
) -> ApiResult<Json<Milestones>> {
    blocking(move || {
        Ok(Json(app.board.delivery(id)?.milestones(
            q.recipient.as_deref(),
            q.environment.as_deref(),
        )))
    })
    .await
}
async fn item(
    State(app): State<App>,
    Path((id, item)): Path<(Uuid, Uuid)>,
    Query(q): Query<Filters>,
) -> ApiResult<Json<ItemDelivery>> {
    blocking(move || {
        Ok(Json(app.board.item_delivery(
            id,
            item,
            q.recipient.as_deref(),
            q.environment.as_deref(),
        )?))
    })
    .await
}
async fn receipt(
    State(app): State<App>,
    Path((id, op)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Receipt>> {
    blocking(move || {
        app.board
            .delivery_receipt(id, op)?
            .map(Json)
            .ok_or_else(|| Failure::message(StatusCode::NOT_FOUND, "operation_unknown"))
    })
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    expected_revision: i32,
    command: String,
    payload: board_wire::Strict,
}

async fn execute(
    axum::Extension(access): axum::Extension<board_composition::collaboration::Access>,
    State(app): State<App>,
    Path((product_id, operation_id)): Path<(Uuid, Uuid)>,
    body: Result<Json<Request>, JsonRejection>,
) -> ApiResult<(StatusCode, Json<Receipt>)> {
    let invalid = || Failure::message(StatusCode::BAD_REQUEST, "invalid_delivery_command");
    let Json(input) = body.map_err(|_| invalid())?;
    let change: Change =
        serde_json::from_value(json!({"command":input.command,"payload":input.payload.0}))
            .map_err(|e| {
                if e.to_string().starts_with("unknown variant") {
                    Failure::message(StatusCode::BAD_REQUEST, "unsupported_delivery_command")
                } else {
                    invalid()
                }
            })?;
    blocking(move || {
        let receipt = app.board.deliver(&Operation {
            product_id,
            operation_id,
            expected_revision: input.expected_revision,
            actor: access.subject().into(),
            change,
        })?;
        Ok((
            StatusCode::from_u16(receipt.status).map_err(|_| Failure::invalid())?,
            Json(receipt),
        ))
    })
    .await
}
