//! Shared native workspace colors, navigation and Sprint controls. Styles stay scoped to each panel.
use super::{Action, Page, Pane};
use crate::{
    platform,
    views::{INK, MUTED, RED, TEAL},
};
use eframe::egui::{self, Align, Color32, FontId, Frame, Layout, RichText, Stroke, Ui, vec2};
use sprint_sources::Mode;

pub(crate) const NIGHT: Color32 = Color32::from_rgb(22, 36, 57);
pub(crate) const SEA: Color32 = Color32::from_rgb(113, 232, 204);
pub(crate) const SURFACE: Color32 = Color32::from_rgb(244, 247, 251);
pub(crate) const LINE: Color32 = Color32::from_rgb(216, 225, 235);
const DIM: Color32 = Color32::from_rgb(173, 193, 216);
const SELECTED: Color32 = Color32::from_rgb(31, 77, 84);

pub(crate) fn tune(ui: &mut Ui) {
    ui.spacing_mut().item_spacing = vec2(8., 8.);
    ui.spacing_mut().button_padding = vec2(11., 6.);
    if platform::high_contrast(ui.ctx()) {
        return;
    }
    let v = ui.visuals_mut();
    v.text_edit_bg_color = Some(Color32::WHITE);
    v.widgets.inactive.weak_bg_fill = Color32::WHITE;
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(230, 245, 243);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, TEAL);
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(163, 182, 199));
    v.widgets.active.bg_stroke = Stroke::new(1.5_f32, TEAL);
    v.widgets.open.bg_stroke = Stroke::new(1.0_f32, TEAL);
    for style in [
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        style.corner_radius = egui::CornerRadius::same(7);
    }
}

pub(crate) fn surface(ui: &Ui, inset: i8) -> Frame {
    crate::views::panel(ui)
        .inner_margin(inset)
        .stroke(if platform::high_contrast(ui.ctx()) {
            ui.visuals().window_stroke
        } else {
            Stroke::new(1.0_f32, LINE)
        })
}

pub(crate) fn pill(ui: &mut Ui, label: &str, ink: Color32, bg: Color32) {
    Frame::new()
        .corner_radius(6)
        .inner_margin(egui::Margin::symmetric(8, 3))
        .fill(bg)
        .show(ui, |ui| {
            ui.add(egui::Label::new(RichText::new(label).color(ink).size(13.).strong()).wrap());
        });
}

pub(super) fn step(ui: &mut Ui, n: &str, name: &str) {
    ui.horizontal(|ui| {
        pill(ui, n, TEAL, Color32::from_rgb(220, 245, 239));
        ui.label(RichText::new(name).size(16.).strong().color(INK));
    });
}

fn mode(ui: &mut Ui, mode: Mode) {
    match mode {
        Mode::Mock => pill(ui, "離線模擬", rgb(129, 76, 8), rgb(255, 239, 206)),
        Mode::ReadOnly => pill(ui, "實際連線 · 唯讀", rgb(24, 75, 143), rgb(222, 237, 255)),
        Mode::Write => pill(ui, "實際連線 · 可寫入", RED, rgb(255, 231, 223)),
    }
}

pub(super) const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

fn logo(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(28., 28.), egui::Sense::hover());
    let paint = ui.painter();
    paint.rect_filled(r, 8, SEA);
    for (i, h) in [11., 16., 8.].iter().enumerate() {
        paint.rect_filled(
            egui::Rect::from_min_size(r.min + vec2(5.5 + i as f32 * 6.5, 6.), vec2(4., *h)),
            2,
            NIGHT,
        );
    }
}

#[derive(Clone, Copy)]
enum Icon {
    Board,
    Layers,
    Template,
    Settings,
    Workspace,
    Clear,
}

fn icon(ui: &Ui, at: egui::Pos2, symbol: Icon, color: Color32) {
    let p = ui.painter();
    let pen = Stroke::new(1.6_f32, color);
    let line = |x, y, a, b| {
        p.line_segment([at + vec2(x, y), at + vec2(a, b)], pen);
    };
    let box_at = |x, y, w, h| {
        p.rect_stroke(
            egui::Rect::from_min_size(at + vec2(x, y), vec2(w, h)),
            2,
            pen,
            egui::StrokeKind::Middle,
        );
    };
    match symbol {
        Icon::Board => {
            box_at(1., 2., 16., 14.);
            line(6., 2., 6., 16.);
            line(11.5, 2., 11.5, 16.);
        }
        Icon::Layers => {
            line(1., 6., 9., 2.);
            line(9., 2., 17., 6.);
            for y in [6., 9.5, 13.] {
                line(1., y, 9., y + 4.);
                line(9., y + 4., 17., y);
            }
        }
        Icon::Template => {
            box_at(3., 1., 12., 16.);
            for y in [5., 9., 13.] {
                line(6., y, 12., y);
            }
        }
        Icon::Settings => {
            for (y, x) in [(4., 6.), (10., 13.), (16., 8.)] {
                line(1., y, x - 2., y);
                line(x + 2., y, 17., y);
                p.circle_stroke(at + vec2(x, y), 2., pen);
            }
        }
        Icon::Workspace => {
            box_at(1., 2., 6., 6.);
            box_at(11., 2., 6., 6.);
            line(1., 12., 17., 12.);
            line(1., 16., 12., 16.);
        }
        Icon::Clear => {
            box_at(3., 7., 12., 10.);
            p.circle_stroke(at + vec2(9., 5.), 3., pen);
        }
    }
}

