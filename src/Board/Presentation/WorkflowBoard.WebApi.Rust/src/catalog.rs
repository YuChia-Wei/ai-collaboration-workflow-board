use crate::binding::{Guid, Path, Payload};
use crate::{ApiResult, App, Failure, blocking};
use axum::{Json, Router, extract::State, http::StatusCode, routing::get};
use board_composition::{
    Operation, Receipt,
    source_observation::{Catalog, ObservationInput},
};
use serde::Deserialize;
use serde_json::{Value, json};

pub(super) fn routes() -> Router<App> {
    Router::new()
        .route("/{id}/catalog", get(read))
        .route("/{id}/catalog/operations/{op}", get(receipt).put(replace))
}

async fn read(State(app): State<App>, Path(Guid(id)): Path<Guid>) -> ApiResult<Json<Catalog>> {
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
    Path((Guid(id), Guid(op))): Path<(Guid, Guid)>,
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
    catalog: board_wire::Strict<false>,
}

async fn replace(
    axum::Extension(access): axum::Extension<board_composition::collaboration::Access>,
    State(app): State<App>,
    Path((Guid(product_id), Guid(operation_id))): Path<(Guid, Guid)>,
    body: Payload,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let invalid = || Failure::message(StatusCode::BAD_REQUEST, "invalid_catalog");
    // The envelope ignores extension fields. The observation itself is closed.
    let input: Replacement = body.decode().map_err(|_| invalid())?;
    let board_wire::Strict(value) = input.catalog;
    if !value["pbis"]
        .as_array()
        .is_some_and(|list| list.iter().all(|pbi| pbi.is_object() || pbi.is_null()))
    {
        return Err(invalid());
    }
    let catalog: ObservationInput = serde_json::from_value(value).map_err(|_| invalid())?;
    blocking(move || {
        let receipt = app.board.replace_catalog(&Operation {
            product_id,
            operation_id,
            expected_revision: input.expected_revision,
            actor: access.subject().into(),
            change: catalog,
        })?;
        Ok((
            StatusCode::from_u16(receipt.status).map_err(|_| Failure::invalid())?,
            http(receipt),
        ))
    })
    .await
}
