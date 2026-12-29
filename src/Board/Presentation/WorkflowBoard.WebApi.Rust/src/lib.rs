mod backlog;
mod catalog;
mod configuration;
mod delivery;
mod middleware;
mod registry;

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
    key: Arc<str>,
    planner: bool,
}

pub fn router(config: Config) -> Result<Router, board_composition::OpenError> {
    let app = App {
        board: Board::web(&config.database)?,
        key: config.gateway_key.into(),
        planner: config.planner,
    };
    Ok(Router::new()
        .route("/api/local/access", get(middleware::access))
        .nest(
            "/api/local/products",
            registry::routes()
                .merge(backlog::routes())
                .merge(catalog::routes())
                .merge(delivery::routes()),
        )
        .route("/api/local/products/", get(registry::list))
        .layer(axum::middleware::from_fn_with_state(
            app.clone(),
            middleware::authorize,
        ))
        .with_state(app))
}

struct Failure(StatusCode, Value);
type ApiResult<T> = Result<T, Failure>;

impl Failure {
    fn message(status: StatusCode, error: &str) -> Self {
        Self(status, json!({"error":error}))
    }
    fn invalid() -> Self {
        Self::message(StatusCode::BAD_REQUEST, "invalid_request")
    }
}
impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        (self.0, Json(self.1)).into_response()
    }
}
impl From<board_composition::OpenError> for Failure {
    fn from(error: board_composition::OpenError) -> Self {
        use board_composition::OpenError::*;
        match error {
            Invalid(msg) => Self::message(StatusCode::BAD_REQUEST, msg),
            Missing(msg) => Self::message(StatusCode::NOT_FOUND, msg),
            Conflict(msg) => Self::message(StatusCode::CONFLICT, msg),
            _ => Self::message(StatusCode::SERVICE_UNAVAILABLE, "storage_unavailable"),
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
