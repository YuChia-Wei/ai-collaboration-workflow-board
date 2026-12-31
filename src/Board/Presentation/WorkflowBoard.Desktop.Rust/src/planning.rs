mod agenda;
mod cards;
mod creation;
mod dates;
pub(crate) mod drag;
mod editor;
mod flow;
mod names;
mod relations;
mod tree;

use crate::{
    views::{primary, tag},
    windows::{InFlight, Worker},
    workspace::{Result, Workspace},
};
use board_composition::product_backlog::{Change, Operation, Plan, Receipt, Request};
use editor::Form;
use eframe::egui::{Color32, ScrollArea, Ui};
use std::{sync::mpsc::TryRecvError, time::Duration};
use uuid::Uuid;

// An AccessKit or keyboard activation does not emit a pointer click to dismiss a popup.
fn choice<T: PartialEq>(
    ui: &mut Ui,
    selected: &mut T,
    value: T,
    caption: &str,
) -> eframe::egui::Response {
    let response = ui.selectable_value(selected, value, caption);
    if response.clicked() {
        ui.close();
    }
    response
}

#[derive(Default, Clone, Copy, PartialEq, Eq, Hash)]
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
struct Snapshot {
    names: names::Names,
    plan: Plan,
    pending: Vec<Operation>,
}

struct Loaded {
    // A write can commit even when a later SELECT fails. Preserve the decision
    // until the independent readback catches up with that revision.
    snapshot: Result<Snapshot>,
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
    let snapshot = (|| {
        let plan = work.plan(id)?;
        Ok(Snapshot {
            names: names::Names::for_items(&plan.backlog.items),
            plan,
            pending: work.planning_pending(id)?,
        })
    })();
    Ok(Loaded { snapshot, answer })
}

// Both entry points share the snapshot and journal. Only the controls and
// selection on the product Sprint board are independent of the AI workspace.
#[derive(Default)]
struct SprintBoard {
    active: bool,
    kind: String,
    selected: Option<Uuid>,
    filters: tree::Filters,
}

#[derive(Default)]
pub struct Pane {
    instance: drag::Instance,
    sprint: SprintBoard,
    product: Option<Uuid>,
    loaded: Option<Plan>,
    names: names::Names,
    queue: Option<InFlight<Result<Loaded>>>,
    pub refresh: bool,
    tab: Tab,
    history: Vec<Tab>,
    selected: Option<Uuid>,
    form: Option<Form>,
    kind: String,
    error: Option<String>,
    pending: Vec<Operation>,
    retry: Option<Uuid>,
    awaiting: Option<Box<(Operation, Receipt)>>,
    conflict: bool,
    filters: tree::Filters,
    jump: bool,
    folded: std::collections::HashSet<Uuid>,
    agenda: agenda::Agenda,
    pub(crate) support: crate::product::Support,
    pub(crate) lanes: crate::product::Lanes,
}

impl Pane {
    pub(crate) fn location(&self) -> impl Eq + use<> {
        self.tab
    }
    pub(crate) fn back(&mut self) -> bool {
        if let Some(tab) = self.history.pop() {
            self.tab = tab;
            true
        } else {
            false
        }
    }
    pub(crate) fn go_to(&mut self, product: Uuid, card: &board_composition::product_backlog::Item) {
        *self = Self {
            product: Some(product),
            selected: Some(card.id),
            kind: card.kind.clone(),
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
        self.form.is_some()
            || self.awaiting.is_some()
            || !self.pending.is_empty()
            || self.queue.as_ref().is_some_and(InFlight::blocks_switch)
    }
    fn start(&mut self, worker: &Worker, id: Uuid, job: Job) {
        self.error = None;
        let waiting = if matches!(job, Job::Read) {
            InFlight::Reading
        } else {
            InFlight::Settling
        };
        self.queue = Some(waiting(worker.schedule(move |work| execute(work, id, job))));
    }
    fn receive(&mut self, worker: &Worker) {
        let Some(channel) = &self.queue else { return };
        let result = match channel.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("工作區已中斷，請重新開啟。".into()),
            Ok(r) => r.map_err(|e| e.to_string()),
        };
        self.queue = None;
        let response = match result {
            Ok(loaded) => loaded,
            Err(error) => {
                self.unavailable(error);
                return;
            }
        };
        if let Some((op, answer)) = response.answer {
            self.retry = None;
            match answer {
                Some(receipt)
                    if receipt.product_id == op.product_id
                        && receipt.operation_id == op.operation_id =>
                {
                    self.awaiting = Some(Box::new((op, receipt)));
                }
                Some(_) => {
                    self.unavailable("回條目標不符，請核對原操作。".into());
                    return;
                }
                None => self.retry = Some(op.operation_id),
            }
        }
        let mut snapshot = match response.snapshot {
            Ok(snapshot) => snapshot,
            Err(error) => {
                self.unavailable(error.to_string());
                return;
            }
        };
        if let Some(saved) = self.awaiting.as_deref()
            && snapshot.plan.revision_for(&saved.0.request.change) < saved.1.revision
        {
            self.unavailable("讀到的修訂早於回條，已保留待確認操作。".into());
            return;
        }
        if let Some(saved) = self.awaiting.take() {
            let (op, receipt) = *saved;
            snapshot.pending.retain(|p| *p != op);
            if receipt.accepted {
                self.form = None;
                match &op.request.change {
                    Change::Create(c) => {
                        if self.sprint.active {
                            self.sprint.kind.clone_from(&c.kind);
                        }
                        self.reveal(c.item_id);
                    }
                    Change::CreateStoryWithParents { item_id, .. } => {
                        if self.sprint.active {
                            self.sprint.kind = "User Story".into();
                        }
                        self.reveal(*item_id);
                    }
                    Change::CreateSprint(s) => {
                        self.agenda = Default::default();
                        self.agenda.period = agenda::Period::Sprint(s.sprint_id);
                    }
                    _ => (),
                }
            } else {
                self.error = receipt.error.clone();
                self.conflict =
                    op.request.expected_revision != snapshot.plan.revision_for(&op.request.change);
            }
            self.queue = Some(InFlight::Settling(worker.schedule(move |work| {
                work.confirm_plan(&op, &receipt)?;
                Ok(Loaded {
                    snapshot: Ok(snapshot),
                    answer: None,
                })
            })));
            return;
        }
        self.lanes.invalidate();
        self.support = Default::default();
        self.pending = snapshot.pending;
        self.names = snapshot.names;
        self.loaded = Some(snapshot.plan);
    }

