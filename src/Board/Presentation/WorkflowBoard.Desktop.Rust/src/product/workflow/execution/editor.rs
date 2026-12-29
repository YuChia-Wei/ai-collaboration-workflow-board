use super::*;
use plan::PlanDraft;

pub(super) fn lines(s: &str) -> Vec<&str> {
    s.lines().map(str::trim).filter(|s| !s.is_empty()).collect()
}
pub(super) fn toggle(ui: &mut Ui, items: &mut Vec<String>, id: &str, label: &str) {
    let mut selected = items.iter().any(|i| i == id);
    if ui.checkbox(&mut selected, label).changed() {
        if selected {
            items.push(id.into())
        } else {
            items.retain(|i| i != id)
        }
    }
}
fn label(command: &str) -> &str {
    match command {
        "plan.revise" => "編輯執行計畫",
        "workflow.start" => "開始工作流",
        "workflow.resume" => "繼續工作流",
        "workflow.pause" => "暫停工作流",
        "workflow.complete" => "完成工作流",
        "workflow.cancel" => "取消工作流",
        "task.claim" => "認領任務",
        "task.release" => "交回任務",
        "task.block" => "標示受阻",
        "task.unblock" => "解除阻礙",
        "task.progress" => "回報進度",
        "task.complete" => "完成任務",
        "task.cancel" => "取消任務",
        "decision.open" => "新增決策",
        "decision.resolve" => "作成決策",
        "handoff.record" => "工作交接",
        "document.append" => "寫入文件",
        "checkpoint.append" => "記錄檢查點",
        _ => command,
    }
}
#[derive(Default)]
pub(super) struct Draft {
    command: &'static str,
    revision: i64,
    plan: Option<PlanDraft>,
    target: Value,
    summary: String,
    reason: String,
    next: String,
    completed: String,
    remaining: String,
    blockers: String,
    limits: String,
    evidence: String,
    outcome: String,
    artifact_ids: Vec<Value>,
    explanations: Vec<String>,
    task_ids: Vec<String>,
    closure: bool,
    waived: bool,
    stale: bool,
    document: String,
    purpose: String,
    options: String,
}
fn filled(s: &str) -> bool {
    !s.trim().is_empty()
}
impl Draft {
    pub(super) fn new(command: &'static str, view: &Value, target: Option<&Value>) -> Self {
        let target = target.cloned().unwrap_or_default();
        Self {
            command,
            revision: view["revision"].as_i64().unwrap_or_default(),
            plan: (command == "plan.revise").then(|| PlanDraft::new(view)),
            explanations: vec![
                String::new();
                rows(&target["definition"]["completion_criteria"]).len()
            ],
            purpose: "supporting".into(),
            outcome: "not_run".into(),
            target,
            ..Default::default()
        }
    }
    pub(super) fn reject(&mut self, reason: &str) {
        self.stale = matches!(
            reason,
            "revision_conflict"
                | "assignment_expired"
                | "definition_conflict"
                | "document_revision_conflict"
        )
    }
    fn need_handoff(&self) -> bool {
        matches!(
            self.command,
            "task.release" | "task.block" | "handoff.record"
        ) || (self.command == "task.cancel" && !self.target["assignment"].is_null())
    }
    fn fields(&mut self, ui: &mut Ui, state: &Value) -> bool {
        let mut ready = match self.command {
            "plan.revise" => return self.plan.as_mut().is_some_and(|p| p.show(ui, state)),
            "workflow.start" | "workflow.resume" | "task.claim" | "task.release"
            | "handoff.record" => true,
            "task.block" | "task.cancel" | "workflow.pause" | "workflow.cancel"
            | "task.unblock" => {
                field(
                    ui,
                    if self.command == "task.unblock" {
                        "解決方式"
                    } else {
                        "原因"
                    },
                    &mut self.reason,
                );
                if self.command == "workflow.cancel" {
                    area(ui, "尚未完成的工作", &mut self.remaining);
                    tag(ui, "將取消這個工作流尚未結束的所有任務。");
                }
                filled(&self.reason)
                    && (self.command != "workflow.cancel" || filled(&self.remaining))
            }
            "document.append" => {
                field(ui, "文件識別碼", &mut self.document);
                pick(
                    ui,
                    &mut self.purpose,
                    &[("supporting", "參考文件"), ("result", "成果文件")],
                );
                if let Some(d) = state["document_heads"].get(&self.document) {
                    tag(
                        ui,
                        &format!(
                            "將在第 {} 版後新增一版，原用途為 {}",
                            d["ref"]["revision"],
                            text(&d["purpose"])
                        ),
                    );
                }
                area(ui, "文件原文", &mut self.summary);
                tag(ui, &format!("{} / 256000 位元組", self.summary.len()));
                board_wire::identifier(&self.document)
                    && self.summary.len() <= 256000
                    && filled(&self.summary)
            }
            "decision.open" => {
                area(ui, "待決問題", &mut self.summary);
                area(ui, "選項，每行一項", &mut self.options);
                ui.checkbox(&mut self.closure, "決定前不能結案");
                ui.label("決定前不能開始的任務");
                for t in rows(&state["tasks"]) {
                    toggle(ui, &mut self.task_ids, text(&t["id"]), text(&t["title"]))
                }
                tag(ui, "由本人在此工作區決定，不代表獨立審閱。");
                filled(&self.summary)
            }
            "decision.resolve" => {
                ui.strong(text(&self.target["question"]));
                ui.label(joined(&self.target["options"]));
                ui.checkbox(&mut self.waived, "豁免此決策");
                if !self.waived {
                    field(ui, "結論", &mut self.summary);
                }
                field(ui, "決定理由", &mut self.reason);
                (self.waived || filled(&self.summary)) && filled(&self.reason)
            }
            "checkpoint.append" => {
                area(ui, "目前觀察", &mut self.summary);
                field(ui, "下一步", &mut self.next);
                filled(&self.summary) && filled(&self.next)
            }
            "workflow.complete" => {
                area(ui, "結案摘要", &mut self.summary);
                filled(&self.summary)
            }
            "task.complete" | "task.progress" => {
                let finish = self.command == "task.complete";
                area(
                    ui,
                    if finish {
                        "成果摘要"
                    } else {
                        "最新進度"
                    },
                    &mut self.summary,
                );
                if finish {
                    ui.strong("說明每一項條件如何達成");
                    for (criterion, detail) in
                        rows(&self.target["definition"]["completion_criteria"])
                            .iter()
                            .zip(&mut self.explanations)
                    {
                        field(ui, text(criterion), detail);
                    }
                }
                field(ui, "證據摘要（選填）", &mut self.evidence);
                if filled(&self.evidence) {
                    pick(
                        ui,
                        &mut self.outcome,
                        &[
                            ("not_run", "未執行"),
                            ("passed", "通過"),
                            ("failed", "失敗"),
                            ("blocked", "受阻"),
                            ("interrupted", "中斷"),
                        ],
                    );
                }
                if finish || filled(&self.evidence) {
                    field(ui, "限制（選填）", &mut self.limits);
                }
                filled(&self.summary) && (!finish || self.explanations.iter().all(|s| filled(s)))
            }
            _ => false,
        };
        if self.need_handoff() {
            field(ui, "已完成", &mut self.completed);
            field(ui, "待處理", &mut self.remaining);
            field(ui, "下一步", &mut self.next);
            field(ui, "阻礙（選填）", &mut self.blockers);
            field(ui, "限制（選填）", &mut self.limits);
            ready &= filled(&self.completed) && filled(&self.remaining) && filled(&self.next);
        }
        if self.need_handoff()
            || matches!(
                self.command,
                "task.complete" | "workflow.complete" | "decision.open" | "checkpoint.append"
            )
            || self.command == "task.progress" && filled(&self.evidence)
        {
            ui.label("關聯的文件版本");
            for d in rows(&state["documents"]).iter().rev() {
                let r = &d["ref"];
                let mut checked = self.artifact_ids.contains(r);
                if ui.checkbox(&mut checked, doc_label(r)).changed() {
                    if checked {
                        self.artifact_ids.push(r.clone())
                    } else {
                        self.artifact_ids.retain(|x| x != r)
                    }
                }
            }
        }
        ready
    }
    pub(super) fn show(&mut self, ui: &mut Ui, view: &Value) -> Option<Intent> {
        let title = label(self.command);
        ui.heading(title);
        tag(
            ui,
            &format!("{} · 修訂 {}", text(&view["title"]), self.revision),
        );
        if self.target["title"].is_string() {
            ui.strong(format!(
                "{} · {}",
                text(&self.target["id"]),
                text(&self.target["title"])
            ));
            if let Some(gen_no) = self.target["assignment"]["ref"]["generation"].as_i64() {
                tag(ui, &format!("第 {gen_no} 次承接"));
            }
        }
        let stale = self.stale || view["revision"] != self.revision;
        if stale {
            ui.colored_label(
                RED,
                "選取的修訂已失效。請複製需要保留的文字，取消後核對最新承接與文件版本。",
            );
        }
        let valid = self.fields(ui, view);
        if ui
            .add_enabled(valid && !stale, primary(&format!("確認{title}")))
            .clicked()
        {
            return Some(Intent::Collaborate(
                json!({"service_contract_version":PROFILE,"schema_version":"2.0",
            "workflow_ref":view["workflow_ref"],"operation_id":Uuid::new_v4(),"expected_revision":self.revision,
            "command":self.command,"payload":self.payload(view)}),
            ));
        }
        None
    }

