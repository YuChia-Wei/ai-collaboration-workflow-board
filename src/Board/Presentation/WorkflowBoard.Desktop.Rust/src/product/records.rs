mod editor;
mod transfer;
use super::*;
use crate::workspace::RecordSet;
use board_composition::work_records;
use editor::{Form, Kind};
use serde_json::json;
use transfer::{Action, Files};

#[derive(Default)]
pub(super) struct Journal {
    set: RecordSet,
    namespace: String,
    selected: String,
    scopes: Read<Uuid, Vec<String>>,
    list: Read<(Uuid, RecordSet), Vec<Value>>,
    context: Read<(Uuid, RecordSet, String, i64), Value>,
    document: Read<(Uuid, RecordSet, String, String, i32), Value>,
    opened: Option<(String, i32)>,
    form: Option<Form>,
    files: Option<Files>,
    notice: Option<String>,
}
fn values(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_object().into_iter().flat_map(|obj| obj.values())
}
fn state(status: &str) -> &str {
    match status {
        "planned" | "pending" => "待處理",
        "active" | "in_progress" => "進行中",
        "completed" => "完成",
        "blocked" => "受阻",
        "deferred" => "延後",
        s => s,
    }
}
fn list_text(value: &Value) -> String {
    rows(value).iter().map(text).collect::<Vec<_>>().join("、")
}

impl Journal {
    pub fn editing(&self) -> bool {
        self.form.is_some() || self.opened.is_some() || self.files.is_some()
    }
    pub fn refresh(&mut self) {
        self.list = Read::default();
        self.context = Read::default();
        self.scopes = Read::default();
    }
    pub fn decision(&mut self, intent: &Intent, accepted: bool) {
        if !accepted {
            return;
        }
        if let Intent::Record { body, .. } = intent {
            self.selected = text(&body["workflow_id"]).into()
        }
        self.form = None;
        self.files = None;
    }
    fn change(&mut self, set: RecordSet) {
        if self.set != set {
            self.set = set;
            self.notice = None;
            self.selected.clear();
            self.refresh()
        }
    }
    fn header(&mut self, ui: &mut Ui, worker: &Worker, id: Uuid) {
        let mut next = None;
        ui.horizontal_wrapped(|ui| {
            ui.heading("工作紀錄");
            if ui
                .selectable_label(self.set == RecordSet::Human, "個人人工紀錄")
                .clicked()
            {
                next = Some(RecordSet::Human)
            }
            for name in self
                .scopes
                .get(ui, worker, id, move |w| w.namespaces(id))
                .into_iter()
                .flatten()
            {
                let set = RecordSet::Portable(name.clone());
                if ui
                    .selectable_label(self.set == set, format!("可攜 · {name}"))
                    .clicked()
                {
                    next = Some(set)
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            let input = ui.label("可攜 namespace");
            ui.add(
                TextEdit::singleline(&mut self.namespace)
                    .desired_width(170.)
                    .hint_text("例如 clinic"),
            )
            .labelled_by(input.id);
            if ui
                .add_enabled(
                    board_wire::identifier(&self.namespace),
                    Button::new("開啟可攜紀錄"),
                )
                .clicked()
            {
                next = Some(RecordSet::Portable(self.namespace.clone()))
            }
        });
        if let Some(set) = next {
            self.change(set)
        }
        match &self.set {
            RecordSet::Human => tag(ui, "個人工作紀錄與協作工作流的修訂各自獨立。"),
            RecordSet::Portable(ns) => {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(format!("可攜紀錄 · {ns}"));
                    if ui.button("預檢與還原").clicked() {
                        self.files = Some(Files::new(Action::Import))
                    }
                    if ui.button("匯出套件").clicked() {
                        self.files = Some(Files::new(Action::Export))
                    }
                });
                tag(ui, "僅本機綁定可操作。歷史審閱可查，這裡不接受本人代批。");
            }
        }
        if let Some(msg) = &self.notice {
            ui.colored_label(TEAL, msg);
        }
    }
    pub fn show(
        &mut self,
        ui: &mut Ui,
        board: &PlanningSnapshot,
        message: &Option<(bool, String)>,
        worker: &Worker,
    ) -> Option<Intent> {
        let product = board.product.id;
        self.header(ui, worker, product);
        let mut submit = None;
        let set = self.set.clone();
        let data = self
            .list
            .get(ui, worker, (product, set.clone()), move |w| {
                Ok(w.records(product, &set)?
                    .iter()
                    .map(work_records::summary)
                    .collect::<Vec<_>>())
            })?;
        let human = self.set == RecordSet::Human;
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(primary(if human {
                    "建立人工紀錄"
                } else {
                    "建立可攜工作"
                }))
                .clicked()
            {
                self.form = Some(Form::new(Kind::New, human, &Value::Null));
            }
            tag(ui, &format!("{} 筆", data.len()));
            for w in data {
                let id = text(&w["id"]);
                ui.selectable_value(
                    &mut self.selected,
                    id.to_owned(),
                    format!("{} · {id}", text(&w["title"])),
                );
            }
        });
        if self.selected.is_empty()
            && let Some(w) = data.first()
        {
            self.selected = text(&w["id"]).into()
        }
        let mut current = &Value::Null;
        if let Some(row) = data.iter().find(|w| w["id"] == self.selected) {
            let name = self.selected.clone();
            let revision = row["revision"].as_i64()?;
            let set = self.set.clone();
            if let Some(view) = self.context.get(
                ui,
                worker,
                (product, set.clone(), name.clone(), revision),
                move |w| {
                    let context = w.record_context(product, &set, &name)?;
                    if context["workflow"]["revision"] != revision {
                        return Err(
                            board_composition::OpenError::Conflict("revision_conflict").into()
                        );
                    }
                    Ok(context)
                },
            ) {
                current = &view["workflow"];
                details(
                    ui,
                    view,
                    human,
                    &mut self.form,
                    &mut self.opened,
                    &mut self.files,
                );
            }
        } else {
            tag(ui, "此範圍還沒有工作紀錄。");
        }
        if let Some(form) = &mut self.form
            && (form.creating() || !current.is_null())
        {
            let closed = sheet(ui.ctx(), message, |ui| {
                submit = form.show(ui, worker, product, &self.set, current);
            });
            if closed {
                self.form = None
            }
        }
        if let Some((document, revision)) = self.opened.clone() {
            let set = self.set.clone();
            let name = self.selected.clone();
            let mut close = false;
            egui::Modal::new("record-document".into()).show(ui.ctx(), |ui| {
                ui.set_width(530.);
                ui.heading(format!("{document} · 第 {revision} 版"));
                if let Some(d) = self.document.get(
                    ui,
                    worker,
                    (
                        product,
                        set.clone(),
                        name.clone(),
                        document.clone(),
                        revision,
                    ),
                    move |w| w.record_document(product, &set, &name, &document, revision),
                ) {
                    ui.monospace(text(&d["hash"]));
                    if ui.button("複製文件原文").clicked() {
                        ui.ctx().copy_text(text(&d["content"]).into())
                    }
                    ScrollArea::vertical()
                        .max_height(ui.ctx().content_rect().height() - 218.)
                        .show(ui, |ui| {
                            ui.monospace(text(&d["content"]));
                        });
                }
                close = ui.button("關閉原文").clicked()
            });
            if close {
                self.opened = None
            }
        }
        if let Some(files) = &mut self.files
            && let RecordSet::Portable(ns) = &self.set
        {
            let mut cancel = false;
            egui::Modal::new("transfer".into()).show(ui.ctx(), |ui| {
                ui.set_width(540.);
                ScrollArea::vertical()
                    .max_height(ui.ctx().content_rect().height() - 130.)
                    .show(ui, |ui| submit = files.show(ui, worker, board, ns));
                cancel = ui
                    .add_enabled(!files.busy(), Button::new("取消並返回"))
                    .clicked();
            });
            if cancel || files.done.is_some() || submit.is_some() {
                self.notice = files.done.take();
                self.files = None;
            }
        }
        submit
    }
}

