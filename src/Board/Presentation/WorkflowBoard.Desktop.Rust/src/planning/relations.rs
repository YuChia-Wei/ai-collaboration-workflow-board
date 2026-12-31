use super::Pane;
use board_composition::product_backlog::{Item, Plan, child_kind};
use eframe::egui::{Button, ScrollArea, Ui};
use uuid::Uuid;

fn entry(ui: &mut Ui, name: String, row: f32) -> bool {
    let button = ui.add_sized(
        [ui.available_width(), row],
        Button::selectable(false, (name.clone(), eframe::egui::Atom::grow())).truncate(),
    );
    ui.ctx()
        .accesskit_node_builder(button.id, |n| n.set_label(name.clone()));
    button.on_hover_text(name).clicked()
}

impl Pane {
    pub(super) fn relations(&mut self, ui: &mut Ui, plan: &Plan, card: &Item) {
        let Some(family) = plan.backlog.relations(card.id) else {
            return;
        };
        let mut target = None;
        let row = ui.spacing().interact_size.y.max(26.);
        if let Some(parent) = family.parent
            && entry(
                ui,
                format!("上層 · {} · {}", parent.kind, self.names.label(parent)),
                row,
            )
        {
            target = Some(parent)
        }
        if let Some(story) = family.story
            && entry(ui, format!("關聯 Story　{}", self.names.label(story)), row)
        {
            target = Some(story)
        }
        if child_kind(&card.kind).is_some() {
            ui.strong(format!(
                "直屬子項 {} · 已關閉 {}",
                family.children.len(),
                family.closed
            ));
            list(
                ui,
                card.id,
                "children",
                &family.children,
                row,
                |ui, item| {
                    let label = plan
                        .backlog
                        .flows
                        .get(&item.kind)
                        .and_then(|flow| flow.state(&item.state_id).ok())
                        .map_or("找不到階段", |s| s.label.as_str());
                    let sprint = item.sprint_id.map_or("尚未排期", |id| {
                        plan.calendar
                            .sprints
                            .iter()
                            .find(|s| s.id == id)
                            .map_or("找不到 Sprint", |s| s.name.as_str())
                    });
                    if entry(
                        ui,
                        format!(
                            "{} · {} · {} · {}",
                            item.kind,
                            self.names.label(item),
                            label,
                            sprint
                        ),
                        row,
                    ) {
                        target = Some(item);
                    }
                },
            );
        }
        list(ui, card.id, "bugs", &family.bugs, row, |ui, item| {
            if entry(ui, format!("相關 Bug · {}", self.names.label(item)), row) {
                target = Some(item);
            }
        });
        if let Some(item) = target {
            self.reveal(item.id);
            self.kind.clone_from(&item.kind);
            ui.ctx().request_repaint();
        }
    }
}

fn list<'a>(
    ui: &mut Ui,
    id: Uuid,
    group: &str,
    items: &[&'a Item],
    row: f32,
    mut render: impl FnMut(&mut Ui, &'a Item),
) {
    if !items.is_empty() {
        ScrollArea::vertical()
            .id_salt((group, id))
            .max_height(142.)
            .show_rows(ui, row, items.len(), |ui, range| {
                for item in &items[range] {
                    ui.push_id(item.id, |ui| render(ui, item));
                }
            });
    }
}
