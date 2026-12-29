use super::*;
use std::collections::HashSet;

impl Transition<'_> {
    fn assignment(&self, task: &Value, provided: &Value, manager: bool) -> Result<()> {
        let a = &task["assignment"];
        let reference = &a["ref"];
        if a.is_null()
            || provided.is_null()
            || provided["assignment_id"] != reference["assignment_id"]
            || provided["generation"] != reference["generation"]
        {
            return Err(Fault::conflict("assignment_expired"));
        }
        if provided["definition_revision"] != task["definition_revision"] {
            return Err(Fault::conflict("definition_conflict"));
        }
        if a["actor"] != self.access.actor && !(manager && self.access.can("manage")) {
            return Err(Fault::forbidden("assignment_actor_mismatch"));
        }
        Ok(())
    }
    pub(super) fn close_assignment(&mut self, t: &mut Value, outcome: &str) -> Result<()> {
        let mut assignment = t["assignment"].take();
        let reference = &assignment["ref"];
        self.effect(
            "assignment",
            string(&reference["assignment_id"]),
            reference["generation"].as_u64().ok_or_else(storage)?,
        );
        assignment["task_id"] = t["id"].clone();
        assignment["status"] = outcome.into();
        assignment["ended_at"] = self.at.into();
        assignment["ended_by"] = self.access.actor.clone();
        assignment["workflow_revision"] = self.next.into();
        self.fact("assignments", assignment)
    }
    fn claim(&mut self, t: &mut Value, p: &Value) -> Result<()> {
        if self.state["status"] != "active" || !ready(&self.state, t) {
            return Err(Fault::conflict("task_not_ready"));
        }
        if p["expected_definition_revision"] != t["definition_revision"] {
            return Err(Fault::conflict("definition_conflict"));
        }
        let generation = increment(t["generation"].as_u64().ok_or_else(storage)?)?;
        let id = self.generated("assignment")?;
        if values(&self.state["tasks"]).any(|t| t["assignment"]["ref"]["assignment_id"] == id) {
            return Err(Fault::new("duplicate_generated_id", "unavailable"));
        }
        let mut a = json!({"ref":{"assignment_id":id,"generation":generation,"definition_revision":t["definition_revision"]},
            "actor":self.access.actor,"plan_basis":t["definition"]["plan_basis"],"session":p["session"],"started_at":self.at});
        t["assignment"] = a.clone();
        t["status"] = "in_progress".into();
        t["generation"] = generation.into();
        a["task_id"] = t["id"].clone();
        a["status"] = "active".into();
        a["ended_at"] = Value::Null;
        a["ended_by"] = Value::Null;
        a["workflow_revision"] = self.next.into();
        self.fact("assignments", a)?;
        self.effect("assignment", &id, generation);
        Ok(())
    }
    fn complete_task(&mut self, t: &mut Value, result: &Value) -> Result<()> {
        if !blocking(&self.state, t)?.is_empty() {
            return Err(Fault::conflict("decision_required"));
        }
        let d = &t["definition"];
        let expected = rows(&d["completion_criteria"]).len();
        let criteria = rows(&result["criterion_results"]);
        let mut seen = HashSet::new();
        if criteria.len() != expected
            || criteria.iter().any(|c| {
                c["outcome"] != "satisfied"
                    || c["criterion_index"]
                        .as_u64()
                        .is_none_or(|i| i >= expected as u64 || !seen.insert(i))
            })
        {
            return Err(Fault::conflict("incomplete_criteria"));
        }
        self.artifacts(&result["artifacts"])?;
        self.save_evidence(&result["evidence"])?;
        for id in criteria.iter().flat_map(|c| rows(&c["evidence_ids"])) {
            if !rows(&self.state["facts"]["evidence"])
                .iter()
                .any(|e| e["id"] == *id)
            {
                return Err(Fault::invalid("invalid_evidence_reference"));
            }
        }
        if !rows(&d["expected_artifacts"]).is_empty() && rows(&result["artifacts"]).is_empty() {
            return Err(Fault::invalid("missing_required_artifacts"));
        }
        let mut saved = result.clone();
        saved["definition_revision"] = t["definition_revision"].clone();
        saved["plan_basis"] = d["plan_basis"].clone();
        saved["actor"] = self.access.actor.clone();
        saved["completed_at"] = self.at.into();
        t["result"] = saved;
        self.close_assignment(t, "completed")?;
        t["status"] = "completed".into();
        Ok(())
    }
    pub(super) fn update_task(&mut self, name: &str, p: &Value) -> Result<()> {
        let id = string(&p["task_id"]);
        let mut t = self.task(id)?.clone();
        if name != "task.claim" && terminal(&t) {
            return Err(Fault::conflict("terminal_task"));
        }
        match name {
            "task.claim" => self.claim(&mut t, p)?,
            "task.unblock" => {
                if t["status"] != "blocked" || !t["assignment"].is_null() {
                    return Err(Fault::conflict("illegal_transition"));
                }
                t["status"] = "pending".into();
                t["unblock_resolution"] = p["resolution"].clone();
            }
            "task.cancel" => {
                if !t["assignment"].is_null() {
                    if p["assignment"].is_null() || p["handoff"].is_null() {
                        return Err(Fault::invalid("handoff_required"));
                    }
                    self.assignment(&t, &p["assignment"], true)?;
                    self.handoff(&t["id"], &p["handoff"])?;
                    self.close_assignment(&mut t, "cancelled")?;
                } else if p.get("assignment") != Some(&Value::Null) {
                    return Err(Fault::conflict("assignment_expired"));
                }
                t["status"] = "cancelled".into();
                t["cancel_reason"] = p["reason"].clone();
            }
            _ => {
                if !matches!(string(&self.state["status"]), "active" | "paused") {
                    return Err(Fault::conflict("illegal_transition"));
                }
                self.assignment(
                    &t,
                    &p["assignment"],
                    matches!(name, "task.release" | "task.block"),
                )?;
                match name {
                    "task.progress" => {
                        self.save_evidence(&p["evidence"])?;
                        let evidence: Vec<_> =
                            rows(&p["evidence"]).iter().map(|e| &e["id"]).collect();
                        t["progress"] = json!({"summary":p["summary"],"evidence_ids":evidence,"actor":self.access.actor,"at":self.at});
                    }
                    "task.complete" => self.complete_task(&mut t, &p["result"])?,
                    "task.block" | "task.release" => {
                        let block = name == "task.block";
                        self.handoff(&t["id"], &p["handoff"])?;
                        self.close_assignment(&mut t, if block { "blocked" } else { "released" })?;
                        t["status"] = if block { "blocked" } else { "pending" }.into();
                        if !string(&p["reason"]).is_empty() {
                            t["block_reason"] = p["reason"].clone()
                        }
                    }
                    _ => return Err(Fault::invalid("invalid_command")),
                }
            }
        }
        self.effect(
            "task",
            id,
            t["definition_revision"].as_u64().ok_or_else(storage)?,
        );
        self.state["tasks"][id] = t;
        Ok(())
    }
}
