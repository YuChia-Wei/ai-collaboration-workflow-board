use crate::{ApiResult, App, Failure, binding::Parameters, blocking};
use axum::{
    Json, Router,
    extract::State,
    http::StatusCode,
    routing::{get, post},
};
use board_composition::{FixedCatalog, source_archive::fixed::Filter};
use board_wire::Fault;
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
async fn list(State(app): State<App>, query: Parameters) -> ApiResult<Json<Value>> {
    let f = Filter {
        q: query.value("q").unwrap_or_default(),
        status: query.value("status").unwrap_or_default(),
        kind: query.value("kind").unwrap_or_default(),
        skill: query.value("skill").unwrap_or_default(),
        source: query.value("source").unwrap_or_default(),
        offset: query.scalar("offset")?,
        limit: query.scalar("limit")?,
    };
    read(app, move |store| store.list(&f)).await
}
async fn detail(State(app): State<App>, query: Parameters) -> ApiResult<Json<Value>> {
    let dataset = query.required("dataset")?;
    let source = query.required("source")?;
    let workflow = query.required("workflow")?;
    read(app, move |store| store.detail(&dataset, &source, &workflow)).await
}
async fn document(State(app): State<App>, query: Parameters) -> ApiResult<Json<Value>> {
    let dataset = query.required("dataset")?;
    let source = query.required("source")?;
    let workflow = query.required("workflow")?;
    let doc = query.required("doc")?;
    let revision = query
        .scalar("revision")?
        .ok_or_else(|| Failure::empty(StatusCode::BAD_REQUEST))?;
    let hash = query.required("hash")?;
    read(app, move |store| {
        store.document(&dataset, &source, &workflow, &doc, revision, &hash)
    })
    .await
}
