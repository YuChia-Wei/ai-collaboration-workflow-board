//! Validate a stored command decision without re-running it against today's
//! workflow. A rejection has no event. A project command uses the registry
//! revision and never participates in the workflow event sequence.
use super::{SCHEMA, project_id};
use board_wire::Schema;
use serde_json::Value;
use std::sync::LazyLock;
use uuid::Uuid;

static RECEIPT: LazyLock<Schema> = LazyLock::new(|| Schema::definition(SCHEMA, "receipt"));
static PROJECT: LazyLock<Schema> = LazyLock::new(|| Schema::definition(SCHEMA, "project_receipt"));
static EVENT: LazyLock<Schema> = LazyLock::new(|| Schema::definition(SCHEMA, "event"));

fn next(before: &Value, after: &Value) -> bool {
    before
        .as_u64()
        .and_then(|n| n.checked_add(1))
        .is_some_and(|n| *after == n)
}

pub fn consistent_decision(
    product: Uuid,
    operation: &str,
    receipt: &Value,
    event: Option<&Value>,
) -> bool {
    if receipt["operation_id"] != operation {
        return false;
    }
    let accepted = receipt["accepted"] == true;
    if let Some(project) = receipt.get("project_ref") {
        return event.is_none()
            && PROJECT.valid(receipt)
            && project_id(project) == Ok(product)
            && accepted == receipt["error"].is_null()
            && (!accepted || next(&receipt["expected_revision"], &receipt["revision"]));
    }
    if !RECEIPT.valid(receipt) || project_id(&receipt["workflow_ref"]) != Ok(product) {
        return false;
    }
    if !accepted {
        return event.is_none();
    }
    let Some(event) = event else { return false };
    EVENT.valid(event)
        && next(&receipt["before_revision"], &receipt["revision"])
        && receipt["accepted_at"] == event["occurred_at"]
        && [
            "workflow_ref",
            "operation_id",
            "revision",
            "actor",
            "effects",
        ]
        .iter()
        .all(|&key| receipt[key] == event[key])
}
