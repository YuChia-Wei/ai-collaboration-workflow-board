use super::*;
use crate::{
    product::chooser::{Chooser, Mode},
    workspace::{Transfer, files},
};
use std::path::PathBuf;

pub(super) enum Action {
    Export,
    Import,
    Save(String),
}
enum Reply {
    Saved(String),
    Verified(Box<Transfer>),
}
pub(super) struct Files {
    action: Action,
    chooser: Chooser,
    path: Option<PathBuf>,
    reply: Option<Receiver<Result<Reply>>>,
    ready: Option<Transfer>,
    error: Option<String>,
    pub done: Option<String>,
}

impl Files {
    pub fn new(action: Action) -> Self {
        Self {
            action,
            chooser: Chooser::default(),
            reply: None,
            ready: None,
            path: None,
            done: None,
            error: None,
        }
    }
    pub fn busy(&self) -> bool {
        self.reply.is_some()
    }
    pub fn show(
        &mut self,
        ui: &mut Ui,
        worker: &Worker,
        board: &PlanningSnapshot,
        ns: &str,
    ) -> Option<Intent> {
        let product = board.product.id;
        ui.heading(match self.action {
            Action::Import => "還原前預檢",
            Action::Export => "匯出可攜套件",
            Action::Save(_) => "另存證據附件",
        });
        ui.strong(format!("{} · namespace {ns}", board.product.name));
        ui.monospace(product.to_string());
        if let Some(rx) = &self.reply {
            match rx.try_recv() {
                Ok(Ok(Reply::Saved(label))) => self.done = Some(label),
                Ok(Ok(Reply::Verified(verified))) => self.ready = Some(*verified),
                Ok(Err(error)) => self.error = Some(detail(&error.to_string())),
                Err(TryRecvError::Disconnected) => self.error = Some("工作階段已中斷".into()),
                Err(TryRecvError::Empty) => {
                    ui.spinner();
                    ui.ctx().request_repaint_after(Duration::from_millis(20));
                    return None;
                }
            }
            self.reply = None
        }
        if let Some(err) = &self.error {
            ui.colored_label(RED, err);
        }
        if let Some(preview) = &self.ready {
            let m = &preview.manifest;
            let source = self.path.as_ref()?.display();
            ui.label(format!("來源檔案　{source}"));
            ui.label(format!("原綁定　{}", preview.source_principals.join("、")));
            ui.label(format!("新綁定　{}", preview.principal));
            ui.label(format!(
                "匯出於 {} · 截止序號 {}",
                text(&m["exported_at"]),
                m["cutoff_seq"]
            ));
            let counts = &m["counts"];
            ui.label(format!(
                "工作 {} · 事件 {} · 附件 {} · 回條 {}",
                counts["workflows"], counts["events"], counts["blobs"], counts["operations"]
            ));
            ui.monospace(text(&m["payload_sha256"]));
            ui.label(
                "保留歷史角色供核對。本機綁定可讀寫及匯出，無獨立審閱權限。還原後不傳送外部事件。",
            );
            if !preview.empty {
                ui.colored_label(RED, "目的範圍已有資料，無法還原。");
            }
            if ui
                .add_enabled(preview.empty, primary("確認還原到此產品"))
                .clicked()
            {
                match self.ready.take()?.confirm() {
                    Ok(intent) => return Some(intent),
                    Err(e) => self.error = Some(e.to_string()),
                }
            }
            return None;
        }
        let (label, mode, action) = match self.action {
            Action::Import => ("來源套件路徑", Mode::Open, "預檢套件"),
            Action::Export => ("匯出位置", Mode::Save("workflow-portable.json"), "確認匯出"),
            Action::Save(_) => ("附件另存位置", Mode::Save("evidence.bin"), "核對並另存"),
        };
        let path = self.chooser.show(ui, label, mode)?;
        if ui.add(primary(action)).clicked() {
            self.path = Some(path.clone());
            self.error = None;
            let ns = ns.to_owned();
            self.reply = Some(match &self.action {
                Action::Import => worker.schedule(move |w| {
                    Ok(Reply::Verified(Box::new(w.preflight(
                        product,
                        &ns,
                        &files::read(&path, files::ARCHIVE_LIMIT)?,
                    )?)))
                }),
                Action::Export => worker.schedule(move |w| {
                    let m = w.export_file(product, &ns, &path)?;
                    Ok(Reply::Saved(format!(
                        "已匯出 · 截止序號 {} · {}",
                        m["cutoff_seq"],
                        path.display()
                    )))
                }),
                Action::Save(hash) => {
                    let hash = hash.clone();
                    worker.schedule(move |w| {
                        let bytes = w.attachment(product, &ns, &hash)?;
                        files::save_new(&path, &bytes)?;
                        Ok(Reply::Saved(format!(
                            "已驗證並另存 {} 位元組 · {}",
                            bytes.len(),
                            path.display()
                        )))
                    })
                }
            });
            ui.ctx().request_repaint();
        }
        None
    }
}
