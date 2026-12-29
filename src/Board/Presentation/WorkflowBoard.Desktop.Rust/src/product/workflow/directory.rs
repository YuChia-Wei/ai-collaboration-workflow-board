//! Group a single read by workflow status. Keep only positions into that read.
//! When a search hides the selection none of its commands should stay on screen.
use super::*;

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
            search(ui, &mut flow.search, "篩選工作名稱或識別碼", 280.);
            if !flow.search.is_empty() && ui.button("清除工作篩選").clicked() {
                flow.search.clear();
            }
        });
        if self.filter != flow.search {
            *self = Self::build(data, flow.search.clone(), flow.selected.as_deref());
        }
        let mut visible = false;
        for (name, section) in NAMES.iter().zip(&mut self.sections) {
            if section.indices.is_empty() {
                continue;
            }
            ui.push_id(name, |ui| {
                let total = section.indices.len();
                let pages = total.div_ceil(PAGE);
                ui.horizontal_wrapped(|ui| {
                    ui.strong(format!("{name} · {total} 筆"));
                    if pages > 1 {
                        if ui
                            .add_enabled(section.page > 0, Button::new(format!("{name}上一頁")))
                            .clicked()
                        {
                            section.page -= 1;
                        }
                        if ui
                            .add_enabled(
                                section.page + 1 < pages,
                                Button::new(format!("{name}下一頁")),
                            )
                            .clicked()
                        {
                            section.page += 1;
                        }
                        tag(ui, &format!("第 {} / {pages} 頁", section.page + 1));
                    }
                });
                for &index in section.indices.iter().skip(section.page * PAGE).take(PAGE) {
                    let row = &data.workflows[index];
                    let id = text(&row["workflow_id"]);
                    let title = text(&row["title"]);
                    let selected = flow.selected.as_deref() == Some(id);
                    visible |= selected;
                    ui.push_id(id, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            let action = ui.add(
                                Button::selectable(selected, format!("{title} · {id}")).wrap(),
                            );
                            let counts = format!(
                                "關聯 {} · 受阻 {} · 待決 {}",
                                rows(&row["pbis"]).len(),
                                rows(&row["blocked_tasks"]).len(),
                                rows(&row["pending_decisions"]).len()
                            );
                            let info =
                                format!("修訂 {} · {}", row["revision"], text(&row["updated_at"]));
                            tag(ui, &counts);
                            tag(ui, &info);
                            ui.ctx().accesskit_node_builder(action.id, |node| {
                                node.set_description(format!("{name}　{counts}　{info}"))
                            });
                            if action.clicked() && !selected {
                                flow.selected = Some(id.to_string());
                                flow.refresh = true;
                            }
                        });
                    });
                }
            });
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
