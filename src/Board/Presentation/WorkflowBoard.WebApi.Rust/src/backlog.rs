use crate::binding::{Path, Payload, typed_command};
use crate::{ApiResult, App, Failure, blocking};
use axum::{Json, Router, extract::State, http::StatusCode, routing::get};
use board_composition::product_backlog::{Operation, Plan, Receipt, Request};
use uuid::Uuid;

pub(super) fn routes() -> Router<App> {
    Router::new()
        .route("/{id}/backlog", get(read))
        .route("/{id}/backlog/operations/{op}", get(receipt).put(execute))
}
async fn read(State(app): State<App>, Path(id): Path<Uuid>) -> ApiResult<Json<Plan>> {
    blocking(move || Ok(Json(app.board.backlog().get(id)?))).await
}
async fn receipt(
    State(app): State<App>,
    Path((id, op)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Receipt>> {
    blocking(move || {
        app.board
            .backlog()
            .receipt(id, op)?
            .map(Json)
            .ok_or_else(|| Failure::message(StatusCode::NOT_FOUND, "operation_unknown"))
    })
    .await
}
async fn execute(
    axum::Extension(access): axum::Extension<board_composition::collaboration::Access>,
    State(app): State<App>,
    Path((product_id, operation_id)): Path<(Uuid, Uuid)>,
    body: Payload,
) -> ApiResult<(StatusCode, Json<Receipt>)> {
    let request: Request = body
        .fields()
        .and_then(|v| typed_command(&v))
        .map_err(|error| {
            let message = if error.to_string().starts_with("unknown variant") {
                "不支援的待辦操作。"
            } else {
                "待辦操作欄位不正確。"
            };
            Failure::message(StatusCode::BAD_REQUEST, message)
        })?;
    blocking(move || {
        let r = app.board.plan(&Operation {
            product_id,
            operation_id,
            actor: access.subject().into(),
            request,
        })?;
        Ok((
            StatusCode::from_u16(r.status).map_err(|_| Failure::invalid())?,
            Json(r),
        ))
    })
    .await
}
