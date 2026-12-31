use super::{INK, Window, primary, tag};
use board_composition::product_registry::Product;
use eframe::egui::{self, Button, Key, Modifiers, RichText, ScrollArea, TextEdit, Ui};

pub(super) fn short(id: &str) -> String {
    format!("{}…{}", &id[..8], &id[32..])
}

pub(super) fn list(ui: &mut Ui, state: &mut Window) {
    ui.horizontal(|ui| {
        ui.heading("產品");
        tag(ui, &format!("{} 個", state.data.products.len()));
    });
    let search_id = ui.make_persistent_id("product-search");
    let first = ui.is_enabled()
        && ui.memory(|m| m.has_focus(search_id))
        && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowDown));
    let search = ui.add(
        TextEdit::singleline(&mut state.search)
            .id(search_id)
            .hint_text("搜尋名稱或識別碼")
            .desired_width(f32::INFINITY),
    );
    ui.ctx().accesskit_node_builder(search.id, |node| {
        node.set_label("搜尋產品名稱或識別碼");
        node.set_description(
            "按向下鍵移至第一筆，再按 Enter 選取。可用 Home、End 或 Page Up、Page Down 移動。",
        );
    });
    if state.focus_search && ui.is_enabled() {
        search.request_focus();
        state.focus_search = false;
    }
    if ui
        .add_sized([ui.available_width(), 36.], primary("＋  建立產品"))
        .clicked()
    {
        state.picker = false;
        state.edit(None)
    }
    if !state.data.products.is_empty()
        && ui
            .add_sized(
                [ui.available_width(), 32.],
                Button::selectable(state.overview.is_some(), "工作總覽"),
            )
            .clicked()
    {
        state.picker = false;
        state.overview = Some(Default::default());
    }
    ui.separator();
    let positions = &mut state.directory;
    let filter = state.search.trim();
    let changed = positions.update(&state.data.products, filter);
    let total = positions.indices.len();
    if total == 0 {
        if !filter.is_empty() {
            tag(ui, "沒有相符的產品。");
        }
        return;
    }
    let font = egui::TextStyle::Button.resolve(ui.style());
    let row_height = (2. * ui.fonts_mut(|fonts| fonts.row_height(&font))
        + 2. * ui.spacing().button_padding.y)
        .ceil()
        .max(52.);
    let step = row_height + ui.spacing().item_spacing.y;
    let per_page = (ui.available_height() / step).floor().max(1.) as usize;
    let (next, jump) = positions.navigate(ui, &search, per_page, first);
    let mut area = ScrollArea::vertical().id_salt("directory").animated(false);
    if jump || changed {
        let row = next.unwrap_or_default();
        let offset = step * row.saturating_sub(per_page / 2) as f32;
        area =
            area.vertical_scroll_offset(offset.min(step * total.saturating_sub(per_page) as f32));
    }
    // One extra screen allows the next keyboard move to target a real node.
    area.show_viewport(ui, |ui, viewport| {
        let spacing = ui.spacing().item_spacing.y;
        ui.set_height((step * total as f32 - spacing).max(0.));
        let start = ((viewport.min.y / step).floor() as usize)
            .saturating_sub(per_page)
            .min(total);
        let end = ((viewport.max.y / step).ceil() as usize + per_page).min(total);
        ui.skip_ahead_auto_ids(start);
        ui.add_space(start as f32 * step);
        for i in start..end {
            let p = &state.data.products[positions.indices[i]];
            let selected = state.overview.is_none() && state.selected == Some(p.id);
            let pending = state.data.unfinished.contains_key(&p.id);
            let button = product_button(ui, p, selected, pending, &font, row_height);
            ui.ctx().accesskit_node_builder(button.id, |node| {
                node.set_position_in_set(i + 1);
                node.set_size_of_set(total);
            });
            if next == Some(i) {
                button.request_focus();
                button.scroll_to_me(None);
            }
            if button.has_focus() && button.enabled() {
                positions.focused = Some((i, button.id));
                ui.memory_mut(|m| {
                    m.set_focus_lock_filter(
                        button.id,
                        egui::EventFilter {
                            vertical_arrows: true,
                            ..Default::default()
                        },
                    )
                });
            }
            if button.clicked() {
                state.selected = Some(p.id);
                state.overview = None;
                state.focus_product = state.picker || button.has_focus();
                state.picker = false;
                state.notice.clear();
                state.error = None;
            }
        }
    });
}

