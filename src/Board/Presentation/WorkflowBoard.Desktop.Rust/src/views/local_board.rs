//! The current product is a Sprint source with its own view state. All reads,
//! edits, conflicts and receipts still go through the workspace planning pane.
use super::{INK, back_requested, chrome, primary};
use crate::{
    sprints::Navigation,
    windows::{Window, Worker},
};
use eframe::egui::{self, Color32, Context, Key, Modifiers, RichText};

pub(super) fn show(ctx: &Context, state: &mut Window, worker: &Worker) -> Navigation {
    let mut next = Navigation::Stay;
    let enabled = !state.planning.editing() && !state.busy();
    let wide = ctx.content_rect().width() >= 900. && ctx.content_rect().height() >= 595.;
    if enabled && back_requested(ctx) {
        return Navigation::Back;
    }
    if wide
        && chrome::rail(ctx, true, enabled, |ui| {
            if chrome::source_heading(ui, true, enabled) {
                next = Navigation::Azure;
            }
            ui.add_space(6.);
            ui.label(
                RichText::new("使用 AI 工作區選取的產品")
                    .size(13.)
                    .color(Color32::WHITE),
            );
        })
    {
        return Navigation::Workspace;
    }
    egui::TopBottomPanel::top(egui::Id::new((ctx.viewport_id(), "product-sprint-actions")))
        .frame(
            egui::Frame::new()
                .fill(Color32::WHITE)
                .inner_margin(egui::Margin::symmetric(18, 12)),
        )
        .show(ctx, |ui| {
            chrome::tune(ui);
            ui.horizontal_wrapped(|ui| {
                if !wide {
                    if ui
                        .add_enabled(enabled, egui::Button::new("AI 工作區"))
                        .clicked()
                    {
                        next = Navigation::Workspace;
                    }
                    if chrome::source_picker(ui, true, enabled) {
                        next = Navigation::Azure;
                    }
                }
                ui.label(RichText::new("Sprint 看板").size(22.).strong().color(INK));
                if let Some(product) = state.current() {
                    chrome::pill(ui, &product.name, INK, chrome::SURFACE);
                    if enabled && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F5))
                        || ui
                            .add_enabled(enabled, egui::Button::new("重新整理  F5"))
                            .clicked()
                    {
                        state.planning.refresh = true;
                    }
                }
            });
        });
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(chrome::SURFACE).inner_margin(16))
        .show(ctx, |ui| {
            chrome::tune(ui);
            if let Some(id) = state.current().map(|p| p.id) {
                ui.push_id(("product-sprint", id), |ui| {
                    state.planning.show_sprint(ui, id, worker);
                });
            } else {
                ui.heading("還沒有選取本機產品");
                ui.label("在 AI 工作區選擇產品，或建立範例產品來試用 Sprint 看板。");
                if ui.add(primary("前往 AI 工作區")).clicked() {
                    next = Navigation::Workspace;
                }
            }
        });
    if state.planning.editing() {
        Navigation::Stay
    } else {
        next
    }
}
