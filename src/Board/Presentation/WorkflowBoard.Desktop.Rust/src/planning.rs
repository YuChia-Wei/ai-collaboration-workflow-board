mod cards;
mod editor;

use crate::{
    views::{primary, tag},
    windows::Worker,
    workspace::{Result, Workspace},
};
use board_composition::product_backlog::{Change, Operation, Plan, Receipt, Request};
use editor::Form;
use eframe::egui::{Color32, ScrollArea, Ui};
use std::{
    sync::mpsc::{Receiver, TryRecvError},
    time::Duration,
};
use uuid::Uuid;

#[derive(Default, Clone, Copy, PartialEq)]
enum Tab {
    #[default]
    Backlog,
    Board,
    Calendar,
}
enum Job {
    Read,
    Write(Operation),
    Recover(Operation),
    Retry(Operation),
}
struct Loaded {
    plan: Plan,
    pending: Vec<Operation>,
    answer: Option<(Operation, Option<Receipt>)>,
}

fn execute(work: &Workspace, id: Uuid, job: Job) -> Result<Loaded> {
    let answer = match job {
        Job::Read => None,
        Job::Write(op) => {
            let receipt = work.submit_plan(&op)?;
            Some((op, Some(receipt)))
        }
        Job::Recover(op) => {
            let receipt = work.check_plan(&op)?;
            Some((op, receipt))
        }
        Job::Retry(op) => {
            let receipt = match work.check_plan(&op)? {
                Some(r) => r,
                None => work.submit_plan(&op)?,
            };
            Some((op, Some(receipt)))
        }
    };
    Ok(Loaded {
        plan: work.plan(id)?,
        pending: work.planning_pending(id)?,
        answer,
    })
}

#[derive(Default)]
pub struct Pane {
    product: Option<Uuid>,
    loaded: Option<Plan>,
    queue: Option<Receiver<Result<Loaded>>>,
    pub refresh: bool,
    tab: Tab,
    selected: Option<Uuid>,
    form: Option<Form>,
    kind: String,
    error: Option<String>,
    pending: Vec<Operation>,
    retry: Option<Uuid>,
    conflict: bool,
    search: String,
    jump: bool,
}