fn details(
    ui: &mut Ui,
    data: &Value,
    human: bool,
    form: &mut Option<Form>,
    opened: &mut Option<(String, i32)>,
    files: &mut Option<Files>,
) {
    let w = &data["workflow"];
    let mut edit = None;
    let active = w["status"] != "completed";
    panel(ui).inner_margin(15).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.heading(text(&w["title"]));
            tag(
                ui,
                &format!(
                    "{} · {} · 修訂 {}",
                    text(&w["id"]),
                    state(text(&w["status"])),
                    w["revision"]
                ),
            );
        });
        ui.label(text(&w["goal"]));
        tag(ui, &format!("授權範圍 · {}", text(&w["authorized_scope"])));
        ui.strong(format!(
            "下一步 · {} · {}",
            text(&w["next_step"]),
            text(&w["next_owner"])
        ));
        if w["status"] == "deferred" {
            ui.label(format!(
                "延後原因 · {} · 恢復條件 {}",
                text(&w["deferred_reason"]),
                text(&w["resume_condition"])
            ));
        }
        if w["result_summary"].is_string() {
            ui.label(text(&w["result_summary"]));
        }
        ui.horizontal_wrapped(|ui| {
            if active {
                if ui.button("編輯紀錄").clicked() {
                    edit = Some(Kind::Edit)
                }
                if ui.button("新增紀錄任務").clicked() {
                    edit = Some(Kind::Step)
                }
                if ui.button("變更整體狀態").clicked() {
                    edit = Some(Kind::Lifecycle(None))
                }
            }
            if ui.button("寫工作日誌").clicked() {
                edit = Some(Kind::Log)
            }
            if ui.button("新增交接").clicked() {
                edit = Some(Kind::Handoff)
            }
            if ui.button("新增證據").clicked() {
                edit = Some(Kind::Evidence)
            }
            if ui.button("建立文件").clicked() {
                edit = Some(Kind::Document("create", String::new()))
            }
        })
    });
    let mut tasks: Vec<_> = values(&w["steps"]).collect();
    tasks.sort_by_key(|t| t["order"].as_i64());
    for t in tasks {
        let id = text(&t["id"]);
        ui.push_id(("task", id), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.strong(format!("{} · {}", id, text(&t["title"])));
                tag(
                    ui,
                    &format!(
                        "{} · {}",
                        state(text(&t["status"])),
                        text(&t["owner_skill"])
                    ),
                );
                if active && t["status"] != "completed" && ui.button("變更任務狀態").clicked()
                {
                    edit = Some(Kind::Lifecycle(Some(id.into())))
                }
            });
            if !rows(&t["dependencies"]).is_empty() {
                tag(ui, &format!("前置 · {}", list_text(&t["dependencies"])));
            }
            if !rows(&t["evidence_ids"]).is_empty() {
                tag(ui, &format!("證據 · {}", list_text(&t["evidence_ids"])));
            }
            if let Some(r) = t["result_summary"].as_str().or(t["result"].as_str()) {
                ui.label(r);
            }
            if t["status"] == "deferred" {
                tag(
                    ui,
                    &format!(
                        "{} · {}",
                        text(&t["deferred_reason"]),
                        text(&t["resume_condition"])
                    ),
                );
            }
            for b in rows(&t["blockers"]) {
                ui.label(text(b));
            }
        });
    }
    if !rows(&data["missing_required_documents"]).is_empty() {
        ui.colored_label(
            RED,
            format!(
                "缺少必要文件 · {}",
                list_text(&data["missing_required_documents"])
            ),
        );
    }
    for doc in values(&w["documents"]) {
        let id = text(&doc["id"]);
        ui.push_id(("doc", id), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.strong(format!("{} · {id}", text(&doc["name"])));
                if doc["deleted"] == true {
                    tag(ui, "已封存")
                } else {
                    if doc["required"] == true {
                        tag(ui, "必要")
                    }
                    if ui.button("修訂文件").clicked() {
                        edit = Some(Kind::Document("revise", id.into()))
                    }
                    if ui.button("更改文件名稱").clicked() {
                        edit = Some(Kind::Document("rename", id.into()))
                    }
                    if doc["required"] != true && ui.button("封存文件").clicked() {
                        edit = Some(Kind::Document("archive", id.into()))
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                for version in rows(&doc["revisions"]).iter().rev() {
                    let n = version["revision"].as_i64().unwrap_or_default() as i32;
                    let suffix = if version["final"] == true {
                        " · 定稿"
                    } else {
                        ""
                    };
                    if ui.button(format!("核對第 {n} 版{suffix}")).clicked() {
                        *opened = Some((id.into(), n))
                    }
                }
            });
        });
    }
    for ev in values(&w["evidence"]) {
        ui.horizontal_wrapped(|ui| {
            ui.strong(format!("{} · {}", text(&ev["id"]), text(&ev["outcome"])));
            ui.label(format!(
                "{} · {}",
                text(&ev["command"]),
                text(&ev["result"])
            ));
            if !human && ui.button("另存附件").clicked() {
                *files = Some(Files::new(Action::Save(text(&ev["blob_hash"]).to_owned())))
            }
        });
        tag(
            ui,
            &format!(
                "{} · {} · {}",
                text(&ev["source_commit"]),
                ev["environment"],
                text(&ev["observed_at"])
            ),
        );
    }
    for h in rows(&w["handoffs"]).iter().rev() {
        ui.label(format!(
            "交接給 {} · {}",
            text(&h["next_owner"]),
            text(&h["next_step"])
        ));
        for (k, name) in [
            ("blockers", "阻礙"),
            ("failures", "失敗"),
            ("limitations", "限制"),
        ] {
            if !rows(&h[k]).is_empty() {
                tag(ui, &format!("{name} · {}", list_text(&h[k])))
            }
        }
    }
    for l in rows(&w["logs"]).iter().rev() {
        ui.label(text(&l["text"]));
        tag(ui, text(&l["at"]));
    }
    for a in rows(&w["approvals"]) {
        ui.label(format!(
            "歷史審閱 · {} · {} 第 {} 版",
            text(&a["principal"]),
            text(&a["document_id"]),
            a["revision"]
        ));
    }
    ui.collapsing("操作歷程與來源", |ui| {
        let s = &w["source"];
        ui.label(format!(
            "{} · {} · {}",
            text(&s["repo"]),
            text(&s["branch"]),
            text(&s["commit"])
        ));
        for e in rows(&data["events"]).iter().rev() {
            ui.label(format!(
                "修訂 {} · {} · {}",
                e["after_revision"],
                text(&e["command"]["type"]),
                text(&e["principal"])
            ));
            tag(
                ui,
                &format!("{} · {}", text(&e["operation_id"]), text(&e["at"])),
            );
        }
    });
    if let Some(kind) = edit {
        *form = Some(Form::new(kind, human, w))
    }
}
