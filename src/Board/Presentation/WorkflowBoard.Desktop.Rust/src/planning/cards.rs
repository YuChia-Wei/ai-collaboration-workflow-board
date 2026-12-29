use super::{Form, Pane};
use crate::views::{panel, primary, tag};
use board_composition::product_backlog::{Change, Item, Plan};
use eframe::egui::{self, Button, ComboBox, ScrollArea, Ui};
use uuid::Uuid;

fn flatten<'a>(
    items: &'a [Item],
    parent: Option<Uuid>,
    level: usize,
    rows: &mut Vec<(usize, &'a Item)>,
) {
    for item in items.iter().filter(|i| i.parent_id == parent) {
        rows.push((level, item));
        flatten(items, Some(item.id), level + 1, rows);
    }
}

fn kind_picker(ui: &mut Ui, kind: &mut String) {
    ComboBox::from_id_salt("kind")
        .selected_text(&*kind)
        .show_ui(ui, |ui| {
            for name in ["Epic", "Feature", "User Story", "Task", "Bug"] {
                ui.selectable_value(kind, name.into(), name);
            }
        });
}

impl Pane {
    pub(super) fn tree(&mut self, ui: &mut Ui, plan: &Plan) -> Option<Change> {
        let b = &plan.backlog;
        let mut command = None;
        ui.horizontal_wrapped(|ui| {
            kind_picker(ui, &mut self.kind);
            if ui.add(primary("＋ 新增卡片")).clicked() {
                self.form = Some(Form::create(&self.kind, None))
            }
            ui.add(
                egui::TextEdit::singleline(&mut self.search)
                    .desired_width(170.)
                    .hint_text("篩選標題"),
            );
        });
        let mut rows = vec![];
        flatten(&b.items, None, 0, &mut rows);
        if rows.is_empty() {
            tag(ui, "新增 Epic 開始分解需求，或建立獨立的 Bug。")
        }
        let filter = self.search.trim().to_lowercase();
        for (level, item) in rows {
            if !item.title.to_lowercase().contains(&filter) {
                continue;
            }
            let selected = self.selected == Some(item.id);
            let row = ui.horizontal(|ui| {
                ui.add_space(level as f32 * 18.);
                let drag = ui.dnd_drag_source(egui::Id::new(("order", item.id)), item.id, |ui| {
                    ui.label("⠿");
                });
                drag.response.on_hover_text("拖曳至同層卡片前方");
                tag(ui, &item.kind);
                let stage = b.flows[&item.kind]
                    .state(&item.state_id)
                    .map_or("?", |s| s.label.as_str());
                if ui
                    .add(Button::selectable(selected, &item.title).wrap())
                    .clicked()
                {
                    self.selected = if selected { None } else { Some(item.id) };
                }
                tag(ui, stage);
                if let Some(s) = plan
                    .calendar
                    .sprints
                    .iter()
                    .find(|s| Some(s.id) == item.sprint_id)
                {
                    ui.small(&s.name);
                }
            });
            if let Some(source) = row.response.dnd_release_payload::<Uuid>()
                && *source != item.id
            {
                command = Some(Change::Move {
                    item_id: *source,
                    before_id: Some(item.id),
                });
            }
            if selected {
                if self.jump {
                    row.response.scroll_to_me(Some(egui::Align::Min));
                    self.jump = false;
                }
                panel().show(ui, |ui| {
                    if let Some(c) = self.details(ui, plan, item) {
                        command = Some(c)
                    }
                });
            }
        }
        command
    }
    fn details(&mut self, ui: &mut Ui, plan: &Plan, item: &Item) -> Option<Change> {
        let mut command = None;
        ui.label(&item.description);
        if item.kind == "Bug" {
            ui.label(format!(
                "預期　{}\n實際　{}",
                item.expected_behavior, item.actual_behavior
            ));
            if let Some(story) = plan
                .backlog
                .items
                .iter()
                .find(|s| Some(s.id) == item.related_story_id)
            {
                ui.label(format!("關聯 Story　{}", story.title));
            }
        }
        let siblings: Vec<_> = plan
            .backlog
            .items
            .iter()
            .filter(|i| i.parent_id == item.parent_id)
            .collect();
        let index = siblings.iter().position(|i| i.id == item.id)?;
        ui.horizontal_wrapped(|ui| {
            if ui.button("編輯").clicked() {
                self.form = Some(Form::edit(item))
            }
            let child = match item.kind.as_str() {
                "Epic" => Some("Feature"),
                "Feature" => Some("User Story"),
                "User Story" => Some("Task"),
                _ => None,
            };
            if let Some(child) = child
                && ui.button(format!("新增 {child}")).clicked()
            {
                self.form = Some(Form::create(child, Some(item.id)))
            }
            if ui.add_enabled(index > 0, Button::new("上移")).clicked() {
                command = Some(Change::Move {
                    item_id: item.id,
                    before_id: Some(siblings[index - 1].id),
                })
            }
            if ui
                .add_enabled(index + 1 < siblings.len(), Button::new("下移"))
                .clicked()
            {
                command = Some(Change::Move {
                    item_id: item.id,
                    before_id: siblings.get(index + 2).map(|i| i.id),
                })
            }
        });
        let flow = &plan.backlog.flows[&item.kind];
        ui.horizontal_wrapped(|ui| {
            tag(ui, "變更階段");
            for edge in flow.targets(&item.state_id) {
                if let Ok(to) = flow.state(&edge.to)
                    && ui.button(&to.label).clicked()
                {
                    self.form = Some(Form::step(
                        item.id,
                        edge.to.clone(),
                        edge.mode == "bug_resolution",
                    ))
                }
            }
        });
        ui.collapsing("階段歷程", |ui| {
            for h in &item.history {
                let from = h.from.as_ref().map_or("建立", |s| s.label.as_str());
                ui.label(format!(
                    "{} → {}  {}  {}",
                    from,
                    h.to.label,
                    h.reason,
                    h.resolution.as_deref().unwrap_or("")
                ));
                tag(
                    ui,
                    &format!("{}  ·  {}  ·  修訂 {}", h.at, h.actor, h.revision),
                );
            }
        });
        command
    }
    pub(super) fn board(&mut self, ui: &mut Ui, plan: &Plan) -> Option<Change> {
        kind_picker(ui, &mut self.kind);
        let b = &plan.backlog;
        let flow = b.flows.get(&self.kind)?;
        ScrollArea::horizontal().show(ui, |ui| {
            ui.horizontal_top(|ui| {
                for stage in &flow.states {
                    let response = ui.dnd_drop_zone::<Uuid, _>(panel(), |ui| {
                        ui.set_width(162.);
                        ui.set_min_height(140.);
                        ui.strong(&stage.label);
                        for item in b
                            .items
                            .iter()
                            .filter(|i| i.kind == self.kind && i.state_id == stage.id)
                        {
                            ui.dnd_drag_source(egui::Id::new(("card", item.id)), item.id, |ui| {
                                ui.label(&item.title);
                            });
                            if ui.small_button("查看及移動").clicked() {
                                self.selected = Some(item.id)
                            }
                            ui.separator();
                        }
                    });
                    if let Some(id) = response.1
                        && let Some(item) =
                            b.items.iter().find(|i| i.id == *id && i.kind == self.kind)
                    {
                        if let Some(edge) = flow
                            .targets(&item.state_id)
                            .find(|edge| edge.to == stage.id)
                        {
                            self.form = Some(Form::step(
                                item.id,
                                stage.id.clone(),
                                edge.mode == "bug_resolution",
                            ));
                        } else {
                            self.error = Some("此階段沒有可用的轉換。".into())
                        }
                    }
                }
            });
        });
        if let Some(item) = b
            .items
            .iter()
            .find(|i| Some(i.id) == self.selected && i.kind == self.kind)
        {
            ui.strong(&item.title);
            self.details(ui, plan, item)
        } else {
            None
        }
    }
}
