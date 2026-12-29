use super::Value;
use super::{Command, HUMAN, hex};
use crate::application::*;
use board_wire::{Fault, Result, identifier};

fn bad(code: &'static str) -> Fault {
    Fault::new(code, "bad_request")
}
fn expect(ok: bool, code: &'static str) -> Result<()> {
    if !ok {
        return Err(bad(code));
    }
    Ok(())
}
fn keys(v: &Value, allowed: &[&str]) -> Result<()> {
    expect(fields(v, allowed), "invalid_fields")
}
fn size(v: &Value, limit: usize, error: &'static str) -> Result<()> {
    if v.to_string().len() > limit {
        return Err(Fault::new(error, "limit_exceeded"));
    }
    Ok(())
}
fn write_metadata(w: &mut Value, p: &Value, create: bool) -> Result<()> {
    keys(
        p,
        &[
            "title",
            "goal",
            "workflow_kind",
            "owner_skill",
            "authorized_scope",
            "next_step",
            "next_owner",
            "source",
            "work_items",
            "extensions",
        ],
    )?;
    let source = &p["source"];
    if !source.is_null() {
        expect(source.is_object(), "invalid_source")?;
        keys(source, &["repo", "commit", "branch"])?;
        expect(
            values(source).all(|v| v.is_null() || v.is_string()),
            "invalid_source",
        )?;
        let repo = text(&source["repo"]);
        if !repo.is_empty() {
            expect(
                repo.trim().split_once("://").is_some_and(|(scheme, host)| {
                    scheme.eq_ignore_ascii_case("https") && !host.starts_with(['/', '\\'])
                }) && url::Url::parse(repo).is_ok_and(|u| {
                    u.scheme() == "https"
                        && u.has_host()
                        && u.username().is_empty()
                        && u.password().is_none()
                }),
                "invalid_source",
            )?;
        }
    }
    if !p["work_items"].is_null() {
        expect(
            p["work_items"].as_array().is_some_and(|a| {
                a.len() <= 30
                    && a.iter()
                        .all(|item| text(&item["url"]).starts_with("https://"))
            }),
            "invalid_work_items",
        )?;
    }
    expect(
        p["extensions"].is_null() || p["extensions"].is_object(),
        "invalid_extensions",
    )?;
    merge(w, p)?;
    if create {
        for (k, v) in [
            ("source", record!({})),
            ("work_items", record!([])),
            ("extensions", record!({})),
        ] {
            if w[k].is_null() {
                w[k] = v
            }
        }
    }
    Ok(())
}

