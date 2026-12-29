use super::*;
use importer::Import;
use serde_json::json;

#[derive(Default)]
pub(super) struct Copies {
    versions: Read<Uuid, Vec<VersionInfo>>,
    data: Read<(Identity, bool, usize), Value>,
    selected: Option<Identity>,
    pub form: Option<Import>,
    files: bool,
    offset: usize,
    pages: Vec<usize>,
    filter: String,
}
impl Copies {
    pub fn refresh(&mut self) {
        self.versions = Read::default();
        self.data = Read::default();
    }
    pub fn decision(&mut self, accepted: bool) {
        if accepted && let Some(form) = self.form.take() {
            self.selected = Some(form.identity);
            self.filter.clear();
            self.files = false;
            self.rewind()
        }
    }
    fn rewind(&mut self) {
        self.pages.clear();
        self.offset = 0
    }
    pub fn show(
        &mut self,
        ui: &mut Ui,
        board: &PlanningSnapshot,
        worker: &Worker,
        message: &Option<(bool, String)>,
    ) -> (Option<Document>, Option<Intent>) {
        let id = board.product.id;
        let Some(versions) = self.versions.get(ui, worker, id, move |ws| ws.versions(id)) else {
            return (None, None);
        };
        ui.horizontal_wrapped(|ui| {
            if ui.add(primary("建立本機副本")).clicked() {
                self.form = Some(Import::new())
            }
            tag(ui, "已保存版本保留在產品內，不依賴原資料夾。");
        });
        if let Some(form) = &mut self.form {
            let mut intent = None;
            if sheet(ui.ctx(), message, |ui| {
                intent = form.show(ui, worker, board, versions)
            }) {
                self.form = None;
            }
            return (None, intent);
        }
        if versions.is_empty() {
            ui.label("尚未保存任何版本。");
            return (None, None);
        }
        field(ui, "搜尋版本、來源或名稱", &mut self.filter);
        let term = self.filter.trim().to_lowercase();
        let before = self.selected.clone();
        ScrollArea::vertical()
            .id_salt("published")
            .max_height(124.)
            .show(ui, |ui| {
                for entry in versions {
                    let key = &entry.identity;
                    let caption = format!(
                        "{} / {} · {}　{}　{}",
                        key.source,
                        key.workflow,
                        key.version,
                        entry.title,
                        if entry.current {
                            "目前版本"
                        } else {
                            "歷史版本"
                        }
                    );
                    if !term.is_empty() && !caption.to_lowercase().contains(&term) {
                        continue;
                    }
                    if ui
                        .selectable_label(self.selected.as_ref() == Some(key), caption)
                        .clicked()
                    {
                        self.selected = Some(key.clone());
                    }
                }
            });
        let Some(v) = versions
            .iter()
            .find(|v| Some(&v.identity) == self.selected.as_ref())
            .or(versions.first())
        else {
            return (None, None);
        };
        self.selected = Some(v.identity.clone());
        ui.separator();
        ui.heading(format!("{} · {}", v.title, v.identity.version));
        ui.label(format!(
            "{} / {} · 來源狀態 {} · 修訂 {}",
            v.identity.source, v.identity.workflow, v.status, v.revision
        ));
        ui.monospace(&v.hash);
        let file_view = self.files;
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.files, false, "來源看板");
            ui.selectable_value(&mut self.files, true, "檔案清單");
        });
        if self.files != file_view || before != self.selected {
            self.rewind()
        }
        (self.detail(ui, worker, id), None)
    }

    fn detail(&mut self, ui: &mut Ui, worker: &Worker, product: Uuid) -> Option<Document> {
        let identity = self.selected.clone()?;
        let mut payload = identity.payload();
        payload["offset"] = self.offset.into();
        payload["limit"] = source_archive::PAGE.into();
        let query = if self.files {
            "replica.manifest"
        } else {
            "replica.board"
        };
        let data=self.data.get(ui,worker,(identity.clone(),self.files,self.offset),move|ws|{
            ws.replica(&json!({"service_contract_version":source_archive::PROFILE,"schema_version":"1.0",
                "project_ref":{"store_id":"local","namespace":"personal","project_id":product},
                "query":query,"payload":payload}))
        })?;
        if data["projection_complete"] == false {
            ui.colored_label(
                RED,
                format!(
                    "部分解讀 · {} 個問題，無法由此推斷全部工作或完成狀態。",
                    data["issue_count"]
                ),
            );
            ui.collapsing("查看未解讀項目", |ui| {
                for issue in rows(&data["issues"]) {
                    ui.label(format!(
                        "{} · {}",
                        text(&issue["path"]),
                        text(&issue["code"])
                    ));
                }
            });
        }
        let records = rows(&data[if self.files { "files" } else { "tasks" }]);
        pager(ui, data, records.len(), &mut self.offset, &mut self.pages);
        for record in records {
            let open = if self.files {
                let path = text(&record["path"]);
                ui.button(format!("{path}　{} B", record["size"]))
                    .on_hover_text(text(&record["sha256"]))
                    .clicked()
                    .then_some(path)
            } else {
                panel(ui)
                    .show(ui, |ui| {
                        ui.strong(format!(
                            "{} · {}",
                            text(&record["id"]),
                            text(&record["title"])
                        ));
                        let state = text(&record["status"]);
                        tag(
                            ui,
                            if state.is_empty() {
                                "來源未標示狀態"
                            } else {
                                state
                            },
                        );
                        if !text(&record["description"]).is_empty() {
                            ui.label(text(&record["description"]));
                        }
                        if record["details_truncated"] == true {
                            tag(ui, "已截短，請核對原檔。");
                        }
                        let path = text(&record["source_path"]);
                        (!path.is_empty() && ui.button(format!("核對原檔 · {path}")).clicked())
                            .then_some(path)
                    })
                    .inner
            };
            if let Some(path) = open {
                return Some(Document::Copy {
                    product,
                    identity,
                    path: path.into(),
                });
            }
        }
        None
    }
}
