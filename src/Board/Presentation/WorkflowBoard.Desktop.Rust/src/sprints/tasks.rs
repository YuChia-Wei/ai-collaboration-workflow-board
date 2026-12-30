use super::{Action, board::item_line, edit, field, filters::identity};
use crate::views::{MUTED, RED, TEAL, panel, primary};
use eframe::egui::{self, RichText, Ui};
use sprint_sources::{
    Draft, Fields, Iteration, Outcome, Parent, Plan, Result, Selection, Status, Template,
};

struct Row {
    enabled: bool,
    fields: Fields,
    hours: String,
}

pub(super) struct Editor {
    parent: Parent,
    templates: Vec<Template>,
    selected: usize,
    rows: Vec<Row>,
    area: String,
    iteration: String,
    iterations: Vec<Iteration>,
    assignee: String,
    pub plan: Option<Plan>,
    pub results: Option<Vec<Outcome>>,
    pub checking: Option<String>,
}

impl Editor {
    pub fn new(
        parent: Parent,
        iterations: Vec<Iteration>,
        mut templates: Vec<Template>,
    ) -> Result<Self> {
        templates.retain(|t| t.parent_types.contains(&parent.item.kind));
        if templates.is_empty() {
            return Err("沒有適用的範本，請回看板編輯範本。".into());
        }
        let iteration = iterations
            .iter()
            .find(|i| i.current)
            .map(|i| i.path.clone())
            .unwrap_or_else(|| parent.item.iteration.clone());
        let mut editor = Self {
            area: parent.item.area.clone(),
            assignee: parent.item.assigned_to.clone(),
            parent,
            iteration,
            iterations,
            templates,
            selected: 0,
            rows: vec![],
            plan: None,
            checking: None,
            results: None,
        };
        editor.select(0)?;
        Ok(editor)
    }

    pub fn id(&self) -> u32 {
        self.parent.item.id
    }

    fn select(&mut self, index: usize) -> Result<()> {
        let fields = self.templates[index].expand(
            &self.parent.item,
            Some(&self.iteration),
            &Selection::default(),
        )?;
        self.rows = fields
            .into_iter()
            .map(|fields| Row {
                enabled: true,
                hours: fields
                    .remaining_work
                    .map(|n| n.to_string())
                    .unwrap_or_default(),
                fields,
            })
            .collect();
        self.selected = index;
        Ok(())
    }

    pub fn draft(&self) -> Result<Draft> {
        let mut fields = vec![];
        for row in self.rows.iter().filter(|r| r.enabled) {
            let mut f = row.fields.clone();
            f.area = self.area.clone();
            f.iteration = self.iteration.clone();
            f.remaining_work = if row.hours.trim().is_empty() {
                None
            } else {
                Some(
                    row.hours
                        .trim()
                        .parse()
                        .map_err(|_| "剩餘工時請填非負數字。")?,
                )
            };
            fields.push(f)
        }
        Ok(Draft::Edited {
            parent_revision: self.parent.item.revision,
            fields: sprint_sources::normalize(fields)?,
        })
    }

    pub fn tools(&mut self, ui: &mut Ui, action: &mut Action) {
        ui.horizontal_wrapped(|ui| {
            if ui.button("回到看板").clicked() {
                *action = Action::Back
            }
            if self.results.is_some() {
                ui.strong("開單結果");
                if ui.button("重新核對父項").clicked() {
                    *action = Action::Open(self.id())
                }
            } else if let Some(plan) = &self.plan {
                if ui.button("返回修改").clicked() {
                    self.plan = None;
                    self.checking = None;
                    return;
                }
                if !plan.can_write {
                    ui.colored_label(MUTED, "唯讀預覽 · 請於連線設定啟用寫入");
                } else if plan.tasks.iter().any(|t| t.needs_review) {
                    ui.colored_label(RED, "先核對上次未確認的項目。");
                } else {
                    let count = plan
                        .tasks
                        .iter()
                        .filter(|r| r.existing_id.is_none())
                        .count();
                    if count > 0 {
                        if ui
                            .add(primary(&format!("確認建立 {count} 筆 Task")))
                            .clicked()
                        {
                            *action = Action::Apply
                        }
                    } else {
                        ui.colored_label(TEAL, "全部已有同名 Task，無需建立。");
                    }
                }
            } else {
                let mut index = self.selected;
                egui::ComboBox::from_id_salt("select-template")
                    .height(super::filters::HEIGHT)
                    .width(200.)
                    .selected_text(&self.templates[index].name)
                    .show_ui(ui, |ui| {
                        for (i, t) in self.templates.iter().enumerate() {
                            ui.selectable_value(&mut index, i, &t.name);
                        }
                    });
                if index != self.selected {
                    match self.select(index) {
                        Ok(()) => *action = Action::Clear,
                        Err(e) => *action = Action::Error(e),
                    }
                }
                if ui.add(primary("預覽 Task")).clicked() {
                    *action = Action::Preview
                }
                ui.label(format!(
                    "已選 {} 筆",
                    self.rows.iter().filter(|r| r.enabled).count()
                ));
            }
        });
    }

