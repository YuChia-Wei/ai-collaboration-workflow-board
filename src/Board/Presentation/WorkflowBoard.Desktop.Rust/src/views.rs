pub(crate) mod overview;
pub(crate) mod products;

use crate::platform;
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
pub(crate) fn panel(ui: &Ui) -> Frame {
    Frame::new()
        .inner_margin(20)
        .fill(Color32::WHITE)
        .corner_radius(10)
        .stroke(if platform::high_contrast(ui.ctx()) {
            ui.visuals().window_stroke
        } else {
            egui::Stroke::new(1_f32, Color32::from_rgb(224, 230, 236))
        })
}

pub fn show(ctx: &Context, state: &mut Window, worker: &Worker) -> bool {
    show_window(ctx, state, worker, 0)
}

pub(crate) fn announce(ui: &mut Ui, message: &str, error: bool) -> egui::accesskit::NodeId {
    use egui::accesskit::{Live, Role};
    let response = ui.colored_label(if error { RED } else { TEAL }, message);
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_role(if error { Role::Alert } else { Role::Status });
        node.set_label(message);
        node.set_live(if error { Live::Assertive } else { Live::Polite });
    });
    response.id.value().into()
}

fn feedback(ui: &mut Ui, state: &Window) {
    if let Some(message) = &state.error {
        announce(ui, message, true);
    }
    if !state.notice.is_empty() {
        announce(ui, &state.notice, false);
    }
}

