use crate::windows::{Task, Window, Worker};
use eframe::egui::{
    self, Align, Button, Color32, Context, Frame, Key, Layout, Modifiers, RichText, ScrollArea,
    TextEdit, Ui,
};
use std::time::Duration;

pub const INK: Color32 = Color32::from_rgb(27, 45, 65);
pub(crate) const TEAL: Color32 = Color32::from_rgb(0, 106, 98);
pub(crate) const MUTED: Color32 = Color32::from_rgb(78, 98, 117);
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
    show_window(ctx, state, worker, 0)
}

fn handle_ime(ctx: &Context, state: &mut Window) {
    ctx.input_mut(|input| {
        let mut guarded = state.composing;
        for event in &input.events {
            match event {
                egui::Event::Ime(ime) => {
                    guarded = true;
                    match ime {
                        egui::ImeEvent::Preedit(value) => state.composing = !value.is_empty(),
                        egui::ImeEvent::Commit(_) | egui::ImeEvent::Disabled => {
                            state.composing = false
                        }
                        egui::ImeEvent::Enabled => (),
                    }
                }
                egui::Event::WindowFocused(false) => state.composing = false,
                _ => (),
            }
        }
        // The key can follow the last Preedit event in a later frame, or share
        // the Commit frame. Only the input method may accept it in either case.
        if guarded {
            input.events.retain(|e| {
                !matches!(
                    e,
                    egui::Event::Key {
                        key: Key::Enter | Key::Escape,
                        ..
                    }
                )
            });
        }
    })
}

pub(crate) fn show_window(
    ctx: &Context,
    state: &mut Window,
    worker: &Worker,
    peers: usize,
) -> bool {
    handle_ime(ctx, state);
    if state.close_approved {
        return false;
    }
    let close = ctx.input(|i| i.viewport().close_requested());
    let shortcut = ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::W));
    if close || shortcut {
        if peers > 0
            || state.busy()
            || state.editor.is_some()
            || state.product.editing()
            || state.planning.editing()
            || !state.data.pending.is_empty()
            || !state.data.unfinished.is_empty()
            || state.confirming_close
        {
            if close {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose)
            }
            state.confirming_close = true
        } else {
            state.close_approved = true;
            if shortcut {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close)
            }
            return false;
        }
    }
    if state.confirming_close {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(72.);
                ui.heading(if peers > 0 {
                    "要關閉所有視窗嗎？"
                } else {
                    "要關閉這個視窗嗎？"
                });
                if peers > 0 {
                    ui.label(format!("關閉主視窗會一併關閉另外 {peers} 個視窗。"));
                }
                ui.label("未送出的草稿將捨棄。已送出的操作仍可能生效，重開後可核對回條。");
                if ui.add(primary("返回工作區繼續編輯")).clicked()
                    || ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
                {
                    state.confirming_close = false;
                    if let Some(editor) = &mut state.editor {
                        editor.focus = true
                    }
                    ctx.request_repaint()
                }
                if ui.button("捨棄草稿並關閉").clicked() {
                    state.close_approved = true;
                    state.confirming_close = false;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close)
                }
            })
        });
        return false;
    }
    state.poll(worker);
    let mut new_window =
        ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::N));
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
    egui::TopBottomPanel::top(egui::Id::new((ctx.viewport_id(), "tools")))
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
                    new_window |= ui
                        .button("另開視窗")
                        .on_hover_text("Ctrl / ⌘ + Shift + N")
                        .clicked();
                    if ui
                        .add_enabled(enabled, Button::new("重新整理  F5"))
                        .clicked()
                    {
                        state.send(worker, Task::Refresh)
                    }
                    if ui
                        .add_enabled(
                            enabled
                                || (!state.busy()
                                    && !state.recovery
                                    && (state.product.checking_work()
                                        || state.planning.checking_work())),
                            Button::new(format!("核對操作  {}", state.data.pending_count())),
                        )
                        .clicked()
                    {
                        state.send(worker, Task::Refresh);
                        state.recovery = true;
                    }
                    if state.busy() {
                        ui.add(egui::Spinner::new().color(Color32::WHITE));
                    }
                });
            });
        });
    egui::SidePanel::left(egui::Id::new((ctx.viewport_id(), "products")))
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
                .inner_margin(20),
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
                panel().inner_margin(14).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(&p.name).strong().size(23.));
                        if ui
                            .add_enabled(writable, Button::new("變更產品名稱"))
                            .clicked()
                        {
                            state.edit(Some(p.clone()));
                        }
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
                        if state.recovery {
                            return;
                        }
                        let mut pending = state
                            .data
                            .unfinished
                            .get(&p.id)
                            .copied()
                            .unwrap_or_default();
                        state.product.show(
                            ui,
                            p.id,
                            worker,
                            &mut state.planning,
                            pending.work > 0 && pending.planning == 0,
                        );
                        if let Some(n) = state.product.pending_count() {
                            pending.work = n
                        }
                        if let Some(n) = state.planning.pending_count(p.id) {
                            pending.planning = n
                        }
                        if pending.count() == 0 {
                            state.data.unfinished.remove(&p.id);
                        } else {
                            state.data.unfinished.insert(p.id, pending);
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
                    ui.add_space(14.);
                    if ui
                        .add_enabled(writable, Button::new("建立範例產品"))
                        .clicked()
                    {
                        let example = crate::windows::Editor {
                            name: "預約服務".into(),
                            ..Default::default()
                        }
                        .command();
                        state.send(worker, Task::Example(example))
                    }
                    tag(ui, "「預約服務」含 7 張可編輯的卡片與 1 期 Sprint。");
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
    let composing =
        state.composing || ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Ime(_))));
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
            let mut go_to = None;
            if state.data.pending_count() == 0 {
                ui.label("目前沒有待確認的操作。");
            }
            ScrollArea::vertical().max_height(320.).show(ui, |ui| {
                for p in &state.data.products {
                    let Some(bucket) = state.data.unfinished.get(&p.id) else {
                        continue;
                    };
                    ui.separator();
                    ui.strong(&p.name);
                    ui.monospace(p.id.to_string());
                    ui.add_enabled_ui(state.data.pending.is_empty(), |ui| {
                        for (count, planning, label) in [
                            (bucket.planning, true, "前往核對待辦"),
                            (bucket.work, false, "前往核對工作"),
                        ] {
                            if count > 0 && ui.button(format!("{label} · {count} 筆")).clicked() {
                                go_to = Some((p.id, planning))
                            }
                        }
                    });
                }
                if !state.data.pending.is_empty() {
                    tag(ui, "請先核對產品登錄，以確保後續操作的目標。");
                }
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
            if let Some((id, planning)) = go_to {
                state.selected = Some(id);
                state.product = crate::product::Pane::recover(id, planning);
                state.planning = crate::planning::Pane::default();
                state.recovery = false;
                state.search.clear();
                ctx.request_repaint();
            }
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
