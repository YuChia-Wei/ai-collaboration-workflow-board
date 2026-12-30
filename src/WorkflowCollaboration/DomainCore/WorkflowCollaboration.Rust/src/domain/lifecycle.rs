use super::*;

impl Transition<'_> {
    pub(super) fn lifecycle(&mut self, name: &str, p: &Value) -> Result<()> {
        let status = string(&self.state["status"]);
        match (name, status) {
            ("workflow.start", "draft") => {
                if self.state["plan"].is_null()
                    || !values(&self.state["tasks"]).any(|t| ready(&self.state, t))
                {
                    return Err(Fault::conflict("no_ready_task"));
                }
                self.state["status"] = "active".into();
            }
            ("workflow.pause", "active") => {
                self.state["status"] = "paused".into();
                self.state["pause_reason"] = p["reason"].clone();
            }
            ("workflow.resume", "paused") => {
                self.state["status"] = "active".into();
                self.state
                    .as_object_mut()
                    .ok_or_else(storage)?
                    .remove("pause_reason");
            }
            ("workflow.cancel", _) => {
                let mut tasks = self.state["tasks"].take();
                for (id, t) in tasks.as_object_mut().ok_or_else(storage)? {
                    if terminal(t) {
                        continue;
                    }
                    if !t["assignment"].is_null() {
                        self.close_assignment(t, "cancelled")?
                    }
                    t["status"] = "cancelled".into();
                    t["cancel_reason"] = p["reason"].clone();
                    self.effect(
                        "task",
                        id,
                        t["definition_revision"].as_u64().ok_or_else(storage)?,
                    );
                }
                self.state["tasks"] = tasks;
                self.state["status"] = "cancelled".into();
                self.state["result"] = json!({"reason":p["reason"],"remaining":p["remaining"],"actor":self.access.actor,"completed_at":self.at});
            }
            ("workflow.complete", "active" | "paused") => {
                self.validate_completion(p)?;
                self.state["status"] = "completed".into();
                self.state["result"] = p.clone();
                self.state["result"]["actor"] = self.access.actor.clone();
                self.state["result"]["completed_at"] = self.at.into();
            }
            _ => return Err(Fault::conflict("illegal_transition")),
        }
        Ok(())
    }
    fn validate_completion(&self, p: &Value) -> Result<()> {
        let tasks = &self.state["tasks"];
        if !values(tasks).any(|t| t["status"] == "completed")
            || values(tasks).any(|t| !terminal(t) || !t["assignment"].is_null())
        {
            return Err(Fault::conflict("incomplete_tasks"));
        }
        let requirements = rows(&self.state["completion_requirements"]);
        if requirements.is_empty() {
            return Err(Fault::conflict("incomplete_requirements"));
        }
        for r in requirements {
            if rows(&self.state["requirement_dispositions"])
                .iter()
                .any(|d| d["requirement_id"] == r["id"])
            {
                continue;
            }
            for id in rows(&r["task_ids"]) {
                if self.task(string(id))?["status"] != "completed" {
                    return Err(Fault::conflict("incomplete_requirements"));
                }
            }
            for doc in rows(&r["document_refs"]) {
                self.check_document(doc)?
            }
        }
        for q in values(&self.state["decisions"]).filter(|d| d["status"] == "pending") {
            if q["blocks"]["workflow_closure"] == true
                || !rows(&q["blocks"]["task_ids"]).is_empty()
                || values(tasks).any(|t| rows(&t["definition"]["decision_ids"]).contains(&q["id"]))
            {
                return Err(Fault::conflict("decision_required"));
            }
        }
        for doc in rows(&p["document_refs"]) {
            self.check_document(doc)?
        }
        Ok(())
    }
}
