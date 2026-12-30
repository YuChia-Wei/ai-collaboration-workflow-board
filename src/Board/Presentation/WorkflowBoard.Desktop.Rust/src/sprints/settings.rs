use super::{Action, chrome, directory::Directory, field};
use crate::views::{MUTED, RED, TEAL, primary};
use eframe::egui::{self, RichText, Ui};
use sprint_sources::{Mode, Profile, Settings};
use zeroize::{Zeroize, Zeroizing};

pub(super) struct Form {
    pub settings: Settings,
    pub password: Zeroizing<String>,
    pub remember: bool,
    write_ack: bool,
    manual: bool,
    suffix: String,
    directory: Directory,
}

impl Form {
    pub fn new(settings: &Settings) -> Self {
        Self {
            settings: settings.clone(),
            password: Zeroizing::new(String::with_capacity(1024)),
            remember: settings.saved,
            write_ack: false,
            manual: false,
            suffix: String::new(),
            directory: Directory::default(),
        }
    }

    pub fn tools(&mut self, ui: &mut Ui, action: &mut Action) {
        ui.horizontal_wrapped(|ui| {
            if ui.button("取消").clicked() {
                *action = Action::Back
            }
            let writing = self.settings.mode == Mode::Write;
            if ui
                .add_enabled(
                    (!writing || self.write_ack) && !self.directory.busy(),
                    primary("套用連線設定"),
                )
                .clicked()
            {
                *action = Action::SaveSettings
            }
            ui.colored_label(MUTED, "測試只讀取清單或迭代，不會儲存或開單。");
        });
    }

    fn destination(&mut self, ui: &mut Ui, width: f32) -> bool {
        let s = &mut self.settings;
        let old = s.mode;
        ui.horizontal_wrapped(|ui| {
            ui.radio_value(&mut s.mode, Mode::Mock, "離線模擬");
            ui.radio_value(&mut s.mode, Mode::ReadOnly, "實際連線 · 唯讀");
            ui.radio_value(
                &mut s.mode,
                Mode::Write,
                "實際連線 · 可建立 Task 與移動卡片",
            );
        });
        let mut changed = s.mode != old;
        if s.mode == Mode::Mock {
            ui.label(
                "模擬資料只保存在本機，無需 PAT。選回模擬並套用時會移除本設定的 Windows 認證。",
            );
            return changed;
        }
        ui.horizontal_wrapped(|ui| {
            changed |= field(ui, "集合網址", &mut s.collection, (width - 270.).max(170.)).changed();
            changed |= field(ui, "Collection", &mut self.suffix, 146.).changed();
        });
        ui.colored_label(
            MUTED,
            "可分填 https://server:8443/tfs 和集合名稱。網址已含集合時，Collection 留空。",
        );
        ui.horizontal_wrapped(|ui| {
            ui.label("API 版本");
            for version in ["6.0", "7.0", "7.1"] {
                changed |= ui
                    .radio_value(&mut s.version, version.to_string(), version)
                    .changed();
            }
            ui.colored_label(MUTED, "Server 2022 先試 7.0");
        });
        changed
    }

    pub fn draft(&self) -> sprint_sources::Result<Settings> {
        let mut draft = self.settings.clone();
        draft.team.clear();
        let suffix = self.suffix.trim();
        if draft.mode != Mode::Mock && !suffix.is_empty() {
            if suffix.contains(['/', '\\', '?', '#', '%'])
                || matches!(suffix, "." | "..")
                || suffix.chars().any(char::is_control)
            {
                return Err("Collection 請只填集合名稱。完整網址請填在集合網址。".into());
            }
            draft.collection = format!("{}/{}", draft.collection.trim_end_matches('/'), suffix);
        }
        Ok(draft)
    }

