mod backlog;
mod binding;
mod catalog;
mod collaboration;
mod configuration;
mod delivery;
mod fixed;
mod mcp;
mod middleware;
mod records;
mod registry;
mod replicas;

use axum::{
    Json, Router,
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::get,
};
use board_composition::{Board, product_registry::Error};
pub use configuration::Config;
use serde_json::{Value, json};
use std::sync::Arc;

#[derive(Clone)]
struct App {
    board: Board,
    fixed: board_composition::FixedCatalog,
    key: Arc<str>,
    planner: bool,
    bindings: Arc<middleware::Bindings>,
    record_bindings: Arc<middleware::Bindings>,
}

pub fn router(config: Config) -> Result<Router, board_composition::OpenError> {
    let app = App {
        fixed: board_composition::fixed_catalog(
            std::env::var("Board__SourceCatalog")
                .ok()
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .map(Into::into),
        ),
        board: Board::web(&config.database)?,
        key: config.gateway_key.into(),
        planner: config.planner,
        bindings: Arc::new(middleware::Bindings::read()),
        record_bindings: Arc::new(middleware::Bindings::records()),
    };
    let routes = Router::new()
        .route("/api/local/access", get(middleware::access))
        .nest(
            "/api/local/products",
            registry::routes()
                .merge(backlog::routes())
                .merge(catalog::routes())
                .merge(delivery::routes())
                .merge(collaboration::workflows()),
        )
        .merge(collaboration::routes())
        .merge(mcp::routes())
        .merge(records::routes())
        .merge(replicas::routes())
        .merge(fixed::routes())
        .layer(axum::middleware::from_fn_with_state(
            app.clone(),
            middleware::authorize,
        ))
        .with_state(app);
    Ok(Router::new()
        .fallback_service(routes)
        .layer(axum::middleware::from_fn(binding::normalize)))
}

struct Failure(StatusCode, Value);
type ApiResult<T> = Result<T, Failure>;

impl Failure {
    fn empty(status: StatusCode) -> Self {
        Self(status, Value::Null)
    }
    fn message(status: StatusCode, error: &str) -> Self {
        Self(status, json!({"error":error}))
    }
    fn invalid() -> Self {
        Self::message(StatusCode::BAD_REQUEST, "invalid_request")
    }
}
impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        if self.1.is_null() {
            self.0.into_response()
        } else {
            (self.0, Json(self.1)).into_response()
        }
    }
}
impl From<board_wire::Fault> for Failure {
    fn from(fault: board_wire::Fault) -> Self {
        let status = category_status(fault.category);
        Self(status, json!(fault))
    }
}

fn category_status(category: &str) -> StatusCode {
    match category {
        "invalid" => StatusCode::UNPROCESSABLE_ENTITY,
        "unauthenticated" => StatusCode::UNAUTHORIZED,
        "forbidden" => StatusCode::FORBIDDEN,
        "not_found" => StatusCode::NOT_FOUND,
        "conflict" => StatusCode::CONFLICT,
        "limit_exceeded" => StatusCode::PAYLOAD_TOO_LARGE,
        "unsupported" => StatusCode::NOT_IMPLEMENTED,
        _ => StatusCode::SERVICE_UNAVAILABLE,
    }
}
impl From<board_composition::OpenError> for Failure {
    fn from(error: board_composition::OpenError) -> Self {
        use board_composition::OpenError::*;
        match error {
            Refused(fault) => Self::from(fault),
            Invalid(msg) => Self::message(StatusCode::BAD_REQUEST, msg),
            Missing(msg) => Self::message(StatusCode::NOT_FOUND, msg),
            Conflict(msg) => Self::message(StatusCode::CONFLICT, msg),
            _ => Self::from(board_wire::Fault::new("storage_unavailable", "unavailable")),
        }
    }
}
impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        let status = match error {
            Error::NotFound => StatusCode::NOT_FOUND,
            Error::PayloadConflict => StatusCode::CONFLICT,
            Error::Invalid(_) => StatusCode::BAD_REQUEST,
            Error::Busy | Error::Storage => StatusCode::SERVICE_UNAVAILABLE,
            Error::StorageFull => {
                return Self::message(StatusCode::SERVICE_UNAVAILABLE, "storage_unavailable");
            }
        };
        Self::message(status, &error.to_string())
    }
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> ApiResult<T> + Send + 'static,
) -> ApiResult<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| Failure::message(StatusCode::INTERNAL_SERVER_ERROR, "service_error"))?
}
