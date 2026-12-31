use super::*;
use std::path::PathBuf;
#[derive(Default)]
pub(super) struct Chooser {
    field: String,
    chosen: Option<PathBuf>,
    no_selection: bool,
}

pub enum Mode<'a> {
    Open,
    Folder,
    Save(&'a str),
}
impl Chooser {
    pub fn empty(&self) -> bool {
        self.field.is_empty()
    }
    pub fn show(&mut self, ui: &mut Ui, label: &str, mode: Mode<'_>) -> Option<PathBuf> {
        let caption = ui.label(label);
        let response = ui
            .add(
                TextEdit::singleline(&mut self.field)
                    .desired_width(f32::INFINITY)
                    .hint_text("輸入或貼上絕對路徑"),
            )
            .labelled_by(caption.id);
        if response.changed() {
            self.chosen = None;
            self.no_selection = false;
        }
        let save = matches!(mode, Mode::Save(_));
        ui.horizontal_wrapped(|ui| {
            if ui.button("瀏覽…").clicked() {
                let dialog = crate::platform::file_dialog(ui.ctx()).set_title(label);
                let selection = match mode {
                    Mode::Open => dialog.pick_file(),
                    Mode::Folder => dialog.pick_folder(),
                    Mode::Save(name) => dialog.set_file_name(name).save_file(),
                };
                // A cancelled dialog and an unavailable OS chooser can both
                // return None. Keep the original path until the user changes it.
                self.no_selection = selection.is_none();
                if let Some(path) = selection {
                    self.field = path.to_string_lossy().into_owned();
                    self.chosen = Some(path)
                }
            }
            tag(
                ui,
                if save {
                    "另存新檔，不會覆寫現有檔案。"
                } else {
                    "可使用系統選擇器或輸入完整路徑。"
                },
            );
        });
        if self.no_selection {
            let message = if self.field.is_empty() {
                "未選取新路徑。可輸入或貼上絕對路徑。"
            } else {
                "未選取新路徑，保留上方內容。"
            };
            crate::views::announce(ui, message, false);
        }
        let path = self
            .chosen
            .clone()
            .unwrap_or_else(|| PathBuf::from(&self.field));
        if !self.field.is_empty() && !path.is_absolute() {
            ui.colored_label(RED, "請提供絕對路徑。");
        }
        path.is_absolute().then_some(path)
    }
}
