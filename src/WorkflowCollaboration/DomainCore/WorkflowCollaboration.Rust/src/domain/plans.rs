use super::*;
use std::collections::HashSet;

pub(super) fn validate_dependencies(tasks: &Value) -> Result<()> {
    fn visit<'a>(
        tasks: &'a Value,
        id: &'a str,
        visiting: &mut HashSet<&'a str>,
        done: &mut HashSet<&'a str>,
    ) -> Result<()> {
        if done.contains(id) {
            return Ok(());
        }
        let task = tasks.get(id).ok_or(Fault::invalid("invalid_dependency"))?;
        if !visiting.insert(id) {
            return Err(Fault::invalid("dependency_cycle"));
        }
        for dep in rows(&task["definition"]["dependencies"]) {
            if dep == id {
                return Err(Fault::invalid("invalid_dependency"));
            }
            visit(tasks, string(dep), visiting, done)?;
        }
        visiting.remove(id);
        done.insert(id);
        Ok(())
    }
    let (mut visiting, mut done) = (HashSet::new(), HashSet::new());
    for task in values(tasks) {
        visit(tasks, string(&task["id"]), &mut visiting, &mut done)?
    }
    Ok(())
}

fn docs(definition: &Value) -> Vec<&Value> {
    let mut list = vec![];
    if !definition["plan_basis"].is_null() {
        list.push(&definition["plan_basis"])
    }
    list.extend(
        rows(&definition["inputs"])
            .iter()
            .filter(|i| i["kind"] == "document")
            .map(|i| &i["ref"]),
    );
    list
}

