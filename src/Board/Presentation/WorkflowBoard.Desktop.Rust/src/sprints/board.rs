use super::{
    Action, field,
    filters::{Filters, HEIGHT, identity, options},
};
use crate::views::{INK, MUTED, TEAL, panel, primary};
use eframe::egui::{self, Color32, RichText, Ui};
use sprint_sources::{Board, DirectoryEntry, Item, Iteration, Parent};
use std::collections::HashMap;

const PAGE: usize = 16;

#[derive(Default)]
pub(super) struct List {
    iterations: Vec<Iteration>,
    sprint: Option<Iteration>,
    groups: Vec<Group>,
    matching: Vec<usize>,
    filters: Filters,
    ids: HashMap<u32, usize>,
    pub calendar: String,
    pub calendars: Option<Vec<DirectoryEntry>>,
    pub portfolio: bool,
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
    visible: Vec<usize>,
    context: bool,
    expanded: bool,
}

impl Group {
    fn new(root: Item) -> Self {
        Self {
            root,
            children: vec![],
            visible: vec![],
            expanded: false,
            context: false,
        }
    }
}

impl List {
    pub fn selected(&self) -> Option<String> {
        self.sprint.as_ref().map(|s| s.id.clone())
    }

    pub fn refresh(&self) -> Action {
        if self.portfolio {
            Action::Portfolio
        } else {
            Action::Load(self.selected())
        }
    }

    pub fn switch_calendar(&mut self, calendar: String) {
        let calendars = self.calendars.take();
        *self = Self {
            calendar,
            calendars,
            ..Default::default()
        };
    }

    pub fn load(&mut self, board: Option<Board>, iterations: Vec<Iteration>) {
        if self.portfolio {
            self.filters.clear();
        }
        self.portfolio = false;
        self.iterations = iterations;
        self.sprint = board.as_ref().map(|b| b.sprint.clone());
        self.set_items(board.map(|b| b.items).unwrap_or_default());
    }

    pub fn load_portfolio(&mut self, items: Vec<Item>) {
        if !self.portfolio {
            self.filters.clear();
        }
        self.portfolio = true;
        self.sprint = None;
        self.set_items(items);
    }

    fn set_items(&mut self, items: Vec<Item>) {
        self.filters.index(&items);
        self.loaded = true;
        self.ids.clear();
        self.groups.clear();
        let (parents, others): (Vec<_>, Vec<_>) = items.into_iter().partition(Item::accepts_tasks);
        for root in parents {
            self.ids.insert(root.id, self.groups.len());
            self.groups.push(Group::new(root));
        }
        for item in others {
            if item.kind == "Task"
                && let Some(&index) = item.parent.and_then(|id| self.ids.get(&id))
                && self.groups[index].root.accepts_tasks()
            {
                self.groups[index].children.push(item);
            } else {
                self.ids.insert(item.id, self.groups.len());
                self.groups.push(Group::new(item));
            }
        }
        self.filter();
    }

    fn ancestors(&self, item: &Item) -> String {
        let mut parts = Vec::new();
        let mut next = item.parent;
        while let Some(id) = next
            && parts.len() < 3
        {
            let Some(&index) = self.ids.get(&id) else {
                parts.push(format!("上層 #{id}"));
                break;
            };
            let parent = &self.groups[index].root;
            parts.push(format!("{} #{}  {}", parent.kind, id, parent.title));
            next = parent.parent;
        }
        parts.reverse();
        parts.join("  /  ")
    }

    fn filter(&mut self) {
        self.page = 0;
        self.matching.clear();
        {
            let matches = self.filters.predicate();
            for (index, group) in self.groups.iter_mut().enumerate() {
                group.visible.clear();
                group.visible.extend(
                    group
                        .children
                        .iter()
                        .enumerate()
                        .filter(|(_, item)| matches(item))
                        .map(|(i, _)| i),
                );
                group.context = !matches(&group.root);
                if !group.context || !group.visible.is_empty() {
                    self.matching.push(index);
                }
            }
        }
        self.lanes.clear();
        self.first_lane = 0;
        if self.by_status {
            self.group_tasks();
        }
    }

