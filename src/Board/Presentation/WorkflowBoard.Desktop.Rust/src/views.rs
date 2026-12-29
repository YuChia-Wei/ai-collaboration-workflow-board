use crate::windows::{Task, Window, Worker};
use eframe::egui::{
    self, Align, Button, Color32, Context, Frame, Key, Layout, Modifiers, RichText, ScrollArea,
    TextEdit, Ui,
};
use std::time::Duration;

pub const INK: Color32 = Color32::from_rgb(27, 45, 65);
pub(crate) const TEAL: Color32 = Color32::from_rgb(0, 106, 98);
const MUTED: Color32 = Color32::from_rgb(78, 98, 117);
pub(crate) const RED: Color32 = Color32::from_rgb(164, 43, 34);

pub(crate) fn primary(text: &str) -> Button<'static> {
    Button::new(
        RichText::new(text.to_owned())
            .color(Color32::WHITE)
            .strong(),
    )
    .fill(TEAL)
}
pub(crate) fn tag(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).color(MUTED).size(13.));
}
pub(crate) fn panel() -> Frame {
    Frame::new()
        .inner_margin(20)
        .fill(Color32::WHITE)
        .corner_radius(10)
        .stroke(egui::Stroke::new(1_f32, Color32::from_rgb(224, 230, 236)))
}

pub fn show(ctx: &Context, state: &mut Window, worker: &Worker) -> bool {
    state.poll(worker);
    let mut new_window = false;
    let modal = state.editor.is_some()
        || state.recovery
        || state.planning.editing()
        || state.product.editing();
    let enabled = !state.busy() && !modal;
    let writable = enabled && state.loaded && state.data.pending.is_empty();
    if enabled {
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F5)) {
            state.send(worker, Task::Refresh)
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F)) {
            state.focus_search = true
        }
        if writable && ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::N)) {
            state.edit(None)
        }
    }
    egui::TopBottomPanel::top("tools")
        .frame(Frame::new().inner_margin(14).fill(INK))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.add_space(4.);
                ui.label(
                    RichText::new("▦")
                        .size(23.)
                        .color(Color32::from_rgb(106, 220, 196)),
                );
                ui.label(
                    RichText::new("Workflow Board")
                        .size(20.)
                        .color(Color32::WHITE)
                        .strong(),
                );
                ui.separator();
                ui.label(RichText::new("本機工作區").color(Color32::LIGHT_GRAY));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    new_window = ui.button("另開視窗").clicked();
                    if ui
                        .add_enabled(enabled, Button::new("重新整理  F5"))
                        .clicked()
                    {
                        state.send(worker, Task::Refresh)
                    }
                    if ui
                        .add_enabled(
                            enabled,
                            Button::new(format!("核對操作  {}", state.data.pending.len())),
                        )
                        .clicked()
                    {
                        state.send(worker, Task::Refresh);
                        state.recovery = true;
                    }
                    if state.busy() {
                        ui.spinner();
                    }
                });
            });
        });
    egui::SidePanel::left("products")
        .resizable(true)
        .width_range(235.0..=390.)
        .default_width(264.)
        .frame(Frame::new().fill(Color32::WHITE).inner_margin(18))
        .show(ctx, |ui| {
            ui.add_enabled_ui(writable, |ui| {
                ui.horizontal(|ui| {
                    ui.heading("產品");
                    tag(ui, &format!("{} 個", state.data.products.len()));
                });
                let search = ui.add(
                    TextEdit::singleline(&mut state.search)
                        .hint_text("搜尋名稱或識別碼")
                        .desired_width(f32::INFINITY),
                );
                if state.focus_search {
                    search.request_focus();
                    state.focus_search = false
                }
                if ui
                    .add_sized([ui.available_width(), 36.], primary("＋  建立產品"))
                    .clicked()
                {
                    state.edit(None)
                }
                ui.separator();
                let filter = state.search.trim().to_lowercase();
                ScrollArea::vertical().show(ui, |ui| {
                    for p in &state.data.products {
                        let id = p.id.to_string();
                        if !p.name.to_lowercase().contains(&filter) && !id.contains(&filter) {
                            continue;
                        }
                        let badge = if state.data.unfinished.contains_key(&p.id) {
                            " · 待核對"
                        } else {
                            ""
                        };
                        let short: String = p.name.chars().take(18).collect();
                        let title = format!("{}\n{}…{}{}", short, &id[..8], &id[32..], badge);
                        if ui
                            .add_sized(
                                [ui.available_width(), 52.],
                                Button::selectable(state.selected == Some(p.id), title).wrap(),
                            )
                            .on_hover_text(format!("{}\n{id}", p.name))
                            .clicked()
                        {
                            state.selected = Some(p.id);
                            state.notice.clear();
                            state.error = None;
                        }
                    }
                });
            });
        });
    egui::CentralPanel::default()
        .frame(
            Frame::new()
                .fill(Color32::from_rgb(244, 247, 249))
                .inner_margin(26),
        )
        .show(ctx, |ui| {
            if let Some(error) = &state.error {
                ui.colored_label(RED, error);
            }
            if !state.notice.is_empty() {
                ui.colored_label(TEAL, &state.notice);
            }
            if !state.loaded {
                if state.busy() {
                    ui.label("正在讀取工作區…");
                }
                return;
            }
            if let Some(p) = state.current().cloned() {
                ui.add_space(6.);
                panel().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(&p.name).strong().size(23.));
                        if ui
                            .add_enabled(writable, Button::new("變更產品名稱"))
                            .clicked()
                        {
                            state.edit(Some(p.clone()));
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        tag(ui, &format!("登錄修訂  {}", p.revision));
                        ui.separator();
                        ui.monospace(p.id.to_string());
                        if ui.small_button("複製").clicked() {
                            ctx.copy_text(p.id.to_string())
                        }
                    });
                });
                ui.add_enabled_ui(
                    !state.busy() && !state.recovery && state.editor.is_none(),
                    |ui| {
                        state.product.show(
                            ui,
                            p.id,
                            worker,
                            &mut state.planning,
                            state.data.unfinished.contains_key(&p.id),
                        );
                        if let Some(n) = state.product.pending_count() {
                            if n == 0 {
                                state.data.unfinished.remove(&p.id);
                            } else {
                                state.data.unfinished.insert(p.id, n);
                            }
                        }
                    },
                );
            } else {
                ui.vertical_centered(|ui| {
                    ui.add_space(88.);
                    ui.label(RichText::new("建立第一個產品").size(27.).strong());
                    ui.label("先取個名稱。即使同名，每個產品也有獨立的識別碼。");
                    if ui.add_enabled(writable, primary("建立產品")).clicked() {
                        state.edit(None)
                    }
                    tag(ui, "資料只保存在這台電腦。");
                });
            }
        });
    if state.recovery {
        recovery(ctx, state, worker);
    } else if state.editor.is_some() {
        editor(ctx, state, worker);
    }
    if state.busy() {
        ctx.request_repaint_after(Duration::from_millis(16))
    }
    new_window
}

