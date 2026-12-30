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

const STALE: &str = "revision_conflict";
const LIMIT: &str = "revision_limit";

impl Receipt {
    /// Compare only the persisted request and decision. A newer observation
    /// or delivery must never invalidate a valid historical receipt.
    pub fn matches<C>(&self, op: &Operation<C>) -> bool {
        let expected = op.expected_revision;
        if self.product_id != op.product_id
            || self.operation_id != op.operation_id
            || op.operation_id.is_nil()
            || expected < 0
            || self.revision < 0
        {
            return false;
        }
        if self.accepted {
            return expected.checked_add(1) == Some(self.revision)
                && self.status == 200
                && self.error.is_none();
        }
        let Some(error) = self.error.as_deref() else {
            return false;
        };
        if expected != self.revision {
            return self.status == 409 && error == STALE;
        }
        if expected == i32::MAX {
            return self.status == 400 && error == LIMIT;
        }
        matches!(self.status, 400 | 404 | 409)
            && !error.trim().is_empty()
            && !matches!(error, STALE | LIMIT)
    }
}

impl<C> Operation<C> {
    pub fn decide<S>(
        &self,
        revision: i32,
        apply: impl FnOnce() -> Decision<S>,
    ) -> (Receipt, Option<S>) {
        let result = if self.expected_revision != revision {
            Err(Rejection::Conflict(STALE))
        } else if revision == i32::MAX {
            Err(Rejection::Invalid(LIMIT))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_decision_must_match_its_own_revision_and_status() {
        let mut op = Operation {
            product_id: Uuid::from_u128(1),
            operation_id: Uuid::from_u128(2),
            actor: "local-owner".into(),
            expected_revision: 1,
            change: (),
        };
        for result in [
            Ok(()),
            Err(Rejection::Missing("gone")),
            Err(Rejection::Invalid("empty")),
            Err(Rejection::Conflict("locked")),
        ] {
            let (receipt, _) = op.decide(1, || result);
            assert!(receipt.matches(&op));
            assert!(
                !Receipt {
                    revision: 100,
                    ..receipt.clone()
                }
                .matches(&op)
            );
            assert!(
                !Receipt {
                    accepted: !receipt.accepted,
                    ..receipt.clone()
                }
                .matches(&op)
            );
        }
        let (stale, _) = op.decide(2, || Ok(()));
        assert!(stale.matches(&op));
        assert!(
            !Receipt {
                revision: 1,
                ..stale.clone()
            }
            .matches(&op)
        );
        op.expected_revision = i32::MAX;
        let (last, _) = op.decide(i32::MAX, || Ok(()));
        assert!(last.matches(&op));
        assert!(
            !Receipt {
                accepted: true,
                status: 200,
                error: None,
                ..last
            }
            .matches(&op)
        );
    }
}
