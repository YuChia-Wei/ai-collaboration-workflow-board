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

pub(super) fn controls(filters: &mut Filters, ui: &mut Ui) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        let w = ((ui.available_width() - 490.) * 0.5).clamp(105., 286.);
        changed |= editable(ui, "Area", &mut filters.area, &filters.areas, w);
        changed |= editable(ui, "指派人", &mut filters.assignee, &filters.people, w);
        let label = ui.label("類型");
        egui::ComboBox::from_id_salt("sprint-kind")
            .width(126.)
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
        if ui
            .add_enabled(filters.active(), egui::Button::new("清除篩選"))
            .clicked()
        {
            filters.clear();
            changed = true;
        }
    });
    changed
}

fn editable(ui: &mut Ui, label: &str, text: &mut String, values: &[String], width: f32) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.;
        let caption = ui.label(label);
        let hint = if label == "Area" {
            "全部區域（含子區域）"
        } else {
            "姓名、帳號或未指派"
        };
        changed = ui
            .add(
                egui::TextEdit::singleline(text)
                    .desired_width(width)
                    .hint_text(hint)
                    .char_limit(4096),
            )
            .labelled_by(caption.id)
            .on_hover_text(if label == "Area" {
                "可輸入部分路徑。選擇完整 Area 時包含子區域。"
            } else {
                "輸入姓名、帳號、電子郵件或未指派。"
            })
            .changed();
        let picker = egui::ComboBox::from_id_salt(("sprint-filter", label))
            .width(30.)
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
    changed
}
