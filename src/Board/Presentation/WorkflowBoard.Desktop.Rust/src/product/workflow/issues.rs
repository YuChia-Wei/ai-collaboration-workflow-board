//! A catalog entry and a workflow selection have different lifetimes. Keep
//! offsets into one immutable read instead of copying every earlier version.
use super::*;
use board_composition::{collaboration::SupportingWork, source_observation::ObservedPbi};
use std::collections::BTreeMap;

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct IssueId {
    repository: String,
    issue: String,
}

impl IssueId {
    pub(super) fn saved(item: &Value) -> Option<Self> {
        Some(Self {
            repository: item["repository_id"].as_str()?.into(),
            issue: item["issue_id"].as_str()?.into(),
        })
    }
    fn current(item: &ObservedPbi) -> Self {
        Self {
            repository: item.repository_id.clone(),
            issue: item.issue_id.clone(),
        }
    }
}

struct Event {
    work: usize,
    event: usize,
    item: usize,
}

impl Event {
    fn values<'a>(&self, data: &'a PlanningSnapshot) -> (&'a Value, &'a Value, &'a Value) {
        let work = &data.workflows[self.work];
        let event = &work["history"][self.event];
        (work, event, &event["pbis"][self.item])
    }
}

#[derive(Default)]
struct Entry {
    current: Option<usize>,
    history: Vec<Event>,
    links: Vec<support::Row>,
    reference: String,
    label: String,
    versioned_title: String,
}

#[derive(Default)]
pub(in crate::product) struct Index {
    entries: BTreeMap<IssueId, Entry>,
    groups: BTreeMap<String, Vec<IssueId>>,
}

impl Index {
    pub(in crate::product) fn build(data: &PlanningSnapshot) -> Self {
        let mut index = Self::default();
        for (i, issue) in data.catalog.observation.pbis.iter().enumerate() {
            index
                .entries
                .entry(IssueId::current(issue))
                .or_default()
                .current = Some(i);
        }
        let mut links = BTreeMap::<_, Vec<_>>::new();
        for (wi, w) in data.workflows.iter().enumerate() {
            for item in rows(&w["pbis"]) {
                if let Some(id) = IssueId::saved(item) {
                    links.entry(id).or_default().push(SupportingWork {
                        workflow_id: text(&w["workflow_id"]).into(),
                        title: text(&w["title"]).into(),
                        status: text(&w["status"]).into(),
                        revision: w["revision"].as_i64().unwrap_or_default(),
                        source_version: text(&item["source_version"]).into(),
                    })
                }
            }
            for (ei, event) in rows(&w["history"]).iter().enumerate() {
                for (pi, item) in rows(&event["pbis"]).iter().enumerate() {
                    if let Some(id) = IssueId::saved(item) {
                        index.entries.entry(id).or_default().history.push(Event {
                            work: wi,
                            event: ei,
                            item: pi,
                        });
                    }
                }
            }
        }
        for (id, entry) in &mut index.entries {
            entry.links = support::named(links.remove(id).unwrap_or_default());
            entry
                .history
                .sort_by(|a, b| text(&b.values(data).1["at"]).cmp(text(&a.values(data).1["at"])));
            let (group, number, title, version) = if let Some(i) = entry.current {
                let item = &data.catalog.observation.pbis[i];
                let group = item
                    .project_status
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
                    .map_or_else(
                        || format!("Issue · {}", item.issue_state),
                        |s| format!("Project · {s}"),
                    );
                (group, item.number, &*item.title, &*item.source_version)
            } else if let Some(latest) = entry.history.first() {
                let (_, _, item) = latest.values(data);
                (
                    "僅在歷史出現".to_owned(),
                    item["number"].as_i64().unwrap_or_default(),
                    text(&item["title"]),
                    text(&item["source_version"]),
                )
            } else {
                continue;
            };
            entry.reference = format!("{} #{number}", id.repository);
            entry.label = format!("查看外部需求 · {} · {title}", entry.reference);
            entry.versioned_title = if entry.current.is_some() {
                format!("{title} · {version}")
            } else {
                format!("工作流保存 · {title} · {version}")
            };
            index.groups.entry(group).or_default().push(id.clone());
        }
        index
    }

    pub(super) fn reference(&self, key: &IssueId) -> &str {
        self.entries
            .get(key)
            .map_or("已無目前觀察", |item| item.reference.as_str())
    }
}

#[derive(Default)]
pub(super) struct Browser {
    pub current: Option<IssueId>,
    filter: String,
    expanded: bool,
}

impl Browser {
    pub(super) fn return_to_list(&mut self) -> bool {
        if self.current.take().is_none() {
            return false;
        }
        self.expanded = true;
        true
    }

