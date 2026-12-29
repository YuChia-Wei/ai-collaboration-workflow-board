use crate::binding::Path;
use crate::{ApiResult, App, Failure, blocking, category_status};
use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Query, State},
    http::{HeaderMap, StatusCode, header},
    routing::{get, post},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use board_composition::{
    OpenError,
    work_records::{self, Access},
};
use board_wire::Fault;
use serde::Deserialize;
use serde_json::{Value, json};
use subtle::ConstantTimeEq;
use uuid::Uuid;

pub(super) fn routes() -> Router<App> {
    Router::new()
        .route(
            "/api/local/products/{id}/records/{profile}/workflows",
            get(list),
        )
        .route(
            "/api/local/products/{id}/records/{profile}/workflows/{workflow}/context",
            get(context),
        )
        .route(
            "/api/local/products/{id}/records/{profile}/documents/{doc}/{revision}",
            get(document),
        )
        .route(
            "/api/local/products/{id}/records/{profile}/operations/{operation}",
            get(lookup),
        )
        .route(
            "/api/local/products/{id}/records/{profile}/events",
            get(events),
        )
        .route(
            "/api/local/products/{id}/records/{profile}/blobs/{hash}",
            get(blob),
        )
        .route(
            "/api/local/products/{id}/records/{profile}/commands",
            post(command),
        )
        .route(
            "/api/local/products/{id}/records/{profile}/export",
            get(export),
        )
        .route(
            "/api/local/products/{id}/records/{profile}/preflight",
            post(transfer::<false>),
        )
        .route(
            "/api/local/products/{id}/records/{profile}/restore",
            post(transfer::<true>),
        )
        .layer(DefaultBodyLimit::max(30_000_000))
        .layer(axum::middleware::map_response(
            |mut response: axum::response::Response| async move {
                response.headers_mut().insert(
                    header::CACHE_CONTROL,
                    header::HeaderValue::from_static("no-store"),
                );
                response
            },
        ))
}
#[derive(Deserialize, Default)]
struct Options {
    namespace: Option<String>,
    q: Option<String>,
    status: Option<String>,
    external_link: Option<String>,
    offset: Option<i32>,
    limit: Option<i32>,
    after: Option<i64>,
    workflow_id: Option<String>,
}
type Reply = ApiResult<Json<Value>>;
fn fail(f: Fault) -> Failure {
    Failure::message(
        match f.category {
            "bad_request" => StatusCode::BAD_REQUEST,
            "internal" => StatusCode::INTERNAL_SERVER_ERROR,
            _ => category_status(f.category),
        },
        f.error,
    )
}
fn fault(error: OpenError) -> Failure {
    match error {
        OpenError::Refused(f) => fail(f),
        _ => Failure::from(error),
    }
}
fn missing() -> Failure {
    fail(Fault::missing("not_found"))
}
fn invalid() -> Failure {
    fail(Fault::invalid("invalid_request"))
}
fn access(
    app: &App,
    id: Uuid,
    profile: &str,
    q: &Options,
    headers: &HeaderMap,
    role: &str,
) -> ApiResult<Access> {
    let human = match profile {
        "human" => true,
        "local" => false,
        _ => return Err(missing()),
    };
    if human && !headers.contains_key("authorization") {
        let local = Access::personal(id);
        local.require(role).map_err(fail)?;
        return Ok(local);
    }
    let ns = if human {
        "personal"
    } else {
        q.namespace.as_deref().unwrap_or("demo")
    };
    if ns.trim().is_empty() {
        return Err(fail(Fault::invalid("invalid_namespace")));
    }
    let unauthenticated = || Failure::message(StatusCode::UNAUTHORIZED, "unauthenticated");
    let mut auth = headers.get_all("authorization").iter();
    let (scheme, token) = auth
        .next()
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.split_once(' '))
        .ok_or_else(unauthenticated)?;
    if auth.next().is_some() || !scheme.eq_ignore_ascii_case("Bearer") || token.is_empty() {
        return Err(unauthenticated());
    }
    let hash = work_records::hex(token);
    let mut found = false;
    for binding in &app.record_bindings.0 {
        let field = |k: &str| binding.get(k).map(String::as_str).unwrap_or_default();
        if !bool::from(
            hash.as_bytes()
                .ct_eq(field("tokensha256").to_ascii_lowercase().as_bytes()),
        ) {
            continue;
        }
        found = true;
        if field("namespace") != ns
            || field("productid").parse::<Uuid>() != Ok(id)
            || field("principal").trim().is_empty()
        {
            continue;
        }
        let roles: Vec<_> = binding
            .iter()
            .filter(|(k, _)| k.starts_with("roles__"))
            .map(|(_, v)| v.clone())
            .collect();
        if roles.iter().any(|r| r == role) {
            return Ok(Access {
                product: id,
                human,
                namespace: ns.into(),
                principal: field("principal").into(),
                roles,
            });
        }
    }
    if found {
        Err(fail(Fault::forbidden("forbidden")))
    } else {
        Err(unauthenticated())
    }
}
fn body(raw: &[u8], max: usize) -> ApiResult<Value> {
    if raw.len() > max {
        return Err(Failure::message(
            StatusCode::PAYLOAD_TOO_LARGE,
            "request_too_large",
        ));
    }
    board_wire::parse_record(raw)
        .ok()
        .filter(Value::is_object)
        .ok_or_else(invalid)
}

