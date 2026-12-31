//! Reverse lookup uses current selections only. Workflow history and original
//! external references are evidence, not proof of a current link.
use serde::Deserialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

#[derive(Debug, PartialEq, Eq)]
pub struct SupportingWork {
    pub workflow_id: String,
    pub title: String,
    pub status: String,
    pub revision: i64,
    pub source_version: String,
}

pub type CardWork = HashMap<Uuid, Vec<SupportingWork>>;

#[derive(Deserialize)]
pub struct CurrentLinks {
    workflow_ref: Value,
    title: String,
    status: String,
    revision: i64,
    #[serde(default)]
    pbis: Vec<Selection>,
}

#[derive(Deserialize)]
struct Selection {
    source: Option<String>,
    item_id: Option<Uuid>,
    source_version: String,
}

impl CurrentLinks {
    /// Reject a mismatched record instead of routing to another project.
    pub fn project(self, product: Uuid, workflow: &str, index: &mut CardWork) -> Option<()> {
        if !crate::matches_reference(&self.workflow_ref, product, workflow) {
            return None;
        }
        let mut seen = HashSet::new();
        for selection in self.pbis {
            if selection.source.as_deref() != Some("native") {
                continue;
            }
            let card = selection.item_id?;
            if !seen.insert(card) {
                return None;
            }
            index.entry(card).or_default().push(SupportingWork {
                workflow_id: workflow.into(),
                title: self.title.clone(),
                status: self.status.clone(),
                revision: self.revision,
                source_version: selection.source_version,
            });
        }
        Some(())
    }
}
