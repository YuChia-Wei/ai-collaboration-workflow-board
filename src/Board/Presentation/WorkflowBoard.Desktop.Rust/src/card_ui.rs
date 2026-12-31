//! Card interaction belongs to the body behind the controls. A nested card owns
//! its own press. The floating preview is paint only, never a hit-test target.
use crate::{
    sprints::chrome,
    views::{INK, TEAL},
};
use eframe::egui::{
    self, Color32, Context, CursorIcon, FontId, Rect, Response, Sense, Stroke, StrokeKind, Ui, vec2,
};

pub(crate) fn body<R>(
    ui: &mut Ui,
    frame: egui::Frame,
    movable: bool,
    draw: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    // Register before drawing children. Upgrading a Frame response afterwards
    // would put a large invisible drag target on top of the Quick Task button.
    let sense = if movable {
        Sense::click_and_drag()
    } else {
        Sense::click()
    };
    let card = ui.scope_builder(
        egui::UiBuilder::new().sense(sense.difference(Sense::focusable_noninteractive())),
        |ui| {
            ui.style_mut().interaction.selectable_labels = false;
            frame
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    draw(ui)
                })
                .inner
        },
    );
    let r = &card.response;
    if r.enabled() && r.hovered() {
        ui.ctx().set_cursor_icon(if movable {
            CursorIcon::Grab
        } else {
            CursorIcon::PointingHand
        });
        ui.painter()
            .rect_stroke(r.rect, 8., Stroke::new(1_f32, TEAL), StrokeKind::Inside);
    }
    card
}

// The dots advertise the whole surface. They deliberately do not have
// their own interaction ID, so a press here goes to the body, too.
pub(crate) fn grip(ui: &mut Ui) {
    let (rect, r) = ui.allocate_exact_size(vec2(12., 22.), Sense::hover());
    let color = crate::views::MUTED;
    for y in [-5., 0., 5.] {
        for x in [-2.5, 2.5] {
            ui.painter()
                .circle_filled(rect.center() + vec2(x, y), 1.45, color);
        }
    }
    r.on_hover_text("拖曳整張卡片以移動");
}

pub(crate) fn task_badge(ui: &mut Ui, id: &str, clickable: bool) -> Response {
    let (ink, bg) = chrome::type_color("Task");
    let text = format!("#{id}  Task");
    let label = ui
        .painter()
        .layout_no_wrap(text.clone(), FontId::proportional(13.), ink);
    let sense = if clickable {
        Sense::click_and_drag()
    } else {
        Sense::hover()
    };
    let (rect, r) = ui.allocate_exact_size(vec2(label.size().x + 36., 28.), sense);
    r.widget_info(|| {
        egui::WidgetInfo::labeled(
            if clickable {
                egui::WidgetType::Button
            } else {
                egui::WidgetType::Label
            },
            r.enabled(),
            text.as_str(),
        )
    });
    let border = if r.has_focus() || (clickable && r.hovered()) {
        Stroke::new(2_f32, ink)
    } else {
        Stroke::new(1_f32, Color32::from_rgb(151, 211, 197))
    };
    ui.painter().rect(rect, 6., bg, border, StrokeKind::Inside);
    let center = rect.left_center() + vec2(15., 0.);
    let pen = Stroke::new(1.45_f32, ink);
    ui.painter().rect_stroke(
        Rect::from_center_size(center, vec2(14., 16.)),
        3.,
        pen,
        StrokeKind::Inside,
    );
    for y in [-3., 0., 3.] {
        ui.painter().line_segment(
            [
                center + vec2(-3.5, y),
                center + vec2(if y == 3. { 1.5 } else { 3.5 }, y),
            ],
            pen,
        );
    }
    ui.painter().galley(
        rect.left_center() + vec2(28., -label.size().y / 2.),
        label,
        ink,
    );
    r
}

pub(crate) fn preview(ctx: &Context, kind: &str, id: &str, title: &str) {
    let Some(pointer) = ctx.input(|i| i.pointer.hover_pos().filter(|_| i.pointer.primary_down()))
    else {
        return;
    };
    let view = ctx.content_rect().shrink(6.);
    if view.width() < 120. || view.height() < 72. {
        return;
    }
    let size = vec2(276_f32.min(view.width()), 68.);
    let adjacent = |p: f32, length: f32, min: f32, max: f32| {
        let right = p + 17.;
        let left = p - length - 17.;
        if right + length <= max {
            right
        } else if left >= min {
            left
        } else {
            (max - length).max(min)
        }
    };
    let at = egui::pos2(
        adjacent(pointer.x, size.x, view.left(), view.right()),
        adjacent(pointer.y, size.y, view.top(), view.bottom()),
    );
    let rect = Rect::from_min_size(at, size);
    let paint = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Tooltip,
        egui::Id::new(("card-preview", ctx.viewport_id())),
    ));
    let (accent, _) = chrome::type_color(kind);
    paint.rect_filled(
        rect.translate(vec2(2., 4.)),
        10.,
        Color32::from_black_alpha(45),
    );
    paint.rect(
        rect,
        9.,
        Color32::WHITE,
        Stroke::new(2_f32, accent),
        StrokeKind::Inside,
    );
    paint.rect_filled(
        Rect::from_min_size(at + vec2(7., 9.), vec2(4., 50.)),
        2.,
        accent,
    );
    let text = at + vec2(20., 10.);
    paint.text(
        text,
        egui::Align2::LEFT_TOP,
        format!("移動 · {kind} #{id}"),
        FontId::proportional(14.),
        accent,
    );
    let mut job = egui::text::LayoutJob::simple_singleline(
        title
            .chars()
            .take(128)
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect(),
        FontId::proportional(16.),
        INK,
    );
    job.wrap.max_width = size.x - 32.;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = paint.layout_job(job);
    paint.galley(text + vec2(0., 24.), galley, INK);
    ctx.set_cursor_icon(CursorIcon::Grabbing);
}