#[derive(Default)]
pub(crate) struct Directory {
    filter: Option<String>,
    indices: Vec<usize>,
    focused: Option<(usize, egui::Id)>,
}

impl Directory {
    fn update(&mut self, products: &[Product], filter: &str) -> bool {
        let changed = self.filter.as_deref() != Some(filter);
        if changed {
            self.filter = Some(filter.to_string());
            self.focused = None;
            let query = board_wire::OrdinalQuery::new(filter);
            self.indices.clear();
            for (i, p) in products.iter().enumerate() {
                if query.matches(&p.name) || query.matches(&p.id.to_string()) {
                    self.indices.push(i);
                }
            }
        }

        changed
    }

    fn navigate(
        &mut self,
        ui: &Ui,
        search: &egui::Response,
        per_page: usize,
        first: bool,
    ) -> (Option<usize>, bool) {
        let total = self.indices.len();
        let mut next = first.then_some(0);
        let mut jump = first;
        if let Some((i, id)) = self.focused.take()
            && ui.is_enabled()
            && ui.memory(|m| m.has_focus(id))
        {
            let key = |key| ui.input_mut(|i| i.consume_key(Modifiers::NONE, key));
            if key(Key::ArrowDown) {
                next = Some((i + 1).min(total - 1));
            } else if key(Key::ArrowUp) {
                if i == 0 {
                    search.request_focus();
                } else {
                    next = Some(i - 1);
                }
            } else if key(Key::End) {
                next = Some(total - 1);
                jump = true;
            } else if key(Key::Home) {
                next = Some(0);
                jump = true;
            } else if key(Key::PageDown) {
                next = Some((i + per_page).min(total - 1));
                jump = true;
            } else if key(Key::PageUp) {
                next = Some(i.saturating_sub(per_page));
                jump = true;
            }
        }

        (next, jump)
    }
}

fn product_button(
    ui: &mut Ui,
    p: &Product,
    selected: bool,
    pending: bool,
    font: &egui::FontId,
    row_height: f32,
) -> egui::Response {
    let id = p.id.to_string();
    let badge = if pending { " · 待核對" } else { "" };
    let width = ui.available_width() - 2. * ui.spacing().button_padding.x;
    let title = format!(
        "{}\n{}{badge}",
        name_line(ui, font, width, &p.name),
        short(&id)
    );
    let button = ui
        .push_id(p.id, |ui| {
            ui.add_sized(
                [ui.available_width(), row_height],
                Button::selectable(selected, title).wrap_mode(egui::TextWrapMode::Extend),
            )
            .on_hover_text(format!("{}\n{id}", p.name))
        })
        .inner;
    ui.ctx().accesskit_node_builder(button.id, |node| {
        node.set_description(format!("{}　{id}　登錄修訂 {}{badge}", p.name, p.revision));
        node.set_selected(selected);
    });

    button
}

fn name_line(ui: &Ui, font: &egui::FontId, width: f32, name: &str) -> String {
    ui.fonts_mut(|fonts| {
        let mut remaining = width - fonts.glyph_width(font, '…');
        let mut shown = String::new();
        for c in name.chars() {
            let c = if c.is_control() { ' ' } else { c };
            remaining -= fonts.glyph_width(font, c);
            if remaining < 0. {
                shown.push('…');
                break;
            }
            shown.push(c);
        }
        shown
    })
}

// Restore focus only after the modal is gone and the saved operation is
// acknowledged. The compact picker removes its own controls from the tree.
pub(super) fn restore_focus(state: &mut Window, button: &egui::Response) {
    if state.focus_product && button.enabled() {
        button.request_focus();
        button.scroll_to_me(None);
        state.focus_product = false;
    }
}

