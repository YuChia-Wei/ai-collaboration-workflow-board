use crate::{
    Access, PROFILE,
    domain::{blocking, header, ready},
    fields, rows, string,
};
use board_wire::{Fault, Result, canonical, digest};
use serde_json::{Value, json};
use std::collections::HashSet;

pub trait Cursors {
    fn save(&self, descriptor: Value) -> Result<String>;
    fn get(&self, token: &str) -> Result<Option<Value>>;
}
const SECTIONS: [&str; 3] = ["tasks", "decisions", "handoffs"];
const PLACEHOLDER: &str = "00000000000000000000000000000000";
const LIMIT: usize = 64000;

pub fn available(access: &Access) -> Vec<&'static str> {
    [
        "workflow.create",
        "plan.revise",
        "document.append",
        "task.unblock",
        "decision.open",
        "handoff.record",
        "checkpoint.append",
        "workflow.start",
        "workflow.pause",
        "workflow.resume",
        "workflow.cancel",
        "workflow.complete",
        "task.cancel",
        "task.claim",
        "task.progress",
        "task.complete",
        "task.release",
        "task.block",
        "decision.resolve",
    ]
    .into_iter()
    .filter(|name| access.command(name).is_ok())
    .collect()
}
fn capabilities(payload: &Value, access: &Access) -> Value {
    json!({"service_contract_version":PROFILE,"schema_version":"2.0","store_id":"local","namespace":"personal","project_id":payload["project_id"],
        "commands":available(access),"queries":["capabilities","workflow.find","workflow.context","context.page","task.read","decision.read","document.read","operation.get"],
        "contract_status":"implemented","limits":{"request_utf8_bytes":300000,"document_utf8_bytes":256000,"record_utf8_bytes":64000,
        "context_utf8_bytes":64000,"tasks_per_workflow":100,"decisions_per_workflow":100,"context_page_items":20,"header_utf8_bytes":16000}})
}
fn task(state: &Value, t: &Value) -> Result<Value> {
    let mut result = fields(t, &["id", "status", "definition_revision", "assignment"]);
    for key in ["title", "dependencies", "plan_basis"] {
        result[key] = t["definition"][key].clone()
    }
    let can_start = ready(state, t);
    result["ready"] = can_start.into();
    result["claimable"] = (can_start && state["status"] == "active").into();
    result["blocking_decision_ids"] = Value::Array(blocking(state, t)?);
    Ok(result)
}
fn decision(row: &Value) -> Value {
    fields(
        row,
        &[
            "id",
            "revision",
            "question",
            "status",
            "required_decider",
            "blocks",
            "basis",
        ],
    )
}
fn missing(state: &Value) -> Result<Vec<Value>> {
    let mut seen = HashSet::new();
    let known: HashSet<_> = rows(&state["facts"]["documents"])
        .iter()
        .map(|d| canonical(&d["ref"]))
        .collect();
    let mut result = vec![];
    let mut check = |r: &Value, external: bool| {
        if r.is_null() {
            return;
        }
        let key = canonical(r);
        let available = if external {
            r["availability"] == "available" && !r["observed_at"].is_null()
        } else {
            known.contains(&key)
        };
        if !available && seen.insert(key.clone()) {
            result.push(if external{json!({"kind":"external","ref":r["original"],"reason":"availability_unknown_or_unavailable"})}
                else{json!({"kind":"document","ref":key,"reason":"revision_not_found"})})
        }
    };
    check(&state["plan"], false);
    for r in rows(&state["external_work_refs"]) {
        check(r, true)
    }
    for t in state["tasks"]
        .as_object()
        .into_iter()
        .flat_map(|o| o.values())
    {
        let d = &t["definition"];
        check(&d["plan_basis"], false);
        for input in rows(&d["inputs"]) {
            check(&input["ref"], input["kind"] != "document")
        }
    }
    for d in state["decisions"]
        .as_object()
        .into_iter()
        .flat_map(|o| o.values())
    {
        for r in rows(&d["basis"]) {
            check(r, false)
        }
    }
    for requirement in rows(&state["completion_requirements"]) {
        for r in rows(&requirement["document_refs"]) {
            check(r, false)
        }
    }
    if result.len() > 100 {
        return Err(Fault::limit());
    }
    Ok(result)
}
fn collection(state: &Value, section: &str) -> Result<Vec<Value>> {
    let values = state[section]
        .as_object()
        .into_iter()
        .flat_map(|v| v.values());
    match section {
        "tasks" => values.map(|v| task(state, v)).collect(),
        "decisions" => Ok(values.map(decision).collect()),
        "handoffs" => Ok(rows(&state["facts"]["handoffs"]).to_vec()),
        _ => Err(Fault::forbidden("invalid_cursor")),
    }
}
fn page(items: &[Value], start: usize, count: usize) -> Value {
    let end = start + count;
    let more = end < items.len();
    json!({"items":items[start..end],"total":items.len(),"has_more":more,"cursor":more.then_some(PLACEHOLDER)})
}

