use crate::{ApiResult, App, Failure, blocking};
use axum::{
    Json, Router,
    extract::{Path, State, rejection::JsonRejection},
    http::StatusCode,
    routing::get,
};
use board_composition::{
    Operation, Receipt,
    source_observation::{Catalog, Observation},
};
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

pub(super) fn routes() -> Router<App> {
    Router::new()
        .route("/{id}/catalog", get(read))
        .route("/{id}/catalog/", get(read))
        .route("/{id}/catalog/operations/{op}", get(receipt).put(replace))
}

async fn read(State(app): State<App>, Path(id): Path<Uuid>) -> ApiResult<Json<Catalog>> {
    blocking(move || Ok(Json(app.board.catalog(id)?))).await
}

// Catalog observations use snake_case, while HTTP receipts use the registry casing.
fn http(r: Receipt) -> Json<Value> {
    Json(
        json!({"productId":r.product_id,"operationId":r.operation_id,"accepted":r.accepted,"revision":r.revision,"status":r.status,"error":r.error}),
    )
}

async fn receipt(
    State(app): State<App>,
    Path((id, op)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Value>> {
    blocking(move || {
        app.board
            .catalog_receipt(id, op)?
            .map(http)
            .ok_or_else(|| Failure::message(StatusCode::NOT_FOUND, "operation_unknown"))
    })
    .await
}

#[derive(Deserialize)]
struct Replacement {
    expected_revision: i32,
    catalog: Observation,
}

async fn replace(
    axum::Extension(access): axum::Extension<board_composition::collaboration::Access>,
    State(app): State<App>,
    Path((product_id, operation_id)): Path<(Uuid, Uuid)>,
    body: Result<Json<Replacement>, JsonRejection>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let Json(input) =
        body.map_err(|_| Failure::message(StatusCode::BAD_REQUEST, "invalid_catalog"))?;
    blocking(move || {
        let receipt = app.board.replace_catalog(&Operation {
            product_id,
            operation_id,
            expected_revision: input.expected_revision,
            actor: access.subject().into(),
            change: input.catalog,
        })?;
        Ok((
            StatusCode::from_u16(receipt.status).map_err(|_| Failure::invalid())?,
            http(receipt),
        ))
    })
    .await
}
