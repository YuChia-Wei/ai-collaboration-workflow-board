use super::{Action, field};
use crate::views::{INK, MUTED, TEAL, panel, primary};
use eframe::egui::{self, Color32, RichText, Ui};
use sprint_sources::{Board, Item, Iteration};
use std::collections::HashMap;

const PAGE: usize = 16;

#[derive(Default)]
pub(super) struct List {
    iterations: Vec<Iteration>,
    sprint: Option<Iteration>,
    groups: Vec<Group>,
    matching: Vec<usize>,
    query: String,
    lookup: String,
    page: usize,
    loaded: bool,
    by_status: bool,
    lanes: Vec<Lane>,
    first_lane: usize,
}

#[derive(Default)]
struct Lane {
    title: Option<String>,
    cards: Vec<(usize, Option<usize>)>,
    page: usize,
}

struct Group {
    root: Item,
    children: Vec<Item>,
    search: String,
    expanded: bool,
}

fn text(item: &Item) -> String {
    format!(
        "#{} {} {} {} {} {} {}",
        item.id, item.kind, item.title, item.state, item.assigned_to, item.tags, item.area
    )
    .to_lowercase()
}

impl List {
    pub fn selected(&self) -> Option<String> {
        self.sprint.as_ref().map(|s| s.id.clone())
    }

    pub fn load(&mut self, board: Option<Board>, iterations: Vec<Iteration>) {
        self.iterations = iterations;
        self.groups.clear();
        self.loaded = true;
        self.sprint = None;
        if let Some(board) = board {
            self.sprint = Some(board.sprint);
            let mut ids = HashMap::new();
            let (parents, others): (Vec<_>, Vec<_>) =
                board.items.into_iter().partition(Item::accepts_tasks);
            for root in parents {
                ids.insert(root.id, self.groups.len());
                self.groups.push(Group {
                    search: text(&root),
                    root,
                    children: vec![],
                    expanded: false,
                });
            }
            for item in others {
                if let Some(index) = item.parent.and_then(|id| ids.get(&id)) {
                    let group = &mut self.groups[*index];
                    group.search.push('\n');
                    group.search.push_str(&text(&item));
                    group.children.push(item);
                } else {
                    self.groups.push(Group {
                        search: text(&item),
                        root: item,
                        children: vec![],
                        expanded: false,
                    });
                }
            }
        }
        self.filter();
    }

    fn filter(&mut self) {
        let term = self.query.trim().to_lowercase();
        self.page = 0;
        self.matching = self
            .groups
            .iter()
            .enumerate()
            .filter(|(_, group)| term.is_empty() || group.search.contains(&term))
            .map(|(i, _)| i)
            .collect();
        self.lanes.clear();
        self.first_lane = 0;
        if self.by_status {
            self.group_tasks();
        }
    }

    // Keep one copy of each work item. Rebuild the index only when the data,
    // filter or layout changes, never as a result of moving the mouse.
    fn group_tasks(&mut self) {
        let mut states = std::collections::BTreeMap::<Option<&str>, Lane>::new();
        for &index in &self.matching {
            let group = &self.groups[index];
            let mut has_tasks = false;
            for (pos, task) in group
                .children
                .iter()
                .enumerate()
                .filter(|(_, c)| c.kind == "Task")
            {
                states
                    .entry(Some(&task.state))
                    .or_default()
                    .cards
                    .push((index, Some(pos)));
                has_tasks = true;
            }
            if group.root.kind == "Task" {
                states
                    .entry(Some(&group.root.state))
                    .or_default()
                    .cards
                    .push((index, None));
            } else if !has_tasks && group.root.accepts_tasks() {
                states.entry(None).or_default().cards.push((index, None));
            }
        }
        self.lanes = states
            .into_iter()
            .map(|(state, mut lane)| {
                lane.title = state.map(str::to_owned);
                lane
            })
            .collect();
        self.lanes.sort_by_key(|lane| match lane.title.as_deref() {
            None => 0,
            Some("New" | "To Do" | "Proposed") => 1,
            Some("Active" | "In Progress") => 2,
            Some("Resolved") => 4,
            Some("Closed" | "Done" | "Completed") => 5,
            _ => 3,
        });
    }