// These are real focusable AccessKit buttons; their icon and label share one target.
fn nav(ui: &mut Ui, label: &str, glyph: Icon, selected: bool) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 39.), egui::Sense::click());
    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label));
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let ink = if selected { SEA } else { Color32::WHITE };
        if selected || r.hovered() {
            p.rect_filled(rect, 7, if selected { SELECTED } else { rgb(42, 59, 81) });
        }
        if selected {
            p.rect_filled(
                egui::Rect::from_min_size(rect.min + vec2(0., 9.), vec2(3., 21.)),
                2,
                SEA,
            );
        }
        if r.has_focus() {
            p.rect_stroke(rect, 7, Stroke::new(2.0_f32, SEA), egui::StrokeKind::Inside);
        }
        icon(ui, rect.left_center() + vec2(12., -9.), glyph, ink);
        p.text(
            rect.left_center() + vec2(41., 0.),
            egui::Align2::LEFT_CENTER,
            label,
            FontId::proportional(15.),
            ink,
        );
    }
    r.clicked()
}

fn caption(ui: &mut Ui, label: &str) {
    ui.label(RichText::new(label).color(DIM).size(13.));
}

pub(crate) fn rail(
    ctx: &egui::Context,
    external: bool,
    enabled: bool,
    content: impl FnOnce(&mut Ui),
) -> bool {
    let mut switch = false;
    egui::SidePanel::left(egui::Id::new((ctx.viewport_id(), "workspace-navigation")))
        .exact_width(202.)
        .resizable(false)
        .show_separator_line(false)
        .frame(
            Frame::new()
                .fill(NIGHT)
                .inner_margin(egui::Margin::symmetric(14, 20)),
        )
        .show(ctx, |ui| {
            ui.set_width(174.);
            ui.visuals_mut().widgets.noninteractive.bg_stroke =
                Stroke::new(1_f32, rgb(57, 80, 107));
            ui.spacing_mut().item_spacing = vec2(8., 5.);
            brand(ui);
            ui.add_space(7.);
            ui.add_enabled_ui(enabled, |ui| {
                ui.set_width(174.);
                let local = nav(ui, "AI 工作區", Icon::Workspace, !external);
                let sprint = nav(ui, "Sprint 看板", Icon::Board, external);
                switch = if external { local } else { sprint };
            });
            ui.separator();
            content(ui);
        });
    switch
}

pub(crate) fn source_picker(ui: &mut Ui, local: bool, ready: bool) -> bool {
    let label = if local {
        "本機產品"
    } else {
        "Azure DevOps"
    };
    let mut changed = false;
    ui.add_enabled_ui(ready, |ui| {
        let combo = egui::ComboBox::from_id_salt("sprint-source")
            .width(166.)
            .selected_text(RichText::new(label).color(INK).strong())
            .show_ui(ui, |ui| {
                for (is_local, name) in [(false, "Azure DevOps"), (true, "本機產品")] {
                    if ui.selectable_label(local == is_local, name).clicked() {
                        changed = local != is_local;
                        ui.close();
                    }
                }
            });
        ui.ctx().accesskit_node_builder(combo.response.id, |node| {
            node.set_label(format!("資料來源　{label}"))
        });
    });
    changed
}

pub(crate) fn source_heading(ui: &mut Ui, local: bool, ready: bool) -> bool {
    caption(ui, "資料來源");
    source_picker(ui, local, ready)
}

fn brand(ui: &mut Ui) {
    ui.horizontal(|ui| {
        logo(ui);
        ui.label(
            RichText::new("Workflow Board")
                .color(Color32::WHITE)
                .size(17.)
                .strong(),
        );
    });
}