fn add(w: &mut Value, p: &Value, at: &str) -> Result<()> {
    keys(
        p,
        &["id", "title", "owner_skill", "dependencies", "extensions"],
    )?;
    let id = text(&p["id"]);
    let tasks = &w["steps"];
    expect(
        identifier(id) && tasks[id].is_null() && present(&p["title"]) && present(&p["owner_skill"]),
        "invalid_task",
    )?;
    expect(
        p["dependencies"].is_null()
            || texts(&p["dependencies"])
                && rows(&p["dependencies"])
                    .iter()
                    .all(|d| d != id && !tasks[text(d)].is_null()),
        "invalid_dependency",
    )?;
    expect(
        p["extensions"].is_null() || p["extensions"].is_object(),
        "invalid_extensions",
    )?;
    expect(w["status"] != "completed", "terminal_workflow")?;
    let extensions = if p["extensions"].is_null() {
        record!({})
    } else {
        p["extensions"].clone()
    };
    let task = record!({"id":id,"title":&p["title"],"owner_skill":&p["owner_skill"],"task_id":id,"workflow_id":&w["id"],"schema_version":"1.0",
        "status":"pending","order":values(tasks).count()+1,"created_at":at,"updated_at":at,"template_source":"workflow-board/manual-task",
        "template_version":"1.0","execution_kind":"human","model":Value::Null,"reasoning_effort":Value::Null,"result_summary":Value::Null,"finding_status":"open",
        "evidence_ids":[],"dependencies":rows(&p["dependencies"]),"extensions":extensions});
    w["steps"][id] = task;
    Ok(())
}
fn valid_status(status: &Value) -> bool {
    matches!(
        text(status),
        "pending" | "in_progress" | "completed" | "deferred"
    )
}
fn activate(w: &mut Value, id: &str, at: &str) -> Result<()> {
    expect(
        rows(&w["steps"][id]["dependencies"])
            .iter()
            .all(|dep| w["steps"][text(dep)]["status"] == "completed"),
        "unmet_dependencies",
    )?;
    w["steps"][id]["status"] = "in_progress".into();
    w["steps"][id]["updated_at"] = at.into();
    w["status"] = "in_progress".into();
    w["current_phase"] = "execution".into();
    Ok(())
}
fn transition(w: &mut Value, p: &Value, at: &str) -> Result<()> {
    keys(
        p,
        &[
            "task_id",
            "status",
            "result_summary",
            "finding_status",
            "deferred_reason",
            "resume_condition",
            "next_task_id",
            "workflow_status",
            "workflow_result",
            "workflow_finding_status",
            "next_step",
            "next_owner",
            "evidence_ids",
        ],
    )?;
    expect(w["status"] != "completed", "terminal_workflow")?;
    if !p["task_id"].is_null() {
        let id = text(&p["task_id"]);
        expect(
            identifier(id) && w["steps"][id].is_object(),
            "task_not_found",
        )?;
        let t = &mut w["steps"][id];
        expect(t["status"] != "completed", "terminal_task")?;
        expect(valid_status(&p["status"]), "invalid_status")?;
        for k in [
            "status",
            "result_summary",
            "finding_status",
            "deferred_reason",
            "resume_condition",
            "evidence_ids",
        ] {
            if let Some(v) = p.get(k) {
                t[k] = v.clone()
            }
        }
        t["updated_at"] = at.into();
        if t["status"] == "in_progress" {
            activate(w, id, at)?
        }
    }
    if !p["next_task_id"].is_null() {
        let id = text(&p["next_task_id"]);
        expect(
            identifier(id) && matches!(text(&w["steps"][id]["status"]), "pending" | "deferred"),
            "invalid_next_task",
        )?;
        activate(w, id, at)?;
    }
    if !p["workflow_status"].is_null() {
        expect(valid_status(&p["workflow_status"]), "invalid_status")?;
        w["status"] = p["workflow_status"].clone();
        w["current_phase"] = match text(&w["status"]) {
            "in_progress" => "execution",
            "completed" => "completed",
            "deferred" => "deferred",
            _ => "planning",
        }
        .into();
    }
    for (input, k) in [
        ("next_step", "next_step"),
        ("next_owner", "next_owner"),
        ("workflow_result", "result_summary"),
        ("workflow_finding_status", "finding_status"),
    ] {
        if let Some(v) = p.get(input) {
            w[k] = v.clone()
        }
    }
    if w["status"] == "deferred" {
        for k in ["deferred_reason", "resume_condition"] {
            w[k] = p[k].clone()
        }
    }
    Ok(())
}

