use super::{
    Action,
    chrome::{self, rgb},
    filters::{Filters, HEIGHT, identity, options},
    moving,
};
use crate::card_ui;
use crate::views::{INK, MUTED, TEAL, panel, primary};
use eframe::egui::{self, RichText, Ui};
use sprint_sources::{Board, DirectoryEntry, Item, Iteration, Parent};
use std::collections::HashMap;

const PAGE: usize = 16;
const CHILD_PAGE: usize = 3;

#[derive(Default)]
pub(super) struct List {
    pub(super) iterations: Vec<Iteration>,
    pub(super) sprint: Option<Iteration>,
    mock: bool,
    groups: Vec<Group>,
    matching: Vec<usize>,
    filters: Filters,
    picker: super::filters::Picker,
    ids: HashMap<u32, usize>,
    pub calendar: String,
    pub calendars: Option<Vec<DirectoryEntry>>,
    pub portfolio: bool,
    lookup: String,
    last_sprint: Option<String>,
    reset_scroll: bool,
    summary: String,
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
    first_child: usize,
}

impl Group {
    fn new(root: Item) -> Self {
        Self {
            root,
            children: vec![],
            visible: vec![],
            first_child: 0,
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
        self.mock = board
            .as_ref()
            .is_some_and(|b| b.scope.starts_with("mock://"));
        self.iterations = iterations;
        self.sprint = board.as_ref().map(|b| b.sprint.clone());
        self.set_items(board.map(|b| b.items).unwrap_or_default());
    }

    pub fn load_portfolio(&mut self, items: Vec<Item>) {
        if !self.portfolio {
            self.last_sprint = self.selected();
            self.filters.clear();
        }
        self.portfolio = true;
        self.sprint = None;
        self.set_items(items);
    }

    pub(super) fn items(&self) -> impl Iterator<Item = &Item> {
        self.groups
            .iter()
            .flat_map(|g| std::iter::once(&g.root).chain(g.children.iter()))
    }

    pub(super) fn known_states(&self) -> Vec<String> {
        self.items()
            .map(|i| i.state.as_str())
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .map(str::to_owned)
            .collect()
    }

    fn set_items(&mut self, items: Vec<Item>) {
        self.picker = Default::default();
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
                group.first_child = 0;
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

        self.reset_scroll = true;
        let mut owners = 0;
        let mut tasks = 0;
        let mut portfolio = 0;
        for index in &self.matching {
            let g = &self.groups[*index];
            tasks += g.visible.len();
            if !g.context {
                match g.root.kind.as_str() {
                    "Task" => tasks += 1,
                    "Epic" | "Feature" => portfolio += 1,
                    _ if g.root.accepts_tasks() => owners += 1,
                    _ => {}
                }
            }
        }
        self.summary = format!(
            "Story / Bug  {owners}     ·     Task  {tasks}     ·     Epic / Feature  {portfolio}"
        );
        self.lanes.clear();
        self.first_lane = 0;
        if self.by_status {
            self.group_tasks();
        }
    }

    // Rebuild only when data, layout or criteria change, never on mouse movement.
    fn group_tasks(&mut self) {
        let mut states = std::collections::BTreeMap::<Option<&str>, Lane>::new();
        if self.mock && !self.portfolio {
            for name in ["New", "Active", "Resolved", "Closed"] {
                states.entry(Some(name)).or_default();
            }
        } else {
            for item in self.items() {
                states.entry(Some(&item.state)).or_default();
            }
        }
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
            if !group.context {
                states
                    .entry(Some(&group.root.state))
                    .or_default()
                    .cards
                    .push((index, None));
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

    pub(super) fn resume(&self) -> Action {
        Action::Load(self.last_sprint.clone())
    }

    pub(super) fn scroll_key(&self) -> String {
        format!(
            "{}-{}-{}",
            self.portfolio,
            self.by_status,
            self.selected().unwrap_or_default()
        )
    }

    pub(super) fn take_reset(&mut self) -> bool {
        std::mem::take(&mut self.reset_scroll)
    }

    pub(super) fn lookup(&mut self, ui: &mut Ui, action: &mut Action, rail: bool) {
        let caption = if rail {
            Some(
                ui.label(
                    RichText::new("單號查詢   Ctrl+G")
                        .color(rgb(173, 193, 216))
                        .size(13.),
                ),
            )
        } else {
            None
        };
        ui.horizontal(|ui| {
            let label = caption.unwrap_or_else(|| ui.label("單號"));
            let input = ui
                .add_sized(
                    [if rail { 100. } else { 77. }, 33.],
                    egui::TextEdit::singleline(&mut self.lookup)
                        .char_limit(20)
                        .margin(egui::Margin::symmetric(8, 6))
                        .hint_text("# 編號"),
                )
                .labelled_by(label.id);
            if ui.is_enabled()
                && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::G))
            {
                input.request_focus();
            }
            let lookup = if rail {
                egui::Button::new(RichText::new("查單").strong().color(chrome::NIGHT))
                    .fill(chrome::SEA)
            } else {
                primary("查單")
            };
            if ui.add(lookup).clicked()
                || input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
            {
                let id = self
                    .lookup
                    .trim()
                    .trim_start_matches('#')
                    .parse()
                    .unwrap_or(0);
                *action = Action::Inspect(id);
            }
        });
    }

    pub fn tools(&mut self, ui: &mut Ui, action: &mut Action, live: bool, wide: bool) {
        ui.horizontal_wrapped(|ui| {
            if wide {
                ui.label(
                    RichText::new(if self.portfolio {
                        "跨迭代總覽"
                    } else {
                        "Sprint 看板"
                    })
                    .color(INK)
                    .size(23.)
                    .strong(),
                );
                ui.add_space(8.);
            }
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

            let label = ui.label(RichText::new("迭代").size(14.).strong().color(MUTED));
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
                .width(if wide { 208. } else { 168. })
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

            if !wide {
                self.lookup(ui, action, false);
            }
        });
        if self.loaded && (self.sprint.is_some() || self.portfolio) {
            if super::filters::controls(&mut self.filters, &mut self.picker, ui) {
                self.filter();
            }
            ui.horizontal_wrapped(|ui| {
                if moving::targets(ui, action) {
                    return;
                }
                if chrome::segmented(ui, &mut self.by_status, "依父項") {
                    self.filter();
                }
                ui.add_space(5.);
                ui.label(
                    RichText::new(format!(
                        "{} / {} 組",
                        self.matching.len(),
                        self.groups.len()
                    ))
                    .color(MUTED)
                    .size(14.),
                );
                let pages = self.matching.len().div_ceil(PAGE);
                if pages > 1 && !self.by_status {
                    if ui
                        .add_enabled(self.page > 0, egui::Button::new("上一頁"))
                        .clicked()
                    {
                        self.page -= 1;
                        self.reset_scroll = true;
                    }
                    ui.label(format!("{} / {pages}", self.page + 1));
                    if ui
                        .add_enabled(self.page + 1 < pages, egui::Button::new("下一頁"))
                        .clicked()
                    {
                        self.page += 1;
                        self.reset_scroll = true;
                    }
                } else if wide {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(&self.summary).size(13.).color(MUTED));
                    });
                }
            });
        }
    }

    pub fn rows(&mut self, ui: &mut Ui, action: &mut Action, read_only: bool) {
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
                if !self.groups.is_empty()
                    && self.filters.active()
                    && ui.button("顯示全部項目").clicked()
                {
                    self.filters.clear();
                    self.filter();
                }
            });
            return;
        }
        if self.by_status {
            self.columns(ui, action, read_only);
            return;
        }
        for index in self.matching.iter().skip(self.page * PAGE).take(PAGE) {
            let ancestors = self.ancestors(&self.groups[*index].root);
            let attributes = self.sprint.as_ref();
            let group = &mut self.groups[*index];
            ui.push_id(group.root.id, |ui| {
                let frame = card_ui::body(ui, chrome::surface(ui, 14), !read_only, |ui| {
                    ui.spacing_mut().item_spacing.y = 5.;
                    let root = &group.root;
                    let outside = attributes
                        .is_some_and(|it| !it.path.is_empty() && it.path != root.iteration);
                    ui.horizontal_wrapped(|ui| {
                        if !read_only {
                            card_ui::grip(ui);
                        }
                        type_label(ui, root);
                        state_label(ui, &root.state);
                        if group.context {
                            ui.colored_label(MUTED, "父項參考");
                        }
                        if outside {
                            ui.colored_label(MUTED, "跨迭代上層");
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if root.accepts_tasks() {
                                quick(ui, root.id, read_only, false, action);
                            }
                            moving::button(ui, root, read_only, action);
                            if ui.button(format!("查看 #{}", root.id)).clicked() {
                                *action = Action::Inspect(root.id);
                            }
                        });
                    });
                    title_link(ui, root, 18., read_only, action);
                    if !ancestors.is_empty() {
                        ui.label(RichText::new(&ancestors).size(13.).color(rgb(89, 82, 146)));
                    }
                    ui.horizontal_wrapped(|ui| {
                        person(ui, root);
                        ui.separator();
                        ui.label(RichText::new(&root.area).color(MUTED).size(13.))
                            .on_hover_text(&root.iteration);
                        if outside || attributes.is_none() {
                            ui.colored_label(MUTED, &root.iteration);
                        }
                        if !root.tags.is_empty() {
                            ui.colored_label(MUTED, &root.tags);
                        }
                    });
                    if !group.visible.is_empty() {
                        ui.add_space(3.);
                        egui::Frame::new()
                            .fill(chrome::SURFACE)
                            .corner_radius(7)
                            .inner_margin(egui::Margin::symmetric(11, 6))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                for &pos in group
                                    .visible
                                    .iter()
                                    .skip(group.first_child)
                                    .take(CHILD_PAGE)
                                {
                                    let item = &group.children[pos];
                                    ui.push_id(item.id, |ui| {
                                        task_row(ui, item, attributes, read_only, action)
                                    });
                                }
                                let count = group.visible.len();
                                if count > CHILD_PAGE {
                                    ui.horizontal(|ui| {
                                        let start = group.first_child;
                                        let end = (start + CHILD_PAGE).min(count);
                                        if ui
                                            .add_enabled(
                                                start > 0,
                                                egui::Button::new("上一組 Task")
                                                    .sense(egui::Sense::click_and_drag()),
                                            )
                                            .clicked()
                                        {
                                            group.first_child = start.saturating_sub(CHILD_PAGE);
                                        }
                                        ui.colored_label(
                                            MUTED,
                                            format!("{}–{end} / {count}", start + 1),
                                        );
                                        if ui
                                            .add_enabled(
                                                end < count,
                                                egui::Button::new("下一組 Task")
                                                    .sense(egui::Sense::click_and_drag()),
                                            )
                                            .clicked()
                                        {
                                            group.first_child = end;
                                        }
                                    });
                                }
                            });
                    }
                });
                interact(
                    ui,
                    &frame.response,
                    &group.root,
                    attributes,
                    false,
                    read_only,
                    action,
                );
            });
        }
    }
}