    pub fn tools(&mut self, ui: &mut Ui, action: &mut Action) {
        ui.horizontal_wrapped(|ui| {
            ui.strong("團隊迭代");
            let caption = self
                .sprint
                .as_ref()
                .map(|s| s.name.as_str())
                .unwrap_or("選擇迭代");
            egui::ComboBox::from_id_salt("sprint-list")
                .width(172.)
                .selected_text(caption)
                .show_ui(ui, |ui| {
                    for it in &self.iterations {
                        let label = if it.path.is_empty() {
                            &it.name
                        } else {
                            &it.path
                        };
                        let current = if it.current { "  ·  當期" } else { "" };
                        if ui
                            .selectable_label(
                                self.sprint.as_ref().is_some_and(|s| s.id == it.id),
                                format!("{label}{current}"),
                            )
                            .clicked()
                        {
                            *action = Action::Load(Some(it.id.clone()))
                        }
                    }
                });
            if ui
                .button(if self.loaded {
                    "重新整理  F5"
                } else {
                    "讀取看板"
                })
                .clicked()
            {
                *action = Action::Load(self.selected())
            }
            ui.separator();
            let input = field(ui, "單號", &mut self.lookup, 82.);
            if ui.add(primary("查單開 Task")).clicked()
                || input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
            {
                let id = self
                    .lookup
                    .trim()
                    .trim_start_matches('#')
                    .parse()
                    .unwrap_or(0);
                *action = Action::Open(id);
            }
        });
        if self.loaded && self.sprint.is_some() {
            ui.horizontal_wrapped(|ui| {
                let changed = ui
                    .selectable_value(&mut self.by_status, false, "依父項")
                    .changed()
                    | ui.selectable_value(&mut self.by_status, true, "依 Task 狀態")
                        .changed();
                if changed {
                    self.filter();
                }
                ui.separator();
                if field(ui, "搜尋", &mut self.query, 252.)
                    .on_hover_text("編號、標題、狀態、標籤或指派人")
                    .changed()
                {
                    self.filter()
                }
                if !self.query.is_empty() && ui.button("清除").clicked() {
                    self.query.clear();
                    self.filter()
                }
                ui.colored_label(
                    MUTED,
                    format!("{} / {} 組", self.matching.len(), self.groups.len()),
                );
                let pages = self.matching.len().div_ceil(PAGE);
                if pages > 1 && !self.by_status {
                    if ui
                        .add_enabled(self.page > 0, egui::Button::new("上一頁"))
                        .clicked()
                    {
                        self.page -= 1
                    }
                    ui.label(format!("{} / {pages}", self.page + 1));
                    if ui
                        .add_enabled(self.page + 1 < pages, egui::Button::new("下一頁"))
                        .clicked()
                    {
                        self.page += 1
                    }
                }
            });
        }
    }

    pub fn rows(&mut self, ui: &mut Ui, action: &mut Action) {
        if !self.loaded || self.sprint.is_none() || self.matching.is_empty() {
            panel(ui).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.strong(if !self.loaded {
                    "按「讀取看板」取得團隊當期，也可以直接輸入 Story 或 Bug 單號。"
                } else if self.sprint.is_none() {
                    "沒有當期迭代。請從上方選擇迭代，或以單號查詢。"
                } else if self.groups.is_empty() {
                    "這個迭代還沒有工作項目。"
                } else {
                    "沒有符合的工作項目，請調整搜尋條件。"
                });
            });
            return;
        }
        if self.by_status {
            self.columns(ui, action);
            return;
        }
        for index in self.matching.iter().skip(self.page * PAGE).take(PAGE) {
            let group = &mut self.groups[*index];
            ui.push_id(group.root.id, |ui| {
                panel(ui).inner_margin(14).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    let root = &group.root;
                    ui.horizontal_wrapped(|ui| {
                        let color = if root.kind == "Bug" {
                            Color32::from_rgb(156, 51, 31)
                        } else {
                            TEAL
                        };
                        ui.label(
                            RichText::new(format!("{}  #{}", root.kind, root.id))
                                .strong()
                                .color(color),
                        );
                        state_label(ui, &root.state);
                        ui.colored_label(MUTED, person(root));
                        if !root.tags.is_empty() {
                            ui.colored_label(MUTED, &root.tags);
                        }
                        if root.accepts_tasks() {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .add(primary(&format!("快速開 Task  #{}", root.id)))
                                        .clicked()
                                    {
                                        *action = Action::Open(root.id);
                                    }
                                },
                            );
                        }
                    });
                    ui.label(RichText::new(&root.title).color(INK).size(18.).strong());
                    ui.colored_label(MUTED, format!("{}   ·   {}", root.area, root.iteration));
                    if !group.children.is_empty() {
                        ui.separator();
                        for child in
                            group
                                .children
                                .iter()
                                .take(if group.expanded { usize::MAX } else { 3 })
                        {
                            item_line(ui, child)
                        }
                        if group.children.len() > 3
                            && ui
                                .small_button(if group.expanded {
                                    "收合子項".into()
                                } else {
                                    format!("展開全部 {} 筆子項", group.children.len())
                                })
                                .clicked()
                        {
                            group.expanded = !group.expanded;
                        }
                    }
                });
            });
        }
    }
}