struct Section<'a> {
    state: &'a Value,
    name: &'a str,
    items: Vec<Value>,
}
impl Section<'_> {
    fn fill(
        &self,
        result: &mut Value,
        field: &str,
        start: usize,
        limit: usize,
        cursors: &impl Cursors,
    ) -> Result<()> {
        let remaining = self
            .items
            .len()
            .checked_sub(start)
            .ok_or(Fault::conflict("snapshot_expired"))?;
        for count in (0..=remaining.min(limit)).rev() {
            result[field] = page(&self.items, start, count);
            if canonical(result).len() <= LIMIT && (count > 0 || remaining == 0) {
                if count < remaining {
                    result[field]["cursor"]=cursors.save(json!({"ref":self.state["workflow_ref"],"revision":self.state["revision"],
                        "section":self.name,"start":start+count,"limit":limit}))?.into();
                }
                return Ok(());
            }
        }
        Err(Fault::limit())
    }
}

fn context(state: &Value, limit: usize, cursors: &impl Cursors) -> Result<Value> {
    let workflow = header(state);
    if canonical(&workflow).len() > 16000 {
        return Err(Fault::limit());
    }
    let mut result = json!({"workflow_ref":state["workflow_ref"],"revision":state["revision"],"service_contract_version":PROFILE,
        "schema_version":"2.0","workflow":workflow,"missing":missing(state)?});
    let mut sections = vec![];
    for name in SECTIONS {
        let items = collection(state, name)?;
        result[name] = page(&items, 0, items.len().min(1));
        sections.push(Section { state, name, items });
    }
    if canonical(&result).len() > LIMIT {
        return Err(Fault::limit());
    }
    for section in sections {
        section.fill(&mut result, section.name, 0, limit, cursors)?
    }
    Ok(result)
}

fn index(row: &Value, key: &str) -> Result<usize> {
    row[key]
        .as_u64()
        .and_then(|i| i.try_into().ok())
        .ok_or(Fault::forbidden("invalid_cursor"))
}

fn find(
    states: &[Value],
    p: &Value,
    cursor: Option<&Value>,
    cursors: &impl Cursors,
) -> Result<Value> {
    let text = board_wire::OrdinalQuery::new(string(&p["q"]));
    let limit = index(p, "limit")?;
    let filtered: Vec<_> = states
        .iter()
        .filter(|w| text.matches(string(&w["title"])))
        .map(|w| fields(w, &["workflow_ref", "title", "status", "revision"]))
        .collect();
    let baseline = digest(
        filtered
            .iter()
            .map(canonical)
            .collect::<Vec<_>>()
            .join("\n"),
    );
    let start = if let Some(c) = cursor {
        if ["project_id", "q", "limit"].iter().any(|k| c[k] != p[k]) {
            return Err(Fault::forbidden("invalid_cursor"));
        }
        if c["baseline"] != baseline {
            return Err(Fault::conflict("snapshot_expired"));
        }
        index(c, "start")?
    } else {
        0
    };
    if start >= filtered.len() {
        return Ok(json!({"items":[],"has_more":false,"cursor":null}));
    }
    for count in (1..=limit.min(filtered.len() - start)).rev() {
        let more = start + count < filtered.len();
        let mut result = json!({"items":filtered[start..start+count],"has_more":more,"cursor":more.then_some(PLACEHOLDER)});
        if canonical(&result).len() <= LIMIT {
            if more {
                result["cursor"]=cursors.save(json!({"project_id":p["project_id"],"q":p["q"],"limit":limit,"start":start+count,"baseline":baseline}))?.into()
            }
            return Ok(result);
        }
    }
    Err(Fault::limit())
}

