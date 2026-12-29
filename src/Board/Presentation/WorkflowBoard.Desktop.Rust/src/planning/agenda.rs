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

#[derive(Default)]
pub(super) struct Agenda {
    pub period: Period,
    query: String,
    page: usize,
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
        let previous = self.agenda.period;
        if self.agenda.period == Period::First
            && let Some(first) = plan.calendar.sprints.first()
        {
            self.agenda.period = Period::Sprint(first.id);
        }
        for sprint in &plan.calendar.sprints {
            let count = groups.get(&Some(sprint.id)).map_or(0, Vec::len);
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(
                    &mut self.agenda.period,
                    Period::Sprint(sprint.id),
                    &sprint.name,
                );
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
            &mut self.agenda.period,
            Period::Unscheduled,
            format!("尚未排期 · {} 張卡", groups.get(&None).map_or(0, Vec::len)),
        );
        ui.separator();
        if previous != self.agenda.period {
            self.agenda.query.clear();
            self.agenda.page = 0;
        }
        let target = match self.agenda.period {
            Period::First | Period::Unscheduled => None,
            Period::Sprint(id) => Some(id),
        };
        let Some(cards) = groups.get(&target) else {
            tag(ui, "此期間尚無卡片。");
            return None;
        };
        let agenda = &mut self.agenda;
        let rows = ui
            .horizontal_wrapped(|ui| {
                if crate::views::search(ui, &mut agenda.query, "搜尋排程卡片", 205.) {
                    agenda.page = 0;
                }
                if !agenda.query.is_empty() && ui.button("清除排程篩選").clicked() {
                    agenda.page = 0;
                    agenda.query.clear();
                }
                let query = board_wire::OrdinalQuery::new(agenda.query.trim());
                let matches = cards
                    .iter()
                    .copied()
                    .filter(|item| {
                        query.matches(self.names.label(item))
                            || query.matches(&item.kind)
                            || query.matches(&item.id.to_string())
                    })
                    .collect::<Vec<_>>();
                if !query.is_empty() {
                    tag(ui, &format!("符合 {} / {} 張", matches.len(), cards.len()));
                }
                let page = crate::views::page(ui, "排程", &mut agenda.page, matches.len(), 10);
                matches[page].to_vec()
            })
            .inner;
        if rows.is_empty() {
            tag(ui, "本期沒有符合篩選的卡片。");
        }
        for item in rows {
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
