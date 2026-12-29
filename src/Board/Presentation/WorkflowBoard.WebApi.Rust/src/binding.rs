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
use std::borrow::Cow;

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

/// Bind only the parameters declared by the endpoint. A filter may be repeated
/// (the Web contract joins strings with commas), while numbers and GUIDs must
/// have exactly one value. Missing and empty are distinct.
pub(super) struct Parameters(Vec<(String, String)>);

impl FromRequestParts<App> for Parameters {
    type Rejection = StatusCode;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self, StatusCode> {
        axum::extract::Query::from_request_parts(parts, app)
            .await
            .map(|params| Self(params.0))
            .map_err(|_| StatusCode::BAD_REQUEST)
    }
}

impl Parameters {
    pub fn first(&self, key: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.as_str())
    }

    pub fn value(&self, key: &str) -> Option<String> {
        let mut values = self
            .0
            .iter()
            .filter(|(name, _)| name.eq_ignore_ascii_case(key))
            .map(|(_, v)| v);
        let mut joined = values.next()?.clone();
        for value in values {
            joined.push(',');
            joined.push_str(value);
        }
        Some(joined)
    }

    pub fn required(&self, key: &str) -> Result<String, Failure> {
        self.value(key)
            .ok_or_else(|| Failure::empty(StatusCode::BAD_REQUEST))
    }

    pub fn scalar<T: std::str::FromStr>(&self, key: &str) -> Result<Option<T>, Failure> {
        self.value(key)
            .map(|value| {
                value
                    .trim()
                    .parse()
                    .map_err(|_| Failure::empty(StatusCode::BAD_REQUEST))
            })
            .transpose()
    }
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
        let text = self.0.get();
        if !text.starts_with('{') {
            return Err(serde::de::Error::custom("expected a JSON object"));
        }
        serde_json::from_slice(&integer_tokens(text))
    }

    pub fn fields(&self) -> serde_json::Result<serde_json::Value> {
        let board_wire::Strict(value) = self.decode::<board_wire::Strict<false>>()?;
        Ok(value)
    }
}

// Json<RawValue> has already validated the syntax. Web integer fields admit the
// JSON token -0, which serde_json would deserialize as a float. Leave strings,
// decimals and exponents untouched, including exponent signs in 1e-0.
fn integer_tokens(text: &str) -> Cow<'_, [u8]> {
    let bytes = text.as_bytes();
    let mut output = Cow::Borrowed(bytes);
    if !text.contains("-0") {
        return output;
    }
    let mut quoted = false;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => quoted = !quoted,
            b'\\' if quoted => i += 1,
            b'-' if !quoted
                && i > 0
                && bytes[i + 1..].starts_with(b"0")
                && !matches!(bytes[i - 1], b'e' | b'E')
                && bytes.get(i + 2).is_some_and(|b| {
                    matches!(b, b',' | b']' | b'}') || b.is_ascii_whitespace()
                }) =>
            {
                output.to_mut()[i] = b' ';
            }
            _ => {}
        }
        i += 1;
    }
    output
}

/// The planning and delivery commands use named JSON records. Serde also accepts
/// positional tuples for structs, relaxed UUID/date spellings and extra keys in
/// flattened enums. Only compare supplied fields so optional defaults stay optional.
pub(super) fn typed_command<T>(input: &serde_json::Value) -> serde_json::Result<T>
where
    T: DeserializeOwned + serde::Serialize,
{
    let command = T::deserialize(input)?;
    if !matches_fields(input, &serde_json::to_value(&command)?) {
        return Err(serde::de::Error::custom("invalid command fields"));
    }
    Ok(command)
}

fn matches_fields(input: &serde_json::Value, output: &serde_json::Value) -> bool {
    use serde_json::Value::{Array, Object, String};
    match (input, output) {
        (Object(fields), Object(record)) => fields.iter().all(|(key, value)| {
            // DateOnly spans 0001-01-01 through 9999-12-31. Chrono also represents year zero.
            if key == "startDate"
                && !value
                    .as_str()
                    .is_some_and(|s| s.len() == 10 && !s.starts_with("0000"))
            {
                return false;
            }
            record.get(key).is_some_and(|v| matches_fields(value, v))
        }),
        (Array(a), Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| matches_fields(a, b))
        }
        (String(a), String(b)) => a.eq_ignore_ascii_case(b), // uppercase UUIDs are valid
        _ => input == output,
    }
}

#[cfg(test)]
mod tests {
    use super::integer_tokens;

    #[test]
    fn web_integer_conversion_preserves_strings_and_fractional_tokens() {
        let raw =
            br#"{"a":-0,"b":[-0 ,-0.0,-0e1,0E-0,1.2e-0,10e-0,-0],"-0":"\"-0, \\[-0]","c":-0}"#;
        let expected =
            br#"{"a": 0,"b":[ 0 ,-0.0,-0e1,0E-0,1.2e-0,10e-0, 0],"-0":"\"-0, \\[-0]","c": 0}"#;
        assert_eq!(
            &*integer_tokens(std::str::from_utf8(raw).unwrap()),
            expected
        );
    }
}