pub fn query(
    request: &Value,
    states: &[Value],
    access: &Access,
    cursors: &impl Cursors,
) -> Result<Value> {
    let name = string(&request["query"]);
    let p = &request["payload"];
    let reference = &p["workflow_ref"];
    let cursor = p["cursor"]
        .as_str()
        .map(|key| cursors.get(key)?.ok_or(Fault::conflict("snapshot_expired")))
        .transpose()?;
    if name == "capabilities" {
        return Ok(capabilities(p, access));
    }
    if name == "workflow.find" {
        return find(states, p, cursor.as_ref(), cursors);
    }
    if let Some(c) = &cursor
        && (c["ref"] != *reference || c["section"] != p["section"])
    {
        return Err(Fault::forbidden("invalid_cursor"));
    }
    let state = states.first().ok_or(Fault::missing("workflow_not_found"))?;
    let at = cursor
        .as_ref()
        .map(|c| &c["revision"])
        .unwrap_or(&p["at_revision"]);
    if !at.is_null() && state["revision"] != *at {
        return Err(Fault::conflict("snapshot_expired"));
    }
    let mut result = json!({"workflow_ref":reference});
    match name {
        "workflow.context" => return context(state, index(p, "limit")?, cursors),
        "context.page" => {
            let c = cursor.ok_or(Fault::forbidden("invalid_cursor"))?;
            let section = string(&p["section"]);
            result["revision"] = state["revision"].clone();
            result["section"] = section.into();
            Section {
                state,
                name: section,
                items: collection(state, section)?,
            }
            .fill(
                &mut result,
                "page",
                index(&c, "start")?,
                index(&c, "limit")?,
                cursors,
            )?;
        }
        "task.read" => {
            let t = &state["tasks"][string(&p["task_id"])];
            if t.is_null() || t["definition_revision"] != p["definition_revision"] {
                return Err(Fault::missing("revision_not_found"));
            }
            result["snapshot_revision"] = state["revision"].clone();
            result["summary"] = task(state, t)?;
            for k in ["definition", "progress", "result"] {
                result[k] = t[k].clone()
            }
        }
        "decision.read" => {
            let d = &state["decisions"][string(&p["decision_id"])];
            if d.is_null() || d["revision"] != p["decision_revision"] {
                return Err(Fault::missing("revision_not_found"));
            }
            result["snapshot_revision"] = state["revision"].clone();
            result["decision"] = decision(d);
            for k in ["resolution", "options"] {
                result[k] = d[k].clone()
            }
        }
        _ => return Err(Fault::new("unsupported_query", "unsupported")),
    }
    if canonical(&result).len() > LIMIT {
        return Err(Fault::limit());
    }
    Ok(result)
}

/// In-process view of a selected workflow. The bounded, paged service queries remain
/// available for remote clients. Document bodies are read separately by exact reference.
pub fn review(state: &Value, access: &Access) -> Result<Value> {
    access.require("read")?;
    let mut view = header(state);
    for key in ["workflow_ref", "revision", "pause_reason", "document_heads"] {
        view[key] = state[key].clone()
    }
    let mut tasks = Vec::new();
    for row in state["tasks"]
        .as_object()
        .into_iter()
        .flat_map(|m| m.values())
    {
        let mut entry = task(state, row)?;
        entry["can_report"] =
            (access.can("execute") && access.can_act_on(&row["assignment"], false)).into();
        entry["can_release"] = (!row["assignment"].is_null()
            && access.command("task.release").is_ok()
            && access.can_act_on(&row["assignment"], true))
        .into();
        for key in [
            "definition",
            "progress",
            "result",
            "block_reason",
            "cancel_reason",
            "unblock_resolution",
        ] {
            entry[key] = row[key].clone()
        }
        tasks.push(entry)
    }
    view["tasks"] = Value::Array(tasks);
    view["decisions"] = Value::Array(
        state["decisions"]
            .as_object()
            .into_iter()
            .flat_map(|m| m.values())
            .cloned()
            .collect(),
    );
    for key in [
        "documents",
        "handoffs",
        "checkpoints",
        "evidence",
        "assignments",
    ] {
        view[key] = state["facts"][key].clone()
    }
    Ok(view)
}
