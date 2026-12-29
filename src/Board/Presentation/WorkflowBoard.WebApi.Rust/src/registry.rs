use crate::{
    ApiResult, App, Failure,
    binding::{Path, Payload},
    blocking,
};
use axum::{
    Json, Router,
    extract::{Query, State},
    http::StatusCode,
    routing::{get, put},
};
use board_composition::product_registry::{
    Action, Change, Page, Product, Receipt, Rejection, Request,
};
use serde_json::Value;
use uuid::Uuid;

pub(super) fn routes() -> Router<App> {
    Router::new()
        .route("/", get(list))
        .route("/{id}", get(product).put(create))
        .route("/{id}/name", put(rename))
        .route("/{id}/operations/{operation}", get(receipt))
}

pub(super) async fn list(
    State(app): State<App>,
    Query(fields): Query<Vec<(String, String)>>,
) -> ApiResult<Json<Page>> {
    let invalid = || Failure::empty(StatusCode::BAD_REQUEST);
    let (mut limit, mut cursor) = (None, None);
    for (name, value) in fields {
        if name.eq_ignore_ascii_case("limit") {
            if limit.is_some() {
                return Err(invalid());
            }
            let number = value.trim().parse::<i32>().map_err(|_| invalid())?;
            limit = Some(u32::try_from(number).unwrap_or(0));
        } else if name.eq_ignore_ascii_case("cursor") {
            if cursor.is_some() {
                return Err(invalid());
            }
            cursor = Some(value.trim().parse::<Uuid>().map_err(|_| invalid())?);
        }
    }
    blocking(move || {
        Ok(Json(
            app.board.registry().list(limit.unwrap_or(50), cursor)?,
        ))
    })
    .await
}

// The registry has the Web JSON binding conventions. Other domains use strict payloads.
fn registration(body: &Payload) -> Option<Request> {
    let Value::Object(values) = body.decode().ok()? else {
        return None;
    };
    let field = |key: &str| {
        values
            .iter()
            .rev()
            .find_map(|(k, value)| k.eq_ignore_ascii_case(key).then_some(value))
    };
    let id = field("operationId")?.as_str()?;
    if id.len() != 36 {
        return None;
    }
    let expected_revision = match field("expectedRevision")? {
        Value::String(number) => number.parse::<i32>().ok()?,
        v => i32::try_from(v.as_i64()?).ok()?,
    };
    let name = match field("name")? {
        Value::Null => String::new(),
        v => v.as_str()?.to_owned(),
    };
    Some(Request {
        operation_id: id.parse().ok()?,
        expected_revision,
        name,
    })
}

async fn product(State(app): State<App>, Path(id): Path<Uuid>) -> ApiResult<Json<Product>> {
    blocking(move || Ok(Json(app.board.registry().get(id)?))).await
}

async fn receipt(
    State(app): State<App>,
    Path((id, op)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Receipt>> {
    blocking(move || {
        app.board
            .registry()
            .receipt(id, op)?
            .map(Json)
            .ok_or_else(|| Failure::message(StatusCode::NOT_FOUND, "operation_unknown"))
    })
    .await
}

type Output = ApiResult<(StatusCode, Json<Receipt>)>;

async fn create(State(app): State<App>, Path(id): Path<Uuid>, body: Payload) -> Output {
    change(app, id, Action::Create, body).await
}
async fn rename(State(app): State<App>, Path(id): Path<Uuid>, body: Payload) -> Output {
    change(app, id, Action::Rename, body).await
}

async fn change(app: App, product_id: Uuid, action: Action, body: Payload) -> Output {
    let request = registration(&body).ok_or_else(|| Failure::empty(StatusCode::BAD_REQUEST))?;
    blocking(move || {
        let receipt = app.board.registry().change(&Change {
            product_id,
            action,
            request,
        })?;
        let status = match receipt.error {
            None => StatusCode::OK,
            Some(Rejection::ProductNotFound) => StatusCode::NOT_FOUND,
            Some(_) => StatusCode::CONFLICT,
        };
        Ok((status, Json(receipt)))
    })
    .await
}