fn document(w: &mut Value, p: &Value, at: &str) -> Result<()> {
    keys(
        p,
        &[
            "id", "action", "name", "content", "required", "final", "relation",
        ],
    )?;
    let id = text(&p["id"]);
    let action = text(&p["action"]);
    expect(
        identifier(id) && matches!(action, "create" | "revise" | "rename" | "archive"),
        "invalid_document_action",
    )?;
    if action == "create" {
        expect(w["documents"][id].is_null(), "document_exists")?;
        expect(p["name"].is_null() || p["name"].is_string(), "missing_name")?;
        let required = truthy(&p["required"]);
        let name = p["name"].as_str().filter(|s| !s.is_empty()).unwrap_or(id);
        w["documents"][id] = record!({"id":id,"name":name,"kind":"markdown","required":required,"deleted":false,"created_at":at,"revisions":[]});
        if required {
            push(&mut w["required_documents"], id.into())?
        }
    } else {
        expect(
            w["documents"][id].is_object() && w["documents"][id]["deleted"] != true,
            "document_not_found",
        )?
    }
    let required = rows(&w["required_documents"]).iter().any(|v| v == id);
    let doc = &mut w["documents"][id];
    match action {
        "archive" => {
            expect(!required, "required_document_archive_forbidden")?;
            doc["deleted"] = true.into();
            doc["deleted_at"] = at.into();
        }
        "rename" => {
            expect(present(&p["name"]), "missing_name")?;
            doc["name"] = p["name"].clone();
        }
        _ => {
            let body = p["content"].as_str().ok_or(bad("missing_content"))?;
            if body.len() > 256_000 {
                return Err(Fault::new("document_too_large", "limit_exceeded"));
            }
            let versions = rows(&doc["revisions"]);
            if versions.last().is_some_and(|r| r["final"] == true) {
                expect(
                    matches!(text(&p["relation"]), "erratum" | "addendum" | "successor"),
                    "final_requires_successor",
                )?;
            }
            let revision = record!({"document_id":id,"revision":versions.len()+1,"hash":hex(body),"final":truthy(&p["final"]),
                "relation":truthy(&p["relation"]).then_some(&p["relation"]),"created_at":at,"content":body});
            push(&mut doc["revisions"], revision)?;
        }
    }
    doc["updated_at"] = at.into();
    Ok(())
}

fn validate(w: &Value) -> Result<()> {
    let result = |v: &Value| {
        present(&v["result_summary"])
            && matches!(text(&v["finding_status"]), "addressed" | "no_findings")
    };
    let deferred = |v: &Value| {
        v["status"] != "deferred"
            || present(&v["deferred_reason"]) && present(&v["resume_condition"])
    };
    expect(
        [
            "id",
            "title",
            "goal",
            "workflow_kind",
            "owner_skill",
            "authorized_scope",
            "next_step",
            "next_owner",
        ]
        .iter()
        .all(|k| present(&w[k])),
        "missing_workflow_fields",
    )?;
    expect(valid_status(&w["status"]), "invalid_status")?;
    let mut active = 0;
    for t in values(&w["steps"]) {
        expect(
            texts(&t["evidence_ids"])
                && rows(&t["evidence_ids"])
                    .iter()
                    .all(|id| !w["evidence"][text(id)].is_null()),
            "invalid_evidence_reference",
        )?;
        expect(
            t["status"] != "completed" || result(t),
            "missing_task_result",
        )?;
        expect(deferred(t), "missing_deferred_context")?;
        active += usize::from(t["status"] == "in_progress");
    }
    if w["status"] == "in_progress" {
        expect(active == 1, "exactly_one_active_task")?
    } else {
        expect(active == 0, "inactive_workflow_has_active_task")?
    }
    expect(deferred(w), "missing_deferred_context")?;
    if w["status"] == "completed" {
        expect(
            values(&w["steps"]).next().is_some()
                && values(&w["steps"]).all(|t| t["status"] == "completed"),
            "incomplete_tasks",
        )?;
        expect(
            matches!(text(&w["current_phase"]), "completed" | "closed"),
            "invalid_terminal_phase",
        )?;
        expect(result(w), "missing_workflow_result")?;
        expect(
            rows(&w["required_documents"])
                .iter()
                .all(|id| w["documents"][text(id)]["deleted"] == false),
            "missing_required_documents",
        )?;
    }
    let mut meta = w.clone();
    for k in ["steps", "documents", "evidence"] {
        meta[k] = record!({})
    }
    for k in ["logs", "handoffs"] {
        meta[k] = record!([])
    }
    size(&meta, 64000, "metadata_too_large")?;
    for t in values(&w["steps"]) {
        size(t, 64000, "task_too_large")?
    }
    for doc in values(&w["documents"]) {
        let mut meta = doc.clone();
        for v in meta["revisions"].as_array_mut().into_iter().flatten() {
            if let Some(obj) = v.as_object_mut() {
                obj.shift_remove("content");
            }
        }
        size(&meta, 64000, "document_metadata_too_large")?;
    }
    for item in values(&w["evidence"])
        .chain(rows(&w["logs"]))
        .chain(rows(&w["handoffs"]))
    {
        size(item, 64000, "entry_too_large")?
    }
    Ok(())
}

