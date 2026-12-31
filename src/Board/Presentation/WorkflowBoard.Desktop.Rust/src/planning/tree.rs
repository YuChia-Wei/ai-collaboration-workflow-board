use super::{Form, Pane, cards::kind_picker, drag};
use crate::views::{panel, tag};
use board_composition::product_backlog::{Change, Item, Plan, child_kind};
use eframe::egui::{self, Button, ScrollArea, Ui};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

#[derive(Clone, Copy)]
struct Row<'a> {
    item: &'a Item,
    depth: usize,
    branch: bool,
    matched: bool,
}

#[derive(Default, PartialEq, Clone, Copy)]
enum Period {
    #[default]
    All,
    Unscheduled,
    Scheduled(Uuid),
}

#[derive(Default)]
pub(super) struct Filters {
    query: String,
    closed: Option<bool>,
    period: Period,
}

impl Filters {
    fn active(&self) -> bool {
        !self.query.trim().is_empty() || self.closed.is_some() || self.period != Period::All
    }
    pub(super) fn matches(&self, item: &Item, term: &str) -> bool {
        self.closed
            .is_none_or(|closed| closed == (item.status == "closed"))
            && match self.period {
                Period::All => true,
                Period::Unscheduled => item.sprint_id.is_none(),
                Period::Scheduled(id) => item.sprint_id == Some(id),
            }
            && (term.is_empty()
                || item.title.to_lowercase().contains(term)
                || item.kind.to_lowercase().contains(term)
                || item.description.to_lowercase().contains(term)
                || item.id.to_string().contains(term))
    }
    // "All" leaves the suggested Sprint alone, while the unscheduled
    // filter is an explicit request to start without a Sprint.
    pub(super) fn chosen_period(&self) -> Option<Option<Uuid>> {
        match self.period {
            Period::All => None,
            Period::Unscheduled => Some(None),
            Period::Scheduled(id) => Some(Some(id)),
        }
    }
    pub(super) fn term(&self) -> String {
        self.query.trim().to_lowercase()
    }
    pub(super) fn show(&mut self, ui: &mut Ui, plan: &Plan) {
        let label = ui.label("篩選待辦");
        ui.add(
            egui::TextEdit::singleline(&mut self.query)
                .desired_width(145.)
                .hint_text("標題、說明或類型"),
        )
        .labelled_by(label.id);
        for (state, caption) in [
            (None, "全部狀態"),
            (Some(false), "未完成"),
            (Some(true), "已完成"),
        ] {
            ui.selectable_value(&mut self.closed, state, caption);
        }
        let sprints = &plan.calendar.sprints;
        if !sprints.is_empty() {
            let label = match self.period {
                Period::All => "所有 Sprint",
                Period::Unscheduled => "尚未排期",
                Period::Scheduled(id) => sprints
                    .iter()
                    .find(|s| s.id == id)
                    .map_or("找不到 Sprint", |s| s.name.as_str()),
            };
            if ui.available_size_before_wrap().x < 134. {
                ui.end_row();
            }
            let combo = egui::ComboBox::from_id_salt("filter-sprint")
                .width(130.)
                .selected_text(label)
                .truncate()
                .show_ui(ui, |ui| {
                    super::choice(ui, &mut self.period, Period::All, "所有 Sprint");
                    super::choice(ui, &mut self.period, Period::Unscheduled, "尚未排期");
                    for sprint in sprints {
                        super::choice(
                            ui,
                            &mut self.period,
                            Period::Scheduled(sprint.id),
                            &sprint.name,
                        )
                        .on_hover_text(format!("{} – {}", sprint.start_date, sprint.end_date));
                    }
                });
            ui.ctx().accesskit_node_builder(combo.response.id, |node| {
                node.set_label(format!("依 Sprint 篩選　{label}"))
            });
        }
        if (self.active() || !self.query.is_empty()) && ui.small_button("清除").clicked() {
            *self = Self::default();
        }
    }
}
fn visible<'a>(items: &'a [Item], folded: &HashSet<Uuid>, filters: &Filters) -> Vec<Row<'a>> {
    let filtered = filters.active();
    let term = filters.term();
    let mut children = HashMap::<Option<Uuid>, Vec<&Item>>::new();
    for item in items {
        children.entry(item.parent_id).or_default().push(item);
    }
    let mut rows = Vec::with_capacity(items.len());
    let mut stack: Vec<_> = children
        .remove(&None)
        .unwrap_or_default()
        .into_iter()
        .rev()
        .map(|i| (i, 0))
        .collect();
    while let Some((item, depth)) = stack.pop() {
        let nested = children.remove(&Some(item.id));
        rows.push(Row {
            item,
            depth,
            branch: nested.is_some(),
            matched: !filtered || filters.matches(item, &term),
        });
        if (filtered || !folded.contains(&item.id))
            && let Some(nested) = nested
        {
            stack.extend(nested.into_iter().rev().map(|child| (child, depth + 1)));
        }
    }
    if filtered {
        // A backwards pass includes the full parent path of every match.
        let mut keep = HashSet::new();
        for row in rows.iter().rev() {
            let item = row.item;
            if keep.contains(&item.id) || row.matched {
                keep.insert(item.id);
                if let Some(parent) = item.parent_id {
                    keep.insert(parent);
                }
            }
        }
        rows.retain(|row| keep.contains(&row.item.id))
    }
    rows
}

