use super::*;
use editor::{lines, toggle};
use std::collections::BTreeMap;

/// Finish document references on the worker. The serialized intent already contains
/// the exact reference before staging. Recovery never regenerates a plan or its content.
pub(crate) fn prepare(op: &mut Intent) {
    let Intent::Collaborate(request) = op else {
        return;
    };
    if request["command"] != "plan.revise" {
        return;
    }
    let p = &mut request["payload"];
    let d = &p["plan"];
    let basis = json!({"document_id":d["document_id"],"revision":d["expected_document_revision"].as_i64().unwrap_or_default()+1,
        "content_hash":board_wire::digest(text(&d["content"]))});
    if let Some(tasks) = p["task_changes"].as_array_mut() {
        for change in tasks {
            change["definition"]["plan_basis"] = basis.clone()
        }
    }
    if let Some(actions) = p["decision_dispositions"].as_array_mut() {
        for action in actions {
            action["basis"] = json!([basis])
        }
    }
}

struct Task {
    id: String,
    title: String,
    description: String,
    criteria: String,
    artifacts: String,
    dependencies: Vec<String>,
    prior: Option<Value>,
    changed: bool,
    editable: bool,
}
impl Task {
    fn new(id: String) -> Self {
        Self {
            id,
            title: String::new(),
            description: String::new(),
            criteria: String::new(),
            artifacts: String::new(),
            dependencies: vec![],
            prior: None,
            changed: true,
            editable: true,
        }
    }
    fn from(t: &Value) -> Self {
        let d = &t["definition"];
        let list = |v: &Value| {
            rows(v)
                .iter()
                .map(|x| text(x).to_owned())
                .collect::<Vec<_>>()
        };
        Self {
            id: text(&d["id"]).into(),
            title: text(&d["title"]).into(),
            description: text(&d["description"]).into(),
            criteria: list(&d["completion_criteria"]).join("\n"),
            artifacts: list(&d["expected_artifacts"]).join("\n"),
            dependencies: list(&d["dependencies"]),
            prior: Some(t.clone()),
            changed: false,
            editable: t["assignment"].is_null(),
        }
    }
    fn show(&mut self, ui: &mut Ui, ids: &[(String, String)]) {
        if self.prior.is_some() {
            ui.strong(format!("{} · {}", self.id, self.title));
            if !self.editable {
                tag(ui, "任務仍有承接，需先交回才能調整定義。");
                return;
            }
            ui.checkbox(&mut self.changed, "更新此任務的定義及計畫依據");
            if !self.changed {
                return;
            }
        } else {
            field(ui, "任務識別碼", &mut self.id);
        }
        field(ui, "任務名稱", &mut self.title);
        field(ui, "說明（空白時沿用名稱）", &mut self.description);
        area(ui, "完成條件，每行一項", &mut self.criteria);
        if ids.len() > 1 {
            ui.horizontal_wrapped(|ui| {
                ui.label("前置任務");
                for (id, title) in ids {
                    if id != &self.id {
                        toggle(ui, &mut self.dependencies, id, &format!("{id} · {title}"))
                    }
                }
            });
        }
        ui.collapsing("要求成果文件", |ui| {
            area(
                ui,
                "成果要求，每行一項。填寫後完成任務時須附上文件。",
                &mut self.artifacts,
            );
        });
    }
    fn payload(&self, view: &Value) -> Value {
        let mut def = if let Some(old) = &self.prior {
            old["definition"].clone()
        } else {
            json!({"id":self.id,"scope":view["scope"],"inputs":[],"decision_ids":[],"workstream":null})
        };
        def["title"] = self.title.clone().into();
        def["description"] = if self.description.trim().is_empty() {
            &self.title
        } else {
            &self.description
        }
        .clone()
        .into();
        def["completion_criteria"] = json!(lines(&self.criteria));
        def["expected_artifacts"] = json!(lines(&self.artifacts));
        def["dependencies"] = json!(self.dependencies);
        match &self.prior {
            Some(t) => {
                json!({"kind":"replace","definition":def,"expected_definition_revision":t["definition_revision"]})
            }
            None => json!({"kind":"add","definition":def}),
        }
    }
}

pub(super) struct PlanDraft {
    content: String,
    tasks: Vec<Task>,
    excluded: BTreeMap<String, String>,
    decisions: BTreeMap<String, (String, String)>,
}

