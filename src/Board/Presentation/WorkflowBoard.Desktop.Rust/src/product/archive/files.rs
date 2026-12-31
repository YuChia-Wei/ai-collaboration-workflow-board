use super::*;
use crate::workspace::{Error, Workspace};
use serde_json::json;

struct Entry {
    path: String,
    size: u64,
    digest: String,
}
impl Entry {
    fn document(&self) -> bool {
        self.path.starts_with("documents/") || self.path.starts_with("docs/")
    }
}

/// The source manifest is limited to 1,000 entries and 240 KB. Search the full
/// directory, including later pages, without loading any file bodies.
fn directory(ws: &Workspace, product: Uuid, id: &Identity, hash: &str) -> Result<Vec<Entry>> {
    let mut files = Vec::new();
    loop {
        let mut payload = id.payload();
        payload["offset"] = files.len().into();
        payload["limit"] = source_archive::PAGE.into();
        let answer = ws.replica(&json!({
            "service_contract_version":source_archive::PROFILE,"schema_version":"1.0",
            "project_ref":{"store_id":"local","namespace":"personal","project_id":product},
            "query":"replica.manifest","payload":payload
        }))?;
        let items = answer["files"].as_array().ok_or(Error::Mismatch)?;
        if answer["manifest_hash"] != hash
            || answer["offset"] != files.len()
            || files.len() + items.len() > source_archive::FILES
        {
            return Err(Error::Mismatch);
        }
        for item in items {
            files.push(Entry {
                path: item["path"].as_str().ok_or(Error::Mismatch)?.to_owned(),
                digest: item["sha256"].as_str().ok_or(Error::Mismatch)?.to_owned(),
                size: item["size"].as_u64().ok_or(Error::Mismatch)?,
            });
        }
        if answer["has_more"] == false && answer["total"] == files.len() {
            return Ok(files);
        }
        if items.is_empty() || answer["has_more"] != true {
            return Err(Error::Mismatch);
        }
    }
}

#[derive(Default)]
pub(super) struct Files {
    data: Read<Identity, Vec<Entry>>,
    filter: String,
    documents: bool,
    offset: usize,
    history: Vec<usize>,
}

impl Files {
    pub fn show(
        &mut self,
        ui: &mut Ui,
        worker: &Worker,
        product: Uuid,
        v: &VersionInfo,
    ) -> Option<Document> {
        let files = self.data.get(ui, worker, v.identity.clone(), {
            let id = v.identity.clone();
            let hash = v.hash.clone();
            move |ws| directory(ws, product, &id, &hash)
        })?;
        let docs = files.iter().filter(|f| f.document()).count();
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            changed |= search(
                ui,
                &mut self.filter,
                "搜尋檔名或路徑",
                (ui.available_width() - 112.).clamp(116., 295.),
            );
            if ui
                .add_enabled(!self.filter.is_empty(), Button::new("清除檔名"))
                .clicked()
            {
                self.filter.clear();
                changed = true;
            }
            if docs > 0 {
                changed |= ui
                    .checkbox(&mut self.documents, format!("文件目錄 · {docs}"))
                    .on_hover_text("只看 documents/ 與 docs/ 底下的檔案")
                    .changed();
            }
        });
        if changed {
            self.history.clear();
            self.offset = 0;
        }
        let query = self.filter.trim();
        let term = board_wire::OrdinalQuery::new(query);
        let matching: Vec<_> = files
            .iter()
            .filter(|f| {
                (!self.documents || f.document()) && (query.is_empty() || term.matches(&f.path))
            })
            .collect();
        let total = matching.len();
        let start = self.offset.min(total);
        let end = (start + source_archive::PAGE).min(total);
        let page = json!({"offset":start,"total":total,"has_more":end<total});
        pager(ui, &page, end - start, &mut self.offset, &mut self.history);
        if self.offset != start {
            ui.ctx().request_repaint();
            return None;
        }
        for entry in &matching[start..end] {
            if ui
                .add(Button::new(format!("{}　{} B", entry.path, entry.size)).wrap())
                .on_hover_text(&entry.digest)
                .clicked()
            {
                return Some(Document::Copy {
                    product,
                    identity: v.identity.clone(),
                    path: entry.path.clone(),
                });
            }
        }
        None
    }
}
