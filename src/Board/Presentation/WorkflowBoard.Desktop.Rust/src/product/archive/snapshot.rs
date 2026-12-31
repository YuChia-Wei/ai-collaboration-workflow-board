//! A sealed workspace never creates a normal editor, Sprint profile, import form
//! or participant session. The only optional write is an explicit Save As.
use super::*;
use crate::{
    platform, views,
    workspace::{Error, Workspace},
};

pub struct ReplicaDesktop {
    worker: Worker,
    owner: Read<(), Uuid>,
    copies: replicas::Copies,
    reader: Option<Reader>,
    composing: bool,
}

impl ReplicaDesktop {
    pub fn new(work: Workspace) -> Self {
        Self {
            worker: Worker::start(work),
            owner: Read::default(),
            copies: replicas::Copies::default(),
            reader: None,
            composing: false,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) {
        views::handle_ime(ctx, &mut self.composing);
        views::contrast_shortcut(ctx, self.composing);
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::W)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if self.reader.as_ref().is_some_and(Reader::can_close) && views::back_requested(ctx) {
            self.reader = None;
        }
        let mut refresh = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F5));
        egui::TopBottomPanel::top("replica-heading").show(ctx, |ui| {
            ui.add_space(6.);
            ui.horizontal_wrapped(|ui| {
                ui.heading("Framework 工作紀錄");
                ui.colored_label(TEAL, "唯讀副本");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    refresh |= ui
                        .button("重新讀取")
                        .on_hover_text("F5 · 僅重新讀取本機副本")
                        .clicked();
                    let high = platform::high_contrast(ctx);
                    if ui.selectable_label(high, "高對比").clicked() {
                        platform::set_contrast(ctx, !high);
                    }
                });
            });
            tag(
                ui,
                "正在查閱本機快照。原始工作由 Framework 管理，這裡不連線、不回寫。",
            );
            ui.add_space(4.);
        });
        if refresh {
            self.copies.refresh();
            self.owner = Read::default();
            if let Some(view) = &mut self.reader {
                view.refresh();
            }
        }
        egui::CentralPanel::default().show(ctx, |ui| {
            let Some(&product) = self.owner.get(ui, &self.worker, (), |ws| {
                let products = ws.products()?;
                match products.as_slice() {
                    [one] if ws.is_read_only() => Ok(one.id),
                    _ => Err(Error::Mismatch),
                }
            }) else {
                return;
            };
            if let Some(doc) = self.copies.snapshot(ui, &self.worker, product) {
                self.reader = Some(Reader::new(doc));
            }
        });
        if let Some(view) = &mut self.reader
            && view.show(ctx, &self.worker)
        {
            self.reader = None;
        }
    }
}
impl eframe::App for ReplicaDesktop {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        platform::render_root(ctx, frame, || self.show(ctx));
    }
}
