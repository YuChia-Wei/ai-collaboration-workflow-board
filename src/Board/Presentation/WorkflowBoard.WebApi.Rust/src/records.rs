use crate::binding::{Guid, Parameters, Path};
use crate::{ApiResult, App, Failure, blocking, category_status};
use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, State},
    http::{HeaderMap, StatusCode, header},
    routing::{get, post},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use board_composition::{
    OpenError,
    work_records::{self, Access},
};
use board_wire::Fault;
use subtle::ConstantTimeEq;
use uuid::Uuid;
use work_records::{Record as Value, record};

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
    q: &Parameters,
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
        q.first("namespace").unwrap_or("demo")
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
    Value::parse(raw)
        .ok()
        .filter(Value::is_object)
        .ok_or_else(invalid)
}

async fn command(
    State(app): State<App>,
    Path((Guid(id), profile)): Path<(Guid, String)>,
    q: Parameters,
    headers: HeaderMap,
    raw: Bytes,
) -> Reply {
    let cmd = body(&raw, if profile == "human" { 300000 } else { 2097152 })?;
    let (_, role) = work_records::Command::authorization(&cmd).map_err(fail)?;
    let a = access(&app, id, &profile, &q, &headers, role)?;
    blocking(move || Ok(Json(app.board.record(&a, &cmd).map_err(fault)?))).await
}
async fn lookup(
    State(app): State<App>,
    Path((Guid(id), profile, op)): Path<(Guid, String, String)>,
    q: Parameters,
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
    Path((Guid(id), profile, w)): Path<(Guid, String, String)>,
    q: Parameters,
    headers: HeaderMap,
) -> Reply {
    let a = access(&app, id, &profile, &q, &headers, "read")?;
    blocking(move || Ok(Json(app.board.records(&a).context(&w).map_err(fault)?))).await
}
async fn document(
    State(app): State<App>,
    Path((Guid(id), profile, doc, rev)): Path<(Guid, String, String, String)>,
    q: Parameters,
    headers: HeaderMap,
) -> Reply {
    let rev = rev
        .trim()
        .parse()
        .map_err(|_| Failure::empty(StatusCode::NOT_FOUND))?;
    let w = q.required("workflow_id")?;
    let a = access(&app, id, &profile, &q, &headers, "read")?;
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
    Path((Guid(id), profile)): Path<(Guid, String)>,
    q: Parameters,
    headers: HeaderMap,
) -> Reply {
    let after = q.scalar("after")?.unwrap_or_default();
    let a = access(&app, id, &profile, &q, &headers, "read")?;
    blocking(move || {
        Ok(Json(Value::Array(
            app.board.records(&a).events(after).map_err(fault)?,
        )))
    })
    .await
}
async fn blob(
    State(app): State<App>,
    Path((Guid(id), profile, hash)): Path<(Guid, String, String)>,
    q: Parameters,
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
            record!({"hash":hash,"blob_base64":STANDARD.encode(data)}),
        ))
    })
    .await
}
async fn list(
    State(app): State<App>,
    Path((Guid(id), profile)): Path<(Guid, String)>,
    q: Parameters,
    headers: HeaderMap,
) -> Reply {
    let search = work_records::Search {
        offset: q.scalar("offset")?.unwrap_or_default(),
        limit: q.scalar("limit")?,
        query: q.value("q").unwrap_or_default(),
        status: q.value("status").unwrap_or_default(),
        external_link: q.value("external_link").unwrap_or_default(),
    };
    let a = access(&app, id, &profile, &q, &headers, "read")?;
    blocking(move || {
        let page = app.board.records(&a).search(&search).map_err(fault)?;
        Ok(Json(
            record!({"workflows":page.items,"total":page.total,"offset":page.offset}),
        ))
    })
    .await
}

async fn export(
    State(app): State<App>,
    Path((Guid(id), profile)): Path<(Guid, String)>,
    q: Parameters,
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
    Path((Guid(id), profile)): Path<(Guid, String)>,
    q: Parameters,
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
