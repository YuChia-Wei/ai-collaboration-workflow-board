use super::*;
use serde_json::json;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Pinned {
    key: Value,
    title: String,
    origin: String,
}
impl Pinned {
    pub(super) fn card(card: &board_composition::product_backlog::Item) -> Self {
        Self::native(&card.id.to_string(), &card.title, &card.source_version)
    }
    fn same_source(&self, other: &Self) -> bool {
        ["source", "item_id", "repository_id", "issue_id"]
            .iter()
            .all(|key| self.key[*key] == other.key[*key])
    }
    fn current(&self, data: &PlanningSnapshot) -> bool {
        if self.key["source"] == "native" {
            let Ok(id) = text(&self.key["item_id"]).parse::<Uuid>() else {
                return false;
            };
            data.plan.backlog.items.iter().any(|card| {
                card.id == id
                    && card.source_version == self.key["source_version"]
                    && card.title == self.title
            })
        } else {
            data.catalog.observation.pbis.iter().any(|p| {
                self.key["repository_id"] == p.repository_id
                    && self.key["issue_id"] == p.issue_id
                    && self.key["source_version"] == p.source_version
                    && self.title == p.title
            })
        }
    }
    fn native(id: &str, title: &str, version: &str) -> Self {
        Self {
            key: json!({"source":"native","item_id":id,"source_version":version}),
            title: title.into(),
            origin: format!("本機 · {}", id.chars().take(8).collect::<String>()),
        }
    }
    pub(super) fn observed(p: &board_composition::source_observation::ObservedPbi) -> Self {
        Self::external(
            &p.repository_id,
            &p.issue_id,
            Some(p.number),
            &p.title,
            &p.source_version,
        )
    }
    fn external(repo: &str, id: &str, number: Option<i64>, title: &str, version: &str) -> Self {
        let mut origin = format!("觀察 · {repo} / {id}");
        if let Some(n) = number {
            origin.push_str(&format!(" #{n}"));
        }
        Self {
            key: json!({"repository_id":repo,"issue_id":id,"source_version":version}),
            title: title.into(),
            origin,
        }
    }
    pub(super) fn saved(item: &Value) -> Self {
        let title = text(&item["title"]);
        let version = text(&item["source_version"]);
        if item["source"] == "native" {
            Self::native(text(&item["item_id"]), title, version)
        } else {
            Self::external(
                text(&item["repository_id"]),
                text(&item["issue_id"]),
                item["number"].as_i64(),
                title,
                version,
            )
        }
    }
    fn label(&self) -> String {
        format!(
            "{}  ·  {}  ·  版本 {}",
            self.title,
            self.origin,
            text(&self.key["source_version"])
        )
    }
    pub(super) fn show(&self, ui: &mut Ui) {
        ui.label(self.label());
    }
}

#[derive(Default)]
struct Choices {
    page: usize,
    indices: Vec<usize>,
    filter: String,
    revisions: Option<(i32, i32, i64)>,
}

/// Resolve only the visible choices. Saved selections must come from the
/// workflow's original snapshots even if the catalog has changed since.
enum Options<'a> {
    Current(&'a PlanningSnapshot),
    Saved(&'a [Value]),
}
impl Options<'_> {
    fn len(&self) -> usize {
        match self {
            Self::Current(data) => {
                data.plan.backlog.items.len() + data.catalog.observation.pbis.len()
            }
            Self::Saved(pbis) => pbis.len(),
        }
    }
    fn pin(&self, index: usize) -> Pinned {
        match self {
            Self::Current(data) => {
                let cards = &data.plan.backlog.items;
                if let Some(card) = cards.get(index) {
                    Pinned::card(card)
                } else {
                    Pinned::observed(&data.catalog.observation.pbis[index - cards.len()])
                }
            }
            Self::Saved(pbis) => Pinned::saved(&pbis[index]),
        }
    }
}
impl Choices {
    fn filter(&mut self, options: &Options<'_>, filter: &str, revisions: (i32, i32, i64)) -> bool {
        if self.revisions == Some(revisions) && self.filter == filter {
            return false;
        }
        self.indices.clear();
        self.filter = filter.into();
        self.revisions = Some(revisions);
        self.page = 0;
        let query = board_wire::OrdinalQuery::new(filter.trim());
        self.indices.extend((0..options.len()).filter(|&index| {
            if query.is_empty() {
                return true;
            }
            let p = options.pin(index);
            query.matches(&p.label()) || query.matches(text(&p.key["item_id"]))
        }));
        true
    }
}