pub(super) fn summary(ui: &mut Ui, state: &mut Window, p: &Product, writable: bool, compact: bool) {
    let id = p.id.to_string();
    let frame = super::panel(ui).inner_margin(if compact { 6 } else { 14 });
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            let text =
                RichText::new(&p.name)
                    .color(INK)
                    .strong()
                    .size(if compact { 19. } else { 23. });
            ui.add(egui::Label::new(text).truncate())
                .on_hover_text(&p.name);
            let rename = ui
                .add_enabled(writable, Button::new("變更產品名稱"))
                .on_hover_text("F2");
            restore_focus(state, &rename);
            if rename.clicked() {
                state.edit(Some(p.clone()));
            }
            tag(ui, &format!("登錄修訂  {}", p.revision));
            if !compact {
                ui.separator();
            }
            let shown = if compact { short(&id) } else { id.clone() };
            let key = ui.monospace(shown).on_hover_text(&id);
            ui.ctx().accesskit_node_builder(key.id, |node| {
                node.set_description(format!("產品識別碼 {id}"))
            });
            if ui
                .small_button("複製")
                .on_hover_text("複製完整產品識別碼")
                .clicked()
            {
                ui.ctx().copy_text(id);
            }
        });
    });
}

// Native window switchers and assistive technology should describe the same
// task. Only show the saved name. Never copy the draft into the OS title.
pub(super) fn caption(ctx: &egui::Context, state: &mut Window) {
    let title = if state.confirming_close {
        "確認關閉 · Workflow Board".into()
    } else if cfg!(target_os = "macos") && state.sprint_visible {
        "Workflow Board · Sprint 看板".into()
    } else if state.recovery {
        "核對操作 · Workflow Board".into()
    } else if let Some(editor) = &state.editor {
        let action = if let Some(product) = &editor.target {
            format!("變更產品名稱 · {}", short(&product.id.to_string()))
        } else {
            "建立產品".into()
        };
        let check = if state.error.is_some() || editor.name_error.is_some() {
            "請核對 · "
        } else {
            ""
        };
        format!("{check}{action} · Workflow Board")
    } else if state.picker {
        "產品清單 · Workflow Board".into()
    } else if state.overview.is_some() {
        "工作總覽 · Workflow Board".into()
    } else if let Some(product) = state.current() {
        let name = product
            .name
            .chars()
            .filter(|c| !c.is_control())
            .take(32)
            .collect::<String>();
        format!(
            "{} · {} · Workflow Board",
            name,
            short(&product.id.to_string())
        )
    } else {
        "Workflow Board · 本機工作區".into()
    };
    #[cfg(target_os = "macos")]
    let title = match state.secondary_number {
        0 => title,
        n => format!("副視窗 {n} · {title}"),
    };
    if state.caption != title {
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
        state.caption = title;
    }
    ctx.accesskit_node_builder(egui::accesskit_root_id(), |node| {
        node.set_label(state.caption.as_str())
    });
}

#[cfg(all(test, target_os = "macos"))]
#[test]
fn mac_window_names_distinguish_identical_views_including_sprint_and_close() {
    let ctx = egui::Context::default();
    let mut root = Window::default();
    let mut peer = Window::default();
    peer.secondary_number = 2;
    for (sprint, closing, expected) in [
        (false, false, "Workflow Board · 本機工作區"),
        (true, false, "Workflow Board · Sprint 看板"),
        (true, true, "確認關閉 · Workflow Board"),
    ] {
        for window in [&mut root, &mut peer] {
            window.sprint_visible = sprint;
            window.confirming_close = closing;
            let out = ctx.run(Default::default(), |ctx| caption(ctx, window));
            assert!(
                out.viewport_output[&egui::ViewportId::ROOT]
                    .commands
                    .contains(&egui::ViewportCommand::Title(window.caption.clone()))
            );
        }
        assert_eq!(root.caption, expected);
        assert_eq!(peer.caption, format!("副視窗 2 · {expected}"));
    }
}
