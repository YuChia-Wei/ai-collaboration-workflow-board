use board_wire::{Fault, Result};
use serde_json::{Value, json};
use std::collections::BTreeSet;

pub const RIGHTS: [&str; 6] = [
    "read",
    "plan",
    "execute",
    "manage",
    "decide",
    "change_scope",
];
#[derive(Clone, Debug)]
pub struct Access {
    pub owner: String,
    pub actor: Value,
    pub rights: BTreeSet<String>,
}
impl Access {
    pub fn local(write: bool) -> Self {
        Self {
            owner: "local-owner".into(),
            actor: json!({"subject_id":"local-owner","kind":"agent","binding_id":"local-board"}),
            rights: RIGHTS
                .into_iter()
                .filter(|r| write || *r == "read")
                .map(String::from)
                .collect(),
        }
    }
    pub fn can(&self, right: &str) -> bool {
        self.owner == "local-owner" && self.rights.contains(right)
    }
    pub fn require(&self, right: &str) -> Result<()> {
        if self.can(right) {
            Ok(())
        } else {
            Err(Fault::forbidden("forbidden"))
        }
    }
    pub fn subject(&self) -> &str {
        super::string(&self.actor["subject_id"])
    }
    pub(crate) fn holds(&self, assignment: &Value) -> bool {
        !assignment.is_null() && assignment["actor"] == self.actor
    }
    pub(crate) fn can_act_on(&self, assignment: &Value, management_allowed: bool) -> bool {
        self.holds(assignment) || management_allowed && self.can("manage")
    }
    pub fn command(&self, name: &str) -> Result<()> {
        self.require("read")?;
        self.require(match name {
            "workflow.create" | "workflow.link" | "workflow.unlink" | "task.unblock" => "plan",
            "task.cancel" => "manage",
            "decision.resolve" => "decide",
            "task.block" | "task.release" if self.can("manage") => "manage",
            _ if name.starts_with("workflow.") => "manage",
            _ if name.starts_with("task.") => "execute",
            _ => "plan",
        })
    }
}