impl Transition<'_> {
    fn definition(&mut self, d: &Value) -> Result<()> {
        let id = string(&d["id"]);
        let old = &self.state["tasks"][id];
        let revision = increment(old["definition_revision"].as_u64().unwrap_or_default())?;
        let task = json!({"id":id,"definition":d,"definition_revision":revision,"status":old["status"].as_str().unwrap_or("pending"),
            "generation":old["generation"].as_u64().unwrap_or_default(),"assignment":null,"result":null,"progress":old["progress"]});
        self.state["tasks"][id] = task;
        self.fact("task_definitions",json!({"task_id":id,"definition_revision":revision,"definition":d,"created_at":self.at,"actor":self.access.actor}))?;
        self.effect("task", id, revision);
        Ok(())
    }
    fn revise_decision(&mut self, action: &Value) -> Result<()> {
        let mut d = self.decision(string(&action["decision_id"]))?.clone();
        if d["revision"] != action["expected_decision_revision"] {
            return Err(Fault::conflict("decision_revision_conflict"));
        }
        for doc in rows(&action["basis"]) {
            self.check_document(doc)?
        }
        let mode = string(&action["action"]);
        if mode != "reconsider" {
            self.can_decide(&d)?
        }
        if mode == "carry_forward" && d["status"] != "decided" {
            return Err(Fault::conflict("decision_required"));
        }
        d["revision"] = increment(d["revision"].as_u64().ok_or_else(storage)?)?.into();
        d["basis"] = action["basis"].clone();
        d["status"] = match mode {
            "reconsider" => "pending",
            "waive" => "waived",
            _ => "decided",
        }
        .into();
        d["resolution"] = if mode == "reconsider" {
            Value::Null
        } else {
            json!({"outcome":d["status"],"value":if mode=="waive"{&Value::Null}else{&d["resolution"]["value"]},
                "reason":action["reason"],"actor":self.access.actor,"decided_at":self.at})
        };
        self.write_decision(d)
    }
    fn requirements(&mut self, p: &Value) -> Result<()> {
        let reqs = rows(&p["completion_requirements"]);
        let dispositions = rows(&p["requirement_dispositions"]);
        let invalid = || Fault::invalid("invalid_requirements");
        if !unique(reqs.iter().map(|r| string(&r["id"])))
            || !unique(dispositions.iter().map(|d| string(&d["requirement_id"])))
        {
            return Err(invalid());
        }
        if rows(&self.state["completion_requirements"])
            .iter()
            .any(|r| !reqs.contains(r))
        {
            return Err(Fault::conflict("requirement_history_required"));
        }
        if self.state["requirement_dispositions"] != p["requirement_dispositions"] {
            self.access.require("change_scope")?
        }
        for r in reqs {
            let tasks = rows(&r["task_ids"]);
            let docs = rows(&r["document_refs"]);
            if tasks.is_empty() && docs.is_empty() {
                return Err(invalid());
            }
            for id in tasks {
                self.task(string(id))?;
            }
            for d in docs {
                self.check_document(d)?
            }
        }
        for d in dispositions {
            if !reqs.iter().any(|r| r["id"] == d["requirement_id"]) {
                return Err(invalid());
            }
            if d["kind"] == "follow_up"
                && (d["follow_up_ref"].is_null() || d["follow_up_ref"] == "")
            {
                return Err(Fault::invalid("missing_follow_up"));
            }
        }
        if reqs.is_empty() && values(&self.state["tasks"]).next().is_some() {
            return Err(invalid());
        }
        self.state["completion_requirements"] = p["completion_requirements"].clone();
        self.state["requirement_dispositions"] = p["requirement_dispositions"].clone();
        Ok(())
    }

    fn basis(&mut self, p: &Value, changed: &HashSet<&str>, unaffected: &[Value]) -> Result<Value> {
        let impact = || Fault::invalid("undeclared_execution_change");
        let actions = rows(&p["decision_dispositions"]);
        let disposition_changed =
            p["requirement_dispositions"] != self.state["requirement_dispositions"];
        if p["execution_impact"] == "none"
            && (!changed.is_empty()
                || !actions.is_empty()
                || p["completion_requirements"] != self.state["completion_requirements"]
                || disposition_changed)
        {
            return Err(impact());
        }
        if p["plan"].is_null() {
            if changed.is_empty()
                || rows(&p["task_changes"]).iter().any(|c| c["kind"] != "add")
                || !actions.is_empty()
                || disposition_changed
            {
                return Err(Fault::invalid("invalid_task_changes"));
            }
            for r in rows(&p["completion_requirements"]) {
                if !rows(&self.state["completion_requirements"]).contains(r)
                    && (!rows(&r["document_refs"]).is_empty()
                        || rows(&r["task_ids"])
                            .iter()
                            .any(|i| !changed.contains(string(i))))
                {
                    return Err(Fault::invalid("invalid_requirements"));
                }
            }
            return Ok(self.state["plan"].clone());
        }
        let plan = self.document(&p["plan"], "plan")?;
        if self.state["plan"].is_null() && !unaffected.is_empty() {
            if p["execution_impact"] != "declared" {
                return Err(impact());
            }
            for id in unaffected {
                let old = self.task(string(id))?;
                let mut d = old["definition"].clone();
                if !d["plan_basis"].is_null() || !old["assignment"].is_null() {
                    return Err(Fault::invalid("invalid_plan_basis"));
                }
                d["plan_basis"] = plan.clone();
                self.definition(&d)?;
            }
        }
        Ok(plan)
    }

    pub(super) fn revise(&mut self, p: &Value) -> Result<()> {
        let changes = rows(&p["task_changes"]);
        let unaffected = rows(&p["unaffected_task_ids"]);
        let changed: HashSet<_> = changes
            .iter()
            .map(|c| string(&c["definition"]["id"]))
            .collect();
        let untouched: HashSet<_> = unaffected.iter().map(string).collect();
        let invalid = || Fault::invalid("invalid_task_changes");
        if changed.len() != changes.len()
            || untouched.len() != unaffected.len()
            || !changed.is_disjoint(&untouched)
        {
            return Err(invalid());
        }
        for t in values(&self.state["tasks"]).filter(|t| !terminal(t)) {
            let id = string(&t["id"]);
            if !changed.contains(id) && !untouched.contains(id) {
                return Err(Fault::invalid("missing_task_disposition"));
            }
        }
        if untouched
            .iter()
            .any(|id| self.state["tasks"].get(id).is_none_or(terminal))
        {
            return Err(invalid());
        }
        let plan = self.basis(p, &changed, unaffected)?;
        let mut reconsider = HashSet::new();
        let mut removed = HashSet::new();
        for change in changes {
            let d = &change["definition"];
            let id = string(&d["id"]);
            if d["plan_basis"] != plan {
                return Err(Fault::invalid("invalid_plan_basis"));
            }
            if change["kind"] == "add" {
                if self.state["tasks"].get(id).is_some() {
                    return Err(Fault::conflict("task_exists"));
                }
            } else {
                let prior = self.task(id)?;
                if terminal(prior) {
                    return Err(Fault::conflict("terminal_task"));
                }
                if !prior["assignment"].is_null() {
                    return Err(Fault::conflict("active_assignment"));
                }
                if change["expected_definition_revision"] != prior["definition_revision"] {
                    return Err(Fault::conflict("definition_conflict"));
                }
                let old = &prior["definition"];
                for q in rows(&old["decision_ids"]) {
                    if !rows(&d["decision_ids"]).contains(q) {
                        removed.insert(string(q).to_string());
                    }
                }
                let (old_docs, new_docs) = (docs(old), docs(d));
                for q in values(&self.state["decisions"]) {
                    if (rows(&q["blocks"]["task_ids"]).contains(&prior["id"])
                        || rows(&old["decision_ids"]).contains(&q["id"]))
                        && rows(&q["basis"])
                            .iter()
                            .any(|b| old_docs.contains(&b) && !new_docs.contains(&b))
                    {
                        reconsider.insert(string(&q["id"]).to_string());
                    }
                }
            }
            for doc in docs(d) {
                self.check_document(doc)?
            }
            for q in rows(&d["decision_ids"]) {
                self.decision(string(q))?;
            }
            self.definition(d)?;
        }
        let actions = rows(&p["decision_dispositions"]);
        if !unique(actions.iter().map(|a| string(&a["decision_id"]))) {
            return Err(Fault::invalid("invalid_decision_dispositions"));
        }
        if reconsider
            .iter()
            .any(|id| !actions.iter().any(|a| a["decision_id"] == *id))
            || removed.iter().any(|id| {
                !actions
                    .iter()
                    .any(|a| a["decision_id"] == *id && a["action"] == "waive")
            })
        {
            return Err(Fault::conflict("decision_disposition_required"));
        }
        for action in actions {
            self.revise_decision(action)?
        }
        self.requirements(p)?;
        self.state["plan"] = plan;
        Ok(())
    }
}
