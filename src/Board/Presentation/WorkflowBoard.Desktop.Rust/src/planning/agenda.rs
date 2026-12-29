use super::{Change, Form, Pane, Plan};
use crate::views::{primary, tag};
use board_composition::product_backlog::{Edit, Item};
use eframe::egui::Ui;
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum Period {
    #[default]
    First,
    Sprint(Uuid),
    Unscheduled,
}

fn assign(item: &Item, sprint_id: Option<Uuid>) -> Change {
    Change::Edit(Edit {
        item_id: item.id,
        title: item.title.clone(),
        description: item.description.clone(),
        related_story_id: item.related_story_id,
        expected_behavior: item.expected_behavior.clone(),
        actual_behavior: item.actual_behavior.clone(),
        sprint_id: Some(sprint_id),
        status: None,
    })
}

pub(super) fn assignments(ui: &mut Ui, plan: &Plan, item: &Item) -> Option<Change> {
    if plan.calendar.sprints.is_empty() {
        return None;
    }
    let mut command = None;
    let options = |ui: &mut Ui| {
        ui.horizontal_wrapped(|ui| {
            if item.sprint_id.is_some() && ui.button("移出 Sprint").clicked() {
                command = Some(assign(item, None))
            }
            for sprint in &plan.calendar.sprints {
                if item.sprint_id == Some(sprint.id) {
                    ui.strong(format!("已排入 {}", sprint.name));
                } else if ui
                    .button(format!("排入 {}", sprint.name))
                    .on_hover_text(format!("{} – {}", sprint.start_date, sprint.end_date))
                    .clicked()
                {
                    command = Some(assign(item, Some(sprint.id)));
                }
            }
        });
    };
    if plan.calendar.sprints.len() > 4 {
        ui.collapsing("調整 Sprint", options);
    } else {
        ui.scope(options);
    }
    command
}

impl Pane {
    pub(super) fn sprints(&mut self, ui: &mut Ui, plan: &Plan) -> Option<Change> {
        let settings = plan.calendar.sprint_settings;
        ui.horizontal_wrapped(|ui| {
            if ui.add(primary("新增 Sprint")).clicked() {
                self.form = Some(Form::Dates(Box::new(super::dates::Dates::new(
                    &plan.calendar,
                    None,
                ))));
            }
            if ui.button("設定預設週期").clicked() {
                self.form = Some(Form::Settings(settings));
            }
            tag(
                ui,
                &format!(
                    "每 {} 週 · 星期 {} 開始",
                    settings.duration_weeks, settings.start_weekday
                ),
            );
        });
        let mut groups = HashMap::<_, Vec<_>>::new();
        for card in &plan.backlog.items {
            groups.entry(card.sprint_id).or_default().push(card);
        }
        let mut moved = None;
        if self.agenda == Period::First
            && let Some(first) = plan.calendar.sprints.first()
        {
            self.agenda = Period::Sprint(first.id);
        }
        for sprint in &plan.calendar.sprints {
            let count = groups.get(&Some(sprint.id)).map_or(0, Vec::len);
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.agenda, Period::Sprint(sprint.id), &sprint.name);
                ui.monospace(format!("{} – {}", sprint.start_date, sprint.end_date));
                tag(ui, &format!("{count} 張卡"));
                let adjust = ui.button("調整日期");
                ui.ctx().accesskit_node_builder(adjust.id, |node| {
                    node.set_label(format!(
                        "調整日期 · {} · {}",
                        sprint.name, sprint.start_date
                    ));
                });
                if adjust.clicked() {
                    self.form = Some(Form::Dates(Box::new(super::dates::Dates::new(
                        &plan.calendar,
                        Some(sprint),
                    ))))
                }
            });
        }
        ui.selectable_value(
            &mut self.agenda,
            Period::Unscheduled,
            format!("尚未排期 · {} 張卡", groups.get(&None).map_or(0, Vec::len)),
        );
        ui.separator();
        let target = match self.agenda {
            Period::First | Period::Unscheduled => None,
            Period::Sprint(id) => Some(id),
        };
        let Some(cards) = groups.get(&target) else {
            tag(ui, "此期間尚無卡片。");
            return None;
        };
        for item in cards {
            ui.push_id(item.id, |ui| {
                ui.horizontal_wrapped(|ui| {
                    tag(ui, &item.kind);
                    if ui.selectable_label(false, self.names.label(item)).clicked() {
                        self.reveal(item.id)
                    }
                    if let Ok(stage) = plan.backlog.flows[&item.kind].state(&item.state_id) {
                        ui.label(&stage.label);
                    }
                    if ui.small_button("變更排期").clicked() {
                        self.form = Some(Form::edit(item));
                    }
                    if target.is_some() && ui.small_button("移出此期").clicked() {
                        moved = Some(assign(item, None))
                    }
                });
                ui.separator();
            });
        }
        moved
    }
}
