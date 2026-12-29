mod readiness;
use crate::{Access, fields, rows, string};
use board_wire::{Fault, Result, canonical};
pub(crate) use readiness::*;
use serde_json::{Value, json};

#[derive(Debug)]
pub struct Change {
    pub state: Value,
    pub effects: Vec<Value>,
    pub documents: Vec<Value>,
}

pub(crate) fn header(state: &Value) -> Value {
    fields(
        state,
        &[
            "title",
            "goal",
            "scope",
            "status",
            "plan",
            "skill",
            "external_work_refs",
            "completion_requirements",
            "requirement_dispositions",
            "result",
        ],
    )
}
pub(crate) fn history(state: &Value) -> Vec<Value> {
    state["history"].as_array().cloned().unwrap_or_else(||vec![json!({"revision":1,"action":"created","at":state["created_at"],"pbis":[],"external_work_refs":state["external_work_refs"]})])
}
pub fn summary(state: &Value) -> Value {
    let mut result = fields(
        state,
        &[
            "workflow_ref",
            "title",
            "goal",
            "scope",
            "status",
            "revision",
            "created_at",
            "updated_at",
            "external_work_refs",
            "document_heads",
        ],
    );
    result["workflow_id"] = state["workflow_ref"]["workflow_id"].clone();
    result["source"] = "collaboration/2".into();
    result["pbis"] = json!(rows(&state["pbis"]));
    result["history"] = Value::Array(history(state));
    for (key, collection, status) in [
        ("pending_decisions", "decisions", "pending"),
        ("blocked_tasks", "tasks", "blocked"),
    ] {
        result[key]=Value::Array(state[collection].as_object().into_iter().flat_map(|m|m.values()).filter(|r|r["status"]==status)
            .map(|row|json!({"id":row["id"],"title":row.get("question").unwrap_or(&row["definition"]["title"])})).collect());
    }
    for key in ["evidence", "checkpoints"] {
        result[key] = json!(rows(&state["facts"][key]))
    }
    result["latest_handoff"] = json!(rows(&state["facts"]["handoffs"]).last());
    result
}

fn seed(request: &Value, at: &str) -> Value {
    let p = &request["payload"];
    json!({"workflow_ref":request["workflow_ref"],"title":p["title"],"goal":p["goal"],"scope":p["scope"],
        "skill":p["skill"],"external_work_refs":p["external_work_refs"],"status":"draft","revision":0,"plan":null,
        "tasks":{},"decisions":{},"document_heads":{},"completion_requirements":[],"requirement_dispositions":[],
        "latest_handoff_id":null,"created_at":at,"updated_at":at,"result":null,
        "facts":{"documents":[],"task_definitions":[],"decision_revisions":[],"assignments":[],"evidence":[],"handoffs":[],"checkpoints":[]}})
}
pub(crate) fn apply(
    current: Option<Value>,
    request: &Value,
    access: &Access,
    at: &str,
) -> Result<Change> {
    let name = string(&request["command"]);
    access.command(name)?;
    let create = name == "workflow.create";
    if create && current.is_some() {
        return Err(Fault::conflict("workflow_exists"));
    }
    if !create && current.is_none() {
        return Err(Fault::missing("workflow_not_found"));
    }
    let state = current.unwrap_or_else(|| seed(request, at));
    let before = state["revision"]
        .as_u64()
        .ok_or(Fault::new("storage_unavailable", "unavailable"))?;
    if request["expected_revision"] != before {
        return Err(Fault::conflict("revision_conflict").with(json!({"current_revision":before})));
    }
    if state["workflow_ref"] != request["workflow_ref"] {
        return Err(Fault::forbidden("workflow_ref_mismatch"));
    }

    if terminal(&state)
        && !matches!(
            name,
            "checkpoint.append" | "handoff.record" | "document.append"
        )
    {
        return Err(Fault::conflict("terminal_workflow"));
    }
    let mut tx = Transition {
        state,
        at,
        access,
        next: increment(before)?,
        effects: vec![],
        documents: vec![],
    };
    let p = &request["payload"];
    match name {
        "workflow.create" => {}
        "plan.revise" => tx.revise(p)?,
        "document.append" => {
            tx.document(&p["document"], string(&p["purpose"]))?;
        }
        "workflow.start" | "workflow.pause" | "workflow.resume" | "workflow.complete"
        | "workflow.cancel" => tx.lifecycle(name, p)?,
        "task.claim" | "task.progress" | "task.release" | "task.block" | "task.unblock"
        | "task.cancel" | "task.complete" => tx.update_task(name, p)?,
        "decision.open" | "decision.resolve" | "handoff.record" | "checkpoint.append" => {
            tx.record(name, p)?
        }
        _ => return Err(Fault::new("unsupported_command", "unsupported")),
    }
    tx.validate(name)?;
    tx.state["revision"] = tx.next.into();
    tx.state["updated_at"] = at.into();
    tx.effect(
        "workflow",
        string(&request["workflow_ref"]["workflow_id"]),
        tx.next,
    );
    Ok(Change {
        state: tx.state,
        effects: tx.effects,
        documents: tx.documents,
    })
}