    pub fn show(&mut self, ui: &mut Ui, action: &mut Action) {
        let p = &self.parent.item;
        panel(ui).inner_margin(14).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(
                RichText::new(format!("{}  #{}    {}", p.kind, p.id, p.title))
                    .size(18.)
                    .strong(),
            );
            ui.colored_label(
                MUTED,
                format!(
                    "{}  ·  {}  ·  {}  ·  修訂 {}",
                    identity(p),
                    p.area,
                    p.iteration,
                    p.revision
                ),
            );
            if !self.parent.children.is_empty() && self.results.is_none() {
                ui.collapsing(
                    format!(
                        "所有直接子項  ·  {} 筆（含其他迭代）",
                        self.parent.children.len()
                    ),
                    |ui| {
                        for child in &self.parent.children {
                            item_line(ui, child);
                            ui.small(&child.iteration);
                        }
                    },
                );
            }
        });
        if let Some(results) = &self.results {
            show_results(ui, results);
        } else if let Some(plan) = &self.plan {
            preview(ui, plan, action, &mut self.checking);
        } else {
            self.edit(ui);
        }
    }

    fn edit(&mut self, ui: &mut Ui) {
        let width = (ui.available_width() - 120.).clamp(230., 555.);
        if !self.iterations.iter().any(|i| i.current) {
            ui.colored_label(MUTED, "未取得當期，已沿用父項迭代，請先確認。");
        }
        ui.horizontal_wrapped(|ui| {
            field(ui, "迭代", &mut self.iteration, width);
            egui::ComboBox::from_id_salt("choose-target")
                .height(super::filters::HEIGHT)
                .selected_text("選團隊迭代")
                .show_ui(ui, |ui| {
                    for it in self.iterations.iter().filter(|i| !i.path.is_empty()) {
                        ui.selectable_value(&mut self.iteration, it.path.clone(), &it.path);
                    }
                });
        });
        ui.horizontal_wrapped(|ui| {
            field(ui, "Area", &mut self.area, width);
        });
        ui.horizontal_wrapped(|ui| {
            field(ui, "統一指派", &mut self.assignee, 228.);
            if ui.button("套用至所有列").clicked() {
                for row in &mut self.rows {
                    row.fields.assigned_to.clone_from(&self.assignee);
                }
            }
            ui.colored_label(MUTED, "空白時省略指派欄位");
        });
        for row in &mut self.rows {
            let f = &mut row.fields;
            ui.push_id(&f.key, |ui| {
                panel(ui).inner_margin(14).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.checkbox(&mut row.enabled, &f.key);
                        ui.add_enabled_ui(row.enabled, |ui| {
                            field(ui, "標題", &mut f.title, (width - 60.).max(160.));
                        });
                        if let Some(existing) = self.parent.existing(&f.title) {
                            ui.colored_label(MUTED, format!("已有 #{existing}"));
                        }
                    });
                    if row.enabled {
                        ui.horizontal_wrapped(|ui| {
                            field(ui, "指派給", &mut f.assigned_to, 188.);
                            field(ui, "標籤", &mut f.tags, 118.);
                            field(ui, "剩餘工時", &mut row.hours, 68.);
                        });
                        ui.collapsing("活動與說明", |ui| {
                            ui.horizontal_wrapped(|ui| {
                                field(ui, "活動", f.activity.get_or_insert_default(), 222.);
                            });
                            edit(ui, "說明", f.description.get_or_insert_default(), 3);
                        });
                    }
                });
            });
        }
    }
}

fn preview(ui: &mut Ui, plan: &Plan, action: &mut Action, checking: &mut Option<String>) {
    ui.strong(format!("目標  ·  {}", plan.scope));
    ui.label("送出前會再次核對子項，並驗證全部新 Task 的欄位。已存在的同名 Task 保持原值。");
    for task in &plan.tasks {
        let f = &task.fields;
        panel(ui).inner_margin(12).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                if let Some(id) = task.existing_id {
                    ui.colored_label(MUTED, format!("略過 · 已有 #{id}"));
                } else if task.needs_review {
                    ui.colored_label(RED, "上次結果未明");
                } else {
                    ui.colored_label(TEAL, "新增");
                }
                ui.strong(&f.title);
            });
            ui.label(format!("迭代  {}    ·    Area  {}", f.iteration, f.area));
            let person = if f.assigned_to.is_empty() {
                "由來源決定"
            } else {
                &f.assigned_to
            };
            ui.label(format!(
                "指派給  {person}    ·    標籤  {}    ·    剩餘工時  {}",
                f.tags,
                f.remaining_work
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "未設定".to_owned())
            ));
            for (name, value) in [("活動", &f.activity), ("說明", &f.description)] {
                if let Some(s) = value
                    && !s.trim().is_empty()
                {
                    ui.label(format!("{name}  {s}"));
                }
            }
            if task.needs_review && plan.can_write {
                if checking.as_ref() == Some(&f.key) {
                    ui.colored_label(
                        RED,
                        "請先到 Azure DevOps 確認此父項沒有同名 Task。解除標記後仍需重新預覽。",
                    );
                    if ui.button("已人工核對，確認未建立").clicked() {
                        *action = Action::Resolve(f.key.clone())
                    }
                } else if ui.button(format!("核對 {} 的結果", f.key)).clicked() {
                    *checking = Some(f.key.clone());
                }
            }
        });
    }
}

fn show_results(ui: &mut Ui, results: &[Outcome]) {
    for result in results {
        let status = match result.status {
            Status::Created => "已建立",
            Status::Existing => "略過同名",
            Status::NotSent => "未送出",
            Status::Unknown => "結果未明",
            Status::Rejected => "已拒絕",
        };
        let id = result.id.map(|n| format!(" #{n}")).unwrap_or_default();
        ui.colored_label(
            if result.succeeded() { TEAL } else { RED },
            format!("{status}{id}   ·   {}", result.title),
        );
        if let Some(reason) = &result.message {
            ui.label(reason);
        }
    }
    if results.iter().any(|r| r.status == Status::Unknown) {
        ui.colored_label(
            RED,
            "請先在來源核對父項與子 Task，勿重複送出。未明項目會保留待核對標記。",
        );
    }
}
