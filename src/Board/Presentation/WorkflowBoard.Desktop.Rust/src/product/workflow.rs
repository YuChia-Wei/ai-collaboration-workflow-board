mod execution;
mod observation;
use execution::Execution;
pub(super) use execution::prepare;
mod selection;
use super::*;
use observation::{ObservationForm, catalog};
use selection::{Links, Pinned};

enum Form {
    Observe(ObservationForm),
    Link(Links),
}

#[derive(Default)]
pub(super) struct Flow {
    pub(super) selected: Option<String>,
    pub(super) refresh: bool,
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
            if let Intent::Link { workflow, .. } = intent {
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
        data: &PlanningSnapshot,
        review: Option<&Value>,
        message: &Option<(bool, String)>,
        worker: &Worker,
    ) -> Option<Intent> {
        let mut intent = None;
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
        catalog(ui, &data.catalog);
        ui.separator();
        if data.workflows.is_empty() {
            panel(ui).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.strong("尚未建立工作流");
                ui.label("從需求或外部觀察選擇要核對的工作。關聯後會保留當時的標題與版本。");
            });
        } else {
            ui.add(
                TextEdit::singleline(&mut self.search)
                    .hint_text("篩選工作名稱或識別碼")
                    .desired_width(280.),
            );
            let filter = self.search.trim().to_lowercase();
            if self.selected.is_none() {
                self.selected = Some(text(&data.workflows[0]["workflow_id"]).into())
            }
            ui.horizontal_wrapped(|ui| {
                for row in &data.workflows {
                    let id = text(&row["workflow_id"]);
                    let title = text(&row["title"]);
                    if !id.to_lowercase().contains(&filter)
                        && !title.to_lowercase().contains(&filter)
                    {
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
            if self.refresh {
                return None;
            }
            if let Some(row) = data
                .workflows
                .iter()
                .find(|w| self.selected.as_deref() == w["workflow_id"].as_str())
            {
                let view = review?;
                self.summary(ui, row);
                intent = self.execution.show(ui, worker, view, message);
            }
        }
        if let Some(form) = &mut self.form {
            let closed = sheet(ui.ctx(), message, |ui| {
                intent = match form {
                    Form::Observe(form) => form.show(ui, data),
                    Form::Link(form) => form.show(ui, data),
                };
            });
            if closed {
                self.form = None
            }
        }
        intent
    }
    fn summary(&mut self, ui: &mut Ui, row: &Value) {
        let pbis = rows(&row["pbis"]);
        panel(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.heading(text(&row["title"]));
                tag(
                    ui,
                    &format!(
                        "{} · 修訂 {} · {}",
                        text(&row["workflow_id"]),
                        row["revision"],
                        text(&row["status"])
                    ),
                );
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
            for item in pbis {
                Pinned::saved(item).show(ui)
            }
            ui.collapsing("歷次選取", |ui| {
                for e in rows(&row["history"]).iter().rev() {
                    let action = match text(&e["action"]) {
                        "created" => "建立",
                        "linked" => "補連",
                        "unlinked" => "解除",
                        s => s,
                    };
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
