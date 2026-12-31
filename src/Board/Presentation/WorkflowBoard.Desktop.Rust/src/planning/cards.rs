use super::{Form, Pane, drag};
use crate::views::{panel, tag};
use board_composition::product_backlog::{Change, Item, Plan, child_kind};
use eframe::egui::{self, Button, ComboBox, ScrollArea, Ui};
use std::collections::HashMap;
use uuid::Uuid;

pub(super) fn kind_picker(ui: &mut Ui, kind: &mut String) {
    ComboBox::from_id_salt("kind")
        .selected_text(&*kind)
        .show_ui(ui, |ui| {
            for name in ["Epic", "Feature", "User Story", "Task", "Bug"] {
                super::choice(ui, kind, name.into(), name);
            }
        });
}

impl Pane {
    pub(super) fn board_kind(&self) -> &str {
        if self.sprint.active {
            &self.sprint.kind
        } else {
            &self.kind
        }
    }

    fn board_selection(&self) -> Option<Uuid> {
        if self.sprint.active {
            self.sprint.selected
        } else {
            self.selected
        }
    }

    pub(super) fn details(
        &mut self,
        ui: &mut Ui,
        plan: &Plan,
        item: &Item,
        worker: &super::Worker,
    ) -> Option<Change> {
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
            if let Some(child) = child_kind(&item.kind)
                && ui.button(format!("新增 {child}")).clicked()
            {
                self.form = Some(Form::create(child, Some(item)))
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
        if !self.sprint.active {
            self.lanes.actions(ui, item.id);
            self.relations(ui, plan, item);
            if let Some(product) = self.product {
                self.support.show(ui, worker, product, item);
            }
        }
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
    fn lane(
        &mut self,
        ui: &mut Ui,
        stage: &str,
        items: &[&Item],
        sprints: &HashMap<Uuid, &str>,
        height: f32,
        origin: drag::Origin,
    ) {
        if items.is_empty() {
            tag(ui, "目前沒有卡片。");
            return;
        }
        let row = ui.spacing().interact_size.y.max(32.);
        let frame = crate::sprints::chrome::surface(ui, 10);
        let header = if self.board_kind() == "Task" {
            row + CARD_GAP
        } else {
            0.
        };
        let card_height = header + row * 2. + CARD_GAP + frame.total_margin().sum().y;
        ScrollArea::vertical()
            .id_salt(("board", self.board_kind(), stage))
            .max_height(height)
            .auto_shrink([false, true])
            .show_rows(ui, card_height, items.len(), |ui, range| {
                for item in &items[range] {
                    let sprint = item.sprint_id.and_then(|id| sprints.get(&id).copied());
                    ui.push_id(item.id, |ui| {
                        if board_card(
                            ui,
                            item,
                            origin.card(item.id),
                            self.names.label(item),
                            row,
                            sprint,
                            self.board_selection() == Some(item.id),
                        ) {
                            if self.sprint.active {
                                self.sprint.selected = Some(item.id);
                            } else {
                                self.selected = Some(item.id);
                            }
                        }
                    });
                }
            });
    }

    pub(super) fn board(
        &mut self,
        ui: &mut Ui,
        plan: &Plan,
        worker: &super::Worker,
        id: Uuid,
    ) -> Option<Change> {
        ui.horizontal_wrapped(|ui| {
            if self.sprint.active {
                if self.sprint.kind.is_empty() {
                    self.sprint.kind = ["Task", "User Story", "Bug", "Feature", "Epic"]
                        .into_iter()
                        .find(|kind| plan.backlog.items.iter().any(|i| i.kind == *kind))
                        .unwrap_or("Task")
                        .into();
                }
                ui.label("類型");
                kind_picker(ui, &mut self.sprint.kind);
                self.sprint.filters.show(ui, plan);
            } else {
                kind_picker(ui, &mut self.kind);
                if ui.button("設定階段").clicked()
                    && let Some(flow) = plan.backlog.flows.get(&self.kind)
                {
                    self.form = Some(Form::Flow(super::flow::Editor::new(&self.kind, flow)));
                }
            }
            tag(ui, "拖曳卡片至目標階段，或按「查看及移動」。");
        });
        let b = &plan.backlog;
        let kind = self.board_kind().to_owned();
        let flow = b.flows.get(&kind)?;
        let term = self.sprint.filters.term();
        let visible = |i: &Item, board: &Pane| {
            i.kind == kind && (!board.sprint.active || board.sprint.filters.matches(i, &term))
        };
        let origin = self.drag_origin(id, b.revision);
        let width = (ui.available_width() / flow.states.len() as f32 - 40.).clamp(170., 310.);
        let mut by_stage = HashMap::<&str, Vec<&Item>>::new();
        for item in b.items.iter().filter(|i| visible(i, self)) {
            by_stage.entry(&item.state_id).or_default().push(item);
        }
        if by_stage.is_empty() && self.sprint.active {
            tag(ui, &format!("此篩選條件沒有 {kind}"));
        }
        let sprints = plan
            .calendar
            .sprints
            .iter()
            .map(|s| (s.id, s.name.as_str()))
            .collect::<HashMap<_, _>>();
        let opened = b
            .items
            .iter()
            .any(|i| Some(i.id) == self.board_selection() && visible(i, self));
        let height =
            (ui.ctx().content_rect().height() - if opened { 640. } else { 360. }).clamp(150., 820.);
        ScrollArea::horizontal()
            .id_salt("board-lanes")
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    if !crate::platform::high_contrast(ui.ctx()) {
                        ui.visuals_mut().widgets.inactive.bg_fill =
                            egui::Color32::from_rgb(228, 235, 241);
                        ui.visuals_mut().widgets.active.bg_fill =
                            egui::Color32::from_rgb(194, 231, 223);
                    }
                    for stage in &flow.states {
                        let response =
                            ui.dnd_drop_zone::<drag::Card, _>(panel(ui).inner_margin(12), |ui| {
                                ui.vertical(|ui| {
                                    ui.set_width(width);
                                    ui.set_min_height(164.);
                                    let group =
                                        by_stage.remove(stage.id.as_str()).unwrap_or_default();
                                    ui.horizontal_wrapped(|ui| {
                                        let (ink, fill) =
                                            crate::sprints::chrome::phase_color(&stage.label);
                                        crate::sprints::chrome::pill(ui, &stage.label, ink, fill);
                                        tag(ui, &format!("{} 張卡", group.len()));
                                    });
                                    if stage.id == flow.initial {
                                        self.add_card(ui, b, true);
                                    }
                                    self.lane(ui, &stage.id, &group, &sprints, height, origin);
                                });
                            });
                        if let Some(card) = response.1
                            && ui.input(|i| i.pointer.primary_released())
                            && let Some(id) = origin.resolve(&card)
                            && let Some(item) =
                                b.items.iter().find(|i| i.id == id && visible(i, self))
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
        origin.preview(ui, &b.items);
        if !self.sprint.active {
            self.lanes.show(ui, worker, id, b, &self.kind, origin);
        }
        if let Some(item) = b
            .items
            .iter()
            .find(|i| Some(i.id) == self.board_selection() && visible(i, self))
        {
            ui.strong(self.names.label(item));
            self.details(ui, plan, item, worker)
        } else {
            None
        }
    }
}

const CARD_GAP: f32 = 6.;

// Keep every slot the same height while scrolling. The full title is also in the inspector.
fn board_card(
    ui: &mut Ui,
    item: &Item,
    dragged: drag::Card,
    display: &str,
    row: f32,
    sprint: Option<&str>,
    selected: bool,
) -> bool {
    let mut card = crate::sprints::chrome::surface(ui, 10);
    if selected {
        card.stroke.color = crate::views::TEAL;
    }
    let body = crate::card_ui::body(ui, card, true, |ui| {
        ui.spacing_mut().item_spacing.y = CARD_GAP;
        if item.kind == "Task" {
            ui.horizontal(|ui| {
                ui.set_height(row);
                crate::card_ui::grip(ui);
                crate::card_ui::task_badge(ui, &item.id.to_string()[..8], false);
            });
        }
        let title = ui
            .horizontal(|ui| {
                ui.set_height(row);
                if item.kind != "Task" {
                    crate::card_ui::grip(ui);
                }
                ui.add(egui::Label::new(egui::RichText::new(display).strong()).truncate())
                    .on_hover_text(display)
            })
            .inner;
        ui.horizontal(|ui| {
            ui.set_height(row);
            ui.spacing_mut().item_spacing.x = 6.;
            let view = ui
                .selectable_label(selected, "查看及移動")
                .labelled_by(title.id);
            if let Some(text) = sprint {
                ui.add(egui::Label::new(egui::RichText::new(text).small()).truncate())
                    .on_hover_text(text);
            }
            view.clicked()
        })
        .inner
    });
    dragged.attach(&body.response);
    body.response.clicked() || body.inner
}
