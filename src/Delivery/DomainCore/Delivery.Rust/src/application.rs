use crate::{Delivery, Environment, Items, Policy};
use board_operations::{Operation, Receipt};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "command", content = "payload", deny_unknown_fields)]
pub enum Change {
    #[serde(rename = "delivery.environment")]
    Environment(Environment),
    #[serde(rename = "delivery.policy")]
    Policy(Policy),
    #[serde(rename = "delivery.applicability")]
    Applicability { item_id: Uuid, deployable: bool },
    #[serde(rename = "delivery.draft")]
    Draft {
        handoff_id: String,
        artifact: String,
        recipient: String,
        scope: Vec<Option<Selection>>,
    },
    #[serde(rename = "delivery.record")]
    Record {
        handoff_id: String,
        artifact: String,
        recipient: String,
        evidence_kind: String,
        evidence: String,
        occurred_at: String,
    },
    #[serde(rename = "delivery.attempt")]
    Attempt(Attempt),
    #[serde(rename = "delivery.observe")]
    Observe(Observe),
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    pub item_id: Uuid,
    pub outcome: String,
    pub included: bool,
    #[serde(default = "partial")]
    pub coverage: String,
}
fn partial() -> String {
    "partial".into()
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Attempt {
    pub attempt_id: String,
    pub environment_id: String,
    pub artifact: String,
    pub mode: String,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    pub previous_id: Option<String>,
    pub result: String,
    pub evidence: String,
    pub occurred_at: String,
    pub scope: Vec<Option<Selection>>,
    pub handoff_id: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Observe {
    pub observation_id: String,
    pub environment_id: String,
    pub artifact: String,
    pub evidence: String,
    pub occurred_at: String,
}

pub fn decide(
    op: &Operation<Change>,
    mut current: Delivery,
    items: &Items,
    now: &str,
) -> (Receipt, Option<Delivery>) {
    op.decide(current.revision, || {
        current.apply(&op.change, items, now)?;
        current.revision += 1;
        Ok(current)
    })
}
