//! A receipt is a past decision. Only activation advances the revision.
//! A rejected command need not have staged a version at all.
use super::{Key, SCHEMA};
use board_wire::Schema;
use serde_json::Value;
use std::sync::LazyLock;

static RECEIPT: LazyLock<Schema> = LazyLock::new(|| Schema::definition(SCHEMA, "receipt"));

pub enum VersionRequirement<'a> {
    Rejected,
    Exists(Key<'a>),
    Published(Key<'a>, i64),
}

pub fn check_receipt<'a>(
    project: &str,
    operation: &str,
    value: &'a Value,
) -> Option<VersionRequirement<'a>> {
    if value["operation_id"] != operation
        || value["project_ref"]["project_id"] != project
        || value["project_ref"]["store_id"] != "local"
        || !RECEIPT.valid(value)
    {
        return None;
    }
    let expected = value["expected_revision"].as_i64()?;
    let revision = value["revision"].as_i64()?;
    if !value["accepted"].as_bool()? {
        return (value["error"] == "revision_conflict" && expected != revision)
            .then_some(VersionRequirement::Rejected);
    }
    let key = Key {
        source: value["source_id"].as_str()?,
        workflow: value["workflow_id"].as_str()?,
        version: value["source_revision"].as_str()?,
    };
    if value["command"] == "replica.activate" {
        (expected.checked_add(1) == Some(revision))
            .then_some(VersionRequirement::Published(key, revision))
    } else {
        (expected == revision).then_some(VersionRequirement::Exists(key))
    }
}

impl super::Command<'_> {
    /// Callers holding the complete original input also know the intended
    /// source, even for a rejection without any persisted source content.
    pub fn matches_receipt(&self, reference: &Value, receipt: &Value) -> bool {
        receipt["project_ref"] == *reference
            && receipt["operation_id"] == self.id
            && receipt["command"] == self.name
            && receipt["expected_revision"] == self.expected
            && receipt["source_id"] == self.key.source
            && receipt["workflow_id"] == self.key.workflow
            && receipt["source_revision"] == self.key.version
    }
}