fn interact(
    ui: &mut Ui,
    response: &egui::Response,
    item: &Item,
    sprint: Option<&Iteration>,
    in_lane: bool,
    read_only: bool,
    action: &mut Action,
) {
    if response.clicked() {
        *action = Action::Inspect(item.id);
    }
    if !read_only {
        moving::source(response, item);
        moving::drop_on_item(ui, response, item, sprint, in_lane, action);
    }
}

fn task_row(
    ui: &mut Ui,
    item: &Item,
    sprint: Option<&Iteration>,
    read_only: bool,
    action: &mut Action,
) {
    let frame = egui::Frame::new()
        .fill(egui::Color32::WHITE)
        .stroke(egui::Stroke::new(1_f32, chrome::LINE))
        .corner_radius(7)
        .inner_margin(egui::Margin::symmetric(9, 6));
    let child = card_ui::body(ui, frame, !read_only, |ui| {
        ui.horizontal_wrapped(|ui| {
            if !read_only {
                card_ui::grip(ui);
            }
            task_link(ui, item, read_only, action);
            title_link(ui, item, 15., read_only, action);
            state_label(ui, &item.state);
            ui.label(RichText::new(identity(item)).color(MUTED).size(13.));
            ui.label(RichText::new(&item.area).color(MUTED).size(13.));
            if !item.tags.is_empty() {
                ui.label(RichText::new(&item.tags).color(TEAL).size(13.));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                moving::button(ui, item, read_only, action)
            });
        });
    });
    interact(ui, &child.response, item, sprint, false, read_only, action);
}

