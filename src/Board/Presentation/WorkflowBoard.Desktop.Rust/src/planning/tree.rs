use super::{Form, Pane, cards::kind_picker};
use crate::views::{panel, primary, tag};
use board_composition::product_backlog::{Change, Item, Plan};
use eframe::egui::{self, Button, ScrollArea, Ui};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

#[derive(Clone, Copy)]
struct Row<'a> {
    item: &'a Item,
    depth: usize,
    branch: bool,
}

fn visible<'a>(items: &'a [Item], folded: &HashSet<Uuid>, filter: &str) -> Vec<Row<'a>> {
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
        });
        if (!filter.is_empty() || !folded.contains(&item.id))
            && let Some(nested) = nested
        {
            stack.extend(nested.into_iter().rev().map(|child| (child, depth + 1)));
        }
    }
    if !filter.is_empty() {
        // A backwards pass includes the full parent path of every match.
        let mut keep = HashSet::new();
        for row in rows.iter().rev() {
            let item = row.item;
            if keep.contains(&item.id)
                || item.title.to_lowercase().contains(filter)
                || item.kind.to_lowercase().contains(filter)
                || item.description.to_lowercase().contains(filter)
                || item.id.to_string().contains(filter)
            {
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
    rows: Vec<Row<'a>>,
    plan: &'a Plan,
    sprints: HashMap<Uuid, &'a str>,
    filtered: bool,
    height: f32,
}
impl Pane {
    pub(super) fn tree(&mut self, ui: &mut Ui, plan: &Plan) -> Option<Change> {
        let b = &plan.backlog;
        let mut command = None;
        let rows = ui
            .horizontal_wrapped(|ui| {
                kind_picker(ui, &mut self.kind);
                if ui.add(primary("＋ 新增卡片")).clicked() {
                    self.form = Some(Form::create(&self.kind, None))
                }
                if ui.button("連同上層新增 Story").clicked() {
                    self.form = Some(Form::hierarchy());
                }
                let label = ui.label("篩選待辦");
                ui.add(
                    egui::TextEdit::singleline(&mut self.search)
                        .desired_width(145.)
                        .hint_text("標題、說明或類型"),
                )
                .labelled_by(label.id);
                if !self.search.is_empty() && ui.small_button("清除").clicked() {
                    self.search.clear();
                }
                let filter = self.search.trim().to_lowercase();
                let rows = visible(&b.items, &self.folded, &filter);
                tag(ui, &format!("清單 {} / {} 張", rows.len(), b.items.len()));
                rows
            })
            .inner;
        if rows.is_empty() {
            tag(
                ui,
                if b.items.is_empty() {
                    "新增 Epic 開始分解需求，或建立獨立的 Bug。"
                } else {
                    "找不到符合的卡片。"
                },
            );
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
            rows,
            plan,
            sprints,
            filtered: !self.search.trim().is_empty(),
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
                if let Some(source) = row.dnd_release_payload::<Uuid>()
                    && *source != item.id
                {
                    command = Some(Change::Move {
                        item_id: *source,
                        before_id: Some(item.id),
                    });
                }
            }
        });
        if let Some(row) = table.rows.iter().find(|r| Some(r.item.id) == self.selected) {
            panel().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.strong(&row.item.title);
                if let Some(c) = self.details(ui, plan, row.item) {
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
        } = table.rows[i];
        let active = self.selected == Some(item.id);
        let collapsed = !table.filtered && self.folded.contains(&item.id);
        let height = table.height;
        ui.set_height(height);
        ui.spacing_mut().item_spacing.x = 5.;
        ui.add_space(depth as f32 * 18.);
        let drag = ui.dnd_drag_source(ui.id().with("order"), item.id, |ui| {
            let (rect, response) =
                ui.allocate_exact_size(egui::vec2(19., height), egui::Sense::hover());
            response.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::WidgetType::Label,
                    true,
                    format!("拖曳排序 {}", item.title),
                )
            });
            let center = rect.center();
            for y in [-5., 0., 5.] {
                for x in [-2.5, 2.5] {
                    ui.painter()
                        .circle_filled(center + egui::vec2(x, y), 1.5, crate::views::MUTED);
                }
            }
        });
        drag.response
            .on_hover_text("拖曳至同層卡片前方，也可以在詳情按上移或下移。");
        if branch && !table.filtered {
            let name = format!("{} {}", if collapsed { "展開" } else { "收合" }, item.title);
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
        } else {
            ui.add_space(31.);
        }
        let stage = table.plan.backlog.flows[&item.kind]
            .state(&item.state_id)
            .map_or("?", |s| s.label.as_str());
        let wide = ui.available_width() > 435.;
        if wide {
            ui.add_sized(
                [72., height],
                egui::Label::new(egui::RichText::new(&item.kind).small()).truncate(),
            );
        }
        let width = (ui.available_width() - if wide { 214. } else { 95. }).max(70.);
        let title = if wide {
            item.title.clone()
        } else {
            format!("{} · {}", item.kind, item.title)
        };
        let btn = ui
            .add_sized(
                [width, height],
                Button::selectable(active, (title, egui::Atom::grow())).truncate(),
            )
            .on_hover_text(format!("{} · {}\n{}", item.kind, item.title, item.id));
        ui.ctx().accesskit_node_builder(btn.id, |node| {
            node.set_label(item.title.clone());
            node.set_selected(active);
            node.set_description(format!("{} · {} · 第 {} 層", item.kind, stage, depth + 1));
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
        ui.add_sized(
            [82., height],
            egui::Label::new(egui::RichText::new(stage).color(crate::views::TEAL)).truncate(),
        );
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
                Some(i + 1)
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
