//! The home screen needs attention and a link count. It does not need
//! historical links, evidence, document heads, or the contents of prior handoffs.
use crate::domain::attention;
use serde::{Deserialize, Serialize, de::IgnoredAny};
use serde_json::Value;

pub const SOURCE: &str = "collaboration/2";

/// Ordinary, unlinked collaboration work omits `pbis`. For linked work,
/// IgnoredAny validates the array syntax and counts elements without owning them.
#[derive(Deserialize)]
pub struct Activity {
    workflow_ref: Value,
    title: String,
    status: String,
    updated_at: String,
    #[serde(default)]
    pbis: Vec<IgnoredAny>,
    tasks: Value,
    decisions: Value,
}

#[derive(Serialize)]
pub struct ActiveWorkflow {
    pub workflow_ref: Value,
    pub title: String,
    source: &'static str,
    status: String,
    pub updated_at: String,
    pub pbi_count: usize,
    pub blocked_tasks: Vec<Value>,
    pub pending_decisions: Vec<Value>,
}

impl Activity {
    pub fn reference(&self) -> &Value {
        &self.workflow_ref
    }
    pub fn active(self) -> Option<ActiveWorkflow> {
        if self.status != "active" {
            return None;
        }
        Some(ActiveWorkflow {
            workflow_ref: self.workflow_ref,
            title: self.title,
            source: SOURCE,
            status: self.status,
            updated_at: self.updated_at,
            pbi_count: self.pbis.len(),
            blocked_tasks: attention(&self.tasks, "blocked"),
            pending_decisions: attention(&self.decisions, "pending"),
        })
    }
}
