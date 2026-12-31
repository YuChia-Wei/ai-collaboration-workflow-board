//! Local drag payloads never leave this viewport. The same targets are available from each Move button.
use super::{Action, Page, Pane, Response, board::List, chrome, filters};
use crate::views::{INK, MUTED, TEAL, primary};
use eframe::egui::{
    self, Context, DragAndDrop, Response as Widget, RichText, Sense, Stroke, StrokeKind, Ui,
};
use sprint_sources::{Item, Iteration, Mode, Move, Result, accepts, siblings};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    State,
    Order,
    Parent,
    Sprint,
}

const KINDS: [(Kind, &str); 4] = [
    (Kind::State, "變更狀態"),
    (Kind::Order, "調整順序"),
    (Kind::Parent, "更換父項"),
    (Kind::Sprint, "移至 Sprint"),
];

pub(super) struct Intent {
    before: Item,
    kind: Kind,
    suggested: Option<Move>,
}

struct Drag {
    viewport: egui::ViewportId,
    item: Item,
}

fn request(action: &mut Action, before: &Item, kind: Kind, suggested: Option<Move>) {
    *action = Action::Move(Box::new(Intent {
        before: before.clone(),
        kind,
        suggested,
    }));
}

pub(super) fn source(response: &Widget, item: &Item) {
    if response.drag_started_by(egui::PointerButton::Primary) && response.enabled() {
        response.dnd_set_drag_payload(Drag {
            viewport: response.ctx.viewport_id(),
            item: item.clone(),
        });
    }
    if response.dragged() {
        response.ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
    }
}

pub(super) fn preview(ctx: &egui::Context) {
    if let Some(drag) = DragAndDrop::payload::<Drag>(ctx)
        && drag.viewport == ctx.viewport_id()
    {
        let item = &drag.item;
        crate::card_ui::preview(ctx, &item.kind, &item.id.to_string(), &item.title);
    }
}

pub(super) fn button(ui: &mut Ui, item: &Item, read_only: bool, action: &mut Action) {
    let sense = Sense::click_and_drag();
    let r = ui
        .add_enabled(
            !read_only,
            egui::Button::new(RichText::new("移動…").size(13.)).sense(sense),
        )
        .on_hover_cursor(egui::CursorIcon::Grab)
        .on_hover_text("拖曳卡片或選擇移動方式")
        .on_disabled_hover_text("目前連線為唯讀");
    ui.ctx()
        .accesskit_node_builder(r.id, |node| node.set_label(format!("移動 #{}", item.id)));
    source(&r, item);
    if r.clicked() {
        request(action, item, Kind::State, None);
    }
}

fn drop_zone(
    ui: &mut Ui,
    zone: &Widget,
    action: &mut Action,
    target: impl FnOnce(&Item) -> Option<(Kind, Option<Move>)>,
) {
    let Some(drag) = zone.dnd_hover_payload::<Drag>() else {
        return;
    };
    if drag.viewport != ui.ctx().viewport_id() || !zone.enabled() {
        return;
    }
    let Some((kind, change)) = target(&drag.item) else {
        return;
    };
    let painter = ui.painter();
    if let Some(Move::Order { after, .. }) = change {
        let y = if after {
            zone.rect.bottom()
        } else {
            zone.rect.top()
        };
        painter.hline(zone.rect.x_range(), y, Stroke::new(3_f32, TEAL));
    } else {
        painter.rect_stroke(zone.rect, 7., Stroke::new(2_f32, TEAL), StrokeKind::Inside);
    }
    if ui.input(|i| i.pointer.primary_released()) && zone.dnd_release_payload::<Drag>().is_some() {
        request(action, &drag.item, kind, change);
    }
}

pub(super) fn drop_on_item(
    ui: &mut Ui,
    zone: &Widget,
    target: &Item,
    sprint: Option<&Iteration>,
    in_lane: bool,
    action: &mut Action,
) {
    let after = ui.input(|i| {
        i.pointer
            .hover_pos()
            .is_some_and(|p| p.y > zone.rect.center().y)
    });
    drop_zone(ui, zone, action, |from| {
        if !in_lane && accepts(from, target) && from.parent != Some(target.id) {
            Some((
                Kind::Parent,
                Some(Move::Parent(Some(Box::new(target.clone())))),
            ))
        } else if let Some(sprint) = sprint
            && sprint.path == from.iteration
            && from.state == target.state
            && siblings(from, target)
        {
            Some((
                Kind::Order,
                Some(Move::Order {
                    iteration: sprint.clone(),
                    neighbor: Box::new(target.clone()),
                    after,
                }),
            ))
        } else {
            None
        }
    });
}