pub(super) fn person(item: &Item) -> &str {
    if item.assigned_to.is_empty() {
        "未指派"
    } else {
        &item.assigned_to
    }
}

pub(super) fn item_line(ui: &mut Ui, item: &Item) {
    ui.horizontal_wrapped(|ui| {
        ui.colored_label(MUTED, format!("{} #{}", item.kind, item.id));
        ui.label(&item.title);
        state_label(ui, &item.state);
        ui.colored_label(MUTED, person(item));
        if !item.tags.is_empty() {
            ui.colored_label(MUTED, &item.tags);
        }
    });
}

fn state_label(ui: &mut Ui, state: &str) {
    let (ink, fill) = match state {
        "Active" | "In Progress" => (
            Color32::from_rgb(27, 78, 141),
            Color32::from_rgb(224, 239, 255),
        ),
        "Resolved" | "Closed" | "Done" | "Completed" => (TEAL, Color32::from_rgb(222, 245, 238)),
        _ => (INK, Color32::from_rgb(232, 237, 243)),
    };
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(8, 3))
        .corner_radius(5)
        .fill(fill)
        .show(ui, |ui| {
            ui.label(RichText::new(state).color(ink).size(14.));
        });
}

impl List {
    fn columns(&mut self, ui: &mut Ui, action: &mut Action) {
        if self.lanes.is_empty() {
            ui.label("沒有符合的 Task、User Story 或 Bug。");
            return;
        }
        let visible = ((ui.available_width() / 286.) as usize)
            .clamp(1, 4)
            .min(self.lanes.len());
        let end = self.lanes.len() - visible;
        self.first_lane = self.first_lane.min(end);
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(MUTED, "依本期 Task 狀態分組。父項可能另有其他迭代的工作。");
            if end > 0 {
                if ui
                    .add_enabled(self.first_lane > 0, egui::Button::new("前一欄"))
                    .clicked()
                {
                    self.first_lane -= 1
                }
                if ui
                    .add_enabled(self.first_lane < end, egui::Button::new("下一欄"))
                    .clicked()
                {
                    self.first_lane += 1
                }
            }
        });
        ui.columns(visible, |columns| {
            for (i, column) in columns.iter_mut().enumerate() {
                let lane = &mut self.lanes[self.first_lane + i];
                column.push_id(("lane", self.first_lane + i), |ui| {
                    let name = lane.title.as_deref().unwrap_or("本期無 Task");
                    ui.horizontal_wrapped(|ui| {
                        state_label(ui, name);
                        ui.strong(format!("{} 筆", lane.cards.len()));
                        if lane.cards.len() > PAGE {
                            if ui
                                .add_enabled(lane.page > 0, egui::Button::new("上頁"))
                                .clicked()
                            {
                                lane.page -= 1
                            }
                            if ui
                                .add_enabled(
                                    (lane.page + 1) * PAGE < lane.cards.len(),
                                    egui::Button::new("下頁"),
                                )
                                .clicked()
                            {
                                lane.page += 1
                            }
                        }
                    });
                    for &(root, child) in lane.cards.iter().skip(lane.page * PAGE).take(PAGE) {
                        let group = &self.groups[root];
                        let card = child.map_or(&group.root, |i| &group.children[i]);
                        ui.push_id(card.id, |ui| {
                            panel(ui).inner_margin(14).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                if child.is_some() {
                                    ui.colored_label(
                                        MUTED,
                                        format!("#{}  {}", group.root.id, group.root.title),
                                    );
                                }
                                ui.label(
                                    RichText::new(format!("{}  #{}", card.kind, card.id))
                                        .color(TEAL)
                                        .strong(),
                                );
                                ui.label(RichText::new(&card.title).size(17.).strong());
                                ui.colored_label(MUTED, person(card));
                                if !card.tags.is_empty() {
                                    ui.label(&card.tags);
                                }
                                if group.root.accepts_tasks()
                                    && ui
                                        .button(format!("快速開 Task  #{}", group.root.id))
                                        .clicked()
                                {
                                    *action = Action::Open(group.root.id);
                                }
                            });
                        });
                    }
                });
            }
        });
    }
}
