use super::*;
impl Transition<'_> {
    pub(super) fn check_document(&self, reference: &Value) -> Result<()> {
        if !rows(&self.state["facts"]["documents"])
            .iter()
            .any(|d| d["ref"] == *reference)
        {
            return Err(Fault::missing("revision_not_found"));
        }
        Ok(())
    }
    pub(super) fn artifacts(&self, list: &Value) -> Result<()> {
        for item in rows(list) {
            if item["kind"] == "document" {
                self.check_document(&item["ref"])?
            }
        }
        Ok(())
    }
    pub(super) fn document(&mut self, input: &Value, purpose: &str) -> Result<Value> {
        let id = string(&input["document_id"]);
        let previous = &self.state["document_heads"][id];
        let revision = previous["ref"]["revision"].as_u64().unwrap_or(0);
        if input["expected_document_revision"] != revision {
            return Err(Fault::conflict("document_revision_conflict"));
        }
        let content = string(&input["content"]);
        if content.len() > 256000 {
            return Err(Fault::limit());
        }
        if !previous.is_null() && previous["purpose"] != purpose {
            return Err(Fault::conflict("document_role_conflict"));
        }
        let next = increment(revision)?;
        let reference =
            json!({"document_id":id,"revision":next,"content_hash":board_wire::digest(content)});
        self.state["document_heads"][id] = json!({"ref":reference,"purpose":purpose});
        let mut record = json!({"workflow_ref":self.state["workflow_ref"],"ref":reference,"created_at":self.at,"actor":self.access.actor});
        self.fact("documents", record.clone())?;
        record["content"] = content.into();
        self.documents.push(record);
        self.effect("document", id, next);
        Ok(reference)
    }

    pub(super) fn save_evidence(&mut self, evidence: &Value) -> Result<()> {
        if !unique(rows(evidence).iter().map(|item| string(&item["id"]))) {
            return Err(Fault::invalid("invalid_evidence"));
        }
        for item in rows(evidence) {
            self.artifacts(&item["artifact_refs"])?;
            if let Some(prior) = rows(&self.state["facts"]["evidence"])
                .iter()
                .find(|e| e["id"] == item["id"])
            {
                if prior != item {
                    return Err(Fault::conflict("evidence_exists"));
                }
            } else {
                self.fact("evidence", item.clone())?
            }
        }
        Ok(())
    }
    pub(super) fn handoff(&mut self, task: &Value, handoff: &Value) -> Result<()> {
        self.artifacts(&handoff["artifact_refs"])?;
        let id = self.generated("handoff")?;
        self.fact(
            "handoffs",
            json!({"id":id,"task_id":task,"actor":self.access.actor,"created_at":self.at,
            "workflow_revision":self.next,"handoff":handoff}),
        )?;
        self.state["latest_handoff_id"] = json!(id);
        self.effect("handoff", &id, 1);
        Ok(())
    }

    pub(super) fn can_decide(&self, d: &Value) -> Result<()> {
        let required = &d["required_decider"];
        let valid = if required["kind"] == "human" {
            self.access.actor["kind"] == "human"
        } else {
            self.access.actor["subject_id"] == required["subject_id"]
        };
        if !self.access.can("decide") || !valid {
            return Err(Fault::forbidden("decision_actor_mismatch"));
        }
        Ok(())
    }
    pub(super) fn write_decision(&mut self, d: Value) -> Result<()> {
        let id = string(&d["id"]);
        self.effect("decision", id, d["revision"].as_u64().ok_or_else(storage)?);
        self.state["decisions"][id] = d.clone();
        self.fact("decision_revisions", d)
    }
    pub(super) fn record(&mut self, name: &str, p: &Value) -> Result<()> {
        let id = string(&p["decision_id"]);
        match name {
            "decision.open" => {
                if self.state["decisions"].get(id).is_some() {
                    return Err(Fault::conflict("decision_exists"));
                }
                for item in rows(&p["blocks"]["task_ids"]) {
                    self.task(string(item))?;
                }
                for doc in rows(&p["basis"]) {
                    self.check_document(doc)?
                }
                self.write_decision(json!({"id":id,"revision":1,"question":p["question"],"options":p["options"],
                    "required_decider":p["required_decider"],"blocks":p["blocks"],"basis":p["basis"],"status":"pending","resolution":null}))
            }
            "decision.resolve" => {
                let mut d = self.decision(id)?.clone();
                if p["expected_decision_revision"] != d["revision"] || p["basis"] != d["basis"] {
                    return Err(Fault::conflict("decision_revision_conflict"));
                }
                self.can_decide(&d)?;
                if d["status"] != "pending" {
                    return Err(Fault::conflict("decision_already_resolved"));
                }
                d["revision"] = increment(d["revision"].as_u64().ok_or_else(storage)?)?.into();
                d["status"] = if p["outcome"] == "waived" {
                    "waived"
                } else {
                    "decided"
                }
                .into();
                d["resolution"] = json!({"outcome":d["status"],"value":p["value"],"reason":p["reason"],"actor":self.access.actor,"decided_at":self.at});
                self.write_decision(d)
            }
            "checkpoint.append" => {
                for r in rows(&p["document_refs"]) {
                    self.check_document(r)?
                }
                let id = self.generated("checkpoint")?;
                let mut checkpoint = p.clone();
                checkpoint["id"] = json!(id);
                checkpoint["actor"] = self.access.actor.clone();
                checkpoint["created_at"] = self.at.into();
                checkpoint["workflow_revision"] = self.next.into();
                self.fact("checkpoints", checkpoint)?;
                self.effect("checkpoint", &id, 1);
                Ok(())
            }
            "handoff.record" => {
                if let Some(task) = p["task_id"].as_str() {
                    self.task(task)?;
                }
                self.handoff(&p["task_id"], &p["handoff"])
            }
            _ => Err(Fault::invalid("invalid_command")),
        }
    }
}
