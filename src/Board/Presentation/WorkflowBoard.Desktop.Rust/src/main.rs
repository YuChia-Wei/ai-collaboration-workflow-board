#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use board_composition::OpenError;
use board_desktop::{
    platform::{self, Desktop},
    workspace::{Error, Workspace},
};
use eframe::egui::{self, Key, ViewportCommand};
use std::{path::PathBuf, process::ExitCode};

struct Blocked {
    heading: &'static str,
    help: &'static str,
    directory: Option<PathBuf>,
}

impl Blocked {
    fn open(directory: PathBuf) -> Result<Workspace, Self> {
        Workspace::open(&directory).map_err(|error| {
            let (heading, help) = match error {
                Error::Local(ref cause) if cause.is_storage_full() => (
                    "工作區儲存空間不足",
                    "請保留工作區的所有檔案，騰出磁碟空間後重新開啟，再逐一核對待確認操作。",
                ),
                Error::Local(OpenError::Busy) => (
                    "工作區正在使用中",
                    "請回到已開啟的視窗，以「另開視窗」同時查看兩份資料。若另一個程序正在結束，請稍後再開啟。",
                ),
                Error::Local(OpenError::Unsupported | OpenError::Incomplete) => (
                    "無法確認工作區的版本或完整性",
                    "請保留整個資料夾，確認使用相符版本、本人專用的 Rust 工作區或完整備份。請勿刪除鎖定檔或以空白資料庫覆蓋。",
                ),
                _ => (
                    "無法存取工作區",
                    "請確認本機磁碟空間及資料夾的讀寫權限，保留原始資料再試。"
                )
            };
            Self {heading, help, directory: Some(directory)}
        })
    }
}

impl eframe::App for Blocked {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add_space(12.);
            ui.heading(self.heading);
            ui.add_space(12.);
            ui.label(self.help);
            if let Some(path) = &self.directory {
                egui::ScrollArea::vertical().max_height(80.).show(ui, |ui| {
                    ui.label(path.display().to_string());
                });
            }
            ui.add_space(16.);
            if ui.button("關閉").clicked() || ctx.input(|i| i.key_pressed(Key::Escape)) {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        });
    }
}

fn run() -> eframe::Result<ExitCode> {
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--sprints")
    {
        return board_desktop::sprints::standalone(std::env::args_os().skip(2).collect());
    }
    let options = platform::launch();
    let participant = options.as_ref().is_ok_and(|o| o.participant);
    let local_sprint = options.as_ref().is_ok_and(|o| o.local_sprint);
    let work = options
        .map(|o| o.directory)
        .map_err(|help| Blocked {
            heading: "找不到指定的工作區",
            help,
            directory: None,
        })
        .and_then(|dir| {
            if participant
                && !(dir.join("workflow-rust.lock").is_file()
                    && dir.join("desktop-rust.sqlite").is_file())
            {
                return Err(Blocked {
                    heading: "尚未建立工作區",
                    help: "受託操作需要現有的 Rust 工作區。請核對所選資料夾。",
                    directory: Some(dir),
                });
            }
            Blocked::open(dir)
        });
    let (viewport, status) = match &work {
        Ok(_) if participant => (
            platform::viewport().with_title("Workflow Board · 受託操作"),
            ExitCode::SUCCESS,
        ),
        Ok(work) if work.is_read_only() => (
            platform::viewport().with_title("Workflow Board · Framework 唯讀副本"),
            ExitCode::SUCCESS,
        ),
        Ok(_) => (platform::viewport(), ExitCode::SUCCESS),
        Err(error) => {
            eprintln!("{}。{}", error.heading, error.help);
            (
                egui::ViewportBuilder::default()
                    .with_title("Workflow Board")
                    .with_inner_size([520., 270.])
                    .with_min_inner_size([420., 250.]),
                ExitCode::FAILURE,
            )
        }
    };
    eframe::run_native(
        "Workflow Board",
        eframe::NativeOptions {
            viewport,
            ..Default::default()
        },
        Box::new(move |cc| {
            platform::style(&cc.egui_ctx);
            match work {
                Ok(work) if participant => Ok(platform::native(
                    &cc.egui_ctx,
                    platform::ParticipantDesktop::new(work),
                )),
                Ok(work) if work.is_read_only() => Ok(platform::native(
                    &cc.egui_ctx,
                    platform::ReplicaDesktop::new(work),
                )),
                Ok(work) => Ok(platform::native(
                    &cc.egui_ctx,
                    Desktop::with_sprint_source(work, local_sprint),
                )),
                Err(error) => Ok(platform::native(&cc.egui_ctx, error)),
            }
        }),
    )?;
    Ok(status)
}

fn main() -> ExitCode {
    run().unwrap_or_else(|error| {
        eprintln!("無法建立視窗。{error}");
        #[cfg(any(windows, target_os = "macos"))]
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("Workflow Board")
            .set_description("無法建立視窗。請確認系統的圖形驅動程式及 OpenGL 支援。")
            .show();
        ExitCode::FAILURE
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locked_and_unknown_folders_show_different_recovery_actions() {
        let root = tempfile::tempdir().unwrap();
        let work = Workspace::open(root.path()).unwrap();
        let busy = Blocked::open(root.path().into()).err().unwrap();
        assert!(busy.help.contains("另開視窗"));
        drop(work);

        let foreign = tempfile::tempdir().unwrap();
        std::fs::write(foreign.path().join("board.db"), "reserved").unwrap();
        let other = Blocked::open(foreign.path().into()).err().unwrap();
        assert!(other.help.contains("保留整個資料夾"));
        assert_ne!(other.heading, busy.heading);
        assert!(!foreign.path().join("desktop-rust.sqlite").exists());
    }
}
