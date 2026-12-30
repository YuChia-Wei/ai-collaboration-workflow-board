use axum::{
    Router,
    body::{Body, to_bytes},
    http::Request,
};
use board_api::{Config, router};
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

fn application(dir: &tempfile::TempDir, planner: bool) -> Router {
    router(Config {
        address: "127.0.0.1:0".parse().unwrap(),
        database: dir.path().join("db"),
        gateway_key: "a".repeat(64),
        planner,
    })
    .unwrap()
}

async fn post(router: &Router, path: &str, data: String, status: u16) -> Value {
    let request = Request::post(path)
        .header("x-board-gateway-key", "a".repeat(64))
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .body(Body::from(data))
        .unwrap();
    let response = router.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), status);
    let stream = path.starts_with("/mcp") && status == 200;
    if stream {
        assert_eq!(response.headers()["content-type"], "text/event-stream");
        assert_eq!(response.headers()["cache-control"], "no-cache,no-store");
    }
    let bytes = to_bytes(response.into_body(), 4_000_000).await.unwrap();
    if stream {
        let json = std::str::from_utf8(&bytes)
            .unwrap()
            .strip_prefix("event: message\ndata: ")
            .unwrap()
            .strip_suffix("\n\n")
            .unwrap();
        return serde_json::from_str(json).unwrap();
    }
    if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap()
    }
}
async fn call(app: &Router, group: &str, method: &str, params: Value) -> Value {
    let body = post(
        app,
        &format!("/mcp?group={group}"),
        json!({"jsonrpc":"2.0","id":7,"method":method,"params":params}).to_string(),
        200,
    )
    .await;
    assert_eq!(body["id"], 7);
    assert!(body["error"].is_null());
    body["result"].clone()
}

#[tokio::test]
async fn discovery_is_scoped_and_rechecks_grants_per_call() {
    let dir = tempfile::tempdir().unwrap();
    let app = application(&dir, true);
    let read = application(&dir, false);
    assert_eq!(
        call(
            &app,
            "",
            "initialize",
            json!({"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"board-tests","version":"1"}})
        )
        .await["protocolVersion"],
        "2025-11-25"
    );
    let malformed = json!({"jsonrpc":"2.0","id":7,"method":"initialize","params":{"protocolVersion":"2025-11-25"}});
    assert_eq!(
        post(&app, "/mcp", malformed.to_string(), 500).await,
        Value::Null
    );
    post(
        &app,
        "/mcp",
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}).to_string(),
        202,
    )
    .await;
    for (group, count) in [
        ("", 69),
        ("source", 11),
        ("product", 26),
        ("collaboration", 32),
        ("backlog", 11),
        ("planning", 4),
        ("delivery", 11),
        ("unknown", 0),
    ] {
        let list = call(&app, group, "tools/list", json!({})).await;
        let tools = list["tools"].as_array().unwrap();
        assert_eq!(tools.len(), count, "{group}");
        for t in tools {
            assert!(t["inputSchema"]["properties"].is_object());
        }
    }
    let hidden = call(&read, "product", "tools/list", json!({})).await;
    assert!(
        hidden["tools"]
            .as_array()
            .unwrap()
            .iter()
            .all(|t| t["annotations"]["readOnlyHint"] == true)
    );
    for (target, group) in [(&read, "product"), (&app, "planning")] {
        let r = call(
            target,
            group,
            "tools/call",
            json!({"name":"board_backlog_create","arguments":{}}),
        )
        .await;
        assert_eq!(r["isError"], true);
        assert_eq!(r["structuredContent"]["category"], "forbidden");
    }
    for invalid in [r#"{"id":7,"id":8}"#, r#"{"id":-0}"#, r#"{"x":1e2}"#] {
        assert_eq!(
            post(&app, "/mcp", invalid.into(), 400).await["error"]["code"],
            -32700
        );
    }
}