mod lifecycle;
mod plans;
mod records;
mod tasks;

struct Transition<'a> {
    state: Value,
    access: &'a Access,
    at: &'a str,
    next: u64,
    effects: Vec<Value>,
    documents: Vec<Value>,
}
fn increment(n: u64) -> Result<u64> {
    if n >= board_wire::MAX_INTEGER {
        return Err(Fault::limit());
    }
    Ok(n + 1)
}
fn terminal(obj: &Value) -> bool {
    matches!(string(&obj["status"]), "completed" | "cancelled")
}
fn values(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_object().into_iter().flat_map(|m| m.values())
}
fn unique<'a>(mut ids: impl Iterator<Item = &'a str>) -> bool {
    let mut seen = std::collections::HashSet::new();
    ids.all(|id| seen.insert(id))
}
fn storage() -> Fault {
    Fault::new("storage_unavailable", "unavailable")
}

impl Transition<'_> {
    fn validate(&self, name: &str) -> Result<()> {
        let tasks = &self.state["tasks"];
        let decisions = &self.state["decisions"];
        if values(tasks).count() > 100
            || values(decisions).count() > 100
            || canonical(&header(&self.state)).len() > 16000
        {
            return Err(Fault::limit());
        }
        plans::validate_dependencies(tasks)?;
        for task in values(tasks) {
            if (task["status"] == "in_progress") == task["assignment"].is_null() {
                return Err(Fault::invalid("invalid_assignment_state"));
            }
            if canonical(task).len() > 64000 {
                return Err(Fault::limit());
            }
            if matches!(name, "decision.open" | "plan.revise") {
                blocking(&self.state, task)?;
            }
        }
        if values(decisions).any(|d| canonical(d).len() > 64000) {
            return Err(Fault::limit());
        }
        Ok(())
    }
    fn task(&self, id: &str) -> Result<&Value> {
        self.state["tasks"]
            .get(id)
            .ok_or(Fault::missing("task_not_found"))
    }
    fn decision(&self, id: &str) -> Result<&Value> {
        self.state["decisions"]
            .get(id)
            .ok_or(Fault::missing("decision_not_found"))
    }
    fn effect(&mut self, kind: &str, id: &str, revision: u64) {
        self.effects
            .push(json!({"kind":kind,"id":id,"revision":revision}))
    }
    fn fact(&mut self, kind: &str, item: Value) -> Result<()> {
        if kind != "documents" && canonical(&item).len() > 64000 {
            return Err(Fault::limit());
        }
        self.state["facts"][kind]
            .as_array_mut()
            .ok_or_else(storage)?
            .push(item);
        Ok(())
    }
    fn generated(&self, kind: &str) -> Result<String> {
        let id = format!("{}_{}", kind, uuid::Uuid::new_v4().simple());
        if rows(&self.state["facts"][format!("{kind}s")])
            .iter()
            .any(|v| v["id"] == id || v["ref"]["assignment_id"] == id)
        {
            return Err(Fault::new("duplicate_generated_id", "unavailable"));
        }
        Ok(id)
    }
}
