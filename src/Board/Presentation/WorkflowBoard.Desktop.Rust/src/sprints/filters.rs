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

#[derive(Default)]
pub(super) struct Picker {
    open: &'static str,
    query: String,
    matches: Vec<usize>,
}

pub(super) fn controls(filters: &mut Filters, picker: &mut Picker, ui: &mut Ui) -> bool {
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
        changed |= select(ui, picker, "Area", &mut filters.area, &filters.areas, width);
        changed |= select(
            ui,
            picker,
            "指派人",
            &mut filters.assignee,
            &filters.people,
            width,
        );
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

fn select(
    ui: &mut Ui,
    picker: &mut Picker,
    label: &'static str,
    text: &mut String,
    values: &[String],
    width: f32,
) -> bool {
    let mut changed = false;
    ui.vertical(|ui| {
        ui.set_width(width);
        let caption = ui.label(
            egui::RichText::new(label)
                .size(13.)
                .strong()
                .color(crate::views::MUTED),
        );
        let empty = if label == "Area" {
            "全部區域"
        } else {
            "全部指派人"
        };
        let response = egui::ComboBox::from_id_salt(("sprint-filter", label))
            .width(width)
            .height(HEIGHT)
            .truncate()
            .selected_text(if text.is_empty() {
                empty
            } else {
                text.as_str()
            })
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show_ui(ui, |ui| {
                ui.set_min_width(width.max(270.));
                if picker.open != label {
                    *picker = Picker {
                        open: label,
                        ..Default::default()
                    };
                }
                let title = ui.label(if label == "Area" {
                    "篩選 Area"
                } else {
                    "篩選指派人"
                });
                let input = ui
                    .add(
                        egui::TextEdit::singleline(&mut picker.query)
                            .char_limit(512)
                            .desired_width(ui.available_width())
                            .hint_text("輸入關鍵字或直接選擇"),
                    )
                    .labelled_by(title.id);
                if input.changed() {
                    let filter = picker.query.trim().to_lowercase();
                    picker.matches.clear();
                    if !filter.is_empty() {
                        picker.matches.extend(
                            values
                                .iter()
                                .enumerate()
                                .filter(|(_, value)| value.to_lowercase().contains(&filter))
                                .map(|(i, _)| i),
                        );
                    }
                }
                let filter = picker.query.trim();
                if !filter.is_empty()
                    && (ui
                        .selectable_label(false, format!("包含「{filter}」"))
                        .clicked()
                        || input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                {
                    *text = filter.to_owned();
                    changed = true;
                    ui.close();
                }
                let count = if filter.is_empty() {
                    values.len()
                } else {
                    picker.matches.len()
                };
                // Rebuild the match index only on input. Layout is limited to visible popup rows.
                ui.push_id((label, filter), |ui| {
                    options(ui, count + 1, |ui, i| {
                        let value = if i == 0 {
                            ""
                        } else if filter.is_empty() {
                            &values[i - 1]
                        } else {
                            &values[picker.matches[i - 1]]
                        };
                        if ui
                            .selectable_label(text == value, if i == 0 { empty } else { value })
                            .clicked()
                        {
                            *text = value.to_owned();
                            changed = true;
                            ui.close();
                        }
                    });
                });
            });
        if response.inner.is_none() && picker.open == label {
            *picker = Picker::default();
        }
        let control = response
            .response
            .labelled_by(caption.id)
            .on_hover_text(if text.is_empty() {
                empty
            } else {
                text.as_str()
            });
        ui.ctx()
            .accesskit_node_builder(control.id, |node| node.set_label(format!("選擇{label}")));
    });
    changed
}