struct Table<'a> {
    origin: drag::Origin,
    rows: Vec<Row<'a>>,
    plan: &'a Plan,
    sprints: HashMap<Uuid, &'a str>,
    filtered: bool,
    height: f32,
}
impl Pane {
    pub(super) fn tree(
        &mut self,
        ui: &mut Ui,
        plan: &Plan,
        worker: &super::Worker,
        product: Uuid,
    ) -> Option<Change> {
        let b = &plan.backlog;
        let mut command = None;
        ui.horizontal_wrapped(|ui| {
            kind_picker(ui, &mut self.kind);
            self.add_card(ui, b, false);
            if !b.items.is_empty() && ui.button("連同上層新增 Story").clicked() {
                self.form = Some(Form::hierarchy());
            }
            if !self.filters.active() && b.items.iter().any(|i| i.parent_id.is_some()) {
                if ui.button("全部收合").clicked() {
                    self.folded = b.items.iter().filter_map(|i| i.parent_id).collect();
                }
                if ui.button("全部展開").clicked() {
                    self.folded.clear();
                }
            }
        });
        let rows = ui
            .horizontal_wrapped(|ui| {
                self.filters.show(ui, plan);
                let rows = visible(&b.items, &self.folded, &self.filters);
                if self.filters.active() {
                    let matches = rows.iter().filter(|row| row.matched).count();
                    tag(ui, &format!("符合 {matches} 張"));
                }
                let count =
                    egui::RichText::new(format!("清單 {} / {} 張", rows.len(), b.items.len()))
                        .color(crate::views::MUTED)
                        .size(13.);
                ui.add(egui::Label::new(count).extend());
                rows
            })
            .inner;
        if rows.is_empty() {
            if b.items.is_empty() {
                self.first_cards(ui);
            } else {
                tag(ui, "找不到符合的卡片。");
            }
            return None;
        }
        let sprints = plan
            .calendar
            .sprints
            .iter()
            .map(|s| (s.id, s.name.as_str()))
            .collect::<HashMap<_, _>>();
        let selected = rows.iter().position(|x| Some(x.item.id) == self.selected);
        let height = ui.spacing().interact_size.y.max(30.);
        let max_height = (ui.ctx().content_rect().height()
            - if selected.is_some() { 640. } else { 320. })
        .max(125.);
        let step = height + ui.spacing().item_spacing.y;
        let mut list = ScrollArea::vertical()
            .id_salt("card-tree")
            .max_height(max_height)
            .auto_shrink([false, true]);
        if self.jump
            && let Some(i) = selected
        {
            list = list.vertical_scroll_offset((i as f32 * step - max_height / 2.).max(0.));
        }

        let table = Table {
            origin: self.drag_origin(product, b.revision),
            rows,
            plan,
            sprints,
            filtered: self.filters.active(),
            height,
        };
        list.show_rows(ui, height, table.rows.len(), |ui, range| {
            for i in range {
                let item = table.rows[i].item;
                let row = ui
                    .push_id(item.id, |ui| {
                        ui.horizontal(|ui| self.row(ui, &table, i)).response
                    })
                    .inner;
                if ui.input(|i| i.pointer.primary_released())
                    && let Some(card) = row.dnd_release_payload::<drag::Card>()
                    && let Some(source) = table.origin.resolve(&card)
                {
                    match b.would_move_before(source, item.id) {
                        Ok(true) => {
                            command = Some(Change::Move {
                                item_id: source,
                                before_id: Some(item.id),
                            })
                        }
                        Ok(false) => (),
                        Err(reason) => self.error = Some(reason.message().into()),
                    }
                    ui.ctx().request_repaint();
                }
            }
        });
        table.origin.preview(ui, &b.items);
        if let Some(row) = table.rows.iter().find(|r| Some(r.item.id) == self.selected) {
            panel(ui).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.strong(self.names.label(row.item));
                if let Some(c) = self.details(ui, plan, row.item, worker) {
                    command = Some(c)
                }
            });
        }
        command
    }

    fn row(&mut self, ui: &mut Ui, table: &Table<'_>, i: usize) {
        let Row {
            item,
            depth,
            branch,
            matched,
        } = table.rows[i];
        let active = self.selected == Some(item.id);
        let display = self.names.label(item);
        let collapsed = !table.filtered && self.folded.contains(&item.id);
        let height = table.height;
        ui.set_height(height);
        ui.spacing_mut().item_spacing.x = 5.;
        // Keep the plus button inside its 26 pt slot on branches and leaves.
        ui.spacing_mut().button_padding.x = 4.;
        ui.add_space(depth as f32 * 18.);
        let dragged = table.origin.card(item.id);
        let (rect, response) = ui.allocate_exact_size(egui::vec2(19., height), egui::Sense::drag());
        let response = response.on_hover_cursor(egui::CursorIcon::Grab);
        dragged.attach(&response);
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Label, true, format!("拖曳排序 {display}"))
        });
        let center = rect.center();
        for y in [-5., 0., 5.] {
            for x in [-2.5, 2.5] {
                ui.painter()
                    .circle_filled(center + egui::vec2(x, y), 1.5, crate::views::MUTED);
            }
        }
        response
            .on_hover_cursor(egui::CursorIcon::Grab)
            .on_hover_text("拖曳至同層卡片前方，也可以在詳情按上移或下移。");
        if branch && !table.filtered {
            let name = format!("{} {display}", if collapsed { "展開" } else { "收合" });
            let button = ui
                .add_sized([26., height], Button::new("").frame_when_inactive(false))
                .on_hover_text(&name);
            let c = button.rect.center();
            let points = if collapsed {
                [(-2., -4.), (2., 0.), (-2., 4.)]
            } else {
                [(-4., -2.), (0., 2.), (4., -2.)]
            };
            ui.painter().add(egui::Shape::line(
                points
                    .into_iter()
                    .map(|(x, y)| c + egui::vec2(x, y))
                    .collect(),
                egui::Stroke::new(1.8_f32, crate::views::INK),
            ));
            ui.ctx().accesskit_node_builder(button.id, |n| {
                n.set_label(name);
                n.set_expanded(!collapsed);
            });
            if button.clicked() {
                if collapsed {
                    self.folded.remove(&item.id);
                } else {
                    self.folded.insert(item.id);
                }
            }
        } else if !matched {
            ui.add_sized(
                [26., height],
                egui::Label::new(egui::RichText::new("上層").small()).truncate(),
            )
            .on_hover_text("下層卡片符合篩選條件");
        } else {
            ui.add_space(31.);
        }
        if let Some(child) = child_kind(&item.kind) {
            let label = format!("在「{display}」下新增 {child}");
            let add = ui
                .add_sized([26., height], Button::new("＋").frame_when_inactive(false))
                .on_hover_text(&label);
            ui.ctx()
                .accesskit_node_builder(add.id, |node| node.set_label(label));
            if add.clicked() {
                self.form = Some(Form::create(child, Some(item)));
            }
        } else {
            ui.add_space(31.);
        }
        let stage = table.plan.backlog.flows[&item.kind]
            .state(&item.state_id)
            .map_or("?", |s| s.label.as_str());
        let wide = ui.available_width() > 435.;
        let task_badge = item.kind == "Task" && ui.available_width() > 320.;
        if task_badge {
            let task = crate::card_ui::task_badge(ui, &item.id.to_string()[..8], true)
                .on_hover_cursor(egui::CursorIcon::Grab);
            dragged.attach(&task);
            if task.clicked() {
                self.selected = if active { None } else { Some(item.id) };
            }
        } else if wide {
            let (ink, fill) = crate::sprints::chrome::type_color(&item.kind);
            ui.allocate_ui(egui::vec2(82., height), |ui| {
                crate::sprints::chrome::pill(ui, &item.kind, ink, fill);
            });
        }
        let width = (ui.available_width() - if wide { 224. } else { 95. }).max(70.);
        let title = if wide || task_badge {
            display.to_owned()
        } else if item.kind == "Task" {
            format!("#{}  {display}", &item.id.to_string()[..8])
        } else {
            format!("{} · {}", item.kind, display)
        };
        let btn = ui
            .add_sized(
                [width, height],
                Button::selectable(active, (title, egui::Atom::grow()))
                    .truncate()
                    .sense(egui::Sense::click_and_drag()),
            )
            .on_hover_cursor(egui::CursorIcon::Grab)
            .on_hover_text(format!("{} · {}\n{}", item.kind, display, item.id));
        dragged.attach(&btn);
        ui.ctx().accesskit_node_builder(btn.id, |node| {
            node.set_label(display.to_owned());
            node.set_selected(active);
            let context = if matched { "" } else { " · 上層卡片" };
            node.set_description(format!(
                "{} · {} · 第 {} 層{context}",
                item.kind,
                stage,
                depth + 1
            ));
        });
        if btn.clicked() {
            self.selected = if active { None } else { Some(item.id) }
        } else if active && self.jump {
            self.jump = false;
            btn.request_focus();
        }
        if btn.has_focus() {
            self.navigate(ui, btn.id, &table.rows, i, !table.filtered);
        }
        let (ink, fill) = crate::sprints::chrome::phase_color(stage);
        ui.allocate_ui(egui::vec2(82., height), |ui| {
            egui::Frame::new()
                .inner_margin(4)
                .fill(fill)
                .corner_radius(6)
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(egui::RichText::new(stage).color(ink).small()).truncate(),
                    )
                    .on_hover_text(stage);
                });
        });
        if wide && let Some(name) = item.sprint_id.and_then(|id| table.sprints.get(&id)) {
            ui.add_sized(
                [110., height],
                egui::Label::new(egui::RichText::new(*name).small()).truncate(),
            );
        }
    }

    fn navigate(&mut self, ui: &mut Ui, id: egui::Id, rows: &[Row<'_>], i: usize, foldable: bool) {
        let Row { item, branch, .. } = rows[i];
        let collapsed = foldable && self.folded.contains(&item.id);
        use egui::{Key, Modifiers};
        ui.memory_mut(|memory| {
            memory.set_focus_lock_filter(
                id,
                egui::EventFilter {
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    ..Default::default()
                },
            )
        });
        let pressed = |key| ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
        let next = if pressed(Key::ArrowUp) {
            i.checked_sub(1)
        } else if pressed(Key::ArrowDown) {
            Some(i + 1)
        } else if pressed(Key::ArrowLeft) {
            if branch && !collapsed && foldable {
                self.folded.insert(item.id);
                None
            } else {
                rows.iter().position(|r| Some(r.item.id) == item.parent_id)
            }
        } else if pressed(Key::ArrowRight) && branch {
            if collapsed {
                self.folded.remove(&item.id);
                None
            } else {
                rows.get(i + 1)
                    .filter(|child| child.item.parent_id == Some(item.id))
                    .map(|_| i + 1)
            }
        } else {
            None
        };
        if let Some(next) = next.and_then(|j| rows.get(j)) {
            ui.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
            self.selected = Some(next.item.id);
            self.jump = true;
            ui.ctx().request_repaint();
        }
    }
}
