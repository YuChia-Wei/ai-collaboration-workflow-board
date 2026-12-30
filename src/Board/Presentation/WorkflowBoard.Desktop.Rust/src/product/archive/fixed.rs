use super::*;
use source_archive::fixed::Filter;
type Selection = (String, String, String);

#[derive(Default)]
pub(super) struct Catalog {
    chooser: Chooser,
    root: Option<PathBuf>,
    query: String,
    search: String,
    offset: usize,
    pages: Vec<usize>,
    catalog: Read<(PathBuf, String, usize), Value>,
    selected: Option<Selection>,
    row: Read<Selection, Value>,
}
impl Catalog {
    pub fn refresh(&mut self) {
        self.catalog = Read::default();
        self.row = Read::default()
    }
    fn reset(&mut self) {
        self.refresh();
        self.offset = 0;
        self.pages.clear();
        self.selected = None;
    }
    pub fn show(&mut self, ui: &mut Ui, worker: &Worker) -> Option<Document> {
        tag(
            ui,
            "讀取含 active.json 的固定資料集。只在這個視窗查閱，不寫入產品。",
        );
        if let Some(root) = self.chooser.show(ui, "目錄路徑", Mode::Folder)
            && ui.button("開啟唯讀目錄").clicked()
        {
            self.root = Some(root);
            self.reset();
        }
        let root = self.root.clone()?;
        ui.monospace(format!("已開啟　{}", root.display()));
        field(ui, "目錄關鍵字", &mut self.search);
        if ui.button("搜尋目錄").clicked() {
            self.query = self.search.trim().into();
            self.reset();
        }
        let filter = Filter {
            q: self.query.clone(),
            offset: i32::try_from(self.offset).ok(),
            limit: Some(30),
            ..Default::default()
        };
        let dir = root.clone();
        let page = self.catalog.get(
            ui,
            worker,
            (dir.clone(), self.query.clone(), self.offset),
            move |_| {
                let catalog = fixed_catalog(Some(dir));
                let state = catalog.status()?;
                if state["available"] != true {
                    return Ok(state);
                }
                Ok(catalog.list(&filter)?)
            },
        )?;
        if page["available"] != true {
            ui.colored_label(RED, format!("找不到完整目錄 · {}", text(&page["reason"])));
            return None;
        }
        let dataset = text(&page["dataset"]);
        ui.monospace(dataset);
        if page["raw_fallback"] == true {
            ui.colored_label(RED, "目錄僅部分解讀，請核對原文及缺漏。");
        }
        let list = rows(&page["items"]);
        let offset = self.offset;
        pager(ui, page, list.len(), &mut self.offset, &mut self.pages);
        if self.offset != offset {
            self.selected = None;
            return None;
        }
        ScrollArea::vertical()
            .id_salt("catalog")
            .max_height(175.)
            .show(ui, |ui| {
                for item in list {
                    let repo = text(&item["source"]["repo"]);
                    let workflow = text(&item["id"]);
                    let key = (dataset.to_owned(), repo.to_owned(), workflow.to_owned());
                    if ui
                        .selectable_label(
                            self.selected.as_ref() == Some(&key),
                            format!("{repo} / {workflow} · {}", text(&item["title"])),
                        )
                        .clicked()
                    {
                        self.selected = Some(key);
                    }
                }
            });
        let key = self.selected.clone()?;
        if key.0 != dataset {
            ui.colored_label(RED, "資料集已更換，請重新選擇。");
            return None;
        }
        let dir = root.clone();
        let row = self.row.get(ui, worker, key.clone(), move |_| {
            Ok(fixed_catalog(Some(dir)).detail(&key.0, &key.1, &key.2)?)
        })?;
        ui.separator();
        ui.heading(text(&row["title"]));
        if row["projection_missing"] == true {
            ui.colored_label(RED, "工作摘要不完整，請參考原檔。");
        }
        ui.label(format!(
            "來源狀態　{}　{}",
            text(&row["status"]),
            text(&row["goal"])
        ));
        for item in rows(&row["work_items"]) {
            ui.label(format!(
                "{} · {}　{}",
                text(&item["id"]),
                text(&item["title"]),
                text(&item["status"])
            ));
        }
        ui.strong("文件與修訂");
        let Some(docs) = row["documents"].as_object().filter(|m| !m.is_empty()) else {
            tag(ui, "未列出任何文件。");
            return None;
        };
        for (id, document) in docs {
            let name = document["name"].as_str().unwrap_or(id);
            if document["binary_reference"] == true {
                ui.label(format!("{name} · 外部二進位參照，未保存原檔"));
                continue;
            }
            let versions = rows(&document["revisions"]);
            if versions.is_empty() {
                ui.label(format!("{name} · 缺少修訂"));
                continue;
            }
            for version in versions {
                let Some(revision) = version["revision"]
                    .as_i64()
                    .and_then(|v| i32::try_from(v).ok())
                else {
                    continue;
                };
                if ui.button(format!("{name} · 修訂 {revision}")).clicked() {
                    return Some(Document::Fixed {
                        root,
                        dataset: dataset.into(),
                        repo: text(&row["source"]["repo"]).into(),
                        workflow: text(&row["id"]).into(),
                        document: id.clone(),
                        revision,
                        hash: text(&version["hash"]).into(),
                    });
                }
            }
        }
        None
    }
}
