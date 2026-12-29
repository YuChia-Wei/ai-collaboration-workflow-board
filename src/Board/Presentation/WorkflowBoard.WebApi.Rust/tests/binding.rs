use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, header, request::Builder},
};
use board_api::{Config, router};
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

fn given_api(dir: &tempfile::TempDir) -> Router {
    given_access(dir, true)
}

fn given_access(dir: &tempfile::TempDir, planner: bool) -> Router {
    router(Config {
        address: "127.0.0.1:0".parse().unwrap(),
        database: dir.path().join("board.sqlite"),
        gateway_key: "a".repeat(64),
        planner,
    })
    .unwrap()
}

async fn when_requesting(app: &Router, req: Builder, body: &str, status: u16) -> Option<Value> {
    let request = req
        .header("x-board-gateway-key", "a".repeat(64))
        .body(Body::from(body.to_owned()))
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), status);
    let media = response.headers().get(header::CONTENT_TYPE).cloned();
    let bytes = to_bytes(response.into_body(), 1_000_000).await.unwrap();
    if bytes.is_empty() {
        assert!(media.is_none());
        None
    } else {
        assert_eq!(media.unwrap(), "application/json; charset=utf-8");
        Some(serde_json::from_slice(&bytes).unwrap())
    }
}

#[tokio::test]
async fn malformed_routes_and_input_never_create_a_product_or_echo_parser_errors() {
    let temp = tempfile::tempdir().unwrap();
    let app = given_api(&temp);
    let path = format!("/api/local/products/{}", Uuid::new_v4());
    let wrong_id = json!({"operationId":Uuid::new_v4().simple().to_string(),"expectedRevision":0,"name":"值班"});
    for (req, body, status) in [
        (Request::get("/api/local/products/not-a-uuid"), "", 404),
        (
            Request::get(format!("{path}/operations/not-a-uuid")),
            "",
            404,
        ),
        (
            Request::get("/api/local/products/?limit=1&limit=2"),
            "",
            400,
        ),
        (Request::head(&path), "", 405),
        (
            Request::put(&path).header(header::CONTENT_TYPE, "text/plain"),
            "{}",
            415,
        ),
        (
            Request::put(&path).header(header::CONTENT_TYPE, "application/json"),
            "{",
            400,
        ),
        (
            Request::put(&path).header(header::CONTENT_TYPE, "application/json"),
            &wrong_id.to_string(),
            400,
        ),
    ] {
        assert_eq!(when_requesting(&app, req, body, status).await, None);
    }
    assert_eq!(
        when_requesting(&app, Request::get("/api/local/products/"), "", 200).await,
        Some(json!({"items":[],"nextCursor":null}))
    );
}

#[tokio::test]
async fn registry_web_binding_does_not_relax_strict_backlog_input() {
    let temp = tempfile::tempdir().unwrap();
    let app = given_api(&temp);
    let path = format!("/api/local/products/{}/", Uuid::new_v4());
    let put = |url: &str| Request::put(url).header(header::CONTENT_TYPE, "application/json");
    let command = json!({"OperationId":Uuid::new_v4(),"ExpectedRevision":"0","Name":" 診所 "});
    let product = when_requesting(&app, put(&path), &command.to_string(), 200)
        .await
        .unwrap();
    assert_eq!(product["product"]["name"], "診所");
    let issue = format!("{path}backlog/operations/{}", Uuid::new_v4());
    let invalid = json!({"type":"create","expectedRevision":"0","data":{"itemId":Uuid::new_v4(),"kind":"Epic","title":"預約"}});
    assert_eq!(
        when_requesting(&app, put(&issue), &invalid.to_string(), 400).await,
        Some(json!({"error":"待辦操作欄位不正確。"}))
    );
    assert_eq!(
        when_requesting(&app, Request::get(&issue), "", 404).await,
        Some(json!({"error":"operation_unknown"}))
    );
}

#[tokio::test]
async fn readonly_post_exceptions_follow_the_original_path_including_its_final_slash() {
    let temp = tempfile::tempdir().unwrap();
    let app = given_access(&temp, false);
    let post = |url: &str| Request::post(url).header(header::CONTENT_TYPE, "application/json");
    let preflight = format!(
        "/api/LOCAL/products/{}/records/local/PreFlight",
        Uuid::new_v4()
    );

    for (path, status, error) in [
        (
            "/API/LOCAL/Collaboration/queries",
            501,
            "unsupported_profile",
        ),
        ("/api/local/%73ource-replica/QUERIES", 400, "invalid_schema"),
        (preflight.as_str(), 401, "unauthenticated"),
    ] {
        let reply = when_requesting(&app, post(path), "{}", status)
            .await
            .unwrap();
        assert_eq!(reply["error"], error);
        let denied = when_requesting(&app, post(&format!("{path}/")), "{}", 403)
            .await
            .unwrap();
        assert_eq!(
            denied,
            json!({"error":"plan_required","category":"forbidden","details":{}})
        );
    }
    let denied = when_requesting(&app, post("/api/local/COLLABORATION/commands"), "{}", 403)
        .await
        .unwrap();
    assert_eq!(denied["error"], "plan_required");
}