fn title_link(ui: &mut Ui, item: &Item, size: f32, read_only: bool, action: &mut Action) {
    let text = RichText::new(&item.title).color(INK).strong().size(size);
    let sense = if read_only {
        egui::Sense::click()
    } else {
        egui::Sense::click_and_drag()
    };
    let response = ui
        .add(egui::Button::new(text).frame(false).wrap().sense(sense))
        .on_hover_cursor(if read_only {
            egui::CursorIcon::PointingHand
        } else {
            egui::CursorIcon::Grab
        })
        .on_hover_text(if read_only {
            "查看說明與討論"
        } else {
            "按一下查看說明與討論，拖曳移動卡片"
        });
    if !read_only {
        moving::source(&response, item);
    }
    if response.clicked() {
        *action = Action::Inspect(item.id);
    }
}

fn task_link(ui: &mut Ui, item: &Item, read_only: bool, action: &mut Action) {
    let r = card_ui::task_badge(ui, &item.id.to_string(), true)
        .on_hover_cursor(if read_only {
            egui::CursorIcon::PointingHand
        } else {
            egui::CursorIcon::Grab
        })
        .on_hover_text("查看 Task 詳情");
    ui.ctx()
        .accesskit_node_builder(r.id, |node| node.set_label(format!("Task  #{}", item.id)));
    if !read_only {
        moving::source(&r, item);
    }
    if r.clicked() {
        *action = Action::Inspect(item.id);
    }
}