async fn command(
    State(app): State<App>,
    Path((id, profile)): Path<(Uuid, String)>,
    Query(q): Query<Options>,
    headers: HeaderMap,
    raw: Bytes,
) -> Reply {
    let cmd = body(&raw, if profile == "human" { 300000 } else { 2097152 })?;
    let role = if cmd["type"] == "approve" {
        "approve"
    } else {
        "write"
    };
    let a = access(&app, id, &profile, &q, &headers, role)?;
    blocking(move || Ok(Json(app.board.record(&a, &cmd).map_err(fault)?))).await
}
async fn lookup(
    State(app): State<App>,
    Path((id, profile, op)): Path<(Uuid, String, String)>,
    Query(q): Query<Options>,
    headers: HeaderMap,
) -> Reply {
    let a = access(&app, id, &profile, &q, &headers, "read")?;
    blocking(move || {
        Ok(Json(
            app.board
                .records(&a)
                .receipt(&op)
                .map_err(fault)?
                .ok_or_else(missing)?,
        ))
    })
    .await
}
async fn context(
    State(app): State<App>,
    Path((id, profile, w)): Path<(Uuid, String, String)>,
    Query(q): Query<Options>,
    headers: HeaderMap,
) -> Reply {
    let a = access(&app, id, &profile, &q, &headers, "read")?;
    blocking(move || Ok(Json(app.board.records(&a).context(&w).map_err(fault)?))).await
}
async fn document(
    State(app): State<App>,
    Path((id, profile, doc, rev)): Path<(Uuid, String, String, i32)>,
    Query(q): Query<Options>,
    headers: HeaderMap,
) -> Reply {
    let a = access(&app, id, &profile, &q, &headers, "read")?;
    let w = q.workflow_id.ok_or_else(Failure::invalid)?;
    blocking(move || {
        Ok(Json(
            app.board
                .records(&a)
                .document(&w, &doc, rev)
                .map_err(fault)?,
        ))
    })
    .await
}
async fn events(
    State(app): State<App>,
    Path((id, profile)): Path<(Uuid, String)>,
    Query(q): Query<Options>,
    headers: HeaderMap,
) -> Reply {
    let a = access(&app, id, &profile, &q, &headers, "read")?;
    blocking(move || {
        Ok(Json(Value::Array(
            app.board
                .records(&a)
                .events(q.after.unwrap_or_default())
                .map_err(fault)?,
        )))
    })
    .await
}
async fn blob(
    State(app): State<App>,
    Path((id, profile, hash)): Path<(Uuid, String, String)>,
    Query(q): Query<Options>,
    headers: HeaderMap,
) -> Reply {
    let a = access(&app, id, &profile, &q, &headers, "read")?;
    blocking(move || {
        let data = app
            .board
            .records(&a)
            .blob(&hash)
            .map_err(fault)?
            .ok_or_else(missing)?;
        Ok(Json(
            json!({"hash":hash,"blob_base64":STANDARD.encode(data)}),
        ))
    })
    .await
}
async fn list(
    State(app): State<App>,
    Path((id, profile)): Path<(Uuid, String)>,
    Query(q): Query<Options>,
    headers: HeaderMap,
) -> Reply {
    let a = access(&app, id, &profile, &q, &headers, "read")?;
    let offset = q.offset.unwrap_or_default();
    let limit = q.limit.unwrap_or(if a.human { 30 } else { i32::MAX });
    if offset < 0 || limit < 1 || q.limit.is_some() && limit > 100 {
        return Err(fail(Fault::invalid("invalid_page")));
    }
    blocking(move || {
        let text = q.q.unwrap_or_default().to_lowercase();
        let status = q.status.unwrap_or_default();
        let link = q.external_link.unwrap_or_default();
        let filtered: Vec<_> = app
            .board
            .records(&a)
            .list()
            .map_err(fault)?
            .into_iter()
            .filter(|w| {
                (text.is_empty()
                    || ["title", "id"].iter().any(|k| {
                        w[k].as_str()
                            .is_some_and(|s| s.to_lowercase().contains(&text))
                    }))
                    && (status.is_empty() || w["status"] == status)
                    && (link.is_empty()
                        || w["external_links"]
                            .as_array()
                            .or_else(|| w["work_items"].as_array())
                            .is_some_and(|items| {
                                items.iter().any(|i| i == &link || i["url"] == link)
                            }))
            })
            .collect();
        let total = filtered.len();
        let page: Vec<_> = filtered
            .into_iter()
            .skip(offset as usize)
            .take(limit as usize)
            .map(|w| {
                if a.human {
                    work_records::summary(&w)
                } else {
                    w
                }
            })
            .collect();
        Ok(Json(
            json!({"workflows":page,"total":total,"offset":offset}),
        ))
    })
    .await
}

async fn export(
    State(app): State<App>,
    Path((id, profile)): Path<(Uuid, String)>,
    Query(q): Query<Options>,
    headers: HeaderMap,
) -> Reply {
    if profile != "local" {
        return Err(missing());
    }
    let a = access(&app, id, &profile, &q, &headers, "export")?;
    blocking(move || Ok(Json(app.board.export_records(&a).map_err(fault)?))).await
}
async fn transfer<const RESTORE: bool>(
    State(app): State<App>,
    Path((id, profile)): Path<(Uuid, String)>,
    Query(q): Query<Options>,
    headers: HeaderMap,
    raw: Bytes,
) -> Reply {
    if profile != "local" {
        return Err(missing());
    }
    let a = access(
        &app,
        id,
        &profile,
        &q,
        &headers,
        if RESTORE { "write" } else { "read" },
    )?;
    blocking(move || {
        let data = body(&raw, 30_000_000)?;
        let manifest = if RESTORE { &data } else { &data["manifest"] };
        if manifest["namespace"] != a.namespace {
            return Err(fail(Fault::invalid("namespace_mismatch")));
        }
        Ok(Json(if RESTORE {
            app.board
                .restore_records(&a, &data["package"])
                .map_err(fault)?
        } else {
            work_records::portable::preflight(&data).map_err(fail)?
        }))
    })
    .await
}
