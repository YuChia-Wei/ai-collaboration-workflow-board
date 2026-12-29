//! Launched by picker-linux.mjs on a private display. File selection goes
//! through the normal Rust UI and operating system dialogs.
use crate::{
    actions, transfer,
    usage::{self, Controls},
};
use board_composition::work_records::Record;
use board_desktop::workspace::Workspace;
use std::{
    fs,
    io::{self, Write},
    path::Path,
};

fn browse(ui: &mut actions::Window, label: &str, path: &Path) {
    let field = ui.field(label);
    let value = |ui: &actions::Window| {
        ui.nodes()
            .iter()
            .find(|(id, _)| *id == field)
            .unwrap()
            .1
            .value()
            .unwrap_or_default()
            .to_owned()
    };
    assert_eq!(value(ui), "");
    println!("PICK\t{}", path.display());
    io::stdout().flush().unwrap();
    ui.button("瀏覽…");
    assert_eq!(value(ui), path.to_str().unwrap());
    if label == "匯出位置" {
        assert!(!path.exists());
        println!("CANCEL");
        io::stdout().flush().unwrap();
        ui.button("瀏覽…");
        ui.sees("未選取新路徑");
        assert_eq!(value(ui), path.to_str().unwrap());
        assert!(!path.exists());
    }
}

pub fn run(source: bool, root: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let package = root.join("轉交 #1.json");
    let (dir, work, id) = usage::fixture();
    if source {
        let file = root.join("核對 #1.bin");
        let dest = package.clone();
        actions::run(work, move |ui| transfer::export(ui, &file, &dest, browse))?;
    } else {
        let file = root.join("結果 #1.bin");
        let source_file = package.clone();
        actions::run(work, move |ui| {
            transfer::restore(ui, &source_file, &file, browse, |ui| {
                ui.sees("建立可攜工作");
                assert!(
                    !ui.nodes()
                        .iter()
                        .any(|(_, n)| actions::Window::name(n).contains("可攜盤點 · audit"))
                );
            })
        })?;
    }
    let reopened = Workspace::open(dir.path())?;
    let expected = Record::parse(&fs::read(package)?)?;
    let exported = reopened.export(id, "clinic")?;
    assert_eq!(exported["payload"], expected["payload"]);
    assert_eq!(reopened.namespaces(id)?, ["clinic"]);
    assert!(reopened.intents(id)?.is_empty());
    println!("PASS DT-09 {}", if source { "source" } else { "restored" });
    Ok(())
}
