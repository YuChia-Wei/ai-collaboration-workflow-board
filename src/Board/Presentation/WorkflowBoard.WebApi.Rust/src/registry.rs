use crate::{ApiResult, App, Failure, blocking};
use axum::{
    Json, Router,
    extract::{
        Path, Query, State,
        rejection::{JsonRejection, QueryRejection},
    },
    http::StatusCode,
    routing::{get, put},
};
use board_composition::product_registry::{
    Action, Change, Page, Product, Receipt, Rejection, Request,
};
use serde::Deserialize;
use uuid::Uuid;

pub(super) fn routes() -> Router<App> {
    Router::new()
        .route("/", get(list))
        .route("/{id}", get(product).put(create))
        .route("/{id}/name", put(rename))
        .route("/{id}/operations/{operation}", get(receipt))
}

#[derive(Deserialize)]
pub(super) struct Paging {
    limit: Option<u32>,
    cursor: Option<Uuid>,
}

pub(super) async fn list(
    State(app): State<App>,
    query: Result<Query<Paging>, QueryRejection>,
) -> ApiResult<Json<Page>> {
    let Query(page) = query.map_err(|_| Failure::invalid())?;
    blocking(move || {
        Ok(Json(
            app.board
                .registry()
                .list(page.limit.unwrap_or(50), page.cursor)?,
        ))
    })
    .await
}

async fn product(State(app): State<App>, Path(id): Path<Uuid>) -> ApiResult<Json<Product>> {
    blocking(move || Ok(Json(app.board.registry().get(id)?))).await
}

async fn receipt(
    State(app): State<App>,
    Path((id, op)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Receipt>> {
    blocking(move || {
        app.board
            .registry()
            .receipt(id, op)?
            .map(Json)
            .ok_or_else(|| Failure::message(StatusCode::NOT_FOUND, "operation_unknown"))
    })
    .await
}

type Input = Result<Json<Request>, JsonRejection>;
type Output = ApiResult<(StatusCode, Json<Receipt>)>;

async fn create(State(app): State<App>, Path(id): Path<Uuid>, body: Input) -> Output {
    change(app, id, Action::Create, body).await
}
async fn rename(State(app): State<App>, Path(id): Path<Uuid>, body: Input) -> Output {
    change(app, id, Action::Rename, body).await
}

async fn change(app: App, product_id: Uuid, action: Action, body: Input) -> Output {
    let Json(request) = body.map_err(|_| Failure::invalid())?;
    blocking(move || {
        let receipt = app.board.registry().change(&Change {
            product_id,
            action,
            request,
        })?;
        let status = match receipt.error {
            None => StatusCode::OK,
            Some(Rejection::ProductNotFound) => StatusCode::NOT_FOUND,
            Some(_) => StatusCode::CONFLICT,
        };
        Ok((status, Json(receipt)))
    })
    .await
}
