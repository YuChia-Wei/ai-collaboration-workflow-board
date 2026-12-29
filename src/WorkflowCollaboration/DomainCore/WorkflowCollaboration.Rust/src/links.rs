use crate::{Access, Change, PROFILE, domain, reference, rows, string, validate};
use board_wire::{Fault, MAX_INTEGER, Result, identifier};
use serde_json::{Value, json};
use std::collections::HashSet;
use uuid::Uuid;

pub fn prepare(id: Uuid, workflow: &str, operation: &str, payload: Value) -> Result<Value> {
    let invalid = || Fault::invalid("invalid_command");
    let obj = payload.as_object().ok_or_else(invalid)?;
    let name = string(obj.get("type").unwrap_or(&payload["command"]));
    let create = name == "workflow.create";
    let selections = payload["pbis"].as_array().ok_or_else(invalid)?;
    let expected = payload["expectedRevision"].as_u64().ok_or_else(invalid)?;
    if !identifier(workflow)
        || !identifier(operation)
        || !matches!(
            name,
            "workflow.create" | "workflow.link" | "workflow.unlink"
        )
        || expected > MAX_INTEGER
        || selections.len() > 30
        || !create && selections.is_empty()
        || obj.contains_key("command") && obj.contains_key("type")
        || obj.keys().any(|k| {
            !(matches!(k.as_str(), "command" | "type" | "expectedRevision" | "pbis")
                || create && matches!(k.as_str(), "title" | "goal"))
        })
        || create
            && (expected != 0
                || string(&payload["title"]).trim().is_empty()
                || string(&payload["goal"]).trim().is_empty())
    {
        return Err(invalid());
    }
    for p in selections {
        let native = p.get("source").is_some();
        let required = if native {
            ["source", "item_id", "source_version"]
        } else {
            ["repository_id", "issue_id", "source_version"]
        };
        if p.as_object().is_none_or(|map| map.len() != 3)
            || required.iter().any(|k| string(&p[k]).trim().is_empty())
            || native && p["source"] != "native"
        {
            return Err(Fault::invalid("invalid_pbi"));
        }
    }
    Ok(
        json!({"command":name,"operation_id":operation,"workflow_ref":reference(id,workflow),
        "expected_revision":expected,"payload":payload}),
    )
}
#[derive(PartialEq, Eq, Hash, Debug)]
enum Key<'a> {
    Native(&'a str),
    Observed(&'a str, &'a str),
}
fn key(s: &Value) -> Key<'_> {
    if s["source"] == "native" {
        Key::Native(string(&s["item_id"]))
    } else {
        Key::Observed(string(&s["repository_id"]), string(&s["issue_id"]))
    }
}
fn select(
    selections: &[Value],
    linked: &[Value],
    available: &[Value],
    unlink: bool,
) -> Result<Vec<Value>> {
    let mut seen = HashSet::new();
    let mut result = vec![];
    for row in selections {
        if !seen.insert(key(row)) {
            return Err(Fault::invalid("duplicate_pbi"));
        }
        let previous = linked.iter().find(|s| key(s) == key(row));
        let snapshot = if unlink {
            previous.ok_or(Fault::conflict("pbi_not_linked"))?
        } else {
            available
                .iter()
                .find(|s| key(s) == key(row))
                .ok_or(Fault::missing("pbi_not_found"))?
        };
        if snapshot["source_version"] != row["source_version"] {
            return Err(Fault::conflict("pbi_version_conflict"));
        }
        if !unlink && previous.is_some() {
            return Err(Fault::conflict("pbi_already_linked"));
        }
        result.push(snapshot.clone());
    }
    Ok(result)
}
fn origin(item: &Value, project: &Value) -> Value {
    let native = item["source"] == "native";
    json!({"original":item["title"],"provider":if native{"board-native"}else{"board-catalog"},
        "scope":if native{project}else{&item["repository_id"]},"work_id":item[if native{"item_id"}else{"issue_id"}],
        "url":null,"observed_at":item[if native{"updated_at"}else{"observed_at"}],
        "source_version":item["source_version"],"availability":"available"})
}

pub fn apply(
    mut current: Option<Value>,
    request: &Value,
    available: &[Value],
    access: &Access,
    at: &str,
) -> Result<Change> {
    let create = request["command"] == "workflow.create";
    let unlink = request["command"] == "workflow.unlink";
    if create && current.is_some() {
        return Err(Fault::conflict("workflow_exists"));
    }
    if !create && current.is_none() {
        return Err(Fault::missing("workflow_not_found"));
    }
    let before = current
        .as_ref()
        .and_then(|v| v["revision"].as_u64())
        .unwrap_or_default();
    if request["expected_revision"] != before {
        return Err(Fault::conflict("revision_conflict"));
    }
    if before >= MAX_INTEGER {
        return Err(Fault::limit());
    }
    let payload = &request["payload"];
    let mut linked = current
        .as_mut()
        .map(|v| domain::take_rows(v, "pbis"))
        .unwrap_or_default();
    let selected = select(rows(&payload["pbis"]), &linked, available, unlink)?;
    let mut history = current
        .as_mut()
        .map(domain::take_history)
        .unwrap_or_default();
    let mut change = if let Some(mut state) = current {
        state["revision"] = (before + 1).into();
        state["updated_at"] = at.into();
        Change {
            state,
            effects: vec![
                json!({"kind":"workflow","id":request["workflow_ref"]["workflow_id"],"revision":before+1}),
            ],
            documents: vec![],
        }
    } else {
        let origins: Vec<_> = selected
            .iter()
            .map(|item| origin(item, &request["workflow_ref"]["project_id"]))
            .collect();
        let mut seed = request.clone();
        seed["schema_version"] = "2.0".into();
        seed["service_contract_version"] = PROFILE.into();
        seed["payload"] = json!({"title":payload["title"],"goal":payload["goal"],"scope":{"included":payload["goal"],"excluded":""},
            "skill":{"id":"unassigned","version":null},"external_work_refs":origins});
        validate(&seed, false)?;
        domain::apply(None, &seed, access, at)?
    };
    if unlink {
        linked.retain(|s| !selected.iter().any(|p| key(p) == key(s)))
    } else {
        linked.extend(selected.iter().cloned())
    }
    let mut entry = json!({"action":if create{"created"}else if unlink{"unlinked"}else{"linked"},
        "at":at,"revision":before+1,"pbis":selected});
    if create {
        entry["external_work_refs"] = change.state["external_work_refs"].clone()
    }
    history.push(entry);
    change.state["pbis"] = Value::Array(linked);
    change.state["history"] = Value::Array(history);
    Ok(change)
}
