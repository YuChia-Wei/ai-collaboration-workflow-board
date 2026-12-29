mod execution;
mod issues;
mod observation;
pub(super) use issues::Index as Issues;
pub(crate) mod support;
pub(super) use execution::Execution;
pub(super) use execution::prepare;
mod selection;
use super::*;
use observation::ObservationForm;
use selection::{Links, Pinned};

#[derive(PartialEq)]
enum Origin {
    Card(Uuid),
    External(issues::IssueId),
}

fn action(name: &str) -> &str {
    match name {
        "created" => "建立",
        "linked" => "補連",
        "unlinked" => "解除",
        other => other,
    }
}

enum Form {
    Observe(ObservationForm),
    Link(Links),
}

#[derive(Default)]
pub(super) struct Flow {
    pub(super) selected: Option<String>,
    pub(super) refresh: bool,
    pub(super) open: Option<Uuid>,
    origin: Option<Origin>,
    browser: issues::Browser,
    created: Option<support::Created>,
    form: Option<Form>,
    search: String,
    execution: Execution,
}

impl Flow {
    pub(super) fn editing(&self) -> bool {
        self.form.is_some() || self.execution.editing()
    }
    pub(super) fn decision(&mut self, intent: &Intent, accepted: bool, reason: &str) {
        self.execution.decision(accepted, reason);
        if accepted {
            if let Intent::Link {
                workflow,
                operation,
                payload,
                ..
            } = intent
            {
                if matches!(&self.form,Some(Form::Link(form)) if form.anchored_creation()) {
                    self.created = Some(support::Created {
                        workflow: workflow.clone(),
                        operation: operation.clone(),
                        title: text(&payload["title"]).into(),
                        count: rows(&payload["pbis"]).len(),
                    });
                }
                self.selected = Some(workflow.clone());
                self.search.clear();
            }
            self.form = None;
        } else {
            match self.form.as_mut() {
                Some(Form::Link(form)) => form.reject(reason),
                Some(Form::Observe(form)) => form.reject(reason),
                None => (),
            }
        }
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        loaded: &Data,
        message: &Option<(bool, String)>,
        worker: &Worker,
    ) -> Option<Intent> {
        let mut intent = None;
        let data = &loaded.board;
        let review = loaded.review.as_ref();
        if let Some(issue) = self.browser.current.clone() {
            self.issue(ui, data, &loaded.issues, &issue);
            return None;
        }
        if self.origin.is_some() {
            self.back(ui, data, &loaded.issues);
        } else {
            self.directory(ui, data, &loaded.issues);
        }
        if let Some(created) = &self.created {
            if created.show(ui, data.product.id) {
                self.created = None;
                self.refresh = true;
            }
            return None;
        }
        if self.refresh {
            return None;
        }
        if let Some(row) = data
            .workflows
            .iter()
            .find(|w| self.selected.as_deref() == w["workflow_id"].as_str())
        {
            let view = review?;
            self.summary(ui, row, data, &loaded.issues);
            intent = self.execution.show(ui, worker, view, message, None);
        }
        if let Some(form) = &mut self.form {
            let closed = sheet(ui.ctx(), message, |ui| {
                intent = match form {
                    Form::Observe(form) => form.show(ui, data),
                    Form::Link(form) => form.show(ui, data),
                };
            });
            if closed {
                if matches!(form,Form::Link(f) if f.anchored_creation()) {
                    self.return_to_source();
                }
                self.form = None
            }
        }
        intent
    }
    fn directory(&mut self, ui: &mut Ui, data: &PlanningSnapshot, issues: &Issues) {
        ui.horizontal_wrapped(|ui| {
            ui.heading("工作流");
            tag(ui, &format!("{} 筆", data.workflows.len()));
            if ui.add(primary("建立工作流")).clicked() {
                self.form = Some(Form::Link(Links::new()));
            }
            if ui.button("更新外部觀察").clicked() {
                self.form = Some(Form::Observe(ObservationForm::new(&data.catalog)));
            }
        });
        self.browser.list(ui, data, issues);
        ui.separator();
        if data.workflows.is_empty() {
            panel(ui).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.strong("尚未建立工作流");
                ui.label("從需求或外部觀察選擇要核對的工作。關聯後會保留當時的標題與版本。");
            });
        } else {
            search(ui, &mut self.search, "篩選工作名稱或識別碼", 280.);
            let filter = board_wire::OrdinalQuery::new(self.search.trim());
            if self.selected.is_none() {
                self.selected = Some(text(&data.workflows[0]["workflow_id"]).into())
            }
            ui.horizontal_wrapped(|ui| {
                for row in &data.workflows {
                    let id = text(&row["workflow_id"]);
                    let title = text(&row["title"]);
                    if !filter.matches(id) && !filter.matches(title) {
                        continue;
                    }
                    let selected = self.selected.as_deref() == Some(id);
                    if ui
                        .add(Button::selectable(selected, format!("{title} · {id}")).wrap())
                        .clicked()
                        && !selected
                    {
                        self.selected = Some(id.into());
                        self.refresh = true;
                    }
                }
            });
        }
    }

    fn summary(&mut self, ui: &mut Ui, row: &Value, data: &PlanningSnapshot, issues: &Issues) {
        let pbis = rows(&row["pbis"]);
        panel(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.heading(text(&row["title"]));
                let stage = format!(
                    "修訂 {} · {}",
                    row["revision"],
                    execution::state_name(text(&row["status"]))
                );
                if self.origin.is_some() {
                    tag(ui, &stage);
                    ui.collapsing("工作流技術資訊", |ui| {
                        ui.monospace(text(&row["workflow_id"]));
                    });
                } else {
                    tag(ui, &format!("{} · {stage}", text(&row["workflow_id"])));
                }
            });
            ui.label(text(&row["goal"]));
            ui.horizontal_wrapped(|ui| {
                ui.strong(format!("已固定 {} 項", pbis.len()));
                if ui.button("補連需求").clicked() {
                    self.form = Some(Form::Link(Links::change(row, false)))
                }
                if ui
                    .add_enabled(!pbis.is_empty(), Button::new("解除關聯"))
                    .clicked()
                {
                    self.form = Some(Form::Link(Links::change(row, true)))
                }
            });
            let mut linked = false;
            for item in pbis {
                Pinned::saved(item).show(ui);
                if item["source"] == "native"
                    && let Ok(id) = text(&item["item_id"]).parse::<Uuid>()
                {
                    if self.origin == Some(Origin::Card(id)) {
                        linked = true;
                    } else if !self.editing()
                        && let Some(card) = data.plan.backlog.items.iter().find(|i| i.id == id)
                        && ui
                            .push_id(id, |ui| ui.button(format!("開啟需求 · {}", card.title)))
                            .inner
                            .clicked()
                    {
                        self.open = Some(id);
                    }
                } else if let Some(key) = issues::IssueId::saved(item) {
                    if matches!(&self.origin,Some(Origin::External(id)) if *id==key) {
                        linked = true;
                    } else if !self.editing()
                        && ui
                            .button(format!("開啟外部需求 · {}", issues.reference(&key)))
                            .clicked()
                    {
                        self.browser.current = Some(key);
                        self.origin = None;
                        self.refresh = true;
                    }
                }
            }
            if self.origin.is_some() && !linked {
                ui.label("這份工作已不再關聯原需求。");
            }
            ui.collapsing("歷次選取", |ui| {
                for e in rows(&row["history"]).iter().rev() {
                    let action = action(text(&e["action"]));
                    ui.strong(format!(
                        "{} · 修訂 {} · {}",
                        action,
                        e["revision"],
                        text(&e["at"])
                    ));
                    for p in rows(&e["pbis"]) {
                        Pinned::saved(p).show(ui)
                    }
                }
            });
        });
    }
}