pub(super) struct Links {
    kind: &'static str,
    workflow: String,
    revision: i64,
    title: String,
    goal: String,
    filter: String,
    choices: Choices,
    selected: Vec<Pinned>,
    anchor: Option<Box<Pinned>>,
    stale: bool,
    review: bool,
}
impl Links {
    pub(super) fn new() -> Self {
        Self {
            kind: "workflow.create",
            workflow: format!("work-{}", &Uuid::new_v4().to_string()[..8]),
            revision: 0,
            title: String::new(),
            goal: String::new(),
            filter: String::new(),
            choices: Choices::default(),
            selected: vec![],
            anchor: None,
            stale: false,
            review: false,
        }
    }
    pub(super) fn anchored(pin: Pinned) -> Self {
        Self {
            anchor: Some(Box::new(pin.clone())),
            selected: vec![pin],
            workflow: format!("work-{}", Uuid::new_v4().simple()),
            ..Self::new()
        }
    }
    pub(super) fn anchored_creation(&self) -> bool {
        self.anchor.is_some()
    }
    pub(super) fn change(work: &Value, remove: bool) -> Self {
        Self {
            kind: if remove {
                "workflow.unlink"
            } else {
                "workflow.link"
            },
            workflow: text(&work["workflow_id"]).into(),
            revision: work["revision"].as_i64().unwrap_or_default(),
            title: text(&work["title"]).into(),
            goal: text(&work["goal"]).into(),
            ..Self::new()
        }
    }
    pub(super) fn reject(&mut self, reason: &str) {
        self.stale = matches!(
            reason,
            "revision_conflict"
                | "pbi_version_conflict"
                | "pbi_not_linked"
                | "pbi_already_linked"
                | "pbi_not_found"
        );
        self.review = false;
    }
    fn command(&self, product: Uuid) -> Intent {
        let keys: Vec<_> = self.selected.iter().map(|p| &p.key).collect();
        let mut payload = json!({"type":self.kind,"expectedRevision":self.revision,"pbis":keys});
        if self.kind == "workflow.create" {
            payload["title"] = self.title.trim().into();
            payload["goal"] = self.goal.trim().into();
        }
        Intent::Link {
            product,
            workflow: self.workflow.clone(),
            operation: Uuid::new_v4().to_string(),
            payload,
        }
    }
    fn options(&mut self, ui: &mut Ui, data: &PlanningSnapshot, current: Option<&Value>) {
        let remove = self.kind == "workflow.unlink";
        let source = if remove {
            Options::Saved(current.map_or(&[], |row| rows(&row["pbis"])))
        } else {
            Options::Current(data)
        };
        let last = self.choices.page;
        let revisions = (
            data.plan.backlog.revision,
            data.catalog.revision,
            current
                .and_then(|row| row["revision"].as_i64())
                .unwrap_or_default(),
        );
        if !self.filter.is_empty() && ui.button("清除需求篩選").clicked() {
            self.filter.clear();
        }
        let reset = self.choices.filter(&source, &self.filter, revisions);
        let total = self.choices.indices.len();
        if total == 0 {
            tag(
                ui,
                if source.len() == 0 {
                    "尚無可選取的項目，請先建立需求或記錄觀察。"
                } else {
                    "沒有符合篩選的需求。"
                },
            );
            return;
        }
        let range = ui
            .horizontal_wrapped(|ui| {
                tag(ui, &format!("符合 {total} 項"));
                crate::views::page(ui, "需求", &mut self.choices.page, total, 10)
            })
            .inner;
        if self.selected.len() >= 30 {
            tag(ui, "已達選取上限，請先取消一項再選擇其他需求。");
        }
        let mut list = ScrollArea::vertical()
            .id_salt("options")
            .max_height(185.)
            .animated(false);
        if reset || last != self.choices.page {
            list = list.vertical_scroll_offset(0.);
        }
        list.show(ui, |ui| {
            for &index in &self.choices.indices[range] {
                let item = source.pin(index);
                let mut checked = self.selected.contains(&item);
                let enabled = checked || self.selected.len() < 30;
                let response = ui
                    .push_id(index, |ui| {
                        ui.add_enabled(enabled, egui::Checkbox::new(&mut checked, item.label()))
                    })
                    .inner;
                if let Some(id) = item.key["item_id"].as_str() {
                    ui.ctx().accesskit_node_builder(response.id, |node| {
                        node.set_description(format!("本機需求 {id}"))
                    });
                }
                if response.changed() {
                    if checked {
                        self.selected.push(item)
                    } else {
                        self.selected.retain(|p| p != &item)
                    }
                }
            }
        });
    }
    fn reset(&mut self, current: Option<&Value>) {
        self.stale = false;
        self.selected.clear();
        if self.kind != "workflow.create"
            && let Some(w) = current
        {
            self.revision = w["revision"].as_i64().unwrap_or_default();
        }
    }
    pub(super) fn show(&mut self, ui: &mut Ui, data: &PlanningSnapshot) -> Option<Intent> {
        let create = self.kind == "workflow.create";
        let remove = self.kind == "workflow.unlink";
        let action = if create {
            "建立工作流"
        } else if remove {
            "解除關聯"
        } else {
            "補連需求"
        };
        let current = data
            .workflows
            .iter()
            .find(|w| w["workflow_id"] == self.workflow);
        if !self.stale && !remove && self.selected.iter().any(|p| !p.current(data)) {
            self.stale = true;
            self.review = false;
        }
        ui.heading(action);
        if create && !self.review {
            field(ui, "工作名稱", &mut self.title);
            area(ui, "目的", &mut self.goal);
            if self.anchor.is_none() {
                field(ui, "識別碼（英數開頭，可加 . _ -）", &mut self.workflow);
            }
        } else {
            ui.strong(&self.title);
            ui.label(&self.goal);
            if self.anchor.is_none() {
                tag(ui, &format!("{} · 修訂 {}", self.workflow, self.revision));
            }
        }
        if self.stale {
            if self.anchor.is_some() {
                ui.label("原先選取的需求已變更，請重新核對後再選取。");
            }
            ui.label("先前選取");
            for item in &self.selected {
                item.show(ui)
            }
            if ui.button("清除舊選取，改從最新版本選擇").clicked() {
                self.reset(current)
            }
            return None;
        }
        if self.review {
            ui.strong(format!("核對選取的 {} 項", self.selected.len()));
            for item in &self.selected {
                item.show(ui)
            }
            if self.selected.is_empty() {
                ui.label("建立後可再補連需求。");
            }
            if remove {
                ui.label("保留歷史紀錄與原始卡片。");
            }
            if ui.add(primary(&format!("確認{action}"))).clicked() {
                return Some(self.command(data.product.id));
            }
            if ui.button("返回修改").clicked() {
                self.review = false
            }
            return None;
        }
        ui.horizontal_wrapped(|ui| {
            ui.strong(if remove {
                "從已固定的版本選取"
            } else {
                "選擇需求"
            });
            tag(ui, &format!("已選 {} / 30", self.selected.len()));
            search(ui, &mut self.filter, "搜尋來源與標題", 190.);
        });
        self.options(ui, data, current);
        let included = self
            .anchor
            .as_ref()
            .is_none_or(|pin| self.selected.iter().any(|p| pin.same_source(p)));
        if !included {
            tag(
                ui,
                "請選取原需求的目前版本，或取消後從工作流清單建立其他工作。",
            );
        }
        let ready = if create {
            !self.title.trim().is_empty()
                && !self.goal.trim().is_empty()
                && board_wire::identifier(&self.workflow)
        } else {
            !self.selected.is_empty()
        };
        if ui
            .add_enabled(
                included && ready && self.selected.len() <= 30,
                primary("核對所選版本"),
            )
            .clicked()
        {
            self.review = true
        }
        None
    }
}
