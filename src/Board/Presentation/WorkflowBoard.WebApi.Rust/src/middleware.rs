use crate::{ApiResult, App, Failure};
use axum::{
    Extension, Json,
    body::{HttpBody, to_bytes},
    extract::{MatchedPath, OriginalUri, Request, State},
    http::{HeaderMap, Method, StatusCode},
    middleware::Next,
    response::Response,
};
use board_composition::collaboration::{Access, RIGHTS};
use board_wire::{Fault, digest, identifier};
use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    time::Duration,
};
use subtle::ConstantTimeEq;

type Binding = BTreeMap<String, String>;
#[derive(Default)]
pub(super) struct Bindings(pub(super) Vec<Binding>);
impl Bindings {
    pub fn records() -> Self {
        Self::environment("board__workrecordbindings__")
    }
    pub fn read() -> Self {
        Self::environment("board__collaboration__bindings__")
    }
    fn environment(prefix: &str) -> Self {
        Self::collect(
            prefix,
            std::env::vars_os()
                .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?))),
        )
    }
    #[cfg(test)]
    fn from_pairs(pairs: impl Iterator<Item = (String, String)>) -> Self {
        Self::collect("board__collaboration__bindings__", pairs)
    }
    fn collect(prefix: &str, pairs: impl Iterator<Item = (String, String)>) -> Self {
        let mut all = BTreeMap::<String, Binding>::new();
        for (key, value) in pairs {
            let key = key.to_ascii_lowercase();
            if let Some((id, field)) = key
                .strip_prefix(prefix)
                .and_then(|key| key.split_once("__"))
            {
                all.entry(id.to_string())
                    .or_default()
                    .insert(field.into(), value);
            }
        }
        Self(all.into_values().collect())
    }
    fn resolve(&self, headers: &HeaderMap, planner: bool) -> Result<Access, Fault> {
        let fail = || Fault::new("signin_required", "unauthenticated");
        let mut values = headers.get_all("authorization").iter();
        let Some(header) = values.next() else {
            return Ok(Access::local(planner));
        };
        let (scheme, token) = header
            .to_str()
            .ok()
            .and_then(|s| s.trim().split_once(' '))
            .ok_or_else(fail)?;
        let token = token.trim();
        if values.next().is_some()
            || !scheme.eq_ignore_ascii_case("Bearer")
            || token.is_empty()
            || token.chars().any(char::is_whitespace)
        {
            return Err(fail());
        }
        let input = digest(token);
        let mut matching = self.0.iter().filter(|binding| {
            binding.get("tokensha256").is_some_and(|hex| {
                bool::from(
                    hex.to_ascii_lowercase()
                        .as_bytes()
                        .ct_eq(&input.as_bytes()[7..]),
                )
            })
        });
        let binding = matching.next().ok_or_else(fail)?;
        if matching.next().is_some()
            || binding
                .get("enabled")
                .is_some_and(|v| !v.eq_ignore_ascii_case("true"))
            || binding.get("expiresat").is_some_and(|v| {
                DateTime::parse_from_rfc3339(v).map_or(true, |end| end <= Utc::now())
            })
        {
            return Err(fail());
        }
        let field = |key: &str| binding.get(key).map(String::as_str).unwrap_or_default();
        let (subject, grant, kind) = (field("subjectid"), field("bindingid"), field("kind"));
        let mut rights: BTreeSet<_> = binding
            .iter()
            .filter(|(k, _)| k.starts_with("capabilities__"))
            .map(|(_, v)| v.clone())
            .collect();
        if !identifier(subject)
            || !identifier(grant)
            || !matches!(kind, "agent" | "human")
            || !rights.contains("read")
            || rights.iter().any(|r| !RIGHTS.contains(&r.as_str()))
        {
            return Err(Fault::forbidden("forbidden"));
        }
        if !planner {
            rights.retain(|r| r == "read")
        }
        Ok(Access {
            owner: "local-owner".into(),
            actor: json!({"subject_id":subject,"kind":kind,"binding_id":grant}),
            rights,
        })
    }
}

