use super::*;
use board_composition::{
    Operation, now,
    source_observation::{Catalog, Observation, ObservedPbi},
};

const COVERAGE: &[(&str, &str)] = &[
    ("partial", "部分"),
    ("complete", "完整"),
    ("stale", "過期"),
    ("unknown", "未知"),
];

fn coverage(c: &str) -> &str {
    COVERAGE
        .iter()
        .find(|(key, _)| *key == c)
        .map_or("未知", |(_, s)| s)
}

pub(super) fn header(current: &Catalog) -> String {
    let data = &current.observation;
    let qualifier = if data.coverage == "complete" {
        "筆"
    } else {
        "筆可見，總數未確認"
    };
    format!(
        "外部觀察 · {} · {} {qualifier} · 修訂 {}",
        coverage(&data.coverage),
        data.pbis.len(),
        current.revision
    )
}

fn catalog(ui: &mut Ui, current: &Catalog) {
    let data = &current.observation;
    ui.collapsing(header(current), |ui| {
        tag(
            ui,
            "手動記錄當時看見的資料。這不會變更來源、需求卡或工作流的已選版本。",
        );
        if let Some(at) = &data.observed_at {
            tag(ui, at)
        }
        for p in &data.pbis {
            ui.label(format!(
                "{} #{}　{} · {} · {}",
                p.repository_id, p.number, p.title, p.source_version, p.issue_state
            ));
            tag(
                ui,
                &format!(
                    "{} · {} · {}",
                    p.issue_id,
                    p.project_status.as_deref().unwrap_or("未註明狀態"),
                    p.observed_at
                ),
            );
        }
    });
}

fn fresh() -> ObservedPbi {
    ObservedPbi {
        repository_id: String::new(),
        issue_id: String::new(),
        number: 1,
        title: String::new(),
        source_version: String::new(),
        observed_at: now(),
        issue_state: "open".into(),
        project_status: None,
    }
}

pub(super) struct ObservationForm {
    revision: i32,
    data: Observation,
    selected: Option<usize>,
    status: String,
    stale: bool,
    review: bool,
}

impl ObservationForm {
    pub(super) fn new(catalog: &Catalog) -> Self {
        let mut data = catalog.observation.clone();
        if data.pbis.is_empty() {
            data.pbis.push(fresh());
            data.coverage = "partial".into()
        }
        data.observed_at = Some(now());
        Self {
            revision: catalog.revision,
            status: data.pbis[0].project_status.clone().unwrap_or_default(),
            data,
            selected: Some(0),
            stale: false,
            review: false,
        }
    }
    fn select(&mut self, index: Option<usize>) {
        self.selected = index;
        self.status = index
            .and_then(|i| self.data.pbis[i].project_status.clone())
            .unwrap_or_default();
    }
    pub(super) fn reject(&mut self, reason: &str) {
        self.stale = reason == "revision_conflict";
        self.review = false;
    }
    fn edit(&mut self, ui: &mut Ui) {
        pick(ui, &mut self.data.coverage, COVERAGE);
        field(
            ui,
            "清單觀察時間（UTC）",
            self.data.observed_at.get_or_insert_with(now),
        );
        if ui.button("改用目前時間").clicked() {
            self.data.observed_at = Some(now())
        }
        ui.horizontal_wrapped(|ui| {
            ui.strong("本次保留的項目");
            if ui.button("新增項目").clicked() {
                self.data.pbis.push(fresh());
                self.select(Some(self.data.pbis.len() - 1));
            }
        });
        let mut activate = None;
        ScrollArea::vertical()
            .id_salt("observations")
            .max_height(98.)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for (i, item) in self.data.pbis.iter().enumerate() {
                        if ui
                            .selectable_label(
                                self.selected == Some(i),
                                format!(
                                    "{} · {} / {} #{} · {}",
                                    i + 1,
                                    item.repository_id,
                                    item.issue_id,
                                    item.number,
                                    item.title
                                ),
                            )
                            .clicked()
                        {
                            activate = Some(i)
                        }
                    }
                });
            });
        if activate.is_some() {
            self.select(activate)
        }
        let Some(i) = self.selected else { return };
        let row = &mut self.data.pbis[i];
        ui.columns(2, |cols| {
            field(&mut cols[0], "倉庫識別碼", &mut row.repository_id);
            field(&mut cols[1], "議題識別碼", &mut row.issue_id);
        });
        ui.horizontal_wrapped(|ui| {
            let label = ui.label("議題編號");
            ui.add(egui::DragValue::new(&mut row.number).range(1..=9_007_199_254_740_991_i64))
                .labelled_by(label.id);
            pick(
                ui,
                &mut row.issue_state,
                &[("open", "開啟"), ("closed", "關閉")],
            );
        });
        field(ui, "議題標題", &mut row.title);
        ui.columns(2, |cols| {
            field(&mut cols[0], "來源版本", &mut row.source_version);
            field(&mut cols[1], "專案狀態（選填）", &mut self.status);
        });
        row.project_status = (!self.status.is_empty()).then(|| self.status.clone());
        field(ui, "此項觀察時間（UTC）", &mut row.observed_at);
        ui.horizontal_wrapped(|ui| {
            if ui.button("與本次清單同時觀察").clicked() {
                row.observed_at = self.data.observed_at.clone().unwrap_or_else(now);
            }
        });
        if ui.button("從本次清單移除").clicked() {
            self.data.pbis.remove(i);
            self.select((!self.data.pbis.is_empty()).then_some(0));
        }
    }
    fn review_rows(&self, ui: &mut Ui) {
        ScrollArea::vertical()
            .id_salt("observation-review")
            .max_height(250.)
            .show(ui, |ui| {
                for p in &self.data.pbis {
                    ui.label(format!(
                        "{} / {} #{} · {} · {} · {}",
                        p.repository_id,
                        p.issue_id,
                        p.number,
                        p.title,
                        p.source_version,
                        p.issue_state
                    ));
                    tag(ui, &p.observed_at);
                }
            });
    }
    pub(super) fn show(&mut self, ui: &mut Ui, data: &PlanningSnapshot) -> Option<Intent> {
        ui.heading("更新外部觀察");
        ui.label("將替換整份觀察清單。請保留仍要參考的項目，已固定的工作流不受影響。");
        if self.stale {
            ui.strong("其他視窗已更新清單");
            catalog(ui, &data.catalog);
            ui.label("目前的草稿");
            self.review_rows(ui);
            if ui.button("捨棄草稿，載入最新清單").clicked() {
                *self = Self::new(&data.catalog);
            }
            return None;
        }
        if self.review {
            ui.strong(format!(
                "{} · {} 項 · 取代修訂 {}",
                coverage(&self.data.coverage),
                self.data.pbis.len(),
                self.revision
            ));
            self.review_rows(ui);
            if ui.add(primary("確認替換清單")).clicked() {
                return Some(Intent::Observe(Operation {
                    product_id: data.product.id,
                    operation_id: Uuid::new_v4(),
                    actor: "local-owner".into(),
                    expected_revision: self.revision,
                    change: self.data.clone().into(),
                }));
            }
            if ui.button("返回修改").clicked() {
                self.review = false
            }
        } else {
            self.edit(ui);
            let valid = self.data.validate().is_ok();
            if !valid {
                tag(
                    ui,
                    "請填妥每一筆的來源與版本，倉庫和議題的組合不可重複。時間格式如 2026-12-01T12:00:00.000Z。",
                )
            }
            if ui.add_enabled(valid, primary("核對清單")).clicked() {
                self.review = true
            }
        }
        None
    }
}
