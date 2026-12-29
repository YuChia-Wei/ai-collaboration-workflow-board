//! Transport rules for the typed local routes. The versioned command and MCP
//! protocols keep their own bounded, canonical parsers and error envelopes.
use crate::{App, Failure};
use axum::{
    Json,
    body::HttpBody,
    extract::{FromRequest, FromRequestParts, Request},
    http::{StatusCode, header, request::Parts},
    middleware::Next,
    response::Response,
};
use serde::de::DeserializeOwned;
use serde_json::value::RawValue;

pub(super) async fn normalize(mut request: Request, next: Next) -> Response {
    // Normalize before routing so writes never require a redirect or another body.
    let uri = request.uri();
    if let Some(path) = uri.path().strip_suffix('/').filter(|path| !path.is_empty()) {
        let mut parts = uri.clone().into_parts();
        let mut target = path.to_owned();
        if let Some(query) = uri.query() {
            target.push('?');
            target.push_str(query);
        }
        if let Ok(target) = target.parse() {
            parts.path_and_query = Some(target);
            if let Ok(trimmed) = axum::http::Uri::from_parts(parts) {
                *request.uri_mut() = trimmed;
            }
        }
    }
    let mut response = next.run(request).await;
    if let Some(content) = response.headers_mut().get_mut(header::CONTENT_TYPE)
        && content == "application/json"
    {
        *content = header::HeaderValue::from_static("application/json; charset=utf-8");
    }
    response
}

/// Typed URL segments are route constraints. An invalid identifier matches no resource.
pub(super) struct Path<T>(pub T);

impl<T: DeserializeOwned + Send> FromRequestParts<App> for Path<T> {
    type Rejection = StatusCode;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self, StatusCode> {
        axum::extract::Path::<T>::from_request_parts(parts, app)
            .await
            .map(|path| Self(path.0))
            .map_err(|_| StatusCode::NOT_FOUND)
    }
}

/// Distinguish a missing/ill-formed HTTP body from an invalid command object.
/// Preserve duplicate fields for the strict deserializers used by typed operations.
pub(super) struct Payload(Box<RawValue>);

impl FromRequest<App> for Payload {
    type Rejection = Failure;

    async fn from_request(request: Request, app: &App) -> Result<Self, Failure> {
        if request.body().size_hint().exact() == Some(0) {
            return Err(Failure::empty(StatusCode::BAD_REQUEST));
        }
        Json::<Box<RawValue>>::from_request(request, app)
            .await
            .map(|body| Self(body.0))
            .map_err(|error| Failure::empty(error.status()))
    }
}

impl Payload {
    pub fn decode<T: DeserializeOwned>(&self) -> serde_json::Result<T> {
        serde_json::from_str(self.0.get())
    }
}
