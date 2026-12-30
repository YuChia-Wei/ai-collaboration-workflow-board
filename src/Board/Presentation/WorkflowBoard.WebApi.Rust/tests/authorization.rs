use axum::{body::Body, http::Request};
use board_api::{Config, router};
use tower::ServiceExt;
use uuid::Uuid;

#[tokio::test]
async fn gateway_and_identity_must_be_unambiguous_before_writing() {
    let dir = tempfile::tempdir().unwrap();
    let key = "a".repeat(64);
    let app = router(Config {
        address: "127.0.0.1:0".parse().unwrap(),
        database: dir.path().join("api.sqlite"),
        gateway_key: key.clone(),
        planner: true,
    })
    .unwrap();
    let path = format!("/api/local/products/{}", Uuid::new_v4());
    let given = || {
        Request::put(&path)
            .header("x-board-gateway-key", &key)
            .header("content-type", "application/json")
    };
    let body = format!(
        r#"{{"operationId":"{}","expectedRevision":0,"name":"Test"}}"#,
        Uuid::new_v4()
    );
    for (request, status) in [
        (
            given()
                .header("x-board-gateway-key", &key)
                .body(Body::from(body.clone()))
                .unwrap(),
            403,
        ),
        (
            given()
                .header("authorization", "Bearer unknown")
                .body(Body::from(body))
                .unwrap(),
            401,
        ),
        (given().body(Body::from("{}")).unwrap(), 400),
        (
            Request::get(&path)
                .header("x-board-gateway-key", &key)
                .body(Body::empty())
                .unwrap(),
            404,
        ),
    ] {
        assert_eq!(app.clone().oneshot(request).await.unwrap().status(), status);
    }
}
