//! Only the open editor owns this draft. The profile still validates and commits the text.
use super::{Action, chrome, edit, field};
use crate::views::{INK, MUTED, RED, TEAL, primary};
use eframe::egui::{self, RichText, Ui};
use sprint_sources::{DEFAULT_TEMPLATES, Result, Template, TemplateTask, templates};

pub(super) struct Templates {
    pub original: String,
    text: String,
    forms: Option<Vec<Template>>,
    selected: usize,
    restore: bool,
    changed: bool,
    discard: bool,
    removing: Option<usize>,
    error: Option<&'static str>,
}

impl Templates {
    pub fn new(text: String) -> Self {
        let decoded = templates(&text);
        let error = decoded.as_ref().err().copied();
        Self {
            original: text.clone(),
            text,
            forms: decoded.ok(),
            selected: 0,
            restore: false,
            changed: false,
            discard: false,
            removing: None,
            error,
        }
    }

    pub fn content(&self) -> Result<String> {
        if self.changed
            && let Some(forms) = &self.forms
        {
            return serde_json::to_string_pretty(forms)
                .map_err(|_| "無法轉換範本，請檢查內容。".into());
        }
        Ok(self.text.clone())
    }

    fn toggle(&mut self) {
        self.error = None;
        self.removing = None;
        self.restore = false;
        if self.forms.is_some() {
            match self.content() {
                Ok(text) => {
                    self.text = text;
                    self.forms = None;
                }
                Err(_) => self.error = Some("無法轉換範本，請檢查內容。"),
            }
        } else {
            match templates(&self.text) {
                Ok(forms) => {
                    self.selected = self.selected.min(forms.len() - 1);
                    self.forms = Some(forms);
                }
                Err(e) => self.error = Some(e),
            }
        }
    }

    pub(super) fn back(&mut self, action: &mut Action) {
        if self.changed {
            self.discard = !self.discard;
        } else {
            *action = Action::Back;
        }
    }

    pub fn tools(&mut self, ui: &mut Ui, action: &mut Action) {
        ui.horizontal_wrapped(|ui| {
            if self.discard {
                ui.colored_label(RED, "捨棄尚未儲存的範本修改？");
                if ui.button("繼續編輯").clicked() {
                    self.discard = false;
                }
                if ui.button("捨棄草稿").clicked() {
                    *action = Action::Back;
                }
                return;
            }
            if ui.button("取消").clicked() {
                if self.changed {
                    self.discard = true;
                } else {
                    *action = Action::Back;
                }
                return;
            }
            if ui.add(primary("驗證並儲存範本")).clicked() {
                *action = Action::SaveTemplates;
            }
            if ui
                .button(if self.forms.is_some() {
                    "進階 JSON"
                } else {
                    "表單編輯"
                })
                .clicked()
            {
                self.toggle();
                *action = Action::Clear;
            }
            if ui
                .button(if self.restore {
                    "確認載入範例"
                } else {
                    "載入 BE 範例"
                })
                .clicked()
            {
                if self.restore {
                    self.text = DEFAULT_TEMPLATES.to_owned();
                    self.selected = 0;
                    self.forms = templates(&self.text).ok();
                    self.changed = true;
                    self.removing = None;
                    self.error = None;
                    *action = Action::Clear;
                }
                self.restore = !self.restore;
            }
            if self.changed {
                chrome::pill(
                    ui,
                    "尚未儲存",
                    chrome::rgb(122, 75, 7),
                    chrome::rgb(255, 239, 209),
                );
            }
        });
        if self.restore {
            ui.colored_label(RED, "將以 BE 範例取代全部草稿。儲存後才會變更共用檔案。");
        }
        if let Some(message) = self.error {
            ui.colored_label(RED, message);
        }
    }

