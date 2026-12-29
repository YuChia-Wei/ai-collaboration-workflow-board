use crate::{rows, string};
use board_wire::{Fault, Result};
use serde_json::Value;

fn blockers<'a>(state: &'a Value, task: &'a Value) -> impl Iterator<Item = &'a Value> {
    state["decisions"]
        .as_object()
        .into_iter()
        .flat_map(|v| v.values())
        .filter(move |d| {
            d["status"] == "pending"
                && (rows(&d["blocks"]["task_ids"]).contains(&task["id"])
                    || rows(&task["definition"]["decision_ids"]).contains(&d["id"]))
        })
}
pub(crate) fn blocking(state: &Value, task: &Value) -> Result<Vec<Value>> {
    let ids: Vec<_> = blockers(state, task).map(|d| d["id"].clone()).collect();
    if ids.len() > 32 {
        return Err(Fault::limit());
    }
    Ok(ids)
}
pub(crate) fn ready(state: &Value, task: &Value) -> bool {
    let d = &task["definition"];
    task["status"] == "pending"
        && task["assignment"].is_null()
        && !d["plan_basis"].is_null()
        && rows(&d["dependencies"])
            .iter()
            .all(|id| state["tasks"][string(id)]["status"] == "completed")
        && rows(&d["inputs"]).iter().all(|input| {
            input["kind"] == "document"
                || (input["ref"]["availability"] == "available"
                    && !input["ref"]["observed_at"].is_null())
        })
        && blockers(state, task).next().is_none()
}