pub(crate) fn handle_ime(ctx: &Context, composing: &mut bool) {
    ctx.input_mut(|input| {
        let mut guarded = *composing;
        for event in &input.events {
            match event {
                egui::Event::Ime(egui::ImeEvent::Preedit(value)) => {
                    *composing = !value.is_empty();
                    guarded |= *composing;
                }
                egui::Event::Ime(egui::ImeEvent::Commit(_)) => {
                    guarded = true;
                    *composing = false;
                }
                // Leaving an idle field can emit Disabled in the same
                // frame as Enter on the newly focused control.
                egui::Event::Ime(egui::ImeEvent::Disabled) => *composing = false,
                egui::Event::WindowFocused(false) => *composing = false,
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

pub(crate) fn contrast_shortcut(ctx: &Context, composing: bool) {
    if !composing && ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::H))
    {
        platform::set_contrast(ctx, !platform::high_contrast(ctx));
    }
}

pub(crate) fn show_window(
    ctx: &Context,
    state: &mut Window,
    worker: &Worker,
    peers: usize,
) -> bool {
    // egui's IdTypeMap is shared across viewports. Modal controls can have
    // identical IDs in two windows. Give each window its own widget storage,
    // releasing the whole map when the window closes.
    if state.widgets.is_none() {
        ctx.memory_mut(|m| m.stop_text_input());
    }
    let mut widgets = state.widgets.take().unwrap_or_default();
    let selected = state.selected;
    let editing = is_editing(state);
    ctx.data_mut(|d| std::mem::swap(d, &mut widgets));
    let open = render(ctx, state, worker, peers);
    ctx.data_mut(|d| std::mem::swap(d, &mut widgets));
    if selected != state.selected || (editing && !is_editing(state)) {
        // Undo history may contain the entire previous draft. It must not
        // carry over into an unrelated form reusing the same field ID.
        widgets.remove_by_type::<egui::text_edit::TextEditState>();
    }
    state.widgets = Some(widgets);
    open
}

fn is_editing(state: &Window) -> bool {
    state.sprints.is_some()
        || state.editor.is_some()
        || state.planning.editing()
        || state.product.editing()
}

fn render(ctx: &Context, state: &mut Window, worker: &Worker, peers: usize) -> bool {
    handle_ime(ctx, &mut state.composing);
    if state.close_approved {
        return false;
    }
    contrast_shortcut(ctx, state.composing);
    let close = ctx.input(|i| i.viewport().close_requested());
    let shortcut = ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::W));
    if (close || shortcut) && state.sprints.as_ref().is_some_and(|p| p.applying()) {
        if close {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose)
        }
    } else if close || shortcut {
        if peers > 0
            || state.busy()
            || is_editing(state)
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
        products::caption(ctx, state);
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
    if let Some(pane) = &mut state.sprints {
        if pane.show(ctx, true) {
            state.sprints = None;
            state.caption.clear();
            ctx.request_repaint();
        }
        return false;
    }
    state.poll(worker);
    let rect = ctx.content_rect();
    let compact = rect.width() < 900. || rect.height() < 600.;
    if !compact || state.recovery {
        state.picker = false;
    }
    let mut new_window =
        ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::N));
    let modal = state.recovery || is_editing(state);
    let enabled = !state.busy() && !modal;
    let writable = enabled && state.loaded && state.data.pending.is_empty();
    if enabled {
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F5)) {
            state.send(worker, Task::Refresh)
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F)) {
            state.picker = compact;
            state.focus_search = true
        }
        if writable && ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::N)) {
            state.picker = false;
            state.edit(None)
        }
        if writable
            && !state.picker
            && state.overview.is_none()
            && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F2))
            && let Some(p) = state.current().cloned()
        {
            state.edit(Some(p));
        }
        if state.picker && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            state.picker = false;
        }
    }
    egui::TopBottomPanel::top(egui::Id::new((ctx.viewport_id(), "tools")))
        .frame(
            Frame::new()
                .inner_margin(if compact { 6 } else { 14 })
                .fill(INK),
        )
        .show(ctx, |ui| {
            if compact {
                ui.spacing_mut().item_spacing = egui::vec2(6., 6.);
                ui.spacing_mut().button_padding = egui::vec2(8., 5.);
            }
            ui.horizontal_wrapped(|ui| {
                if compact {
                    let prompt = if state.picker {
                        "返回工作區"
                    } else {
                        "產品清單"
                    };
                    if ui
                        .add_enabled(writable, Button::new(prompt))
                        .on_hover_text("Ctrl / ⌘ + F 搜尋產品")
                        .clicked()
                    {
                        state.picker = !state.picker;
                        state.focus_search = state.picker;
                    }
                } else {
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
                }
                let actions = |ui: &mut Ui| {
                    new_window |= ui
                        .button("另開視窗")
                        .on_hover_text("Ctrl / ⌘ + Shift + N")
                        .clicked();
                    if ui
                        .add_enabled(enabled, Button::new("外部 Sprint"))
                        .on_hover_text("Azure DevOps · 查詢迭代及快速建立 Task")
                        .clicked()
                    {
                        match crate::sprints::Pane::open(None) {
                            Ok(pane) => {
                                state.sprints = Some(Box::new(pane));
                                ctx.send_viewport_cmd(egui::ViewportCommand::Title(
                                    "Workflow Board · 外部 Sprint".into(),
                                ));
                                ctx.request_repaint();
                            }
                            Err(e) => state.error = Some(e.to_string()),
                        }
                    }
                    if ui
                        .add_enabled(
                            enabled,
                            Button::new(if compact {
                                "重新整理"
                            } else {
                                "重新整理  F5"
                            }),
                        )
                        .on_hover_text("F5 重新整理目前的資料")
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
                        state.picker = false;
                        state.overview = None;
                        state.recovery = true;
                    }
                    let high = platform::high_contrast(ctx);
                    if ui
                        .button(if high { "標準對比" } else { "高對比" })
                        .on_hover_text("Ctrl / ⌘ + Shift + H 切換所有視窗的對比")
                        .clicked()
                    {
                        platform::set_contrast(ctx, !high);
                    }
                    if state.busy() {
                        ui.add(egui::Spinner::new().color(Color32::WHITE));
                    }
                };
                if compact {
                    ui.scope(actions);
                } else {
                    ui.with_layout(Layout::right_to_left(Align::Center), actions);
                }
            });
        });
    if !compact {
        egui::SidePanel::left(egui::Id::new((ctx.viewport_id(), "products")))
            .resizable(true)
            .width_range(235.0..=390.)
            .default_width(264.)
            .frame(Frame::new().fill(Color32::WHITE).inner_margin(18))
            .show(ctx, |ui| {
                ui.add_enabled_ui(writable, |ui| products::list(ui, state));
            });
    }
    egui::CentralPanel::default()
        .frame(
            Frame::new()
                .fill(ctx.style().visuals.panel_fill)
                .inner_margin(if compact { 10 } else { 20 }),
        )
        .show(ctx, |ui| {
            if compact {
                ui.spacing_mut().item_spacing = egui::vec2(6., 6.);
                ui.spacing_mut().button_padding = egui::vec2(8., 5.);
            }
            if state.picker {
                ui.add_enabled_ui(writable, |ui| products::list(ui, state));
                return;
            }
            let main = |ui: &mut Ui| {
                if !state.recovery && state.editor.is_none() {
                    feedback(ui, state);
                }
                if !state.loaded {
                    if state.busy() {
                        ui.label("正在讀取工作區…");
                    }
                    return;
                }
                if state.overview.is_some() && !state.recovery {
                    overview::show(ui, state, worker);
                    return;
                }
                if let Some(p) = state.current().cloned() {
                    products::summary(ui, state, &p, writable, compact);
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
                        let create = ui.add_enabled(writable, primary("建立產品"));
                        products::restore_focus(state, &create);
                        if create.clicked() {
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
            };
            if compact {
                ScrollArea::vertical()
                    .id_salt("narrow-workspace")
                    .auto_shrink([false, false])
                    .show(ui, main);
            } else {
                ui.scope(main);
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
    products::caption(ctx, state);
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
        ui.set_width(405f32.min(ctx.content_rect().width() - 40.));
        // The editor may grow after validation. Keep the actions outside its scroll region.
        ui.set_max_height(ctx.content_rect().height() - 48.);
        ScrollArea::vertical()
            .max_height((ctx.content_rect().height() - 100.).max(82.))
            .show(ui, |ui| {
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
                    const HINT: &str = "請輸入 1 至 160 個字元。可用 Ctrl / ⌘ + Enter 儲存。";
                    tag(ui, HINT);
                    if field.changed()
                        && editor.name_error.is_some()
                        && board_composition::product_registry::valid_name(&editor.name).is_some()
                    {
                        editor.name_error = None;
                    }
                    // An alert and a change of the focused field's description
                    // are separate speech events. Keep the instructions stable.
                    let alert = editor
                        .name_error
                        .as_deref()
                        .map(|error| announce(ui, error, true));
                    ctx.accesskit_node_builder(field.id, |node| {
                        node.set_required();
                        node.set_description(HINT);
                        if let Some(id) = alert {
                            node.set_invalid(egui::accesskit::Invalid::True);
                            node.set_error_message(id);
                        }
                    });
                    if let Some(error) = &state.error {
                        announce(ui, error, true);
                    }
                    if editor.conflict
                        && let Some(p) = latest
                    {
                        ui.label(format!("最新名稱「{}」 · 修訂 {}", p.name, p.revision));
                        reload = ui.button("採用此修訂，保留我的輸入").clicked();
                    }
                });
            });
        ui.horizontal(|ui| {
            submit = ui
                .add_enabled(!busy && !editor.conflict, primary("儲存"))
                .clicked();
            cancel = ui.add_enabled(!busy, Button::new("取消")).clicked();
        });
    });
    if busy {
        return;
    }
    // handle_ime has already removed keys belonging to the composition.
    if cancel || ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
        state.editor = None;
        state.focus_product = true;
        state.error = None;
        ctx.request_repaint();
    } else if reload {
        state.reload_editor();
    } else if !editor.conflict
        && (submit || ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Enter)))
    {
        let command = editor.command();
        if let Err(error) = command.validate() {
            editor.name_error = Some(error.to_string());
            editor.focus = true;
            ctx.request_repaint();
        } else {
            editor.name_error = None;
            state.send(worker, Task::Submit(command));
        }
    }
}

