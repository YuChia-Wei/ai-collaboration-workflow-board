use super::{Form, Pane};
use crate::views::{panel, tag};
use board_composition::product_backlog::{Change, Item, Plan};
use eframe::egui::{self, Button, ComboBox, ScrollArea, Ui};
use uuid::Uuid;

pub(super) fn kind_picker(ui: &mut Ui, kind: &mut String) {
    ComboBox::from_id_salt("kind")
        .selected_text(&*kind)
        .show_ui(ui, |ui| {
            for name in ["Epic", "Feature", "User Story", "Task", "Bug"] {
                ui.selectable_value(kind, name.into(), name);
            }
        });
}

impl Pane {
    pub(super) fn details(&mut self, ui: &mut Ui, plan: &Plan, item: &Item) -> Option<Change> {
        let mut command = None;
        tag(
            ui,
            &format!("{} · 版本 {} · {}", item.kind, item.source_version, item.id),
        );
        if !item.description.is_empty() {
            ui.label(&item.description);
        }
        if let Some(c) = super::agenda::assignments(ui, plan, item) {
            command = Some(c)
        }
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
        ui.horizontal_wrapped(|ui| {
            kind_picker(ui, &mut self.kind);
            if ui.button("設定階段").clicked()
                && let Some(flow) = plan.backlog.flows.get(&self.kind)
            {
                self.form = Some(Form::Flow(super::flow::Editor::new(&self.kind, flow)));
            }
            tag(ui, "拖曳至下一階段，或按「查看及移動」。");
        });
        let b = &plan.backlog;
        let flow = b.flows.get(&self.kind)?;
        let width = (ui.available_width() / flow.states.len() as f32 - 40.).clamp(170., 310.);
        ScrollArea::horizontal().show(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.visuals_mut().widgets.inactive.bg_fill = egui::Color32::from_rgb(228, 235, 241);
                ui.visuals_mut().widgets.active.bg_fill = egui::Color32::from_rgb(194, 231, 223);
                for stage in &flow.states {
                    let response = ui.dnd_drop_zone::<Uuid, _>(panel().inner_margin(12), |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(width);
                            ui.set_min_height(164.);
                            let group: Vec<_> = b
                                .items
                                .iter()
                                .filter(|item| item.kind == self.kind && item.state_id == stage.id)
                                .collect();
                            ui.horizontal_wrapped(|ui| {
                                ui.strong(&stage.label);
                                tag(ui, &format!("{} 張卡", group.len()));
                            });
                            if group.is_empty() {
                                tag(ui, "目前沒有卡片。")
                            }
                            for item in group {
                                panel().inner_margin(12).show(ui, |ui| {
                                    ui.set_width(width - 26.);
                                    ui.dnd_drag_source(ui.id().with(item.id), item.id, |ui| {
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(&item.title).strong(),
                                            )
                                            .wrap(),
                                        );
                                    });
                                    if let Some(s) = plan
                                        .calendar
                                        .sprints
                                        .iter()
                                        .find(|s| Some(s.id) == item.sprint_id)
                                    {
                                        tag(ui, &s.name);
                                    }
                                    if ui.button("查看及移動").clicked() {
                                        self.selected = Some(item.id)
                                    }
                                });
                            }
                        });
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