impl Pane {
    pub(crate) fn go_to(&mut self, product: Uuid, card: Uuid) {
        *self = Self {
            product: Some(product),
            selected: Some(card),
            kind: "Epic".into(),
            refresh: true,
            jump: true,
            ..Default::default()
        };
    }
    pub fn pending_count(&self, id: Uuid) -> Option<usize> {
        (self.product == Some(id) && self.loaded.is_some() && !self.refresh && self.queue.is_none())
            .then_some(self.pending.len())
    }
    pub fn checking_work(&self) -> bool {
        self.queue.is_none() && !self.pending.is_empty()
    }
    pub fn editing(&self) -> bool {
        self.form.is_some() || !self.pending.is_empty() || self.queue.is_some()
    }
    fn start(&mut self, worker: &Worker, id: Uuid, job: Job) {
        self.error = None;
        self.queue = Some(worker.schedule(move |work| execute(work, id, job)));
    }
    fn receive(&mut self, worker: &Worker) {
        let Some(channel) = &self.queue else { return };
        let result = match channel.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("工作區已中斷，請重新開啟。".into()),
            Ok(r) => r.map_err(|e| e.to_string()),
        };
        self.queue = None;
        match result {
            Err(e) => {
                self.error = Some(e);
                self.loaded = None;
                // Keep input while storage is unavailable. The next read checks
                // the durable journal before allowing another submission.
            }
            Ok(mut loaded) => {
                if let Some((op, answer)) = loaded.answer.take() {
                    if let Some(receipt) = answer {
                        self.retry = None;
                        if receipt.product_id != op.product_id
                            || receipt.operation_id != op.operation_id
                        {
                            self.error = Some("回條目標不符，請核對原操作。".into());
                        } else {
                            loaded.pending.retain(|p| *p != op);
                            if receipt.accepted {
                                self.form = None;
                                if let Change::Create(c) = &op.request.change {
                                    self.selected = Some(c.item_id);
                                }
                            } else {
                                self.error = receipt.error;
                                self.conflict = op.request.expected_revision
                                    != loaded.plan.revision_for(&op.request.change);
                            }
                            self.queue = Some(worker.schedule(move |work| {
                                work.confirm_plan(&op)?;
                                Ok(loaded)
                            }));
                            return;
                        }
                    } else {
                        self.retry = Some(op.operation_id);
                    }
                }
                self.pending = loaded.pending;
                self.loaded = Some(loaded.plan);
            }
        }
    }
    pub fn show(&mut self, ui: &mut Ui, id: Uuid, worker: &Worker) {
        if self.product != Some(id) {
            *self = Self {
                product: Some(id),
                kind: "Epic".into(),
                refresh: true,
                ..Default::default()
            };
        }
        self.receive(worker);
        if self.refresh && self.queue.is_none() {
            self.refresh = false;
            self.start(worker, id, Job::Read);
        }
        if self.queue.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(16));
            ui.spinner();
            return;
        }
        if let Some(e) = &self.error {
            ui.colored_label(Color32::DARK_RED, e);
        }
        let Some(plan) = self.loaded.take() else {
            if ui.button("重讀待辦").clicked() {
                self.start(worker, id, Job::Read)
            }
            return;
        };
        if let Some(op) = self.pending.first() {
            ui.label(format!(
                "待核對 · {} · 預期修訂 {}",
                op.operation_id, op.request.expected_revision
            ));
            if self.retry == Some(op.operation_id) {
                if ui.add(primary("查無回條，重送原操作")).clicked() {
                    self.start(worker, id, Job::Retry(op.clone()))
                }
            } else if ui.button("查詢待辦回條").clicked() {
                self.start(worker, id, Job::Recover(op.clone()))
            }
        } else {
            let mut command = None;
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.tab, Tab::Backlog, "需求待辦");
                ui.selectable_value(&mut self.tab, Tab::Board, "狀態看板");
                ui.selectable_value(&mut self.tab, Tab::Calendar, "Sprint");
                tag(
                    ui,
                    &format!(
                        "待辦 {}    行事曆 {}",
                        plan.backlog.revision, plan.calendar.calendar_revision
                    ),
                );
            });
            ui.separator();
            ScrollArea::vertical()
                .id_salt(("planning", id))
                .show(ui, |ui| {
                    command = match self.tab {
                        Tab::Backlog => self.tree(ui, &plan),
                        Tab::Board => self.board(ui, &plan),
                        Tab::Calendar => self.sprints(ui, &plan),
                    };
                });
            if let Some(form) = &mut self.form {
                let mut cancel = false;
                eframe::egui::Modal::new("edit-planning".into()).show(ui.ctx(), |ui| {
                    ui.set_width(450.);
                    ScrollArea::vertical()
                        .max_height(ui.ctx().content_rect().height() - 80.)
                        .show(ui, |ui| {
                            if let Some(e) = &self.error {
                                ui.colored_label(Color32::DARK_RED, e);
                            }
                            if self.conflict {
                                if ui.button("已核對最新修訂，保留輸入").clicked() {
                                    self.conflict = false;
                                }
                            } else if let Some(c) = form.show(ui, &plan) {
                                command = Some(c)
                            }
                            cancel = ui.button("取消").clicked();
                        });
                });
                if cancel {
                    self.form = None;
                    self.error = None;
                    self.conflict = false;
                }
            }
            if let Some(change) = command {
                let request = Request {
                    expected_revision: plan.revision_for(&change),
                    change,
                };
                let op = Operation {
                    product_id: id,
                    operation_id: Uuid::new_v4(),
                    actor: "local-owner".into(),
                    request,
                };
                self.start(worker, id, Job::Write(op));
            }
        }
        self.loaded = Some(plan);
        if self.queue.is_some() || self.refresh {
            ui.ctx().request_repaint()
        }
    }
    fn sprints(&mut self, ui: &mut Ui, plan: &Plan) -> Option<Change> {
        let settings = plan.calendar.sprint_settings;
        ui.horizontal_wrapped(|ui| {
            if ui.add(primary("新增 Sprint")).clicked() {
                self.form = Some(Form::schedule(settings, None));
            }
            if ui.button("設定預設週期").clicked() {
                self.form = Some(Form::Settings(settings));
            }
            tag(
                ui,
                &format!(
                    "每 {} 週 · 星期 {} 開始",
                    settings.duration_weeks, settings.start_weekday
                ),
            );
        });
        for s in &plan.calendar.sprints {
            ui.horizontal_wrapped(|ui| {
                ui.strong(&s.name);
                ui.monospace(format!("{} – {}", s.start_date, s.end_date));
                tag(
                    ui,
                    &format!(
                        "{} 張卡",
                        plan.backlog
                            .items
                            .iter()
                            .filter(|i| i.sprint_id == Some(s.id))
                            .count()
                    ),
                );
                if ui.button("調整日期").clicked() {
                    self.form = Some(Form::schedule(settings, Some(s)))
                }
            });
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use board_composition::{product_backlog::Create, product_registry as registry};
    use std::time::Instant;
    #[test]
    fn switching_products_discards_an_older_card_read() {
        let dir = tempfile::tempdir().unwrap();
        let work = Workspace::open(dir.path()).unwrap();
        let ids = [Uuid::new_v4(), Uuid::new_v4()];
        for id in ids {
            work.change(&registry::Change {
                action: registry::Action::Create,
                product_id: id,
                request: registry::Request {
                    operation_id: Uuid::new_v4(),
                    expected_revision: 0,
                    name: "門診".into(),
                },
            })
            .unwrap();
        }
        let op = Operation {
            product_id: ids[0],
            operation_id: Uuid::new_v4(),
            actor: "local-owner".into(),
            request: Request {
                expected_revision: 0,
                change: Change::Create(Create {
                    item_id: Uuid::new_v4(),
                    kind: "Epic".into(),
                    title: "只有甲有".into(),
                    ..Default::default()
                }),
            },
        };
        assert!(work.submit_plan(&op).unwrap().accepted);
        work.confirm_plan(&op).unwrap();
        let worker = Worker::start(work);
        let ctx = eframe::egui::Context::default();
        let mut pane = Pane::default();
        let mut draw = |id| {
            let _ = ctx.run(Default::default(), |ctx| {
                eframe::egui::CentralPanel::default().show(ctx, |ui| pane.show(ui, id, &worker));
            });
            pane.loaded.as_ref().map(|p| p.backlog.items.len())
        };
        draw(ids[0]);
        let start = Instant::now();
        for (id, count) in [(ids[1], 0), (ids[0], 1)] {
            loop {
                assert!(start.elapsed() < Duration::from_secs(4));
                if let Some(actual) = draw(id) {
                    assert_eq!(actual, count);
                    break;
                }
            }
        }
    }
}
