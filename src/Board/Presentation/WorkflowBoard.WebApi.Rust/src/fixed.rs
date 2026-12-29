use crate::{ApiResult, App, Failure, blocking};
use axum::{
    Json, Router,
    extract::{Query, State},
    http::StatusCode,
    routing::{get, post},
};
use board_composition::{FixedCatalog, source_archive::fixed::Filter};
use board_wire::Fault;
use serde::Deserialize;
use serde_json::Value;

pub(super) fn routes() -> Router<App> {
    Router::new()
        .route("/api/local/source-catalog/status", get(status))
        .route("/api/local/source-catalog/workflows", get(list))
        .route("/api/local/source-catalog/workflow", get(detail))
        .route("/api/local/source-catalog/document", get(document))
        .route(
            "/api/local/source-catalog/import",
            post(|| async { StatusCode::FORBIDDEN }),
        )
}
#[derive(Deserialize)]
struct Selection {
    dataset: String,
    source: String,
    workflow: String,
}
#[derive(Deserialize)]
struct Document {
    dataset: String,
    source: String,
    workflow: String,
    doc: String,
    revision: i32,
    hash: String,
}

async fn read(
    app: App,
    query: impl FnOnce(&FixedCatalog) -> Result<Value, Fault> + Send + 'static,
) -> ApiResult<Json<Value>> {
    blocking(move || {
        query(&app.fixed).map(Json).map_err(|fault| {
            let status = match fault.category {
                "media" => StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "missing_content" => StatusCode::UNPROCESSABLE_ENTITY,
                "invalid" => StatusCode::BAD_REQUEST,
                "not_found" => StatusCode::NOT_FOUND,
                _ => StatusCode::SERVICE_UNAVAILABLE,
            };
            Failure::message(status, fault.error)
        })
    })
    .await
}
async fn status(State(app): State<App>) -> ApiResult<Json<Value>> {
    read(app, FixedCatalog::status).await
}
async fn list(State(app): State<App>, Query(f): Query<Filter>) -> ApiResult<Json<Value>> {
    read(app, move |store| store.list(&f)).await
}
async fn detail(State(app): State<App>, Query(s): Query<Selection>) -> ApiResult<Json<Value>> {
    read(app, move |store| {
        store.detail(&s.dataset, &s.source, &s.workflow)
    })
    .await
}
async fn document(State(app): State<App>, Query(s): Query<Document>) -> ApiResult<Json<Value>> {
    read(app, move |store| {
        store.document(
            &s.dataset,
            &s.source,
            &s.workflow,
            &s.doc,
            s.revision,
            &s.hash,
        )
    })
    .await
}