impl Pane {
    pub(super) fn navigation(
        &mut self,
        ctx: &egui::Context,
        embedded: bool,
        ready: bool,
        action: &mut Action,
    ) -> bool {
        let size = ctx.available_rect().size();
        let home = matches!(self.page, Page::List);
        let wide = if embedded {
            size.x >= 900. && size.y >= 595.
        } else {
            home && size.x >= 1020. && size.y >= 570.
        };
        let key = ctx.viewport_id();
        let s = self.connection.settings();
        if wide {
            let mut menu = |ui: &mut Ui| {
                if embedded && home {
                    if source_heading(ui, false, ready) {
                        *action = Action::Local;
                    }
                } else {
                    caption(ui, "Azure DevOps");
                }
                let project = if s.mode == Mode::Mock {
                    "澄河 / 預約服務"
                } else {
                    &s.project
                };
                ui.add(
                    egui::Label::new(
                        RichText::new(project)
                            .color(Color32::WHITE)
                            .size(16.)
                            .strong(),
                    )
                    .truncate(),
                )
                .on_hover_text(project);
                mode(ui, s.mode);
                ui.add_space(12.);
                ui.separator();
                if !home {
                    let label = match self.page {
                        Page::Tasks(_) => "快速開 Task",
                        Page::Details(_) => "工作項目",
                        Page::Settings(_) => "連線設定",
                        Page::Templates(_) => "Task 範本",
                        Page::Move(_) => "移動工作項目",
                        Page::List => unreachable!(),
                    };
                    caption(ui, label);
                    if let Page::Tasks(e) = &self.page {
                        let index = if e.results.is_some() {
                            2
                        } else if e.plan.is_some() {
                            1
                        } else {
                            0
                        };
                        for (i, name) in ["1  編輯", "2  預覽", "3  結果"].iter().enumerate()
                        {
                            if index == i {
                                pill(ui, name, NIGHT, SEA);
                            } else {
                                caption(ui, name);
                            }
                        }
                    }
                    return;
                }
                ui.add_enabled_ui(ready, |ui| {
                    ui.set_width(174.);
                    if nav(
                        ui,
                        if embedded {
                            "迭代工作"
                        } else {
                            "Sprint 看板"
                        },
                        Icon::Board,
                        !self.list.portfolio,
                    ) && self.list.portfolio
                    {
                        *action = self.list.resume();
                    }
                    if nav(ui, "跨迭代總覽", Icon::Layers, self.list.portfolio)
                        && !self.list.portfolio
                    {
                        *action = Action::Portfolio;
                    }
                    if nav(ui, "編輯範本", Icon::Template, false) {
                        *action = Action::Templates;
                    }
                    ui.add_space(13.);
                    ui.separator();
                    ui.add_space(5.);
                    self.list.lookup(ui, action, true);
                    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                        if nav(ui, "連線設定", Icon::Settings, false) {
                            *action = Action::Settings;
                        }
                        if self.profile.has_session() && nav(ui, "清除本次 PAT", Icon::Clear, false)
                        {
                            *action = Action::ClearSession;
                        }
                        ui.separator();
                        if s.mode == Mode::Mock {
                            caption(ui, "變更只影響本機");
                        } else {
                            caption(ui, &format!("REST API   {}", s.version));
                        }
                    });
                });
            };
            if embedded {
                if rail(ctx, true, ready, |ui| {
                    let rect = ui.available_size();
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .id_salt("sprint-side")
                        .show(ui, |ui| {
                            ui.allocate_ui(egui::vec2(rect.x, rect.y.max(596.)), |ui| menu(ui));
                        });
                }) {
                    *action = Action::Exit;
                }
            } else {
                egui::SidePanel::left(egui::Id::new((key, "sprint-navigation")))
                    .exact_width(202.)
                    .resizable(false)
                    .show_separator_line(false)
                    .frame(
                        Frame::new()
                            .fill(NIGHT)
                            .inner_margin(egui::Margin::symmetric(14, 20)),
                    )
                    .show(ctx, |ui| {
                        ui.set_width(174.);
                        ui.visuals_mut().widgets.noninteractive.bg_stroke =
                            Stroke::new(1_f32, rgb(57, 80, 107));
                        ui.spacing_mut().item_spacing = vec2(8., 5.);
                        brand(ui);
                        ui.add_space(18.);
                        menu(ui);
                    });
            }
        } else {
            egui::TopBottomPanel::top(egui::Id::new((key, "sprint-navigation")))
                .frame(
                    Frame::new()
                        .fill(NIGHT)
                        .inner_margin(egui::Margin::symmetric(16, 10)),
                )
                .show(ctx, |ui| {
                    tune(ui);
                    ui.horizontal_wrapped(|ui| {
                        logo(ui);
                        if embedded
                            && ui
                                .add_enabled(ready, egui::Button::new("AI 工作區"))
                                .clicked()
                        {
                            *action = Action::Exit;
                        }
                        let title = match &self.page {
                            Page::Settings(_) => "連線設定",
                            Page::Details(..) => "工作項目",
                            Page::Move(..) => "移動工作項目",
                            Page::Templates(_) => "Task 範本",
                            Page::Tasks(_) => "快速開 Task",
                            Page::List => "Sprint 看板",
                        };
                        ui.label(
                            RichText::new(title)
                                .color(Color32::WHITE)
                                .strong()
                                .size(19.),
                        );
                        if matches!(self.page, Page::Settings(_)) {
                            caption(ui, "目前使用");
                        }
                        if embedded && home && source_picker(ui, false, ready) {
                            *action = Action::Local;
                        }
                        mode(ui, s.mode);
                        if home {
                            ui.add_enabled_ui(ready, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    if self.list.portfolio {
                                        if ui
                                            .button(if embedded {
                                                "迭代工作"
                                            } else {
                                                "Sprint 看板"
                                            })
                                            .clicked()
                                        {
                                            *action = self.list.resume();
                                        }
                                    } else if ui.button("跨迭代總覽").clicked() {
                                        *action = Action::Portfolio;
                                    }
                                    if ui.button("編輯範本").clicked() {
                                        *action = Action::Templates;
                                    }
                                    if ui.button("連線設定").clicked() {
                                        *action = Action::Settings;
                                    }
                                    if self.profile.has_session()
                                        && ui.button("清除本次 PAT").clicked()
                                    {
                                        *action = Action::ClearSession;
                                    }
                                });
                            });
                        } else if let Page::Tasks(e) = &self.page {
                            let active = if e.results.is_some() {
                                2
                            } else if e.plan.is_some() {
                                1
                            } else {
                                0
                            };
                            ui.add_space(10.);
                            for (i, step) in ["1  編輯", "2  預覽", "3  結果"].iter().enumerate()
                            {
                                if i == active {
                                    pill(ui, step, NIGHT, SEA);
                                } else {
                                    caption(ui, step);
                                }
                            }
                        } else if matches!(self.page, Page::Details(..)) {
                            caption(ui, "唯讀");
                        }
                    });
                });
        }
        wide
    }
}