// On Windows an early close with unread request bytes can reset the connection
// and turn a 401/403 into a YARP 502. Only discard small, bounded requests from
// the authenticated Gateway. Never decode the rejected payload or run a handler.
async fn discard_denied_body(request: Request) {
    const LIMIT: usize = 64 * 1024;
    let Some(size) = request.body().size_hint().exact() else {
        return;
    };
    if size == 0 || size > LIMIT as u64 || request.headers().contains_key("expect") {
        return;
    }
    let _ = tokio::time::timeout(
        Duration::from_millis(250),
        to_bytes(request.into_body(), LIMIT),
    )
    .await;
}

pub(super) async fn authorize(
    State(app): State<App>,
    mut request: Request,
    next: Next,
) -> ApiResult<Response> {
    let mut keys = request.headers().get_all("x-board-gateway-key").iter();
    if !keys
        .next()
        .is_some_and(|v| bool::from(app.key.as_bytes().ct_eq(v.as_bytes())))
        || keys.next().is_some()
    {
        return Ok(Response::builder()
            .status(403)
            .body(axum::body::Body::empty())
            .unwrap());
    }
    request.headers_mut().remove("x-board-gateway-key");
    let path = request.uri().path();
    let records = request
        .extensions()
        .get::<MatchedPath>()
        .is_some_and(|p| p.as_str().contains("/records/{profile}/"));
    let access = if records {
        Access::local(app.planner)
    } else {
        match app.bindings.resolve(request.headers(), app.planner) {
            Ok(access) => access,
            Err(error) => {
                discard_denied_body(request).await;
                return Err(error.into());
            }
        }
    };
    // Endpoint routing ignores a final slash. The reference permission check
    // compares the original path, including that slash, for POST exceptions.
    let exact = !request
        .extensions()
        .get::<OriginalUri>()
        .is_some_and(|uri| uri.path().ends_with('/'));
    let read = matches!(*request.method(), Method::GET | Method::HEAD)
        || *request.method() == Method::POST
            && exact
            && (matches!(
                path,
                "/api/local/collaboration/queries" | "/api/local/source-replica/queries"
            ) || records && path.ends_with("/preflight"));
    if path != "/mcp"
        && (!access.can("read")
            || (!read
                && (!app.planner
                    || (!exact || path != "/api/local/collaboration/commands")
                        && !access.can("plan"))))
    {
        discard_denied_body(request).await;
        return Err(Failure(
            StatusCode::FORBIDDEN,
            json!({"error":"plan_required","category":"forbidden","details":{}}),
        ));
    }
    if request.method() == Method::HEAD && request.extensions().get::<MatchedPath>().is_some() {
        return Err(Failure::empty(StatusCode::METHOD_NOT_ALLOWED));
    }
    request.extensions_mut().insert(access);
    Ok(next.run(request).await)
}

pub(super) async fn access(Extension(access): Extension<Access>) -> Json<Value> {
    Json(
        json!({"canPlan":access.can("plan"),"actor":access.subject(),"owner":access.owner,"actorRef":access.actor}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grants_are_unique_bounded_and_expiring() {
        let grant = |id: &str| {
            [
                ("TokenSha256", digest("test")[7..].to_owned()),
                ("SubjectId", "reader".into()),
                ("BindingId", "r".into()),
                ("Kind", "human".into()),
                ("Capabilities__0", "read".into()),
                ("Capabilities__1", "plan".into()),
            ]
            .map(|(k, v)| (format!("Board__Collaboration__Bindings__{id}__{k}"), v))
        };
        let mut h = HeaderMap::new();
        h.insert("authorization", "Bearer test".parse().unwrap());
        let rights = Bindings::from_pairs(grant("a").into_iter());
        assert!(rights.resolve(&h, true).unwrap().can("plan"));
        assert!(!rights.resolve(&h, false).unwrap().can("plan"));
        let expired = Bindings::from_pairs(grant("a").into_iter().chain([(
            "Board__Collaboration__Bindings__a__ExpiresAt".into(),
            "2020-01-01T00:00:00Z".into(),
        )]));
        assert!(expired.resolve(&h, true).is_err());
        let duplicate = Bindings::from_pairs(grant("a").into_iter().chain(grant("b")));
        assert!(duplicate.resolve(&h, true).is_err());
        h.append("authorization", "Bearer test".parse().unwrap());
        assert!(rights.resolve(&h, true).is_err());
    }
}
