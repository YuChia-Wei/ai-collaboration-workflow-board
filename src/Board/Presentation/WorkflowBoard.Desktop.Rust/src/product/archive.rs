mod files;
mod fixed;
mod importer;
mod picker;
mod reader;
mod replicas;
mod snapshot;
use super::chooser::{Chooser, Mode};
use super::*;
use board_composition::{
    fixed_catalog,
    source_archive::{self, Bundle, Identity, Publication, VersionInfo},
};
use reader::{Document, Reader};
pub use snapshot::ReplicaDesktop;
use std::path::PathBuf;

#[derive(Default)]
pub(super) struct Sources {
    catalog: bool,
    fixed: fixed::Catalog,
    replicas: replicas::Copies,
    reader: Option<Reader>,
}

impl Sources {
    pub(super) fn close_document(&mut self) -> bool {
        if self.reader.as_ref().is_some_and(Reader::can_close) {
            self.reader = None;
            return true;
        }
        false
    }
    pub fn editing(&self) -> bool {
        self.reader.is_some() || self.replicas.form.is_some()
    }
    pub fn refresh(&mut self) {
        self.fixed.refresh();
        self.replicas.refresh();
        if let Some(reader) = &mut self.reader {
            reader.refresh();
        }
    }
    pub fn decision(&mut self, accepted: bool) {
        self.replicas.decision(accepted);
    }
    pub fn show(
        &mut self,
        ui: &mut Ui,
        board: &PlanningSnapshot,
        message: &Option<(bool, String)>,
        worker: &Worker,
    ) -> Option<Intent> {
        ui.horizontal_wrapped(|ui| {
            ui.heading("來源檔案");
            ui.selectable_value(&mut self.catalog, false, "本機副本");
            ui.selectable_value(&mut self.catalog, true, "固定目錄");
        });
        tag(
            ui,
            "此處只供查閱原始資料。可替換的需求觀察請至「工作流與觀察」。",
        );
        let mut intent = None;
        let file = if self.catalog {
            self.fixed.show(ui, worker)
        } else {
            let (file, change) = self.replicas.show(ui, board, worker, message);
            intent = change;
            file
        };
        if let Some(file) = file {
            self.reader = Some(Reader::new(file))
        }
        if let Some(reader) = &mut self.reader
            && reader.show(ui.ctx(), worker)
        {
            self.reader = None
        }
        intent
    }
}

fn pager(ui: &mut Ui, page: &Value, len: usize, offset: &mut usize, history: &mut Vec<usize>) {
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(!history.is_empty(), Button::new("上一頁"))
            .clicked()
            && let Some(prev) = history.pop()
        {
            *offset = prev
        }
        let start = page["offset"].as_u64().unwrap_or_default();
        ui.label(if len == 0 {
            format!("本頁沒有項目 · 共 {} 筆", page["total"])
        } else {
            format!(
                "第 {}–{} 筆 · 共 {} 筆",
                start + 1,
                start + len as u64,
                page["total"]
            )
        });
        if ui
            .add_enabled(page["has_more"] == true && len > 0, Button::new("下一頁"))
            .clicked()
        {
            history.push(*offset);
            *offset += len;
        }
    });
}
