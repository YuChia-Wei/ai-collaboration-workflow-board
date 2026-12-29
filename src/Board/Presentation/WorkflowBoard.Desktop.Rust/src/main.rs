use board_desktop::{
    platform::{self, Desktop},
    workspace::Workspace,
};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = platform::data_dir()?;
    let work = Workspace::open(&path)
        .inspect_err(|e| eprintln!("無法開啟工作區。請檢查資料夾與其他程序。{e}"))?;
    let options = eframe::NativeOptions {
        viewport: platform::viewport(),
        ..Default::default()
    };
    eframe::run_native(
        "Workflow Board",
        options,
        Box::new(move |cc| {
            platform::style(&cc.egui_ctx);
            Ok(Box::new(Desktop::new(work)))
        }),
    )?;
    Ok(())
}