impl PlanDraft {
    pub(super) fn new(view: &Value) -> Self {
        let mut tasks: Vec<_> = rows(&view["tasks"])
            .iter()
            .filter(|t| !matches!(text(&t["status"]), "completed" | "cancelled"))
            .map(Task::from)
            .collect();
        if view["plan"].is_null() && tasks.is_empty() {
            tasks.push(Task::new("T1".into()))
        }
        Self {
            content: text(&view["plan_content"]).into(),
            tasks,
            excluded: BTreeMap::new(),
            decisions: BTreeMap::new(),
        }
    }
    fn adjustments(&mut self, ui: &mut Ui, view: &Value) {
        for row in rows(&view["decisions"]) {
            let id = text(&row["id"]);
            ui.push_id(("decide", id), |ui| {
                let mut changed = self.decisions.contains_key(id);
                if ui
                    .checkbox(
                        &mut changed,
                        format!("調整 {} 的決策依據 · {}", id, text(&row["question"])),
                    )
                    .changed()
                {
                    if changed {
                        self.decisions
                            .insert(id.into(), ("reconsider".into(), String::new()));
                    } else {
                        self.decisions.remove(id);
                    }
                }
                if let Some((action, reason)) = self.decisions.get_mut(id) {
                    pick(
                        ui,
                        action,
                        &[
                            ("reconsider", "重議"),
                            ("carry_forward", "延用結論"),
                            ("waive", "豁免"),
                        ],
                    );
                    field(ui, "調整理由", reason);
                }
            });
        }
        for row in rows(&view["completion_requirements"]) {
            let id = text(&row["id"]);
            if rows(&view["requirement_dispositions"])
                .iter()
                .any(|o| o["requirement_id"] == id)
            {
                continue;
            }
            ui.push_id(("exclude", id), |ui| {
                let mut changed = self.excluded.contains_key(id);
                if ui
                    .checkbox(
                        &mut changed,
                        format!("排除結案要求 {} · {}", id, text(&row["description"])),
                    )
                    .changed()
                {
                    if changed {
                        self.excluded.insert(id.into(), String::new());
                    } else {
                        self.excluded.remove(id);
                    }
                }
                if let Some(reason) = self.excluded.get_mut(id) {
                    field(ui, "排除原因（保留原始要求）", reason);
                }
            });
        }
    }
    pub(super) fn show(&mut self, ui: &mut Ui, view: &Value) -> bool {
        area(ui, "計畫原文", &mut self.content);
        tag(
            ui,
            "新增任務各自列入結案要求。未勾選修改的舊任務保留原定義和計畫依據。",
        );
        let mut remove = None;
        let mut ids: Vec<_> = self
            .tasks
            .iter()
            .map(|t| (t.id.clone(), t.title.clone()))
            .collect();
        for done in rows(&view["tasks"])
            .iter()
            .filter(|t| t["status"] == "completed")
        {
            ids.push((
                text(&done["id"]).to_string(),
                text(&done["title"]).to_string(),
            ))
        }
        for (i, t) in self.tasks.iter_mut().enumerate() {
            ui.separator();
            ui.push_id(i, |ui| {
                t.show(ui, &ids);
                if t.prior.is_none() && ui.small_button("移除此新任務").clicked() {
                    remove = Some(i)
                }
            });
        }
        if let Some(idx) = remove {
            self.tasks.remove(idx);
        }
        if ui.button("再加一項任務").clicked() {
            let mut n = self.tasks.len() + 1;
            while ids.iter().any(|(id, _)| *id == format!("T{n}"))
                || rows(&view["tasks"])
                    .iter()
                    .any(|t| t["id"] == format!("T{n}"))
            {
                n += 1
            }
            self.tasks.push(Task::new(format!("T{n}")))
        }
        if !rows(&view["completion_requirements"]).is_empty()
            || !rows(&view["decisions"]).is_empty()
        {
            ui.collapsing("調整決策依據或排除結案要求", |ui| {
                self.adjustments(ui, view)
            });
        }
        !self.content.trim().is_empty()
            && (!self.tasks.is_empty() || !view["plan"].is_null())
            && self.tasks.iter().all(|t| {
                !t.changed
                    || (board_wire::identifier(&t.id)
                        && !t.title.trim().is_empty()
                        && !t.criteria.trim().is_empty())
            })
            && self.excluded.values().all(|s| !s.trim().is_empty())
            && self.decisions.values().all(|(_, s)| !s.trim().is_empty())
    }
    pub(super) fn payload(&self, view: &Value) -> Value {
        let mut changes = vec![];
        let mut unaffected = vec![];
        let mut requirements = rows(&view["completion_requirements"]).to_vec();
        for task in &self.tasks {
            if task.changed {
                changes.push(task.payload(view))
            } else {
                unaffected.push(&task.id)
            }
            if task.prior.is_none() {
                requirements.push(json!({"id":format!("req-{}",Uuid::new_v4()),"description":task.title,"task_ids":[task.id],"document_refs":[]}))
            }
        }
        let mut dispositions = rows(&view["requirement_dispositions"]).to_vec();
        for (id, reason) in &self.excluded {
            dispositions.push(
                json!({"requirement_id":id,"kind":"excluded","reason":reason,"follow_up_ref":null}),
            )
        }
        let decisions:Vec<_>=rows(&view["decisions"]).iter().filter_map(|d|{
            let (action,reason)=self.decisions.get(text(&d["id"]))?;
            Some(json!({"decision_id":d["id"],"expected_decision_revision":d["revision"],"action":action,"reason":reason}))
        }).collect();
        json!({"plan":{"document_id":view["plan"]["document_id"].as_str().unwrap_or("plan"),
            "expected_document_revision":view["plan"]["revision"].as_i64().unwrap_or_default(),"content":self.content},
            "execution_impact":"declared","task_changes":changes,"unaffected_task_ids":unaffected,
            "decision_dispositions":decisions,"completion_requirements":requirements,"requirement_dispositions":dispositions})
    }
}
