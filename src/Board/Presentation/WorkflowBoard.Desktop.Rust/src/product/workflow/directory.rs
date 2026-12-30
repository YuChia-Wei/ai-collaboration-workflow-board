//! Group a single read by workflow status. Keep only positions into that read.
//! When a search hides the selection none of its commands should stay on screen.
use super::*;
use crate::sprints::chrome;

const PAGE: usize = 6;
const NAMES: [&str; 6] = ["執行中", "草稿", "暫停", "已完成", "已取消", "其他狀態"];

fn phase(value: &str) -> usize {
    match value {
        "active" => 0,
        "draft" => 1,
        "paused" => 2,
        "completed" => 3,
        "cancelled" => 4,
        _ => 5,
    }
}

#[derive(Default)]
struct Section {
    indices: Vec<usize>,
    page: usize,
}
#[derive(Default)]
pub(in crate::product) struct Directory {
    sections: [Section; NAMES.len()],
    filter: String,
}

impl Directory {
    pub(in crate::product) fn build(
        board: &PlanningSnapshot,
        filter: String,
        selected: Option<&str>,
    ) -> Self {
        let query = board_wire::OrdinalQuery::new(filter.trim());
        let mut result = Self {
            filter,
            ..Default::default()
        };
        for (index, row) in board.workflows.iter().enumerate() {
            let id = text(&row["workflow_id"]);
            if query.matches(id) || query.matches(text(&row["title"])) {
                let section = &mut result.sections[phase(text(&row["status"]))];
                if selected == Some(id) {
                    section.page = section.indices.len() / PAGE;
                }
                section.indices.push(index);
            }
        }
        result
    }
    pub(super) fn show(&mut self, ui: &mut Ui, flow: &mut Flow, data: &PlanningSnapshot) -> bool {
        if flow.selected.is_none() {
            flow.selected = Some(text(&data.workflows[0]["workflow_id"]).into())
        }
        ui.horizontal_wrapped(|ui| {
            chrome::segmented(ui, &mut flow.by_status, "依清單");
            search(ui, &mut flow.search, "篩選工作名稱或識別碼", 280.);
            if !flow.search.is_empty() && ui.button("清除工作篩選").clicked() {
                flow.search.clear();
            }
        });
        if self.filter != flow.search {
            *self = Self::build(data, flow.search.clone(), flow.selected.as_deref());
        }
        let mut visible = false;
        let by_status = flow.by_status;
        let mut groups = |ui: &mut Ui| {
            for (name, section) in NAMES.iter().zip(&mut self.sections) {
                if section.indices.is_empty() {
                    continue;
                }
                ui.push_id(name, |ui| {
                    ui.vertical(|ui| {
                        if flow.by_status {
                            ui.set_width(285.);
                        } else {
                            ui.set_width(ui.available_width());
                        }
                        visible |= section.cards(ui, name, flow, data);
                    });
                });
            }
        };
        if by_status {
            ScrollArea::horizontal()
                .id_salt("workflow-phases")
                .show(ui, |ui| {
                    ui.horizontal_top(groups);
                });
        } else {
            groups(ui);
        }
        if !visible && !flow.refresh {
            ui.label(if self.sections.iter().all(|s| s.indices.is_empty()) {
                "沒有相符的工作流。"
            } else if self.filter.trim().is_empty() {
                "請從本頁選擇工作流。"
            } else {
                "請從篩選結果選擇工作流。"
            });
        }
        visible
    }
}

impl Section {
    fn cards(&mut self, ui: &mut Ui, name: &str, flow: &mut Flow, data: &PlanningSnapshot) -> bool {
        let total = self.indices.len();
        let range = ui
            .horizontal_wrapped(|ui| {
                let (ink, fill) = chrome::phase_color(name);
                chrome::pill(ui, &format!("{name} · {total} 筆"), ink, fill);
                crate::views::page(ui, name, &mut self.page, total, PAGE)
            })
            .inner;
        let mut visible = false;
        for &index in &self.indices[range] {
            let row = &data.workflows[index];
            let id = text(&row["workflow_id"]);
            let selected = flow.selected.as_deref() == Some(id);
            visible |= selected;
            let response = ui.push_id(id, |ui| {
                let mut surface = chrome::surface(ui, 10);
                if selected {
                    surface.stroke = egui::Stroke::new(1.5_f32, TEAL);
                }
                surface
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 5.;
                        let title = text(&row["title"]);
                        let button = Button::new((
                            egui::RichText::new(title).strong().size(16.),
                            egui::Atom::grow(),
                        ))
                        .frame(false)
                        .wrap()
                        .selected(selected);
                        let action = ui.add_sized([ui.available_width(), 27.], button);
                        let counts = format!(
                            "關聯 {} · 受阻 {} · 待決 {}",
                            rows(&row["pbis"]).len(),
                            rows(&row["blocked_tasks"]).len(),
                            rows(&row["pending_decisions"]).len()
                        );
                        let info =
                            format!("修訂 {} · {}", row["revision"], text(&row["updated_at"]));
                        ui.horizontal_wrapped(|ui| {
                            tag(ui, &counts);
                            if !flow.by_status {
                                tag(ui, &info);
                            }
                        });
                        ui.ctx().accesskit_node_builder(action.id, |node| {
                            node.set_label(format!("{title} · {id}"));
                            node.set_selected(selected);
                            node.set_description(format!("{name}　{counts}　{info}"));
                        });
                        action.on_hover_text(format!("{id}\n{info}")).clicked()
                    })
                    .inner
            });
            if response.inner && !selected {
                flow.selected = Some(id.to_string());
                flow.refresh = true;
            }
        }
        visible
    }
}
