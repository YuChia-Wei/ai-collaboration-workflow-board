//! Synthetic bearer-bound workflows, separate from the personal framework-board/1 model.
mod validate;
use super::{application::*, *};
use base64::{Engine, engine::general_purpose::STANDARD};
use std::collections::{BTreeMap, HashSet};

fn check(ok: bool, code: &'static str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(Fault::invalid(code))
    }
}
fn has(v: &Value, keys: &[&str]) -> bool {
    keys.iter().all(|k| v.get(k).is_some())
}
fn non_empty(v: &Value, keys: &[&str]) -> bool {
    keys.iter().all(|k| present(&v[k]))
}
fn unique(v: &Value) -> bool {
    let mut seen = HashSet::new();
    texts(v) && rows(v).iter().all(|s| seen.insert(text(s)))
}
fn default(v: &mut Value, key: &str, fallback: Value) {
    if v.get(key).is_none() {
        v[key] = fallback
    }
}
fn transition(target: &mut Value, p: &Value) -> Result<()> {
    if let Some(new) = p.get("status") {
        check(
            matches!(
                (text(&target["status"]), text(new)),
                ("planned" | "blocked", "active") | ("active", "blocked" | "completed")
            ),
            "illegal_transition",
        )?;
    }
    merge(target, p)
}
pub(super) fn apply(
    c: &Command<'_>,
    old: Option<Value>,
    at: &str,
    revision: u64,
    authored: bool,
    blobs: &mut BTreeMap<String, Vec<u8>>,
) -> Result<Value> {
    let p = &c.input["payload"];
    let mut w = old.unwrap_or_default();
    match c.kind {
        "create_workflow" => {
            check(
                has(
                    p,
                    &[
                        "title",
                        "goal",
                        "authorized_scope",
                        "source",
                        "policy_version",
                        "template_version",
                        "next_step",
                        "next_owner",
                    ],
                ),
                "missing_field",
            )?;
            w = p.clone();
            merge(
                &mut w,
                &record!({"id":c.workflow,"namespace":&c.access.namespace,"status":"planned","steps":record!({}),"documents":record!({}),"logs":[],"evidence":record!({}),"handoffs":[]}),
            )?;
            for key in ["required_documents", "external_links", "limitations"] {
                default(&mut w, key, record!([]))
            }
            default(&mut w, "legacy_mapping", record!({}));
        }
        "update_workflow" => {
            check(
                fields(
                    p,
                    &[
                        "status",
                        "next_step",
                        "next_owner",
                        "limitations",
                        "required_documents",
                        "blockers",
                    ],
                ),
                "invalid_workflow_fields",
            )?;
            transition(&mut w, p)?;
        }
        "add_step" => {
            let id = text(&p["id"]);
            check(
                p["id"].is_string() && w["steps"].get(id).is_none(),
                "invalid_or_duplicate_step",
            )?;
            check(
                has(p, &["order", "owner_skill", "title"]),
                "missing_step_fields",
            )?;
            let mut step = p.clone();
            merge(
                &mut step,
                &record!({"status":"planned","blockers":[],"result":Value::Null,"evidence_ids":[]}),
            )?;
            w["steps"][id] = step;
        }
        "update_step" => {
            let id = text(&p["id"]);
            check(w["steps"][id].is_object(), "step_not_found")?;
            check(
                fields(p, &["id", "status", "blockers", "result", "evidence_ids"]),
                "invalid_step_fields",
            )?;
            transition(&mut w["steps"][id], p)?;
        }
        "document" => document(&mut w, p, at)?,
        "log" | "handoff" => {
            let mut entry = p.clone();
            entry["at"] = at.into();
            if c.kind == "log" {
                check(p["text"].is_string(), "missing_log")?;
                push(&mut w["logs"], entry)?;
            } else {
                check(
                    has(
                        p,
                        &[
                            "next_step",
                            "next_owner",
                            "blockers",
                            "failures",
                            "limitations",
                        ],
                    ),
                    "incomplete_handoff",
                )?;
                push(&mut w["handoffs"], entry)?;
                w["next_step"] = p["next_step"].clone();
                w["next_owner"] = p["next_owner"].clone();
            }
        }
        "evidence" => {
            validate::evidence(p)?;
            let id = text(&p["id"]);
            check(
                w["evidence"].get(id).is_none(),
                "invalid_or_duplicate_evidence",
            )?;
            let mut item = p.clone();
            let payload = item
                .as_object_mut()
                .unwrap()
                .shift_remove("blob_base64")
                .unwrap_or_else(|| record!(""));
            let bytes = STANDARD
                .decode(payload.as_str().ok_or(Fault::invalid("invalid_blob"))?)
                .map_err(|_| Fault::invalid("invalid_blob"))?;
            if bytes.len() > 1_048_576 {
                return Err(Fault::new("blob_too_large", "limit_exceeded"));
            }
            let hash = hex(&bytes);
            item["blob_hash"] = hash.clone().into();
            item["observed_at"] = at.into();
            blobs.insert(hash, bytes);
            w["evidence"][id] = item;
        }
        "approve" => {
            let id = text(&p["document_id"]);
            let doc = &w["documents"][id];
            let last = approval_target(doc, authored)?;
            let entry = record!({"document_id":id,"revision":&last["revision"],"principal":&c.access.principal,"at":at});
            default(&mut w, "approvals", record!([]));
            push(&mut w["approvals"], entry)?;
        }
        _ => return Err(Fault::forbidden("unsupported_command")),
    }
    w["revision"] = revision.into();
    validate::workflow(&w)?;
    Ok(w)
}
fn approval_target(doc: &Value, authored: bool) -> Result<&Value> {
    check(doc.is_object(), "document_not_found")?;
    let last = rows(&doc["revisions"])
        .last()
        .filter(|r| r["final"] == true)
        .ok_or(Fault::invalid("not_final"))?;
    if authored {
        return Err(Fault::forbidden("independent_approval_required"));
    }
    Ok(last)
}

