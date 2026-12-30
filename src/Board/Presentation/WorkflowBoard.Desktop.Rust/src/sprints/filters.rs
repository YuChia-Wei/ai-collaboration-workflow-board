use eframe::egui::{self, Ui};
pub(super) use sprint_sources::{WorkItemFilter as Filters, identity};

pub(super) const HEIGHT: f32 = 444.;

// Only instantiate controls for visible choices, even with thousands of project/area names.
pub(super) fn options(ui: &mut Ui, count: usize, mut row: impl FnMut(&mut Ui, usize)) {
    ui.spacing_mut().item_spacing.y = 3.;
    let height =
        ui.spacing().interact_size.y.max(
            ui.text_style_height(&egui::TextStyle::Button) + 2. * ui.spacing().button_padding.y,
        );
    egui::ScrollArea::vertical()
        .max_height(HEIGHT - 10.)
        .auto_shrink([false, true])
        .show_rows(ui, height, count, |ui, range| {
            for i in range {
                ui.push_id(i, |ui| row(ui, i));
            }
        });
}

pub(super) fn search(ui: &mut Ui, filters: &mut Filters, width: f32) -> bool {
    let label = ui.label(
        egui::RichText::new("搜尋")
            .size(13.)
            .strong()
            .color(crate::views::MUTED),
    );
    let r = ui
        .add_sized(
            [width, 34.],
            egui::TextEdit::singleline(&mut filters.query)
                .char_limit(4096)
                .hint_text("標題、單號、標籤…")
                .margin(egui::Margin::symmetric(9, 6)),
        )
        .labelled_by(label.id)
        .on_hover_text("搜尋編號、標題、狀態、標籤或指派人  Ctrl+F");
    if ui.is_enabled() && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::F)) {
        r.request_focus();
    }
    r.changed()
}

pub(super) fn controls(filters: &mut Filters, ui: &mut Ui) -> bool {
    let mut changed = false;
    let available = ui.available_width();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(10., 4.);
        let kind_width = if available >= 870. { 144. } else { 124. };
        let remaining = (available - kind_width - 138.).max(405.);
        let width = (remaining * 0.33).floor();
        ui.vertical(|ui| {
            let search_width = remaining - 2. * width;
            ui.set_width(search_width);
            changed |= search(ui, filters, search_width);
        });
        changed |= editable(ui, "Area", &mut filters.area, &filters.areas, width);
        changed |= editable(ui, "指派人", &mut filters.assignee, &filters.people, width);
        ui.vertical(|ui| {
            ui.set_width(kind_width);
            let label = ui.label(
                egui::RichText::new("類型")
                    .size(13.)
                    .strong()
                    .color(crate::views::MUTED),
            );
            egui::ComboBox::from_id_salt("sprint-kind")
                .width(kind_width)
                .height(HEIGHT)
                .truncate()
                .selected_text(if filters.kind.is_empty() {
                    "全部類型"
                } else {
                    &filters.kind
                })
                .show_ui(ui, |ui| {
                    changed |= ui
                        .selectable_value(&mut filters.kind, String::new(), "全部類型")
                        .changed();
                    for value in &filters.kinds {
                        if ui.selectable_label(&filters.kind == value, value).clicked() {
                            filters.kind.clone_from(value);
                            changed = true;
                        }
                    }
                })
                .response
                .labelled_by(label.id);
        });
        ui.vertical(|ui| {
            ui.set_width(90.);
            ui.add_space(ui.text_style_height(&egui::TextStyle::Small) + 5.);
            if ui
                .add_enabled(
                    filters.active(),
                    egui::Button::new("清除篩選").min_size(egui::vec2(88., 33.)),
                )
                .clicked()
            {
                filters.clear();
                changed = true;
            }
        });
    });
    changed
}

fn editable(ui: &mut Ui, label: &str, text: &mut String, values: &[String], width: f32) -> bool {
    let mut changed = false;
    ui.vertical(|ui| {
        ui.set_width(width);
        let caption = ui.label(
            egui::RichText::new(label)
                .size(13.)
                .strong()
                .color(crate::views::MUTED),
        );
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.;
            let hint = if label == "Area" {
                "全部區域"
            } else {
                "全部指派人"
            };
            changed = ui
                .add_sized(
                    [width - 36., 34.],
                    egui::TextEdit::singleline(text)
                        .hint_text(hint)
                        .margin(egui::Margin::symmetric(8, 6))
                        .char_limit(4096),
                )
                .labelled_by(caption.id)
                .on_hover_text(if label == "Area" {
                    "輸入部分路徑，選取完整區域時包含子區域。"
                } else {
                    "輸入姓名、帳號、電子郵件或未指派。"
                })
                .changed();
            let picker = egui::ComboBox::from_id_salt(("sprint-filter", label))
                .width(32.)
                .height(HEIGHT)
                .selected_text("")
                .show_ui(ui, |ui| {
                    ui.set_min_width(width.max(245.));
                    options(ui, values.len() + 1, |ui, i| {
                        let value = if i == 0 { "" } else { &values[i - 1] };
                        if ui
                            .selectable_label(text == value, if i == 0 { "全部" } else { value })
                            .clicked()
                        {
                            *text = value.to_owned();
                            changed = true;
                        }
                    });
                })
                .response
                .on_hover_text(format!("選擇{label}"));
            ui.ctx()
                .accesskit_node_builder(picker.id, |node| node.set_label(format!("選擇{label}")));
        });
    });
    changed
}
