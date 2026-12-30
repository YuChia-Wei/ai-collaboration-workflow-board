//! A native card can have multiple current workflows. The shared read covers
//! the product so moving between visible cards requires no further disk I/O.
use super::*;
use board_composition::{collaboration::SupportingWork, product_backlog::Item};
use std::collections::HashMap;

pub(super) struct Row {
    label: String,
    pub work: SupportingWork,
}

pub(super) fn named(work: Vec<SupportingWork>) -> Vec<Row> {
    let mut names = HashMap::<String, (usize, usize)>::new();
    for w in &work {
        names.entry(w.title.clone()).or_default().0 += 1;
    }
    work.into_iter()
        .map(|work| {
            let (total, index) = names.get_mut(&work.title).unwrap();
            *index += 1;
            let mut label = format!("開啟工作流 · {}", work.title);
            if *total > 1 {
                label.push_str(&format!("（同名第 {index} 筆）"));
            }
            Row { label, work }
        })
        .collect()
}

#[derive(Default)]
pub(crate) struct Support {
    rows: Read<Uuid, HashMap<Uuid, Vec<Row>>>,
    pub(crate) target: Option<Target>,
}

pub(crate) struct Target {
    card: Uuid,
    action: Action,
}
enum Action {
    Open(String),
    Create(Pinned),
}

impl Support {
    pub(crate) fn show(&mut self, ui: &mut Ui, worker: &Worker, product: Uuid, card: &Item) {
        let Some(index) = self.rows.get(ui, worker, product, move |work| {
            Ok(work
                .supporting_work(product)?
                .into_iter()
                .map(|(id, items)| (id, named(items)))
                .collect())
        }) else {
            return;
        };
        let records = index.get(&card.id).map_or(&[][..], Vec::as_slice);
        ui.horizontal_wrapped(|ui| {
            ui.strong(format!("支援這張卡的工作流 {} 筆", records.len()));
            if ui.button("從此卡建立工作流").clicked() {
                self.target = Some(Target {
                    card: card.id,
                    action: Action::Create(Pinned::card(card)),
                });
            }
        });
        if records.is_empty() {
            return;
        }
        ScrollArea::vertical()
            .id_salt(("support", card.id))
            .max_height(148.)
            .show(ui, |ui| {
                for row in records {
                    let w = &row.work;
                    if row.show(ui, Some(&card.source_version)) {
                        self.target = Some(Target {
                            card: card.id,
                            action: Action::Open(w.workflow_id.clone()),
                        });
                    }
                }
            });
    }
}

impl Row {
    pub(super) fn show(&self, ui: &mut Ui, current: Option<&str>) -> bool {
        let w = &self.work;
        ui.push_id(&w.workflow_id, |ui| {
            ui.horizontal_wrapped(|ui| {
                let open = ui.button(&self.label).clicked();
                tag(
                    ui,
                    &format!("{} · 修訂 {}", execution::state_name(&w.status), w.revision),
                );
                if let Some(version) = current
                    && version != w.source_version
                {
                    tag(
                        ui,
                        &format!("固定版本 {} · 目前版本 {version}", w.source_version),
                    );
                } else {
                    tag(ui, &format!("固定版本 {}", w.source_version));
                }
                open
            })
            .inner
        })
        .inner
    }
}

impl Flow {
    pub(in crate::product) fn follow(target: Target) -> Self {
        let (selected, form) = match target.action {
            Action::Open(workflow) => (Some(workflow), None),
            Action::Create(pin) => (None, Some(Form::Link(Links::anchored(pin)))),
        };
        Self {
            selected,
            form,
            origin: Some(Origin::Card(target.card)),
            ..Self::default()
        }
    }
    pub(super) fn return_to_source(&mut self) {
        match self.origin.take() {
            Some(Origin::Card(card)) => self.open = Some(card),
            Some(Origin::External(key)) => {
                self.browser.current = Some(key);
                self.refresh = true;
            }
            None => (),
        }
        self.created = None;
    }

    pub(super) fn back(&mut self, ui: &mut Ui, data: &PlanningSnapshot, index: &Issues) {
        let label = match self.origin.as_ref() {
            Some(Origin::Card(id)) => data
                .plan
                .backlog
                .items
                .iter()
                .find(|c| c.id == *id)
                .map(|card| format!("返回需求 · {}", card.title)),
            Some(Origin::External(key)) => Some(format!("返回外部需求 · {}", index.reference(key))),
            None => None,
        };
        ui.add_enabled_ui(!self.editing(), |ui| {
            ui.horizontal_wrapped(|ui| {
                if let Some(label) = label
                    && ui.button(label).clicked()
                {
                    self.return_to_source();
                }
                if ui.button("返回工作流").clicked() {
                    self.origin = None;
                    self.created = None;
                    ui.ctx().request_repaint();
                }
            });
        });
    }
}

pub(super) struct Created {
    pub title: String,
    pub workflow: String,
    pub operation: String,
    pub count: usize,
}

impl Created {
    pub fn show(&self, ui: &mut Ui, product: Uuid) -> bool {
        panel(ui)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.strong(format!("已建立工作流並關聯 {} 項需求", self.count));
                let open = ui
                    .add(primary(&format!("開啟工作流 · {}", self.title)))
                    .clicked();
                ui.push_id(&self.operation, |ui| {
                    ui.collapsing("技術資訊", |ui| {
                        ui.monospace(format!(
                            "產品 {product}\n工作流 {}\n操作識別 {}",
                            self.workflow, self.operation
                        ));
                    });
                });
                open
            })
            .inner
    }
}