    pub(super) fn list(&mut self, ui: &mut Ui, data: &PlanningSnapshot, issues: &Index) {
        let catalog = &data.catalog;
        ui.toggle_value(&mut self.expanded, observation::header(catalog));
        if !self.expanded {
            return;
        }
        if let Some(at) = &catalog.observation.observed_at {
            tag(ui, &format!("清單觀察時間 {at}"));
        }
        tag(ui, "目前筆數僅計本次觀察，工作流的選取歷史另外保留。");
        search(ui, &mut self.filter, "搜尋外部需求", 260.);
        let query = board_wire::OrdinalQuery::new(self.filter.trim());
        let mut shown = 0;
        ScrollArea::vertical()
            .id_salt("issues")
            .max_height(208.)
            .show(ui, |ui| {
                for (name, ids) in &issues.groups {
                    let mut header = false;
                    for id in ids {
                        let entry = &issues.entries[id];
                        if !query.matches(&entry.label)
                            && !query.matches(&entry.versioned_title)
                            && !query.matches(&id.issue)
                        {
                            continue;
                        }
                        if !header {
                            ui.strong(name);
                            header = true;
                        }
                        ui.horizontal_wrapped(|ui| {
                            let view = ui.button(format!("查看外部需求 · {}", entry.reference));
                            ui.ctx().accesskit_node_builder(view.id, |node| {
                                node.set_label(entry.label.as_str());
                                node.set_description(entry.versioned_title.as_str());
                            });
                            if view.clicked() {
                                self.current = Some(id.clone());
                                ui.ctx().request_repaint();
                            }
                            ui.strong(&entry.versioned_title);
                            tag(
                                ui,
                                &format!("{} · 工作流 {} 筆", id.issue, entry.links.len()),
                            );
                        });
                        shown += 1;
                    }
                }
            });
        if shown == 0 {
            tag(
                ui,
                if !self.filter.trim().is_empty() {
                    "找不到符合的議題。"
                } else if catalog.observation.coverage == "complete" {
                    "本次完整觀察沒有議題。"
                } else {
                    "本次沒有可見議題，總數未確認。"
                },
            );
        }
    }
}

impl Flow {
    pub(super) fn issue(
        &mut self,
        ui: &mut Ui,
        data: &PlanningSnapshot,
        issues: &Index,
        key: &IssueId,
    ) {
        if ui.button("返回工作流").clicked() {
            self.browser.return_to_list();
            ui.ctx().request_repaint();
            return;
        }
        tag(ui, &observation::header(&data.catalog));
        let Some(entry) = issues.entries.get(key) else {
            ui.label("此產品查無該項目。");
            return;
        };
        let current = entry.current.map(|i| &data.catalog.observation.pbis[i]);
        panel(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.heading(&entry.reference);
            if let Some(p) = current {
                ui.strong(&p.title);
                tag(
                    ui,
                    &format!(
                        "{} / {} #{} · {} · {} · 版本 {}",
                        p.repository_id,
                        p.issue_id,
                        p.number,
                        p.issue_state,
                        p.project_status.as_deref().unwrap_or("無 Project 狀態"),
                        p.source_version
                    ),
                );
                tag(ui, &format!("觀察時間 {}", p.observed_at));
                if ui.add(primary("從此議題建立工作流")).clicked() {
                    self.origin = Some(Origin::External(key.clone()));
                    self.browser.current = None;
                    self.selected = None;
                    self.form = Some(Form::Link(Links::anchored(Pinned::observed(p))));
                    ui.ctx().request_repaint();
                }
            } else {
                ui.label("目前觀察沒有此議題，以下僅顯示工作流保存的版本。");
            }
            ui.strong(format!("支援這個議題的工作流 {} 筆", entry.links.len()));
            for row in &entry.links {
                if row.show(ui, current.map(|p| p.source_version.as_str())) {
                    self.origin = Some(Origin::External(key.clone()));
                    self.selected = Some(row.work.workflow_id.clone());
                    self.browser.current = None;
                    self.refresh = true;
                }
            }
            ui.separator();
            ui.strong("關聯歷史");
            if entry.history.is_empty() {
                tag(ui, "尚未記錄選取。");
            }
            for event in &entry.history {
                let (work, record, item) = event.values(data);
                ui.strong(format!(
                    "{} · {} · 修訂 {}",
                    action(text(&record["action"])),
                    text(&work["title"]),
                    record["revision"]
                ));
                Pinned::saved(item).show(ui);
                tag(ui, text(&record["at"]));
            }
        });
    }
}
