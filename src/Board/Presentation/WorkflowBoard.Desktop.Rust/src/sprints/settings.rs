use super::{Action, edit, field};
use crate::views::{MUTED, RED, TEAL, panel, primary};
use eframe::egui::{self, RichText, Ui};
use sprint_sources::{DEFAULT_TEMPLATES, Mode, Profile, Settings};
use zeroize::{Zeroize, Zeroizing};

pub(super) struct Form {
    pub settings: Settings,
    pub password: Zeroizing<String>,
    pub remember: bool,
    write_ack: bool,
}

impl Form {
    pub fn new(settings: &Settings) -> Self {
        Self {
            settings: settings.clone(),
            password: Zeroizing::new(String::with_capacity(1024)),
            remember: settings.saved,
            write_ack: false,
        }
    }

    pub fn tools(&mut self, ui: &mut Ui, action: &mut Action) {
        ui.horizontal_wrapped(|ui| {
            if ui.button("取消").clicked() {
                *action = Action::Back
            }
            let writing = self.settings.mode == Mode::Write;
            if ui
                .add_enabled(!writing || self.write_ack, primary("套用連線設定"))
                .clicked()
            {
                *action = Action::SaveSettings
            }
            ui.colored_label(MUTED, "套用後按「讀取看板」才會連線");
        });
    }

    fn destination(&mut self, ui: &mut Ui, width: f32) -> bool {
        let s = &mut self.settings;
        let old = s.mode;
        ui.horizontal_wrapped(|ui| {
            ui.radio_value(&mut s.mode, Mode::Mock, "離線模擬");
            ui.radio_value(&mut s.mode, Mode::ReadOnly, "實際連線 · 唯讀");
            ui.radio_value(&mut s.mode, Mode::Write, "實際連線 · 可建立 Task");
        });
        let mut changed = s.mode != old;
        if s.mode == Mode::Mock {
            ui.label(
                "模擬資料只保存在本機，無需 PAT。選回模擬並套用時會移除本設定的 Windows 認證。",
            );
            return changed;
        }
        ui.horizontal_wrapped(|ui| {
            changed |= field(ui, "集合網址", &mut s.collection, width).changed();
        });
        ui.colored_label(
            MUTED,
            "例如 https://server:8443/tfs/DefaultCollection，保留虛擬目錄與集合名稱。",
        );
        ui.horizontal_wrapped(|ui| {
            changed |= field(ui, "專案", &mut s.project, 186.).changed();
            changed |= field(ui, "團隊", &mut s.team, 186.).changed();
        });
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

    fn credentials(&mut self, ui: &mut Ui, width: f32) {
        ui.horizontal_wrapped(|ui| {
            let label = ui.label("PAT");
            let response = ui
                .add(
                    egui::TextEdit::singleline(&mut *self.password)
                        .password(true)
                        .desired_width(width)
                        .char_limit(1024)
                        .hint_text(if self.settings.saved {
                            "相同設定可留空沿用已儲存的 PAT"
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
        });
        ui.checkbox(
            &mut self.remember,
            "儲存至 Windows 認證管理員，允許本機同一使用者的 CLI 使用",
        );
        ui.colored_label(
            MUTED,
            "未勾選時，PAT 只用於目前看板。更改伺服器、專案、團隊、版本或權限後須重新輸入。",
        );
        if self.settings.mode == Mode::Write {
            ui.colored_label(RED, "開單會修改外部專案。請先在唯讀模式確認團隊及迭代。");
            ui.checkbox(
                &mut self.write_ack,
                "我確認此連線可建立 Task，送出前仍需逐次預覽確認",
            );
        } else {
            ui.colored_label(TEAL, "唯讀可查詢與預覽。不會送出驗證或建立請求。");
        }
    }

    pub fn show(&mut self, ui: &mut Ui, profile: &Profile, diagnostics: &mut bool) {
        panel(ui).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.heading("Azure DevOps Server");
            let width = (ui.available_width() - 128.).clamp(212., 640.);
            if self.destination(ui, width) {
                self.password.zeroize();
                self.settings.saved = false;
                self.remember = false;
                self.write_ack = false;
            }
            if self.settings.mode != Mode::Mock {
                self.credentials(ui, width);
            }
        });
        panel(ui).inner_margin(14).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.checkbox(diagnostics, "本次看板啟用診斷記錄");
            ui.label(
                "sprint.log 僅記錄時間、操作、HTTP 與 Windows 狀態碼及耗時，保留兩份各約 256 KiB。",
            );
            let path = profile.folder().to_string_lossy();
            ui.colored_label(
                MUTED,
                format!("資料夾  ·  {}", path.trim_start_matches(r"\\?\")),
            );
        });
    }
}

pub(super) struct Templates {
    pub original: String,
    pub text: String,
    restore: bool,
}

impl Templates {
    pub fn new(text: String) -> Self {
        Self {
            original: text.clone(),
            text,
            restore: false,
        }
    }
    pub fn tools(&mut self, ui: &mut Ui, action: &mut Action) {
        ui.horizontal_wrapped(|ui| {
            if ui.button("取消").clicked() {
                *action = Action::Back
            }
            if ui.add(primary("驗證並儲存範本")).clicked() {
                *action = Action::SaveTemplates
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
                    self.text = DEFAULT_TEMPLATES.to_owned()
                }
                self.restore = !self.restore;
            }
        });
    }

    pub fn show(&mut self, ui: &mut Ui) {
        ui.label(
            RichText::new("桌面與 wb-sprint 共用範本")
                .size(20.)
                .strong(),
        );
        ui.label("每份範本可放 1 至 20 個 Task。標題和說明可用 {id}、{title} 帶入父項。");
        ui.colored_label(
            MUTED,
            "選填欄位包含 assignedTo、remainingWork、activity、description。請勿在這裡填入 PAT。",
        );
        edit(ui, "範本 JSON", &mut self.text, 18);
    }
}