pub(super) fn lane(ui: &mut Ui, zone: &Widget, name: &str, action: &mut Action) {
    drop_zone(ui, zone, action, |from| {
        (from.state != name).then(|| (Kind::State, Some(Move::State(name.to_owned()))))
    });
}

pub(super) fn targets(ui: &mut Ui, action: &mut Action) -> bool {
    let Some(drag) = DragAndDrop::payload::<Drag>(ui.ctx()) else {
        return false;
    };
    if drag.viewport != ui.ctx().viewport_id() {
        return false;
    }
    // Match the segmented switch height so the drop zones do not jump
    // when the first drag frame replaces the tabs.
    ui.spacing_mut().interact_size.y = 38.;
    ui.label(
        RichText::new(format!("#{}", drag.item.id))
            .color(TEAL)
            .strong(),
    );
    for (kind, label) in KINDS {
        let r = ui.button(label);
        drop_zone(ui, &r, action, |_| Some((kind, None)));
    }
    true
}

pub(super) struct Editor {
    item: Item,
    kind: Kind,
    states: Vec<String>,
    warning: bool,
    choices: Vec<(String, Choice)>,
    selected: Option<usize>,
    after: bool,
    confirmed: bool,
}

#[derive(Clone, Copy)]
enum Choice {
    State(usize),
    Sprint(usize),
    Parent(Option<u32>),
    Order(u32),
}

impl Editor {
    pub fn new(intent: Intent, states: Result<Vec<String>>, list: &List) -> Self {
        let warning = !matches!(&states,Ok(values) if !values.is_empty());
        let mut editor = Self {
            item: intent.before,
            kind: intent.kind,
            states: if warning {
                list.known_states()
            } else {
                states.unwrap_or_default()
            },
            choices: Vec::new(),
            selected: None,
            after: false,
            confirmed: false,
            warning,
        };
        editor.populate(list, intent.suggested.as_ref());
        editor
    }
    pub fn id(&self) -> u32 {
        self.item.id
    }
    fn populate(&mut self, list: &List, suggested: Option<&Move>) {
        let item = &self.item;
        let mut choices = vec![];
        match self.kind {
            Kind::State => {
                for (i, state) in self
                    .states
                    .iter()
                    .enumerate()
                    .filter(|(_, s)| **s != item.state)
                {
                    choices.push((state.clone(), Choice::State(i)));
                }
            }
            Kind::Sprint => {
                for (i, it) in list
                    .iterations
                    .iter()
                    .enumerate()
                    .filter(|(_, it)| !it.path.is_empty() && it.path != item.iteration)
                {
                    choices.push((it.path.clone(), Choice::Sprint(i)));
                }
            }
            Kind::Parent => {
                for parent in list
                    .items()
                    .filter(|p| Some(p.id) != item.parent && accepts(item, p))
                {
                    choices.push((
                        format!("#{}  {}", parent.id, parent.title),
                        Choice::Parent(Some(parent.id)),
                    ));
                }
                if item.parent.is_some() {
                    choices.push(("解除父項關聯".into(), Choice::Parent(None)));
                }
            }
            Kind::Order => {
                if let Some(it) = &list.sprint
                    && it.path == item.iteration
                {
                    for other in list
                        .items()
                        .filter(|p| siblings(item, p) && p.state == item.state)
                    {
                        choices.push((
                            format!("#{}  {}", other.id, other.title),
                            Choice::Order(other.id),
                        ));
                    }
                }
            }
        }
        self.after = matches!(suggested, Some(Move::Order { after: true, .. }));
        self.selected = choices
            .iter()
            .position(|(label, choice)| match (suggested, choice) {
                (None, _) => true,
                (Some(Move::State(state)), _) => label == state,
                (Some(Move::Parent(target)), Choice::Parent(id)) => {
                    target.as_deref().map(|t| t.id) == *id
                }
                (Some(Move::Order { neighbor, .. }), Choice::Order(id)) => neighbor.id == *id,
                _ => false,
            });
        self.choices = choices;
        self.confirmed = false;
    }
    fn selected_move(&self, list: &List) -> Option<Move> {
        let find = |id| list.items().find(|i| i.id == id).cloned().map(Box::new);
        Some(match self.choices.get(self.selected?)?.1 {
            Choice::State(i) => Move::State(self.states.get(i)?.clone()),
            Choice::Sprint(i) => Move::Iteration(list.iterations.get(i)?.clone()),
            Choice::Parent(Some(id)) => Move::Parent(Some(find(id)?)),
            Choice::Parent(None) => Move::Parent(None),
            Choice::Order(id) => Move::Order {
                iteration: list.sprint.clone()?,
                neighbor: find(id)?,
                after: self.after,
            },
        })
    }