    // Rebuild only when data, layout or criteria change, never on mouse movement.
    fn group_tasks(&mut self) {
        let mut states = std::collections::BTreeMap::<Option<&str>, Lane>::new();
        for &index in &self.matching {
            let group = &self.groups[index];
            for &pos in &group.visible {
                let task = &group.children[pos];
                states
                    .entry(Some(&task.state))
                    .or_default()
                    .cards
                    .push((index, Some(pos)));
            }
            if group.visible.is_empty() && !group.context {
                let no_task = group.root.accepts_tasks()
                    && group.children.is_empty()
                    && !self.filters.active();
                let state = if no_task {
                    None
                } else {
                    Some(group.root.state.as_str())
                };
                states.entry(state).or_default().cards.push((index, None));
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

    pub fn tools(&mut self, ui: &mut Ui, action: &mut Action, live: bool) {
        ui.horizontal_wrapped(|ui| {
            if live {
                if let Some(calendars) = &self.calendars {
                    let label = ui.label("迭代來源");
                    egui::ComboBox::from_id_salt("iteration-calendar")
                        .width(135.)
                        .height(HEIGHT)
                        .truncate()
                        .selected_text(if self.calendar.is_empty() {
                            "專案預設"
                        } else {
                            &self.calendar
                        })
                        .show_ui(ui, |ui| {
                            options(ui, calendars.len() + 1, |ui, i| {
                                let name = if i == 0 { "" } else { &calendars[i - 1].name };
                                if ui
                                    .selectable_label(
                                        self.calendar == name,
                                        if i == 0 { "專案預設" } else { name },
                                    )
                                    .clicked()
                                {
                                    *action = Action::Calendar(name.to_owned());
                                }
                            });
                        })
                        .response
                        .labelled_by(label.id)
                        .on_hover_text("只切換團隊的迭代清單，不限制 Area。");
                } else if ui
                    .button("其他迭代來源")
                    .on_hover_text("需要別組的迭代時，才讀取團隊清單。")
                    .clicked()
                {
                    *action = Action::Calendars;
                }
            }
            let label = ui.strong("迭代");
            let portfolio = "跨迭代 Epic / Feature";
            let caption = if self.portfolio {
                portfolio
            } else {
                self.sprint
                    .as_ref()
                    .map(|s| s.name.as_str())
                    .unwrap_or("選擇迭代")
            };
            egui::ComboBox::from_id_salt("sprint-list")
                .width(198.)
                .height(HEIGHT)
                .truncate()
                .selected_text(caption)
                .show_ui(ui, |ui| {
                    options(ui, self.iterations.len() + 1, |ui, i| {
                        if i == 0 {
                            if ui.selectable_label(self.portfolio, portfolio).clicked() {
                                *action = Action::Portfolio;
                            }
                            return;
                        }
                        let it = &self.iterations[i - 1];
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
                    });
                })
                .response
                .labelled_by(label.id);
            if ui
                .button(if self.loaded {
                    "重新整理  F5"
                } else {
                    "讀取看板"
                })
                .clicked()
            {
                *action = self.refresh()
            }
            ui.separator();
            let input = field(ui, "單號", &mut self.lookup, 82.);
            if ui.add(primary("查單")).clicked()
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
        if self.loaded && (self.sprint.is_some() || self.portfolio) {
            if super::filters::controls(&mut self.filters, ui) {
                self.filter();
            }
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
                if field(ui, "搜尋", &mut self.filters.query, 225.)
                    .on_hover_text("編號、標題、狀態、標籤或指派人")
                    .changed()
                {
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
        if !self.loaded || (self.sprint.is_none() && !self.portfolio) || self.matching.is_empty() {
            panel(ui).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.strong(if !self.loaded {
                    "按「讀取看板」讀取當期，或輸入 Epic、Feature、Story、Bug、Task 的單號。"
                } else if self.sprint.is_none() && !self.portfolio {
                    "沒有當期迭代。請從上方選擇迭代，或以單號查詢。"
                } else if self.groups.is_empty() {
                    "此範圍還沒有工作項目。"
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
            let ancestors = self.ancestors(&self.groups[*index].root);
            let group = &mut self.groups[*index];
            ui.push_id(group.root.id, |ui| {
                panel(ui).inner_margin(14).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    let root = &group.root;
                    if !ancestors.is_empty() {
                        ui.colored_label(MUTED, ancestors);
                    }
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
                        if group.context {
                            ui.colored_label(MUTED, "父項參考");
                        }
                        if self
                            .sprint
                            .as_ref()
                            .is_some_and(|it| !it.path.is_empty() && it.path != root.iteration)
                        {
                            ui.colored_label(MUTED, "跨迭代上層");
                        }
                        state_label(ui, &root.state);
                        ui.colored_label(MUTED, identity(root));
                        if !root.tags.is_empty() {
                            ui.colored_label(MUTED, &root.tags);
                        }
                        if !root.accepts_tasks() {
                            if ui.button(format!("查看 #{}", root.id)).clicked() {
                                *action = Action::Open(root.id);
                            }
                        } else {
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
                    if !group.visible.is_empty() {
                        ui.separator();
                        for &pos in
                            group
                                .visible
                                .iter()
                                .take(if group.expanded { usize::MAX } else { 3 })
                        {
                            item_line(ui, &group.children[pos]);
                        }
                        if group.visible.len() > 3
                            && ui
                                .small_button(if group.expanded {
                                    "收合子項".into()
                                } else {
                                    format!("展開全部 {} 筆子項", group.visible.len())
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

pub(super) fn details(ui: &mut Ui, parent: &Parent, page: &mut usize, action: &mut Action) {
    let item = &parent.item;
    panel(ui).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.heading(format!("{}  #{}", item.kind, item.id));
        ui.strong(&item.title);
        ui.label(format!(
            "{}  ·  {}  ·  {}",
            item.state,
            identity(item),
            item.tags
        ));
        ui.label(format!("Area   {}", item.area));
        ui.label(format!("迭代   {}", item.iteration));
        if let Some(id) = item.parent
            && ui.button(format!("查看上層 #{id}")).clicked()
        {
            *action = Action::Open(id);
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.strong(format!("直接子項  ·  {}", parent.children.len()));
        let count = parent.children.len().div_ceil(PAGE);
        if count > 1 {
            if ui
                .add_enabled(*page > 0, egui::Button::new("上一頁"))
                .clicked()
            {
                *page -= 1;
            }
            ui.label(format!("{} / {count}", *page + 1));
            if ui
                .add_enabled(*page + 1 < count, egui::Button::new("下一頁"))
                .clicked()
            {
                *page += 1;
            }
        }
    });
    for child in parent.children.iter().skip(*page * PAGE).take(PAGE) {
        ui.horizontal_wrapped(|ui| {
            if ui.button(format!("查看 #{}", child.id)).clicked() {
                *action = Action::Open(child.id);
            }
            item_line(ui, child);
        });
    }
}

pub(super) fn item_line(ui: &mut Ui, item: &Item) {
    ui.horizontal_wrapped(|ui| {
        ui.colored_label(MUTED, format!("{} #{}", item.kind, item.id));
        ui.label(&item.title);
        state_label(ui, &item.state);
        ui.colored_label(MUTED, identity(item));
        ui.colored_label(MUTED, &item.area);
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
            ui.label("沒有符合的工作項目。");
            return;
        }
        let visible = ((ui.available_width() / 286.) as usize)
            .clamp(1, 4)
            .min(self.lanes.len());
        let end = self.lanes.len() - visible;
        self.first_lane = self.first_lane.min(end);
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(MUTED, "依符合條件的 Task 狀態分組。獨立項目顯示自身狀態。");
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
                                ui.colored_label(MUTED, identity(card));
                                ui.colored_label(MUTED, &card.area);
                                if !group.root.accepts_tasks()
                                    && ui.button(format!("查看 #{}", card.id)).clicked()
                                {
                                    *action = Action::Open(card.id);
                                }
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
