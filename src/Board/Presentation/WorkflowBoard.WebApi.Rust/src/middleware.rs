use crate::{ApiResult, App, Failure};
use axum::{
    Json,
    extract::{Request, State},
    http::{Method, StatusCode},
    middleware::Next,
    response::Response,
};
use serde_json::{Value, json};
use subtle::ConstantTimeEq;

pub(super) async fn authorize(
    State(app): State<App>,
    mut request: Request,
    next: Next,
) -> ApiResult<Response> {
    let mut keys = request.headers().get_all("x-board-gateway-key").iter();
    if !keys
        .next()
        .is_some_and(|value| bool::from(app.key.as_bytes().ct_eq(value.as_bytes())))
        || keys.next().is_some()
    {
        return Ok(Response::builder()
            .status(403)
            .body(axum::body::Body::empty())
            .unwrap());
    }
    request.headers_mut().remove("x-board-gateway-key");
    if request.headers().contains_key("authorization") {
        return Err(Failure(
            StatusCode::UNAUTHORIZED,
            json!({"error":"signin_required","category":"unauthenticated","details":{}}),
        ));
    }
    if !app.planner && !matches!(*request.method(), Method::GET | Method::HEAD) {
        return Err(Failure(
            StatusCode::FORBIDDEN,
            json!({"error":"plan_required","category":"forbidden","details":{}}),
        ));
    }
    Ok(next.run(request).await)
}

pub(super) async fn access(State(app): State<App>) -> Json<Value> {
    Json(
        json!({"canPlan":app.planner,"actor":"local-owner","owner":"local-owner",
        "actorRef":{"subject_id":"local-owner","kind":"agent","binding_id":"local-board"}}),
    )
}