    pub fn show(&mut self, ui: &mut Ui, list: &List, mode: Mode, action: &mut Action) {
        let mock = mode == Mode::Mock;
        ui.set_max_width(ui.available_width().min(760.));
        chrome::surface(ui, 18).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                super::board::type_label(ui, &self.item);
                ui.strong(&self.item.state);
                ui.colored_label(MUTED, format!("版本 {}", self.item.revision));
            });
            ui.label(
                RichText::new(&self.item.title)
                    .strong()
                    .size(19.)
                    .color(INK),
            );
            let parent = self
                .item
                .parent
                .map_or_else(|| "無父項".to_string(), |id| format!("父項 #{id}"));
            ui.colored_label(MUTED, format!("{}   ·   {parent}", self.item.iteration));
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                for (kind, name) in KINDS {
                    if ui.selectable_value(&mut self.kind, kind, name).changed() {
                        self.populate(list, None);
                    }
                }
            });
            ui.add_space(6.);
            let chosen = self.selected.and_then(|i| self.choices.get(i));
            let text = chosen.map_or("請選擇目標", |pair| pair.0.as_str());
            egui::ComboBox::from_id_salt("move-target")
                .width(ui.available_width())
                .height(filters::HEIGHT)
                .truncate()
                .selected_text(text)
                .show_ui(ui, |ui| {
                    filters::options(ui, self.choices.len(), |ui, i| {
                        if ui
                            .selectable_value(&mut self.selected, Some(i), &self.choices[i].0)
                            .changed()
                        {
                            self.confirmed = false;
                        }
                    });
                });
            if self.kind == Kind::Order {
                ui.horizontal(|ui| {
                    if ui.radio_value(&mut self.after, false, "前面").changed() {
                        self.confirmed = false;
                    }
                    if ui.radio_value(&mut self.after, true, "後面").changed() {
                        self.confirmed = false;
                    }
                });
            }
            let explanation = if self.selected.is_none() {
                "沒有相符的目標。請先確認迭代、狀態和父項。"
            } else {
                match self.kind {
                    Kind::State if self.warning => "無法取得流程狀態，僅列出已載入的狀態。",
                    Kind::State => "狀態轉換仍須符合專案流程與必填欄位。",
                    Kind::Parent => "只修改父子關聯，保留原有迭代、Area 與其他連結。",
                    Kind::Order => "排序包含篩選外的項目。伺服器排序沒有版本鎖，請避免同時調整。",
                    Kind::Sprint => "只移動這張卡片，不連帶移動子項。",
                }
            };
            ui.label(explanation);
            if !mock {
                ui.checkbox(
                    &mut self.confirmed,
                    "我已核對專案、單號與變更內容，允許這次寫入",
                );
            }
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("取消移動").clicked() {
                    *action = Action::Back;
                }
                ui.add_enabled_ui(self.selected.is_some() && (mock || self.confirmed), |ui| {
                    if ui
                        .add(primary(if mock {
                            "確認移動"
                        } else {
                            "確認寫入 Azure DevOps"
                        }))
                        .clicked()
                    {
                        *action = Action::ConfirmMove;
                    }
                });
            });
        });
    }
}

impl Pane {
    pub(super) fn start_move(&mut self, ctx: &Context, intent: Box<Intent>) -> Result<()> {
        let mode = self.connection.settings().mode;
        if mode == Mode::ReadOnly {
            return Err("此連線為唯讀。".into());
        }
        if mode == Mode::Mock
            && let Some(change) = intent.suggested
        {
            return self.submit_move(ctx, intent.before, change);
        }
        let calendar = self.list.calendar.clone();
        self.run(ctx, move |conn| {
            let states = conn.open_board(&calendar)?.states(&intent.before.kind);
            Ok(Response::ChooseMove(intent, states))
        })
    }

    pub(super) fn confirm_move(&mut self, ctx: &Context) -> Result<()> {
        if let Page::Move(editor) = &self.page
            && (editor.confirmed || self.connection.settings().mode == Mode::Mock)
            && let Some(target) = editor.selected_move(&self.list)
        {
            return self.submit_move(ctx, editor.item.clone(), target);
        }
        Err("請核對移動目標。".into())
    }

    fn submit_move(&mut self, ctx: &Context, item: Item, target: Move) -> Result<()> {
        let calendar = self.list.calendar.clone();
        self.run(ctx, move |conn| {
            conn.open_board(&calendar)?.move_card(&item, &target)?;
            Ok(Response::Moved(item.id))
        })?;
        self.applying = true;
        Ok(())
    }
}