pub fn apply(c: &Command<'_>, old: Option<Value>, at: &str, revision: u64) -> Result<Value> {
    size(c.input, 300000, "command_too_large")?;
    let p = &c.input["payload"];
    let mut w=old.unwrap_or_else(||record!({"id":c.workflow,"workflow_id":c.workflow,"schema_version":"1.0","service_contract_version":HUMAN,
        "execution_kind":"human","lifecycle_contract":"1.0","record_mode":"board","namespace":"personal","status":"pending","current_phase":"planning",
        "revision":0,"created_at":at,"updated_at":at,"template_source":"workflow-board/manual","template_version":"1.0","entrypoint":"overview","artifact_root":Value::Null,
        "required_documents":[],"steps":record!({}),"documents":record!({}),"logs":[],"handoffs":[],"evidence":record!({})}));
    if w["record_mode"] == "source_snapshot" {
        return Err(Fault::forbidden("command_not_allowed"));
    }
    expect(
        w["record_mode"] == "board"
            && w["execution_kind"] == "human"
            && w["namespace"] == "personal",
        "invalid_profile",
    )?;
    match c.kind {
        "create_workflow" | "update_workflow" => {
            write_metadata(&mut w, p, c.kind == "create_workflow")?
        }
        "add_task" => add(&mut w, p, at)?,
        "transition" => transition(&mut w, p, at)?,
        "document" => document(&mut w, p, at)?,
        "log" => {
            keys(p, &["text"])?;
            expect(
                present(&p["text"]) && text(&p["text"]).len() <= 32000,
                "invalid_log",
            )?;
            push(
                &mut w["logs"],
                record!({"id":c.operation,"text":&p["text"],"at":at}),
            )?;
        }
        "handoff" => {
            keys(
                p,
                &[
                    "next_step",
                    "next_owner",
                    "blockers",
                    "failures",
                    "limitations",
                ],
            )?;
            expect(
                present(&p["next_step"])
                    && present(&p["next_owner"])
                    && ["blockers", "failures", "limitations"]
                        .iter()
                        .all(|k| texts(&p[k])),
                "invalid_handoff",
            )?;
            w["next_step"] = p["next_step"].clone();
            w["next_owner"] = p["next_owner"].clone();
            let mut item = p.clone();
            item["id"] = c.operation.into();
            item["at"] = at.into();
            push(&mut w["handoffs"], item)?;
        }
        "evidence" => {
            keys(
                p,
                &[
                    "id",
                    "command",
                    "result",
                    "source_commit",
                    "outcome",
                    "environment",
                ],
            )?;
            let id = text(&p["id"]);
            expect(
                identifier(id)
                    && w["evidence"][id].is_null()
                    && present(&p["command"])
                    && present(&p["result"])
                    && matches!(
                        text(&p["outcome"]),
                        "passed" | "failed" | "interrupted" | "blocked" | "not_run"
                    )
                    && p["environment"].is_object(),
                "invalid_evidence",
            )?;
            w["evidence"][id] = p.clone();
            w["evidence"][id]["observed_at"] = at.into();
        }
        _ => return Err(Fault::forbidden("command_not_allowed")),
    }
    w["revision"] = revision.into();
    w["updated_at"] = at.into();
    validate(&w)?;
    Ok(w)
}
