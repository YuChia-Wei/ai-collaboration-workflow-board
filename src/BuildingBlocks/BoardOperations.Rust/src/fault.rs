use serde::Serialize;
use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq, Serialize, thiserror::Error)]
#[error("{error}")]
pub struct Fault {
    pub error: &'static str,
    pub category: &'static str,
    pub details: Value,
}
impl Fault {
    pub fn new(error: &'static str, category: &'static str) -> Self {
        Self {
            error,
            category,
            details: json!({}),
        }
    }
    pub fn with(mut self, details: Value) -> Self {
        self.details = details;
        self
    }
    pub fn invalid(error: &'static str) -> Self {
        Self::new(error, "invalid")
    }
    pub fn conflict(error: &'static str) -> Self {
        Self::new(error, "conflict")
    }
    pub fn forbidden(error: &'static str) -> Self {
        Self::new(error, "forbidden")
    }
    pub fn missing(error: &'static str) -> Self {
        Self::new(error, "not_found")
    }
    pub fn limit() -> Self {
        Self::new("limit_exceeded", "limit_exceeded")
    }
}