    fn credentials(
        &mut self,
        ui: &mut Ui,
        width: f32,
        profile: &Profile,
        connection: &sprint_sources::Connection,
        diagnostics: bool,
    ) {
        ui.horizontal_wrapped(|ui| {
            let label = ui.label("PAT");
            let response = ui
                .add(
                    egui::TextEdit::singleline(&mut *self.password)
                        .password(true)
                        .margin(egui::Margin::symmetric(8, 6))
                        .desired_width(width)
                        .char_limit(1024)
                        .hint_text(if self.settings.saved || profile.has_session() {
                            "同一連線可留空沿用 PAT"
                        } else {
                            "輸入個人存取權杖"
                        }),
                )
                .labelled_by(label.id);
            // Never retain the token in a shared Undo history.
            if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), response.id) {
                state.clear_undoer();
                state.store(ui.ctx(), response.id);
            }
            if response.changed() {
                self.directory.reset();
                self.write_ack = false;
                if !self.manual {
                    self.settings.project.clear();
                    self.settings.team.clear();
                    if !self.password.is_empty() && !self.settings.collection.is_empty() {
                        self.directory.projects(&mut self.settings, true);
                    }
                }
            }
            if response.lost_focus()
                && ui.input(|i| i.key_pressed(egui::Key::Enter))
                && !self.manual
            {
                self.directory.projects(&mut self.settings, false);
            }
        });
        ui.colored_label(
            MUTED,
            "輸入 PAT 後自動讀取專案。Area 與指派人可在看板篩選。",
        );
        if !self.settings.team.is_empty() {
            ui.colored_label(MUTED, "套用新版的專案連線時，請重新輸入 PAT。");
        }
        if self.manual {
            ui.horizontal_wrapped(|ui| {
                if field(ui, "專案", &mut self.settings.project, 360.).changed() {
                    self.directory.invalidate();
                    self.write_ack = false;
                }
            });
        } else if self.directory.selectors(ui, &mut self.settings) {
            self.write_ack = false;
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button("測試連線").clicked() {
                self.directory.test(&mut self.settings, self.manual);
            }
            if !self.manual && ui.button("重新讀取專案").clicked() {
                self.write_ack = false;
                self.directory.projects(&mut self.settings, false);
            }
            if ui.checkbox(&mut self.manual, "手動輸入").changed() {
                self.directory.reset();
                self.write_ack = false;
                if !self.manual && !self.password.is_empty() {
                    self.directory.projects(&mut self.settings, false);
                }
            }
        });
        match self.draft() {
            Ok(draft) => {
                self.directory
                    .tick(ui, profile, connection, &draft, &self.password, diagnostics);
            }
            Err(e) => {
                self.directory.reset();
                ui.colored_label(RED, e.to_string());
            }
        }
    }

    fn permissions(&mut self, ui: &mut Ui) {
        ui.checkbox(&mut self.remember, "儲存至 Windows 認證管理員");
        ui.colored_label(
            MUTED,
            "未勾選時，PAT 只在此工作區保留到程式關閉。勾選後同一 Windows 使用者的 CLI 也能使用。",
        );
        if self.settings.mode == Mode::Write {
            ui.colored_label(
                RED,
                "開單與移動卡片會修改外部專案。請先在唯讀模式確認專案及迭代。",
            );
            ui.checkbox(
                &mut self.write_ack,
                "我確認此連線可建立 Task 與移動卡片，送出前仍需逐次預覽確認",
            );
        } else {
            ui.colored_label(TEAL, "唯讀可查詢與預覽。不會送出驗證或建立請求。");
        }
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        profile: &Profile,
        connection: &sprint_sources::Connection,
        diagnostics: &mut bool,
    ) {
        let available = ui.available_width();
        let main = |ui: &mut Ui, form: &mut Self, diagnostics: bool| {
            chrome::surface(ui, 16).show(ui, |ui| {
                ui.set_width(ui.available_width());
                chrome::step(ui, "01", "Azure DevOps Server");
                let width = (ui.available_width() - 75.).clamp(240., 900.);
                if form.destination(ui, width) {
                    form.directory.reset();
                    form.settings.project.clear();
                    form.settings.team.clear();
                    form.password.zeroize();
                    form.settings.saved = false;
                    form.remember = false;
                    form.write_ack = false;
                }
            });
            if form.settings.mode != Mode::Mock {
                chrome::surface(ui, 16).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    chrome::step(ui, "02", "驗證與專案");
                    let width = (ui.available_width() - 60.).clamp(220., 900.);
                    form.credentials(ui, width, profile, connection, diagnostics);
                });
            }
        };
        let aside = |ui: &mut Ui, form: &mut Self, diagnostics: &mut bool| {
            if form.settings.mode != Mode::Mock {
                chrome::surface(ui, 16).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    chrome::step(ui, "03", "存取權限");
                    form.permissions(ui);
                });
            }
            chrome::surface(ui,16).show(ui,|ui|{
                ui.set_width(ui.available_width());
                ui.strong("疑難排解");
                ui.checkbox(diagnostics, "本次看板啟用診斷記錄");
                ui.label(RichText::new("sprint.log 僅記錄時間、操作、HTTP 與 Windows 狀態碼及耗時，保留兩份各約 256 KiB。").color(MUTED).size(14.));
                ui.collapsing("查看資料夾位置", |ui|{
                    let path=profile.folder().to_string_lossy();
                    ui.colored_label(MUTED,path.trim_start_matches(r"\\?\"));
                });
            });
        };
        if available >= 925. {
            let side = (available * 0.3).clamp(280., 340.);
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(available - side - 12.);
                    main(ui, self, *diagnostics);
                });
                ui.vertical(|ui| {
                    ui.set_width(side);
                    aside(ui, self, diagnostics);
                });
            });
        } else {
            main(ui, self, *diagnostics);
            aside(ui, self, diagnostics);
        }
    }
}
