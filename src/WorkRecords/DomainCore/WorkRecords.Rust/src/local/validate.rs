use super::*;

pub(super) fn evidence(v: &Value) -> Result<()> {
    check(
        non_empty(v, &["id", "command", "result", "source_commit"]),
        "invalid_evidence_content",
    )?;
    check(
        matches!(
            text(&v["outcome"]),
            "passed" | "failed" | "interrupted" | "blocked"
        ),
        "invalid_evidence_outcome",
    )?;
    check(
        v["environment"].as_object().is_some_and(|env| {
            !env.is_empty()
                && env.iter().all(|(k, v)| {
                    !k.trim().is_empty()
                        && (present(v) || v.is_boolean() || v.number().is_some_and(f64::is_finite))
                })
        }),
        "invalid_evidence_environment",
    )
}
fn valid_status(v: &Value) -> bool {
    matches!(text(v), "planned" | "active" | "blocked" | "completed")
}
pub(super) fn successor(r: &Value) -> bool {
    matches!(text(r), "erratum" | "addendum" | "successor")
}
fn document(w: &Value, id: &str, d: &Value) -> Result<()> {
    check(
        !id.trim().is_empty() && d["id"] == id && non_empty(d, &["name", "kind"]),
        "invalid_document_identity",
    )?;
    check(
        d["deleted"].is_boolean()
            && d["required"].is_boolean()
            && (d["step_id"].is_null() || w["steps"].get(text(&d["step_id"])).is_some()),
        "invalid_document_relationship",
    )?;
    let revs = rows(&d["revisions"]);
    check(!revs.is_empty(), "invalid_document_revisions")?;
    check(
        d["required"] != true || rows(&w["required_documents"]).iter().any(|s| s == id),
        "required_index_mismatch",
    )?;
    check(
        d["deleted"] != true || present(&d["deleted_at"]),
        "invalid_tombstone",
    )?;
    for (i, r) in revs.iter().enumerate() {
        check(
            r["revision"] == i + 1 && r["previous"] == record!((i > 0).then_some(i)),
            "invalid_revision_chain",
        )?;
        check(
            r["content"].as_str().is_some_and(|s| hex(s) == r["hash"])
                && r["final"].is_boolean()
                && present(&r["created_at"]),
            "invalid_revision_content",
        )?;
        check(
            unique(&r["finding_ids"]) && unique(&r["decision_ids"]),
            "invalid_revision_ids",
        )?;
        check(
            r["relation"].is_null() || r["relation"] == "derived" || successor(&r["relation"]),
            "invalid_revision_relation",
        )?;
        if i > 0 && revs[i - 1]["final"] == true {
            check(successor(&r["relation"]), "final_requires_successor")?
        }
    }
    Ok(())
}
pub(super) fn workflow(w: &Value) -> Result<()> {
    check(
        non_empty(
            w,
            &[
                "id",
                "namespace",
                "title",
                "goal",
                "authorized_scope",
                "policy_version",
                "template_version",
                "next_step",
                "next_owner",
            ],
        ),
        "invalid_workflow_field",
    )?;
    check(
        non_empty(&w["source"], &["repo", "commit", "branch"]),
        "invalid_source_provenance",
    )?;
    check(
        valid_status(&w["status"]) && w["revision"].as_u64().is_some(),
        "invalid_workflow_lifecycle",
    )?;
    check(
        unique(&w["required_documents"]),
        "invalid_required_documents",
    )?;
    check(
        w["legacy_mapping"].is_object() && w["external_links"].is_array(),
        "invalid_source_mapping",
    )?;
    let collection = |k: &str| {
        w[k].as_object()
            .ok_or(Fault::invalid("invalid_record_collections"))
    };
    let steps = collection("steps")?;
    let documents = collection("documents")?;
    let attachments = collection("evidence")?;
    for (id, item) in attachments {
        evidence(item)?;
        check(
            item["id"] == *id && non_empty(item, &["blob_hash", "observed_at"]),
            "invalid_evidence_relationship",
        )?;
    }
    for (id, t) in steps {
        check(
            !id.trim().is_empty() && t["id"] == *id,
            "invalid_step_identity",
        )?;
        check(
            valid_status(&t["status"])
                && t["order"].as_i64().is_some_and(|n| n >= 0)
                && non_empty(t, &["title", "owner_skill"]),
            "invalid_step_fields",
        )?;
        let links = &t["evidence_ids"];
        check(
            unique(links)
                && rows(links)
                    .iter()
                    .all(|id| attachments.contains_key(text(id))),
            "invalid_step_relationship",
        )?;
        check(texts(&t["blockers"]), "invalid_step_blockers")?;
        check(
            t["result"].is_null() || t["result"].is_string(),
            "invalid_step_result",
        )?;
        if t["status"] == "completed" {
            check(
                present(&t["result"]) && !rows(links).is_empty(),
                "missing_required_evidence",
            )?
        }
    }
    if w["status"] == "completed" {
        check(
            !steps.is_empty() && steps.values().all(|t| t["status"] == "completed"),
            "incomplete_steps",
        )?;
        check(
            rows(&w["required_documents"])
                .iter()
                .all(|k| w["documents"][text(k)]["deleted"] == false),
            "missing_required_documents",
        )?;
    }
    for (id, d) in documents {
        document(w, id, d)?
    }
    check(
        w["logs"].is_array()
            && rows(&w["logs"])
                .iter()
                .all(|l| non_empty(l, &["text", "at"])),
        "invalid_logs",
    )?;
    for handoff in rows(&w["handoffs"]) {
        check(
            non_empty(handoff, &["next_step", "next_owner", "at"])
                && ["blockers", "failures", "limitations"]
                    .iter()
                    .all(|k| texts(&handoff[k])),
            "invalid_handoff",
        )?;
    }
    check(texts(&w["limitations"]), "invalid_limitations")?;
    if let Some(a) = w.get("approvals") {
        check(a.is_array(), "invalid_approvals")?;
        for approval in rows(a) {
            let d = &w["documents"][text(&approval["document_id"])];
            check(
                non_empty(approval, &["principal", "at"])
                    && d.is_object()
                    && approval["revision"].as_i64().is_some(),
                "invalid_approval",
            )?;
            check(
                rows(&d["revisions"])
                    .iter()
                    .any(|r| r["revision"] == approval["revision"] && r["final"] == true),
                "invalid_approval_revision",
            )?;
        }
    }
    Ok(())
}
