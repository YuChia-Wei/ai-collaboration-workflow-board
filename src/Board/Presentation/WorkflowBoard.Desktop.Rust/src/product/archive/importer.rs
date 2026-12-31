use super::*;

#[derive(Default)]
pub(super) struct Import {
    pub identity: Identity,
    folder: Chooser,
    title: String,
    state: String,
    path: Option<PathBuf>,
    reply: Option<Receiver<Result<Bundle>>>,
    preview: Option<Bundle>,
    error: Option<String>,
}
impl Import {
    pub fn new() -> Self {
        Self {
            state: "active".into(),
            ..Default::default()
        }
    }
    pub fn show(
        &mut self,
        ui: &mut Ui,
        worker: &Worker,
        board: &PlanningSnapshot,
        versions: &[VersionInfo],
    ) -> Option<Intent> {
        let product = board.product.id;
        ui.heading("建立本機副本");
        ui.label(format!("目的產品　{} · {product}", board.product.name));
        if let Some(reply) = &self.reply {
            match reply.try_recv() {
                Ok(Ok(bundle)) => self.preview = Some(bundle),
                Ok(Err(error)) => self.error = Some(detail(&error.to_string())),
                Err(TryRecvError::Disconnected) => self.error = Some("預檢中斷。".into()),
                Err(TryRecvError::Empty) => {
                    ui.spinner();
                    ui.ctx().request_repaint_after(Duration::from_millis(16));
                    return None;
                }
            }
            self.reply = None;
        }
        if let Some(error) = &self.error {
            ui.colored_label(RED, error);
        }
        if let Some(preview) = &self.preview {
            let manifest = preview.manifest();
            let files = rows(&manifest["files"]);
            let bytes: u64 = files.iter().filter_map(|f| f["size"].as_u64()).sum();
            ui.strong(format!(
                "{} · {} · {} · {}",
                self.identity.source, self.identity.workflow, self.identity.version, self.title
            ));
            ui.label(format!(
                "{} 個檔案 · {bytes} 位元組 · 依據修訂 {}",
                files.len(),
                preview.activation()["expected_revision"]
            ));
            ui.label(format!("來源　{}", self.path.as_ref()?.display()));
            ui.monospace(text(&preview.activation()["payload"]["manifest_hash"]));
            ScrollArea::vertical()
                .max_height(190.)
                .id_salt("files")
                .show_rows(
                    ui,
                    ui.text_style_height(&egui::TextStyle::Body) + 6.,
                    files.len(),
                    |ui, range| {
                        for file in &files[range] {
                            ui.add(
                                egui::Label::new(format!(
                                    "{} B　{}",
                                    file["size"],
                                    text(&file["path"])
                                ))
                                .truncate(),
                            )
                            .on_hover_text(text(&file["sha256"]));
                        }
                    },
                );
            ui.label("保存的是已預檢的位元組。此版本保存後無法改寫，也不會更新需求觀察。");
            if ui.add(primary("確認保存副本")).clicked() {
                return Some(Intent::Publish(Box::new(self.preview.take()?)));
            }
            if ui.button("返回修改").clicked() {
                self.preview = None;
            }
            return None;
        }
        tag(
            ui,
            "選擇可信的本機工作資料夾。包含子資料夾，略過以點開頭的項目，拒絕連結。請先排除私人檔案。",
        );
        let path = self.folder.show(ui, "來源資料夾", Mode::Folder);
        ui.columns(2, |cols| {
            field(&mut cols[0], "來源識別", &mut self.identity.source);
            field(&mut cols[1], "工作識別", &mut self.identity.workflow);
        });
        ui.columns(2, |cols| {
            field(&mut cols[0], "版本識別", &mut self.identity.version);
            field(&mut cols[1], "來源狀態", &mut self.state);
        });
        field(ui, "來源工作名稱", &mut self.title);
        let mut expected = 0;
        for v in versions.iter().filter(|v| {
            v.identity.source == self.identity.source
                && v.identity.workflow == self.identity.workflow
        }) {
            if v.identity == self.identity {
                ui.colored_label(RED, "此版本已保存，請指定新版本。");
                return None;
            }
            if v.current {
                expected = v.revision;
                ui.label(format!("目前版本 {} · 修訂 {expected}", v.identity.version));
            }
        }
        let valid = [
            &self.identity.source,
            &self.identity.workflow,
            &self.identity.version,
        ]
        .iter()
        .all(|s| board_wire::identifier(s));
        let ready = valid
            && !self.title.trim().is_empty()
            && !self.state.trim().is_empty()
            && path.is_some();
        tag(ui, "每版最多 1,000 個檔案及 32 MiB，單一檔案上限 16 MiB。");
        if ui.add_enabled(ready, primary("預檢資料夾")).clicked() {
            let path = path?;
            self.path = Some(path.clone());
            let request = Publication {
                product,
                identity: self.identity.clone(),
                operation: Uuid::new_v4(),
                title: self.title.clone(),
                status: self.state.clone(),
                expected,
            };
            self.error = None;
            self.reply =
                Some(worker.schedule(move |_| {
                    Ok(board_composition::prepare_publication(&path, request)?)
                }));
            ui.ctx().request_repaint();
        }
        None
    }
}