pub(super) fn quick(ui: &mut Ui, id: u32, read_only: bool, in_parent: bool, action: &mut Action) {
    let label = if read_only {
        "查看與預覽"
    } else {
        "快速開 Task"
    };
    let text = if in_parent {
        format!("{label}  ·  父項 #{id}")
    } else if read_only {
        label.to_owned()
    } else {
        format!("＋ {label}")
    };
    let button = egui::Button::new(
        RichText::new(text)
            .strong()
            .size(15.)
            .color(egui::Color32::WHITE),
    )
    .fill(TEAL)
    .min_size(egui::vec2(132., 40.))
    .corner_radius(8)
    .sense(egui::Sense::click_and_drag());
    let r = ui
        .add(button)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(format!("開啟 #{id} 並核對既有 Task"));
    ui.ctx()
        .accesskit_node_builder(r.id, |node| node.set_label(format!("{label}  #{id}")));
    if r.clicked() {
        *action = Action::Open(id);
    }
}

pub(super) fn type_label(ui: &mut Ui, item: &Item) {
    if item.kind == "Task" {
        card_ui::task_badge(ui, &item.id.to_string(), false);
        return;
    }
    let (ink, fill) = chrome::type_color(&item.kind);
    chrome::pill(ui, &format!("{}  #{}", item.kind, item.id), ink, fill);
}

fn person(ui: &mut Ui, item: &Item) {
    let name = identity(item);
    let letter = if name == "未指派" {
        '–'
    } else {
        name.chars()
            .next()
            .map(|c| c.to_ascii_uppercase())
            .unwrap_or('–')
    };
    let (r, _) = ui.allocate_exact_size(egui::vec2(22., 22.), egui::Sense::hover());
    let (ink, fill) = match (letter as u32) % 3 {
        1 => chrome::type_color("Feature"),
        2 => chrome::type_color("User Story"),
        _ => chrome::type_color("Task"),
    };
    ui.painter().circle_filled(r.center(), 11., fill);
    ui.painter().text(
        r.center(),
        egui::Align2::CENTER_CENTER,
        letter,
        egui::FontId::proportional(12.),
        ink,
    );
    ui.label(RichText::new(name).size(14.).color(MUTED));
}

