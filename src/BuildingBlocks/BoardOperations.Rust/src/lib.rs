//! Small value types for the product-scoped snake_case operation contracts.
mod fault;
use chrono::{DateTime, Datelike, SecondsFormat};
pub use fault::Fault;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Operation<C> {
    pub product_id: Uuid,
    pub operation_id: Uuid,
    pub actor: String,
    pub expected_revision: i32,
    pub change: C,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Receipt {
    pub product_id: Uuid,
    pub operation_id: Uuid,
    pub revision: i32,
    pub accepted: bool,
    pub status: u16,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Rejection {
    Invalid(&'static str),
    Conflict(&'static str),
    Missing(&'static str),
}
pub type Decision<T> = Result<T, Rejection>;

impl<C> Operation<C> {
    pub fn decide<S>(
        &self,
        revision: i32,
        apply: impl FnOnce() -> Decision<S>,
    ) -> (Receipt, Option<S>) {
        let result = if self.expected_revision != revision {
            Err(Rejection::Conflict("revision_conflict"))
        } else if revision == i32::MAX {
            Err(Rejection::Invalid("revision_limit"))
        } else {
            apply()
        };
        let (status, error) = match &result {
            Ok(_) => (200, None),
            Err(Rejection::Invalid(msg)) => (400, Some((*msg).into())),
            Err(Rejection::Conflict(msg)) => (409, Some((*msg).into())),
            Err(Rejection::Missing(msg)) => (404, Some((*msg).into())),
        };
        (
            Receipt {
                product_id: self.product_id,
                operation_id: self.operation_id,
                revision: revision + i32::from(result.is_ok()),
                accepted: result.is_ok(),
                status,
                error,
            },
            result.ok(),
        )
    }
}

pub fn timestamp(value: &str) -> bool {
    value.len() == 24
        && DateTime::parse_from_rfc3339(value).is_ok_and(|t| {
            t.year() > 0
                && t.timestamp_subsec_nanos() < 1_000_000_000
                && t.to_rfc3339_opts(SecondsFormat::Millis, true) == value
        })
}
pub fn text(value: &str, max: usize) -> bool {
    !value.trim().is_empty() && value.encode_utf16().count() <= max
}