pub(crate) fn type_color(kind: &str) -> (Color32, Color32) {
    match kind {
        "Bug" => (rgb(162, 47, 57), rgb(255, 230, 232)),
        "User Story" => (rgb(35, 81, 164), rgb(228, 239, 255)),
        "Epic" => (rgb(122, 75, 7), rgb(255, 239, 209)),
        "Feature" => (rgb(95, 59, 166), rgb(239, 232, 255)),
        _ => (TEAL, rgb(218, 244, 236)),
    }
}

pub(crate) fn phase_color(state: &str) -> (Color32, Color32) {
    match state {
        "Active" | "In Progress" | "執行中" => (rgb(27, 78, 141), rgb(224, 239, 255)),
        "Resolved" | "Closed" | "Done" | "Completed" | "已完成" => (TEAL, rgb(222, 245, 238)),
        "暫停" => (rgb(122, 75, 7), rgb(255, 239, 209)),
        _ => (INK, rgb(232, 237, 243)),
    }
}

pub(crate) fn segmented(ui: &mut Ui, current: &mut bool, first: &str) -> bool {
    let before = *current;
    let high = platform::high_contrast(ui.ctx());
    Frame::new()
        .fill(rgb(227, 234, 242))
        .corner_radius(8)
        .inner_margin(3)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.;
                ui.spacing_mut().button_padding = vec2(10., 4.);
                ui.spacing_mut().interact_size.y = 27.;
                for (target, label) in [(false, first), (true, "狀態看板")] {
                    let active = *current == target;
                    let ink = if active { TEAL } else { MUTED };
                    let mut button =
                        egui::Button::new(RichText::new(label).color(ink).strong().size(14.))
                            .fill(if active {
                                Color32::WHITE
                            } else {
                                Color32::TRANSPARENT
                            })
                            .selected(active);
                    if !high {
                        button = button.stroke(Stroke::NONE);
                    }
                    let r = ui.add(button);
                    if r.has_focus() {
                        ui.painter().rect_stroke(
                            r.rect,
                            6,
                            Stroke::new(2.0_f32, TEAL),
                            egui::StrokeKind::Inside,
                        );
                    }
                    if r.clicked() {
                        *current = target;
                    }
                }
            });
        });
    before != *current
}