    pub fn show(&mut self, ui: &mut Ui) {
        if self.discard {
            ui.disable();
        }
        let Some(forms) = &mut self.forms else {
            chrome::surface(ui, 16).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.heading("templates.json");
                let tip = concat!(
                    "設定代號、適用類型、剩餘工時、活動與說明。",
                    "切回表單前會驗證內容。請勿填入密碼。"
                );
                ui.colored_label(MUTED, tip);
                if edit(ui, "範本 JSON", &mut self.text, 20).changed() {
                    self.changed = true;
                    self.error = None;
                    self.restore = false;
                }
            });
            return;
        };
        chrome::surface(ui, 16).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                let label = ui.strong("選擇範本");
                egui::ComboBox::from_id_salt("task-templates")
                    .truncate()
                    .width(216.)
                    .height(super::filters::HEIGHT)
                    .selected_text(&forms[self.selected].name)
                    .show_ui(ui, |ui| {
                        for (index, form) in forms.iter().enumerate() {
                            if ui
                                .selectable_value(
                                    &mut self.selected,
                                    index,
                                    format!("{}  ·  {}", form.id, form.name),
                                )
                                .changed()
                            {
                                self.removing = None;
                            }
                        }
                    })
                    .response
                    .labelled_by(label.id);
                let current = &mut forms[self.selected];
                chrome::pill(ui, &current.id, TEAL, chrome::rgb(218, 244, 236));
                if field(ui, "範本名稱", &mut current.name, 235.).changed() {
                    self.changed = true;
                    self.restore = false;
                }
                ui.label(RichText::new(current.parent_types.join(" / ")).color(MUTED));
            });
            let hint = concat!(
                "桌面與 CLI 共用。標題可使用 {id}、{title}，標籤以分號分隔。",
                "其他欄位可用進階 JSON 調整。"
            );
            ui.label(RichText::new(hint).size(14.).color(MUTED));
        });
        let form = &mut forms[self.selected];
        ui.push_id(&form.id, |ui| {
            let count = form.tasks.len();
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!("預設 Task   {count} / 20"))
                        .strong()
                        .size(17.)
                        .color(INK),
                );
                if ui
                    .add_enabled(count < 20, egui::Button::new("新增 Task 列"))
                    .clicked()
                {
                    let next = (1..)
                        .map(|n| format!("task-{n}"))
                        .find(|key| !form.tasks.iter().any(|row| &row.key == key))
                        .unwrap();
                    form.tasks.push(TemplateTask {
                        key: next,
                        title: String::new(),
                        tags: String::new(),
                        assigned_to: None,
                        remaining_work: None,
                        activity: None,
                        description: None,
                    });
                    self.changed = true;
                    self.restore = false;
                    self.removing = None;
                }
            });
            let mut remove = None;
            let count = form.tasks.len();
            for (i, row) in form.tasks.iter_mut().enumerate() {
                let n = i + 1;
                ui.push_id(&row.key, |ui| {
                    chrome::surface(ui, 14).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let width = (ui.available_width() - 420.).clamp(165., 580.);
                        ui.horizontal_wrapped(|ui| {
                            chrome::pill(ui, &row.key, TEAL, chrome::rgb(218, 244, 236));
                            let title = field(ui, &format!("Task 標題 {n}"), &mut row.title, width);
                            let tags = field(ui, &format!("標籤 {n}"), &mut row.tags, 124.);
                            if title.changed() || tags.changed() {
                                self.changed = true;
                                self.restore = false;
                            }
                            if count > 1 {
                                if self.removing == Some(i) {
                                    if ui.button("確認移除").clicked() {
                                        remove = Some(i);
                                    }
                                    if ui.button("保留").clicked() {
                                        self.removing = None;
                                    }
                                } else if ui.small_button(format!("移除第 {n} 列")).clicked() {
                                    self.removing = Some(i);
                                }
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            let mut inherit = row.assigned_to.is_none();
                            if ui.checkbox(&mut inherit, "沿用父項指派人").changed() {
                                row.assigned_to = (!inherit).then(String::new);
                                self.changed = true;
                                self.restore = false;
                            }
                            if let Some(person) = &mut row.assigned_to {
                                if field(ui, &format!("指派人 {n}"), person, 210.).changed() {
                                    self.changed = true;
                                    self.restore = false;
                                }
                                ui.colored_label(MUTED, "留空則不指定人員");
                            }
                            if let Some(hours) = row.remaining_work {
                                ui.colored_label(MUTED, format!("剩餘工時  {hours}"));
                            }
                            if let Some(activity) = &row.activity {
                                ui.colored_label(MUTED, activity);
                            }
                        });
                    });
                });
            }
            if let Some(i) = remove {
                form.tasks.remove(i);
                self.changed = true;
                self.restore = false;
                self.removing = None;
            }
        });
    }
}