fn editor(ctx: &Context, state: &mut Window, worker: &Worker) {
    let busy = state.busy();
    let latest = state.current().cloned();
    let editor = state.editor.as_mut().unwrap();
    let mut submit = false;
    let mut cancel = false;
    let mut reload = false;
    egui::Modal::new("edit-product".into()).show(ctx, |ui| {
        ui.set_width(405.);
        ui.add_enabled_ui(!busy, |ui| {
            ui.heading(if editor.target.is_some() {
                "變更產品名稱"
            } else {
                "建立產品"
            });
            if let Some(p) = &editor.target {
                tag(ui, &format!("{} · 修訂 {}", p.name, p.revision));
                ui.monospace(p.id.to_string());
            }
            let label = ui.label("產品名稱");
            let field = ui
                .add(TextEdit::singleline(&mut editor.name).desired_width(f32::INFINITY))
                .labelled_by(label.id);
            if editor.focus {
                field.request_focus();
                editor.focus = false
            }
            tag(ui, "最多 160 個字元。可用 Ctrl / ⌘ + Enter 儲存。");
            if let Some(error) = &state.error {
                ui.colored_label(RED, error);
            }
            if editor.conflict
                && let Some(p) = latest
            {
                ui.label(format!("最新名稱「{}」 · 修訂 {}", p.name, p.revision));
                reload = ui.button("採用此修訂，保留我的輸入").clicked();
            }
            ui.horizontal(|ui| {
                submit = ui.add_enabled(!editor.conflict, primary("儲存")).clicked();
                cancel = ui.button("取消").clicked();
            });
        });
    });
    if busy {
        return;
    }
    let composing = ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Ime(_))));
    if cancel || (!composing && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))) {
        state.editor = None;
        state.error = None;
    } else if reload {
        state.reload_editor();
    } else if !editor.conflict
        && (submit
            || (!composing && ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Enter))))
    {
        let command = editor.command();
        state.send(worker, Task::Submit(command));
    }
}

fn recovery(ctx: &Context, state: &mut Window, worker: &Worker) {
    egui::Modal::new("confirm".into()).show(ctx, |ui| {
        ui.set_width(450.);
        ui.heading("核對操作");
        if let Some(error) = &state.error {
            ui.colored_label(RED, error);
        }
        ui.label(&state.notice);
        ui.add_enabled_ui(!state.busy(), |ui| {
            let mut task = None;
            if state.data.pending.is_empty() {
                ui.label("目前沒有待確認的操作。");
            }
            ScrollArea::vertical().max_height(320.).show(ui, |ui| {
                for change in &state.data.pending {
                    ui.separator();
                    ui.label(format!(
                        "{} · 預期修訂 {}",
                        change.request.name, change.request.expected_revision
                    ));
                    ui.monospace(change.product_id.to_string());
                    tag(ui, &format!("操作 {}", change.request.operation_id));
                    if state.retry.as_ref() == Some(change) {
                        if ui.add(primary("重送原請求")).clicked() {
                            task = Some(Task::Retry(change.clone()))
                        }
                    } else if ui.add(primary("查詢原回條")).clicked() {
                        task = Some(Task::Check(change.clone()))
                    }
                }
            });
            if let Some(task) = task {
                state.send(worker, task)
            }
            if ui
                .add_enabled(state.data.pending.is_empty(), Button::new("返回工作區"))
                .clicked()
            {
                state.recovery = false;
            }
        });
    });
}