    fn payload(&self, view: &Value) -> Value {
        if let Some(plan) = &self.plan {
            return plan.payload(view);
        }
        let artifacts: Vec<_> = self
            .artifact_ids
            .iter()
            .map(|r| json!({"kind":"document","ref":r}))
            .collect();
        let handoff = if self.need_handoff() {
            json!({"completed":self.completed,"remaining":self.remaining,"next_step":self.next,"artifact_refs":artifacts,
                "blockers":lines(&self.blockers),"limitations":lines(&self.limits),"next_actor_hint":null})
        } else {
            Value::Null
        };
        let id = &self.target["id"];
        let assignment = &self.target["assignment"]["ref"];
        let evidence = if filled(&self.evidence) {
            vec![
                json!({"id":Uuid::new_v4(),"summary":self.evidence,"outcome":self.outcome,"observed_at":board_composition::now(),
                "artifact_refs":artifacts,"limitations":lines(&self.limits)}),
            ]
        } else {
            vec![]
        };
        match self.command {
            "workflow.start" | "workflow.resume" => json!({}),
            "workflow.pause" => json!({"reason":self.reason}),
            "workflow.cancel" => json!({"reason":self.reason,"remaining":self.remaining}),
            "workflow.complete" => {
                json!({"summary":self.summary,"document_refs":self.artifact_ids})
            }
            "task.claim" => {
                json!({"task_id":id,"expected_definition_revision":self.target["definition_revision"],"session":null})
            }
            "task.release" => json!({"task_id":id,"assignment":assignment,"handoff":handoff}),
            "task.block" | "task.cancel" => {
                json!({"task_id":id,"assignment":assignment,"reason":self.reason,"handoff":handoff})
            }
            "task.unblock" => json!({"task_id":id,"resolution":self.reason}),
            "task.progress" => {
                json!({"task_id":id,"assignment":assignment,"summary":self.summary,"evidence":evidence})
            }
            "task.complete" => {
                let ids: Vec<_> = evidence.iter().map(|e| &e["id"]).collect();
                let criteria: Vec<_> = self
                    .explanations
                    .iter()
                    .enumerate()
                    .map(|(i, s)| {
                        json!({"criterion_index":i,"explanation":s,
                    "outcome":"satisfied","evidence_ids":ids})
                    })
                    .collect();
                json!({"task_id":id,"assignment":assignment,"result":{"summary":self.summary,"criterion_results":criteria,
                    "artifacts":artifacts,"evidence":evidence,"limitations":lines(&self.limits)}})
            }
            "decision.open" => {
                json!({"decision_id":Uuid::new_v4(),"question":self.summary,"options":lines(&self.options),"required_decider":{"kind":"human"},
                "blocks":{"task_ids":self.task_ids,"workflow_closure":self.closure},"basis":self.artifact_ids})
            }
            "decision.resolve" => {
                json!({"decision_id":id,"expected_decision_revision":self.target["revision"],"basis":self.target["basis"],
                "outcome":if self.waived{"waived"}else{"decided"},"value":(!self.waived).then_some(&self.summary),"reason":self.reason})
            }
            "handoff.record" => json!({"task_id":null,"handoff":handoff}),
            "checkpoint.append" => {
                json!({"observation":self.summary,"next_step":self.next,"document_refs":self.artifact_ids})
            }
            "document.append" => json!({"document":{"document_id":self.document,
                "expected_document_revision":view["document_heads"][&self.document]["ref"]["revision"].as_i64().unwrap_or_default(),
                "content":self.summary},"purpose":self.purpose}),
            _ => Value::Null,
        }
    }
}
