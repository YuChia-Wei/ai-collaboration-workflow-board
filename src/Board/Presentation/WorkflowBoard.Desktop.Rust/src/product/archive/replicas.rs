use super::*;
use importer::Import;
use serde_json::json;
use std::sync::Arc;

#[derive(Default)]
pub(super) struct Copies {
    versions: Read<Uuid, Arc<[VersionInfo]>>,
    data: Read<(Identity, usize), Value>,
    directory: files::Files,
    picker: picker::Picker,
    last: Option<Identity>,
    page_changed: bool,
    pub form: Option<Import>,
    files: bool,
    offset: usize,
    pages: Vec<usize>,
}
impl Copies {
    pub fn refresh(&mut self) {
        self.versions = Read::default();
        self.picker.invalidate();
        self.directory = files::Files::default();
        self.data = Read::default();
    }
    pub fn decision(&mut self, accepted: bool) {
        if accepted && let Some(form) = self.form.take() {
            self.picker.select(form.identity);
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
        let Some(versions) = self
            .versions
            .get(ui, worker, id, move |ws| ws.versions(id).map(Arc::from))
            .cloned()
        else {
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
                intent = form.show(ui, worker, board, &versions)
            }) {
                self.form = None;
            }
            return (None, intent);
        }
        if versions.is_empty() {
            ui.label("尚未保存任何版本。");
            return (None, None);
        }
        self.picker.show(ui, &versions, false);
        (self.selected(ui, worker, id, &versions, false), None)
    }

    pub fn snapshot(&mut self, ui: &mut Ui, worker: &Worker, product: Uuid) -> Option<Document> {
        let entries = self
            .versions
            .get(ui, worker, product, move |ws| {
                let mut entries = ws.versions(product)?;
                picker::sort(&mut entries);
                Ok(entries.into())
            })?
            .clone();
        let width = ui.available_width();
        if width >= 680. {
            egui::SidePanel::left("snapshot-sources")
                .default_width((width * 0.34).clamp(285., 400.))
                .width_range(268. ..=(width * 0.49).max(268.))
                .show_inside(ui, |ui| {
                    self.picker.show(ui, &entries, true);
                });
        } else {
            ui.allocate_ui(
                egui::vec2(width, (ui.available_height() * 0.42).clamp(168., 265.)),
                |ui| {
                    self.picker.show(ui, &entries, true);
                },
            );
            ui.separator();
        }
        let reset = self.picker.selected != self.last || self.page_changed;
        self.page_changed = false;
        let mut scroll = ScrollArea::vertical().id_salt("snapshot-record");
        if reset {
            scroll = scroll.vertical_scroll_offset(0.);
        }
        scroll
            .show(ui, |ui| self.selected(ui, worker, product, &entries, true))
            .inner
    }

    fn selected(
        &mut self,
        ui: &mut Ui,
        worker: &Worker,
        product: Uuid,
        entries: &[VersionInfo],
        snapshot: bool,
    ) -> Option<Document> {
        if self.picker.selected != self.last {
            self.last = self.picker.selected.clone();
            self.directory = files::Files::default();
            self.rewind();
            self.data = Read::default();
        }
        let Some(v) = self.picker.current(entries) else {
            if snapshot {
                tag(ui, "選取工作後，可在此查看成果和原始文件。");
            }
            return None;
        };
        if !snapshot {
            ui.separator();
        }
        ui.heading(&v.title);
        if let Some(original) = &v.original_id {
            tag(ui, original);
        }
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(TEAL, format!("來源狀態 · {}", v.status));
            ui.collapsing("來源資訊", |ui| {
                ui.label(format!("{} · 修訂 {}", v.identity.source, v.revision));
                ui.add(egui::Label::new(&v.identity.workflow).wrap());
                ui.add(egui::Label::new(&v.identity.version).wrap());
                ui.add(egui::Label::new(egui::RichText::new(&v.hash).monospace()).wrap());
            });
        });
        let file_view = self.files;
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.files, false, "來源看板");
            ui.selectable_value(
                &mut self.files,
                true,
                format!("檔案清單 · {}", v.file_count),
            );
        });
        if file_view != self.files {
            self.rewind();
        }
        if self.files {
            return self.directory.show(ui, worker, product, v);
        }
        self.detail(ui, worker, product)
    }

    fn detail(&mut self, ui: &mut Ui, worker: &Worker, product: Uuid) -> Option<Document> {
        let identity = self.picker.selected.clone()?;
        let mut payload = identity.payload();
        payload["offset"] = self.offset.into();
        payload["limit"] = source_archive::PAGE.into();
        let query = "replica.board";
        let data=self.data.get(ui,worker,(identity.clone(),self.offset),move|ws|{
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
        let records = rows(&data["tasks"]);
        let was = self.offset;
        pager(ui, data, records.len(), &mut self.offset, &mut self.pages);
        if self.offset != was {
            self.page_changed = true;
            ui.ctx().request_repaint();
            return None;
        }
        if records.is_empty() {
            tag(ui, "沒有可顯示的任務。可在「檔案清單」核對原始文件。");
        }
        for record in records {
            let open = panel(ui)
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
                    for (field, title) in [
                        ("result_summary", "成果摘要"),
                        ("deferred_reason", "延後原因"),
                    ] {
                        if !text(&record[field]).is_empty() {
                            ui.strong(title);
                            ui.label(text(&record[field]));
                        }
                    }
                    if let Some(skill) = record["owner_skill"].as_str().filter(|s| !s.is_empty()) {
                        tag(ui, &format!("負責技能 · {skill}"));
                    }
                    if !rows(&record["dependencies"]).is_empty() {
                        let deps = rows(&record["dependencies"])
                            .iter()
                            .map(text)
                            .collect::<Vec<_>>()
                            .join("、");
                        tag(ui, &format!("依賴任務 · {deps}"));
                    }
                    if record["details_truncated"] == true {
                        tag(ui, "已截短，請核對原檔。");
                    }
                    let path = text(&record["source_path"]);
                    (!path.is_empty() && ui.button(format!("核對原檔 · {path}")).clicked())
                        .then_some(path)
                })
                .inner;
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
