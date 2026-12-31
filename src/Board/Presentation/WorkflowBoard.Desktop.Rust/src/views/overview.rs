//! An overview is requested explicitly and owned by the window. One small
//! batch at a time lets a product switch overtake a long directory scan.
use super::{Duration, RED, ScrollArea, Ui, Window, Worker, panel, tag};
use board_composition::{
    ProductOverview, collaboration::ActiveWorkflow, product_registry::Product,
};
use std::sync::mpsc::{Receiver, TryRecvError};
use uuid::Uuid;

type Batch = Vec<crate::workspace::Result<ProductOverview>>;

#[derive(Default)]
pub(crate) struct Model {
    reading: Option<Receiver<Batch>>,
    rows: Vec<Option<(usize, usize)>>,
    active: Vec<(usize, ActiveWorkflow)>,
    count: usize,
    failed: usize,
    disconnected: bool,
}

enum Open {
    Backlog(Uuid),
    Work(Uuid, Option<String>),
    Close,
}

fn name(product: &Product) -> String {
    format!(
        "{} · {}",
        product.name,
        super::products::short(&product.id.to_string())
    )
}
fn counts(all: usize, active: usize) -> String {
    format!("工作流 {all} 筆 · 進行中 {active} 筆")
}

impl Model {
    fn load(&mut self, ui: &mut Ui, worker: &Worker, products: &[Product]) {
        if let Some(read) = &self.reading {
            match read.try_recv() {
                Ok(group) => {
                    self.reading = None;
                    for report in group {
                        let i = self.rows.len();
                        match report {
                            Ok(summary) if summary.product_id == products[i].id => {
                                self.count += summary.workflow_count;
                                self.rows.push(Some((
                                    summary.workflow_count,
                                    summary.active_workflows.len(),
                                )));
                                self.active.extend(
                                    summary
                                        .active_workflows
                                        .into_iter()
                                        .map(|active| (i, active)),
                                );
                            }
                            _ => {
                                self.failed += 1;
                                self.rows.push(None);
                            }
                        }
                    }
                    if self.rows.len() == products.len() {
                        self.active
                            .sort_by(|a, b| b.1.updated_at.cmp(&a.1.updated_at));
                    }
                }
                Err(TryRecvError::Empty) => (),
                Err(TryRecvError::Disconnected) => {
                    self.disconnected = true;
                    self.reading = None;
                }
            }
        }
        if !self.disconnected && self.rows.len() < products.len() {
            if self.reading.is_none() {
                let ids = products[self.rows.len()..]
                    .iter()
                    .take(12)
                    .map(|p| p.id)
                    .collect::<Vec<_>>();
                self.reading =
                    Some(worker.schedule(move |work| {
                        ids.into_iter().map(|id| work.overview(id)).collect()
                    }));
            }
            ui.ctx().request_repaint_after(Duration::from_millis(16));
        }
    }
    fn render(&self, ui: &mut Ui, products: &[Product]) -> Option<Open> {
        let mut next = None;
        ui.horizontal_wrapped(|ui| {
            ui.heading("工作總覽");
            if ui.button("返回目前產品").on_hover_text("Esc").clicked()
                || ui.input_mut(|i| {
                    i.consume_key(eframe::egui::Modifiers::NONE, eframe::egui::Key::Escape)
                })
            {
                next = Some(Open::Close);
            }
        });
        let total = products.len();
        let completed = self.rows.len();
        if self.disconnected {
            ui.colored_label(RED, "工作區已中斷，請重新開啟。");
        }
        if self.failed > 0 || self.disconnected {
            ui.colored_label(
                RED,
                format!(
                    "統計僅涵蓋讀取成功的 {} / {total} 個產品",
                    completed - self.failed
                ),
            );
        } else {
            tag(ui, &format!("已讀取 {completed} / {total} 個產品"));
        }
        if self.reading.is_some() {
            ui.spinner();
            return next;
        }
        ui.strong(counts(self.count, self.active.len()));
        ScrollArea::vertical().id_salt("overview").show(ui, |ui| {
            if !self.active.is_empty() {
                ui.heading("進行中的工作");
            } else if self.failed == 0 && !self.disconnected {
                tag(ui, "目前沒有進行中的工作。");
            }
            for (index, work) in &self.active {
                let product = &products[*index];
                let Some(key) = work.workflow_ref["workflow_id"].as_str() else {
                    continue;
                };
                ui.push_id((product.id, key), |ui| {
                    panel(ui).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let owner = name(product);
                        tag(ui, &format!("{owner} · {key}"));
                        let open = ui.button(format!("繼續工作 · {}", work.title));
                        ui.ctx().accesskit_node_builder(open.id, |node| {
                            node.set_description(format!("{owner}　{key}"))
                        });
                        if open.clicked() {
                            next = Some(Open::Work(product.id, Some(key.into())));
                        }
                        tag(
                            ui,
                            &format!(
                                "關聯 {} · 受阻 {} · 待決 {}",
                                work.pbi_count,
                                work.blocked_tasks.len(),
                                work.pending_decisions.len()
                            ),
                        );
                        for (kind, items) in [
                            ("受阻", &work.blocked_tasks),
                            ("待決", &work.pending_decisions),
                        ] {
                            for row in items {
                                ui.label(format!(
                                    "{kind} · {}",
                                    row["title"].as_str().unwrap_or_default()
                                ));
                            }
                        }
                        tag(ui, &work.updated_at);
                    });
                });
            }
            ui.heading("各產品");
            for (product, summary) in products.iter().zip(&self.rows) {
                ui.push_id(product.id, |ui| {
                    let title = name(product);
                    ui.horizontal_wrapped(|ui| {
                        if ui.button(format!("需求 · {title}")).clicked() {
                            next = Some(Open::Backlog(product.id));
                        }
                        if ui.button(format!("工作流 · {title}")).clicked() {
                            next = Some(Open::Work(product.id, None));
                        }
                    });
                    if let Some((all, active)) = summary {
                        tag(ui, &counts(*all, *active));
                    } else {
                        ui.colored_label(RED, "讀取失敗，請重新整理。其他產品仍可使用。");
                    }
                    ui.separator();
                });
            }
        });
        next
    }
}

pub(super) fn show(ui: &mut Ui, state: &mut Window, worker: &Worker) {
    if state.busy() {
        ui.spinner();
        return;
    }
    let Some(model) = &mut state.overview else {
        return;
    };
    model.load(ui, worker, &state.data.products);
    let Some(target) = model.render(ui, &state.data.products) else {
        return;
    };
    state.overview = None;
    let (id, mut page) = match target {
        Open::Close => {
            state.focus_product = true;
            ui.ctx().request_repaint();
            return;
        }
        Open::Backlog(id) => (id, crate::product::Pane::recover(id, true)),
        Open::Work(id, work) => (id, crate::product::Pane::work(id, work)),
    };
    if let Some(pending) = state.data.unfinished.get(&id) {
        page = crate::product::Pane::recover(id, pending.planning > 0);
    }
    state.selected = Some(id);
    state.product = page;
    state.planning = Default::default();
    state.focus_product = true;
    state.error = None;
    state.notice.clear();
    ui.ctx().request_repaint();
}
