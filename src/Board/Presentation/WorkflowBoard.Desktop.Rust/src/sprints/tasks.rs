use super::{
    Action,
    board::{item_line, type_label},
    chrome, edit, field,
    filters::identity,
};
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
    has_current: bool,
    templates: Vec<Template>,
    selected: usize,
    rows: Vec<Row>,
    drafts: std::collections::HashMap<usize, Vec<Row>>,
    dirty: bool,
    discard: bool,
    children_start: usize,
    area: String,
    iteration: String,
    iterations: Vec<String>,
    assignee: String,
    pub plan: Option<Plan>,
    pub results: Option<Vec<Outcome>>,
    pub checking: Option<String>,
    pub(super) origin: Option<Box<super::Inspection>>,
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
        let has_current = iterations.iter().any(|i| i.current);
        let mut paths = vec![iteration.clone()];
        if parent.item.iteration != iteration {
            paths.push(parent.item.iteration.clone());
        }
        let mut seen = std::collections::HashSet::new();
        paths.extend(iterations.into_iter().map(|it| it.path));
        paths.retain(|p| !p.trim().is_empty() && seen.insert(p.clone()));
        let mut editor = Self {
            area: parent.item.area.clone(),
            assignee: parent.item.assigned_to.clone(),
            parent,
            iteration,
            iterations: paths,
            has_current,
            templates,
            selected: 0,
            rows: vec![],
            drafts: Default::default(),
            dirty: false,
            discard: false,
            children_start: 0,
            plan: None,
            checking: None,
            origin: None,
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
        if !self.rows.is_empty() {
            self.drafts
                .insert(self.selected, std::mem::take(&mut self.rows));
        }
        self.rows = self.drafts.remove(&index).unwrap_or_else(|| {
            fields
                .into_iter()
                .map(|fields| Row {
                    enabled: true,
                    hours: fields
                        .remaining_work
                        .map(|n| n.to_string())
                        .unwrap_or_default(),
                    fields,
                })
                .collect()
        });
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

    pub(super) fn back(&mut self, action: &mut Action) {
        if self.discard {
            self.discard = false;
        } else if self.plan.is_some() && self.results.is_none() {
            self.plan = None;
            self.checking = None;
        } else if self.dirty && self.results.is_none() {
            self.discard = true;
        } else {
            *action = Action::Back;
        }
    }

    pub fn tools(&mut self, ui: &mut Ui, action: &mut Action) {
        ui.horizontal_wrapped(|ui| {
            if self.discard {
                ui.colored_label(RED, "捨棄這次尚未送出的修改？");
                if ui.button("繼續編輯").clicked() {
                    self.discard = false;
                }
                if ui.button("捨棄草稿").clicked() {
                    *action = Action::Back;
                }
                return;
            }
            let back = if self.origin.is_some() {
                "返回工作項目"
            } else {
                "回到看板"
            };
            if ui.button(back).clicked() {
                if self.dirty && self.results.is_none() {
                    self.discard = true;
                    return;
                }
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
                ui.separator();
                ui.label("範本");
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
                let count = self.rows.iter().filter(|r| r.enabled).count();
                if ui.add_enabled(count > 0, primary("預覽 Task")).clicked() {
                    *action = Action::Preview;
                }
                ui.colored_label(
                    MUTED,
                    if count == 0 {
                        "請至少勾選一筆 Task".into()
                    } else {
                        format!("已選 {count} 筆")
                    },
                );
            }
        });
    }

    pub fn show(&mut self, ui: &mut Ui, action: &mut Action) {
        if self.discard {
            ui.disable();
        }
        let p = &self.parent.item;
        chrome::surface(ui, 14).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                type_label(ui, p);
                ui.label(RichText::new(&p.title).size(18.).strong());
                ui.colored_label(MUTED, &p.state);
            });
            ui.label(
                RichText::new(format!(
                    "{}    ·    {}    ·    {}    ·    修訂 {}",
                    identity(p),
                    p.area,
                    p.iteration,
                    p.revision
                ))
                .size(14.)
                .color(MUTED),
            );
            if !self.parent.children.is_empty() && self.results.is_none() {
                ui.collapsing(
                    format!(
                        "所有直接子項  ·  {} 筆（含其他迭代）",
                        self.parent.children.len()
                    ),
                    |ui| {
                        if self.parent.children.len() > 20 {
                            ui.horizontal(|ui| {
                                if ui
                                    .add_enabled(
                                        self.children_start > 0,
                                        egui::Button::new("上一組"),
                                    )
                                    .clicked()
                                {
                                    self.children_start -= 20;
                                }
                                ui.label(format!(
                                    "{}–{} / {}",
                                    self.children_start + 1,
                                    (self.children_start + 20).min(self.parent.children.len()),
                                    self.parent.children.len()
                                ));
                                if ui
                                    .add_enabled(
                                        self.children_start + 20 < self.parent.children.len(),
                                        egui::Button::new("下一組"),
                                    )
                                    .clicked()
                                {
                                    self.children_start += 20;
                                }
                            });
                        }
                        for child in self
                            .parent
                            .children
                            .iter()
                            .skip(self.children_start)
                            .take(20)
                        {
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
        chrome::surface(ui, 16).show(ui, |ui| {
            ui.set_width(ui.available_width());
            chrome::step(ui, "01", "開單位置與指派人");
            if !self.has_current {
                ui.colored_label(MUTED, "未取得當期，已沿用父項迭代，請先確認。");
            }
            let split = ui.available_width() >= 860.;
            let controls = |ui: &mut Ui| {
                let w = ui.available_width();
                let width = if split {
                    (w - 300.) / 2.
                } else {
                    (w - 240.).max(210.)
                };
                ui.horizontal_wrapped(|ui| {
                    let label = ui.label("迭代");
                    let pick = egui::ComboBox::from_id_salt("choose-target")
                        .height(super::filters::HEIGHT)
                        .width(width + 100.)
                        .truncate()
                        .selected_text(&self.iteration)
                        .show_ui(ui, |ui| {
                            super::filters::options(ui, self.iterations.len(), |ui, i| {
                                let path = &self.iterations[i];
                                if ui.selectable_label(path == &self.iteration, path).clicked() {
                                    self.dirty |= &self.iteration != path;
                                    self.iteration.clone_from(path);
                                }
                            });
                        })
                        .response
                        .labelled_by(label.id)
                        .on_hover_text(&self.iteration);
                    ui.ctx()
                        .accesskit_node_builder(pick.id, |node| node.set_label("Task 迭代"));
                    if split {
                        self.dirty |= field(ui, "Area", &mut self.area, width).changed();
                    }
                });
                if !split {
                    ui.horizontal(|ui| {
                        self.dirty |= field(ui, "Area", &mut self.area, width).changed();
                    });
                }
                ui.horizontal_wrapped(|ui| {
                    self.dirty |= field(ui, "統一指派", &mut self.assignee, width - 31.).changed();
                    if ui.button("套用至所有列").clicked() {
                        for row in &mut self.rows {
                            self.dirty |= row.fields.assigned_to != self.assignee;
                            row.fields.assigned_to.clone_from(&self.assignee);
                        }
                    }
                    ui.label(RichText::new("空白時省略指派欄位").size(13.).color(MUTED));
                });
            };
            ui.scope(controls);
        });
        chrome::surface(ui, 16).show(ui, |ui| {
            ui.set_width(ui.available_width());
            chrome::step(ui, "02", "勾選本次要建立的 Task");
            let width = ui.available_width();
            let large = width >= 865.;
            for (index, row) in self.rows.iter_mut().enumerate() {
                let f = &mut row.fields;
                ui.push_id(&f.key, |ui| {
                    if index > 0 {
                        ui.separator();
                    }
                    ui.horizontal_wrapped(|ui| {
                        self.dirty |= ui.checkbox(&mut row.enabled, &f.key).changed();
                        ui.add_enabled_ui(row.enabled, |ui| {
                            self.dirty |= field(
                                ui,
                                "標題",
                                &mut f.title,
                                if large {
                                    (width * 0.30).floor()
                                } else {
                                    width - 220.
                                },
                            )
                            .changed();
                        });
                        if let Some(existing) = self.parent.existing(&f.title) {
                            chrome::pill(ui, &format!("已有 #{existing}"), MUTED, chrome::SURFACE);
                        }
                    });
                    if row.enabled {
                        ui.horizontal_wrapped(|ui| {
                            self.dirty |= field(
                                ui,
                                "指派給",
                                &mut f.assigned_to,
                                if large { width * 0.30 } else { 174. },
                            )
                            .changed();
                            self.dirty |=
                                field(ui, "標籤", &mut f.tags, if large { 145. } else { 89. })
                                    .changed();
                            self.dirty |= field(ui, "剩餘工時", &mut row.hours, 70.).changed();
                        });
                        ui.collapsing("活動與說明", |ui| {
                            ui.horizontal_wrapped(|ui| {
                                self.dirty |=
                                    field(ui, "活動", f.activity.get_or_insert_default(), 250.)
                                        .changed();
                            });
                            self.dirty |=
                                edit(ui, "說明", f.description.get_or_insert_default(), 3)
                                    .changed();
                        });
                    }
                });
            }
        });
    }
}

fn preview(ui: &mut Ui, plan: &Plan, action: &mut Action, checking: &mut Option<String>) {
    let pending = plan.tasks.iter().filter(|t| t.needs_review).count();
    let existing = plan
        .tasks
        .iter()
        .filter(|t| t.existing_id.is_some() && !t.needs_review)
        .count();
    let new = plan.tasks.len() - pending - existing;
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("開單預覽").size(18.).strong());
        chrome::pill(ui, &format!("新增 {new}"), TEAL, chrome::rgb(218, 244, 236));
        chrome::pill(
            ui,
            &format!("略過 {existing}"),
            MUTED,
            chrome::rgb(229, 235, 242),
        );
        if pending > 0 {
            chrome::pill(
                ui,
                &format!("待核對 {pending}"),
                RED,
                chrome::rgb(255, 230, 232),
            );
        }
    });
    ui.label(format!("目標  ·  {}", plan.scope));
    ui.colored_label(
        MUTED,
        if plan.can_write {
            "送出前會再次核對子項，同名 Task 保持原值。"
        } else {
            "本次僅預覽，不會在來源建立工作項目。"
        },
    );
    for task in &plan.tasks {
        let f = &task.fields;
        panel(ui).inner_margin(12).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                if let Some(id) = task.existing_id {
                    chrome::pill(ui, &format!("略過 · 已有 #{id}"), MUTED, chrome::SURFACE);
                } else if task.needs_review {
                    chrome::pill(ui, "上次結果未明", RED, chrome::rgb(255, 230, 232));
                } else {
                    chrome::pill(ui, "新增", TEAL, chrome::rgb(218, 244, 236));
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
        chrome::surface(ui, 14).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                let (ink, bg) = if result.succeeded() {
                    (TEAL, chrome::rgb(218, 244, 236))
                } else {
                    (RED, chrome::rgb(255, 230, 232))
                };
                chrome::pill(ui, &format!("{status}{id}"), ink, bg);
                ui.strong(&result.title);
            });
            if let Some(reason) = &result.message {
                ui.label(reason);
            }
        });
    }
    if results.iter().any(|r| r.status == Status::Unknown) {
        ui.colored_label(
            RED,
            "請先在來源核對父項與子 Task，勿重複送出。未明項目會保留待核對標記。",
        );
    }
}