fn recovery(ctx: &Context, state: &mut Window, worker: &Worker) {
    egui::Modal::new("confirm".into()).show(ctx, |ui| {
        ui.set_width(450f32.min(ctx.content_rect().width() - 40.));
        ui.heading("核對操作");
        feedback(ui, state);
        ui.add_enabled_ui(!state.busy(), |ui| {
            let mut task = None;
            let mut go_to = None;
            if state.data.pending_count() == 0 {
                ui.label("目前沒有待確認的操作。");
            }
            ScrollArea::vertical()
                .max_height((ctx.content_rect().height() - 170.).clamp(86., 320.))
                .show(ui, |ui| {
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
                                if count > 0 && ui.button(format!("{label} · {count} 筆")).clicked()
                                {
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

/// The caller owns the page alongside its filter and resets it on new input.
/// Clamp after a refresh that shrinks or empties the result set.
pub(crate) fn page(
    ui: &mut Ui,
    label: &str,
    number: &mut usize,
    total: usize,
    size: usize,
) -> std::ops::Range<usize> {
    let pages = total.div_ceil(size);
    *number = (*number).min(pages.saturating_sub(1));
    if pages > 1 {
        if ui
            .add_enabled(*number > 0, Button::new(format!("{label}上一頁")))
            .clicked()
        {
            *number -= 1;
        }
        if ui
            .add_enabled(*number + 1 < pages, Button::new(format!("{label}下一頁")))
            .clicked()
        {
            *number += 1;
        }
        tag(ui, &format!("第 {} / {pages} 頁", *number + 1));
    }
    let start = *number * size;
    start..(start + size).min(total)
}

pub(crate) fn search(ui: &mut Ui, query: &mut String, label: &str, width: f32) -> bool {
    let input = ui.add(
        TextEdit::singleline(query)
            .hint_text(label)
            .desired_width(width),
    );
    // A placeholder disappears on input. Keep a stable, spoken search name.
    ui.ctx().accesskit_node_builder(input.id, |node| {
        node.set_role(egui::accesskit::Role::SearchInput);
        node.set_label(label);
    });
    input.changed()
}