    fn unavailable(&mut self, message: String) {
        // Keep the draft and the original decision. Only allow a read until
        // both durable state and the operation journal can be inspected.
        self.error = Some(message);
        self.loaded = None;
    }

    pub fn show(&mut self, ui: &mut Ui, id: Uuid, worker: &Worker) {
        self.present(ui, id, worker, false);
    }

    pub(crate) fn show_sprint(&mut self, ui: &mut Ui, id: Uuid, worker: &Worker) {
        self.present(ui, id, worker, true);
    }

    fn present(&mut self, ui: &mut Ui, id: Uuid, worker: &Worker, sprint: bool) {
        if self.product != Some(id) {
            *self = Self {
                product: Some(id),
                kind: "Epic".into(),
                refresh: true,
                ..Default::default()
            };
        }
        self.sprint.active = sprint;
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
            let mut reload = "重讀待辦";
            if let Some(saved) = self.awaiting.as_deref() {
                let (op, receipt) = saved;
                if receipt.accepted {
                    let description = if op.request.change.is_calendar() {
                        reload = "重新讀取排程";
                        "排程已儲存 · 行事曆修訂"
                    } else {
                        "待辦已儲存 · 待辦修訂"
                    };
                    crate::views::announce(
                        ui,
                        &format!("{description} {}", receipt.revision),
                        false,
                    );
                    ui.label("尚未讀到這次更新。重新讀取不會再次送出。");
                } else if let Some(message) = &receipt.error {
                    crate::views::announce(ui, message, true);
                }
            }
            if ui.button(reload).clicked() {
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
            if !sprint {
                let previous = self.tab;
                ui.horizontal_wrapped(|ui| {
                    ui.selectable_value(&mut self.tab, Tab::Backlog, "需求待辦");
                    ui.selectable_value(&mut self.tab, Tab::Board, "狀態看板");
                    ui.selectable_value(&mut self.tab, Tab::Calendar, "Sprint 排程");
                    tag(
                        ui,
                        &format!(
                            "待辦 {}    行事曆 {}",
                            plan.backlog.revision, plan.calendar.calendar_revision
                        ),
                    );
                });
                if self.tab != previous {
                    if self.history.len() >= 24 {
                        self.history.remove(0);
                    }
                    self.history.push(previous);
                }
                ui.separator();
            }
            ScrollArea::vertical()
                .id_salt((
                    "planning",
                    id,
                    if sprint { None } else { Some(self.tab as u8) },
                ))
                .show(ui, |ui| {
                    command = if sprint {
                        self.board(ui, &plan, worker, id)
                    } else {
                        match self.tab {
                            Tab::Backlog => self.tree(ui, &plan, worker, id),
                            Tab::Board => self.board(ui, &plan, worker, id),
                            Tab::Calendar => self.sprints(ui, &plan),
                        }
                    };
                });
            if let Some(form) = &mut self.form {
                let (submitted, cancel) = form.dialog(
                    ui,
                    &plan,
                    &self.names,
                    self.error.as_deref(),
                    &mut self.conflict,
                );
                command = submitted;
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
    fn reveal(&mut self, card: Uuid) {
        if self.sprint.active {
            self.sprint.selected = Some(card);
            self.sprint.filters = Default::default();
            return;
        }
        self.tab = Tab::Backlog;
        self.selected = Some(card);
        self.filters = tree::Filters::default();
        self.folded.clear();
        self.jump = true;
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
        let receipt = work.submit_plan(&op).unwrap();
        assert!(receipt.accepted);
        work.confirm_plan(&op, &receipt).unwrap();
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