pub(super) fn details(ui: &mut Ui, item: &Item, action: &mut Action) {
    panel(ui).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal(|ui| {
            type_label(ui, item);
            state_label(ui, &item.state);
        });
        ui.heading(&item.title);
        ui.horizontal_wrapped(|ui| {
            person(ui, item);
            ui.colored_label(MUTED, &item.tags);
        });
        ui.label(format!("Area   {}", item.area));
        ui.label(format!("迭代   {}", item.iteration));
        if let Some(id) = item.parent
            && ui.button(format!("查看上層 #{id}")).clicked()
        {
            *action = Action::Inspect(id);
        }
    });
}

pub(super) fn children(ui: &mut Ui, parent: &Parent, page: &mut usize, action: &mut Action) {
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
                *action = Action::Inspect(child.id);
            }
            item_line(ui, child);
        });
    }
}

pub(super) fn item_line(ui: &mut Ui, item: &Item) {
    ui.horizontal_wrapped(|ui| {
        if item.kind == "Task" {
            type_label(ui, item);
        } else {
            ui.colored_label(MUTED, format!("{} #{}", item.kind, item.id));
        }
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
    let (ink, fill) = chrome::phase_color(state);
    chrome::pill(ui, state, ink, fill);
}

impl List {
    fn columns(&mut self, ui: &mut Ui, action: &mut Action, read_only: bool) {
        if self.lanes.is_empty() {
            ui.label("沒有符合的工作項目。");
            return;
        }
        let visible = ((ui.available_width() / 211.) as usize)
            .clamp(1, 4)
            .min(self.lanes.len());
        let end = self.lanes.len() - visible;
        self.first_lane = self.first_lane.min(end);
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(
                MUTED,
                if read_only {
                    "依工作項目狀態分組   ·   唯讀"
                } else {
                    "拖到其他欄變更狀態，拖到同層卡片上方或下方排序。"
                },
            );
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
                let name = lane.title.as_deref().unwrap_or_default();
                let col = column.push_id(("lane", self.first_lane + i), |ui| {
                    ui.set_min_height(305.);
                    ui.set_min_width(ui.available_width());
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
                    if lane.cards.is_empty() {
                        ui.colored_label(MUTED, "此狀態沒有項目");
                    }
                    for &(root, child) in lane.cards.iter().skip(lane.page * PAGE).take(PAGE) {
                        let group = &self.groups[root];
                        let card = child.map_or(&group.root, |i| &group.children[i]);
                        ui.push_id(card.id, |ui| {
                            let surface =
                                card_ui::body(ui, chrome::surface(ui, 11), !read_only, |ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        if !read_only {
                                            card_ui::grip(ui);
                                        }
                                        if child.is_some() {
                                            task_link(ui, card, read_only, action);
                                        } else {
                                            type_label(ui, card);
                                        }
                                        moving::button(ui, card, read_only, action);
                                    });
                                    title_link(ui, card, 17., read_only, action);
                                    if child.is_some() {
                                        ui.label(
                                            RichText::new(format!(
                                                "父項 #{}  {}",
                                                group.root.id, group.root.title
                                            ))
                                            .size(13.)
                                            .color(MUTED),
                                        );
                                    }
                                    if child.is_none()
                                        && card.accepts_tasks()
                                        && group.children.is_empty()
                                        && !self.filters.active()
                                    {
                                        ui.colored_label(MUTED, "本期無 Task");
                                    }
                                    for value in [identity(card).as_str(), card.area.as_str()] {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(value).color(MUTED).size(13.),
                                            )
                                            .truncate(),
                                        )
                                        .on_hover_text(value);
                                    }
                                    if child.is_none()
                                        && ui.button(format!("查看 #{}", card.id)).clicked()
                                    {
                                        *action = Action::Inspect(card.id);
                                    }
                                    if !card.tags.is_empty() {
                                        ui.label(&card.tags);
                                    }
                                    if child.is_none() && card.accepts_tasks() {
                                        quick(ui, card.id, read_only, false, action);
                                    }
                                });
                            interact(
                                ui,
                                &surface.response,
                                card,
                                self.sprint.as_ref(),
                                true,
                                read_only,
                                action,
                            );
                        });
                    }
                });
                if !read_only {
                    moving::lane(column, &col.response, name, action);
                }
            }
        });
    }
}