/// Workflow-wide authorship applies even when a different person wrote the
/// selected revision. Compute eligibility from one consistent history. The
/// writer checks it again inside the transaction that stores the decision.
pub fn document_review(access: &Access, mut workflow: Value, history: &[Value]) -> Result<Value> {
    access.require("read")?;
    access.require("approve")?;
    if access.human || workflow["namespace"] != access.namespace {
        return Err(Fault::forbidden("forbidden"));
    }
    validate::workflow(&workflow)?;
    check(workflow["revision"] == history.len(), "event_revision_gap")?;
    let mut authors = std::collections::BTreeSet::new();
    for (index, event) in history.iter().enumerate() {
        check(
            event["workflow_id"] == workflow["id"]
                && event["namespace"] == access.namespace
                && event["before_revision"] == index
                && event["after_revision"] == index + 1,
            "event_revision_gap",
        )?;
        if require(&event["command"]["type"])? == "document" {
            authors.insert(require(&event["principal"])?);
        }
    }
    let authored = authors.contains(access.principal.as_str());
    for doc in workflow["documents"]
        .as_object_mut()
        .ok_or(Fault::invalid("invalid_document"))?
        .values_mut()
    {
        doc["can_approve"] = approval_target(doc, authored).is_ok().into();
    }
    workflow["document_authors"] = authors.into_iter().collect::<Vec<_>>().into();
    Ok(workflow)
}

fn document(w: &mut Value, p: &Value, at: &str) -> Result<()> {
    let id = text(&p["id"]);
    check(!id.is_empty(), "missing_document_id")?;
    let action = text(&p["action"]);
    check(
        matches!(action, "create" | "revise" | "rename" | "archive"),
        "invalid_document_action",
    )?;
    let required = rows(&w["required_documents"]).iter().any(|x| x == id);
    if action == "create" {
        check(w["documents"].get(id).is_none(), "document_exists")?;
        check(
            p["step_id"].is_null() || w["steps"].get(text(&p["step_id"])).is_some(),
            "step_not_found",
        )?;
        let mut doc = record!({"id":id,"name":id,"kind":"markdown","step_id":&p["step_id"],"required":false,"deleted":false,"revisions":[]});
        for k in ["name", "kind", "required"] {
            if let Some(value) = p.get(k) {
                doc[k] = value.clone()
            }
        }
        if doc["required"] == true && !required {
            push(&mut w["required_documents"], id.into())?
        }
        w["documents"][id] = doc;
    } else {
        check(w["documents"][id]["deleted"] == false, "document_not_found")?;
        if action == "rename" {
            check(p["name"].is_string(), "missing_name")?;
            w["documents"][id]["name"] = p["name"].clone();
            return Ok(());
        }
        if action == "archive" {
            check(!required, "required_document_archive_forbidden")?;
            w["documents"][id]["deleted"] = true.into();
            w["documents"][id]["deleted_at"] = at.into();
            return Ok(());
        }
    }
    let content = p["content"]
        .as_str()
        .ok_or(Fault::invalid("missing_content"))?;
    let revs = &mut w["documents"][id]["revisions"];
    let prev = rows(revs).len();
    if rows(revs).last().is_some_and(|r| r["final"] == true) {
        check(
            validate::successor(&p["relation"]),
            "final_requires_successor",
        )?;
    }
    let mut revision = record!({"revision":prev+1,"previous":(prev>0).then_some(prev),"content":content,
        "hash":hex(content),"final":false,"relation":&p["relation"],"finding_ids":[],"decision_ids":[],"created_at":at});
    for k in ["final", "finding_ids", "decision_ids"] {
        if let Some(value) = p.get(k) {
            revision[k] = value.clone()
        }
    }
    push(revs, revision)
}