#[tokio::test]
async fn same_product_command_yields_one_receipt_across_mcp_and_http() {
    let dir = tempfile::tempdir().unwrap();
    let app = application(&dir, true);
    let product = Uuid::new_v4();
    let create = json!({"service_contract_version":"workflow-board/collaboration/2","schema_version":"2.0",
        "command":"project.create","project_ref":{"store_id":"local","namespace":"personal","project_id":product},
        "expected_revision":0,"operation_id":"new","payload":{"name":"核對"}});
    let reply = call(
        &app,
        "collaboration",
        "tools/call",
        json!({"name":"board_project_create","arguments":create}),
    )
    .await;
    assert_eq!(reply["isError"], false, "{reply}");
    assert_eq!(
        reply["structuredContent"],
        post(
            &app,
            "/api/local/collaboration/commands",
            create.to_string(),
            200
        )
        .await
    );
    let op = Uuid::new_v4();
    let data = json!({"itemId":Uuid::new_v4(),"title":"檢查","kind":"Epic"});
    let params = json!({"name":"board_backlog_create","arguments":{"project_id":product,"expected_revision":0,"operation_id":op,"data":data}});
    for (path, value) in [
        ("/arguments/data/itemId", json!(op.simple().to_string())),
        ("/arguments/operation_id", json!(op.braced().to_string())),
        ("/arguments/project_id", json!(product.urn().to_string())),
        ("/arguments/data", json!([op, "Epic", "檢查"])),
    ] {
        let mut bad = params.clone();
        *bad.pointer_mut(path).unwrap() = value;
        let r = call(&app, "product", "tools/call", bad).await;
        assert_eq!(r["isError"], true, "{r}");
        assert_eq!(r["structuredContent"]["error"], "invalid_json", "{r}");
    }
    let r = call(&app, "product", "tools/call", params).await;
    assert_eq!(r["isError"], false, "{r}");
    assert_eq!(
        r["structuredContent"],
        serde_json::from_str::<Value>(r["content"][0]["text"].as_str().unwrap()).unwrap()
    );
    let lookup=call(&application(&dir,false),"backlog","tools/call",json!({"name":"board_backlog_operation_get","arguments":{"project_id":product,"operation_id":op}})).await;
    assert_eq!(lookup, r);
}

#[tokio::test]
async fn argument_limits_use_wire_bytes_while_rpc_ids_accept_signed_integers() {
    let dir = tempfile::tempdir().unwrap();
    let app = application(&dir, true);
    let ping = |input: &str| {
        format!(
            r#"{{"jsonrpc":"2.0","method":"ping","id":9223372036854775807,"params":{{"argum\u0065nts":{input}}}}}"#
        )
    };
    let max = format!("{{{}}}", " ".repeat(299_998));
    let oversized = format!("{{{}}}", " ".repeat(299_999));
    assert_eq!(post(&app, "/mcp", ping(&max), 200).await["id"], i64::MAX);
    assert_eq!(
        post(&app, "/mcp", ping(&oversized), 413).await["error"]["code"],
        -32700
    );
    for invalid in [
        r#"{"a":1,"\u0061":2}"#,
        r#"{"a":1.0}"#,
        r#"{"a":1e2}"#,
        r#"{"a":-0}"#,
        r#"{"a":9007199254740992}"#,
    ] {
        assert_eq!(
            post(&app, "/mcp", ping(invalid), 400).await["error"]["code"],
            -32700
        );
    }
    let depth = |n| ping(&format!("{}0{}", "[".repeat(n), "]".repeat(n)));
    assert_eq!(post(&app, "/mcp", depth(62), 200).await["id"], i64::MAX);
    assert_eq!(
        post(&app, "/mcp", depth(63), 400).await["error"]["code"],
        -32700
    );
}

#[tokio::test]
async fn wrong_media_and_conflicting_origins_are_rejected_before_dispatch() {
    let dir = tempfile::tempdir().unwrap();
    let app = application(&dir, true);
    let request = || {
        Request::post("/mcp")
            .header("host", "127.0.0.1:32000")
            .header("content-type", "application/json")
            .header("x-board-gateway-key", "a".repeat(64))
    };
    let proxied = || {
        request()
            .header("accept", "*/*")
            .header("x-forwarded-proto", "http")
            .header("x-forwarded-host", "localhost:5180")
    };
    for (req, status) in [
        (request(), 406),
        (request().header("accept", "application/json"), 406),
        (
            request()
                .header("accept", "*/*")
                .header("origin", "http://127.0.0.1:32000"),
            200,
        ),
        (
            request()
                .header("accept", "*/*")
                .header("origin", "http://localhost:5180"),
            403,
        ),
        (proxied().header("origin", "http://localhost:5180"), 200),
        (
            proxied()
                .header("origin", "http://localhost:5180")
                .header("origin", "https://other.invalid"),
            403,
        ),
        (
            proxied()
                .header("origin", "http://localhost:5180")
                .header("x-forwarded-host", "localhost:15180"),
            403,
        ),
        (proxied().header("origin", "http://127.0.0.1:32000"), 403),
        (
            request()
                .header("accept", "*/*")
                .header("origin", "http://example.invalid")
                .header("x-forwarded-proto", "http")
                .header("x-forwarded-host", "example.invalid"),
            403,
        ),
    ] {
        let msg = Body::from(r#"{"jsonrpc":"2.0","id":"transport","method":"ping"}"#);
        let response = app.clone().oneshot(req.body(msg).unwrap()).await.unwrap();
        assert_eq!(response.status(), status);
    }
}
