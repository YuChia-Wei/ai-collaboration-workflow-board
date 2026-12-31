mod archive;
pub use archive::ReplicaDesktop;
mod chooser;
mod deliveries;
pub(crate) use deliveries::lanes::Lanes;
pub(crate) mod participant;
mod read;
mod records;
mod workflow;
use super::{
    planning,
    views::{RED, TEAL, panel, primary, search, tag},
    windows::{InFlight, Worker},
    workspace::{Intent, Result},
};
use board_composition::PlanningSnapshot;
use eframe::egui::{self, Button, ScrollArea, TextEdit, Ui};
use read::Read;
use serde_json::Value;
use std::{
    sync::mpsc::{Receiver, TryRecvError},
    time::Duration,
};
use uuid::Uuid;
pub(crate) use workflow::support::Support;

#[derive(Default, PartialEq, Eq, Clone, Copy)]
enum Page {
    #[default]
    Planning,
    Workflow,
    Delivery,
    Records,
    Archive,
}

struct Data {
    board: std::sync::Arc<PlanningSnapshot>,
    pending: Vec<Intent>,
    review: Option<Value>,
    issues: workflow::Issues,
    directory: workflow::Directory,
}

enum Answer {
    Read(Box<Data>),
    Interrupted {
        fingerprint: Option<String>,
        message: String,
    },
    Decision {
        intent: Box<Intent>,
        receipt: Option<Value>,
        apply_to_form: bool,
    },
}

#[derive(Default)]
pub struct Pane {
    product: Option<Uuid>,
    page: Page,
    previous: Vec<Page>,
    workflow: workflow::Flow,
    delivery: deliveries::Tracker,
    records: records::Journal,
    archive: archive::Sources,
    reply: Option<InFlight<Result<Answer>>>,
    data: Option<Box<Data>>,
    retry: Option<Intent>,
    interrupted: Option<String>,
    pub refresh: bool,
    message: Option<(bool, String)>,
}

fn detail(code: &str) -> String {
    match code {
        "independent_approval_required" => "這份工作有您寫過的文件，需要由其他審閱者核准。".into(),
        "not_final" => "只能核准當前的定稿版本。".into(),
        "assignment_actor_mismatch" => "這項任務屬於其他承接者，請先核對最新工作狀態。".into(),
        "task_not_ready" | "no_ready_task" => "至少需要一項有計畫依據、未受阻擋的待辦任務。".into(),
        "incomplete_tasks" => "請先完成任務並結束所有承接。".into(),
        "incomplete_requirements" => "請核對計畫的完成要求，尚有工作未結案。".into(),
        "decision_required" => "仍有必要決策待處理。".into(),
        "dependency_cycle" => "任務相依形成循環，請檢查前置任務。".into(),
        "evidence_exists" => "這個證據識別碼已有不同內容，請選擇原證據或使用新的識別碼。".into(),
        "missing_required_artifacts" => "此任務要求成果，請先新增文件再選取。".into(),
        "assignment_expired" => "承接已失效，請重新核對目前的承接者與代次。".into(),
        "primary_environment_in_use" => "請先更改主要環境，再停用此環境。".into(),
        "delivery_policy_mismatch" => "收件人或證據類型不符合目前交付政策。".into(),
        "exact_artifact_required" => "請使用可核對的產物版本，例如 clinic:1.2.0。".into(),
        "invalid_occurrence_time" => "請使用 UTC 格式，例如 2026-12-01T12:00:00.000Z。".into(),
        "invalid_delivery_scope" => "請至少納入一項成果，並核對每一項的說明。".into(),
        "deployment_not_applicable" => "所選需求不適用部署，請核對範圍。".into(),
        "invalid_rollback" => "復原需指定同一環境中成功的嘗試，並填寫要回到的另一個產物。".into(),
        "unmet_dependencies" => "前置任務尚未完成。".into(),
        "missing_required_evidence" => "請選取完成任務的證據。".into(),
        "exactly_one_active_task" | "inactive_workflow_has_active_task" => {
            "進行中的人工紀錄需有一項執行中任務。請指定接續任務，或同時修改整體狀態。".into()
        }
        "invalid_task" => "請填寫任務標題與負責技能，並確認任務識別碼有效且尚未使用。".into(),
        "invalid_source" => "請填寫不含帳號和密碼的 HTTPS 倉庫網址，或清空網址。".into(),
        "missing_workflow_fields" => {
            "請填妥標題、目標、類別、技能、授權範圍、下一步和接手人。".into()
        }
        "invalid_handoff" => "交接需要下一步及接手人。".into(),
        "invalid_log" => "請填寫日誌內容。".into(),
        "invalid_status" => "請選擇狀態。".into(),
        "missing_deferred_context" => "請說明延後原因與恢復條件。".into(),
        "missing_task_result" | "missing_workflow_result" => {
            "請填寫完成摘要並選擇發現事項的處理結果。".into()
        }
        "terminal_task" | "terminal_workflow" => "已完成的紀錄不能再變更此狀態。".into(),
        "document_exists" => "此文件識別碼已使用。請選取原文件修訂，或改用另一個識別碼。".into(),
        "final_requires_successor" => "已定稿的文件請指定勘誤、補充或後續版本。".into(),
        "missing_required_documents" => "缺少要求的文件。".into(),
        "required_document_archive_forbidden" => "必要文件不能封存。".into(),
        "restore_requires_new_store" => "目的 namespace 已有資料，還原需要空白目的地。".into(),
        "namespace_mismatch" => "套件與所選 namespace 不一致。".into(),
        "explicit_rebinding_required" => "請在具有新身分綁定的另一工作區還原。".into(),
        "revision_conflict" => "修訂已改變，請核對最新內容後再送出。".into(),
        "pbi_version_conflict" => "需求或觀察版本已更新，請重新選取要固定的版本。".into(),
        "pbi_not_found" => "所選項目已不存在，請重新選取。".into(),
        "workflow_exists" => "此識別碼已用於另一工作流，請更換。".into(),
        "invalid_command" => "請核對識別碼、必填欄位與選取的數量。".into(),
        "unsafe_source_path" => "資料夾包含連結或特殊檔案，請選擇只有一般檔案的目錄。".into(),
        "invalid_identifier" => "請核對識別碼格式。".into(),
        "too_many_files" | "manifest_too_large" | "source_tree_too_large" => {
            "資料夾超過檔案或清單上限，請縮小範圍。".into()
        }
        "file_too_large" | "version_too_large" => "單檔上限 16 MiB，整個版本上限 32 MiB。".into(),
        "invalid_source_directory" | "source_unavailable" => {
            "無法讀取來源，請核對資料夾和存取權限。".into()
        }
        "immutable_conflict" | "immutable_version" => "版本已保存，請指定另一個版本識別。".into(),
        "digest_mismatch" | "corrupt_content" | "file_hash_mismatch" => {
            "原檔或目錄摘要不符，請核對來源。".into()
        }
        "raw_content_missing" | "missing_chunks" => "缺少原始內容，請檢查來源。".into(),
        "dataset_not_found" | "commit_mismatch" => "目錄目前指向不同版本，請重新開啟。".into(),
        "catalog_unavailable" | "catalog_corrupt" => {
            "目錄無法使用，請核對 active.json 和資料集。".into()
        }
        "invalid_catalog" => "請檢查欄位、時間與重複的來源。".into(),
        "operation_payload_conflict" => "此操作已使用不同內容，請核對原操作。".into(),
        _ => format!("無法完成 · {code}"),
    }
}

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}
fn rows(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}
fn field(ui: &mut Ui, label: &str, value: &mut String) -> egui::Response {
    let caption = ui.label(label);
    ui.add(TextEdit::singleline(value).desired_width(f32::INFINITY))
        .labelled_by(caption.id)
}
fn area(ui: &mut Ui, label: &str, value: &mut String) -> egui::Response {
    let caption = ui.label(label);
    ui.add(
        TextEdit::multiline(value)
            .desired_width(f32::INFINITY)
            .desired_rows(2),
    )
    .labelled_by(caption.id)
}
fn pick(ui: &mut Ui, value: &mut String, options: &[(&str, &str)]) {
    ui.horizontal_wrapped(|ui| {
        for &(id, name) in options {
            ui.selectable_value(value, id.into(), name);
        }
    });
}
fn status(ui: &mut Ui, message: &Option<(bool, String)>) {
    if let Some((ok, s)) = message {
        ui.colored_label(if *ok { TEAL } else { RED }, s);
    }
}
fn sheet(
    ctx: &egui::Context,
    message: &Option<(bool, String)>,
    content: impl FnOnce(&mut Ui),
) -> bool {
    editor_sheet(ctx, message, |ui| {
        content(ui);
        None
    }) == EditorAction::Cancel
}

#[derive(PartialEq)]
enum EditorAction {
    Editing,
    Submit,
    Cancel,
}

/// The footer remains reachable while the body scrolls. Older forms with
/// multiple submit actions keep their own controls and supply no primary button.
fn editor_sheet(
    ctx: &egui::Context,
    message: &Option<(bool, String)>,
    content: impl FnOnce(&mut Ui) -> Option<(bool, Button<'static>)>,
) -> EditorAction {
    egui::Modal::new("work-editor".into())
        .show(ctx, |ui| {
            ui.set_width(555f32.min(ctx.content_rect().width() - 50.));
            let top = ui.cursor().top();
            if let Some((false, detail)) = message {
                crate::views::announce(ui, detail, true);
            }
            let used = ui.cursor().top() - top;
            let action = ScrollArea::vertical()
                .id_salt("editor")
                .max_height((ctx.content_rect().height() - used - 130.).max(82.))
                .show(ui, content)
                .inner;
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                if let Some((enabled, button)) = action
                    && ui.add_enabled(enabled, button).clicked()
                {
                    return EditorAction::Submit;
                }
                if ui.button("取消編輯").clicked() {
                    return EditorAction::Cancel;
                }
                EditorAction::Editing
            })
            .inner
        })
        .inner
}

impl Pane {
    pub fn pending_count(&self) -> Option<usize> {
        if self.page == Page::Planning || self.refresh || self.reply.is_some() {
            return None;
        }
        self.data.as_ref().map(|data| data.pending.len())
    }
    pub fn checking_work(&self) -> bool {
        self.data
            .as_ref()
            .is_some_and(|data| !data.pending.is_empty())
            && self.reply.is_none()
    }
    pub(crate) fn work(id: Uuid, selected: Option<String>) -> Self {
        let mut page = Self::recover(id, false);
        page.workflow.selected = selected;
        page
    }
    pub fn recover(id: Uuid, planning: bool) -> Self {
        Self {
            product: Some(id),
            page: if planning {
                Page::Planning
            } else {
                Page::Workflow
            },
            refresh: true,
            ..Default::default()
        }
    }
    pub(crate) fn location(&self) -> impl Eq + use<> {
        self.page
    }
    pub(crate) fn close_document(&mut self) -> bool {
        self.page == Page::Archive && self.archive.close_document()
    }
    pub(crate) fn back(&mut self, planning: &mut planning::Pane) {
        if self.page == Page::Planning && planning.back() {
            return;
        }
        if self.page == Page::Workflow && self.workflow.back_to_listing() {
            return;
        }
        if let Some(target) = self.previous.pop() {
            self.page = target;
            if matches!(self.reply, Some(InFlight::Reading(_))) {
                self.reply = None;
            }
            self.message = None;
            self.refresh = true;
            planning.refresh = true;
        }
    }

    pub fn editing(&self) -> bool {
        self.workflow.editing()
            || self.delivery.editing()
            || self.records.editing()
            || self.archive.editing()
            || self.reply.as_ref().is_some_and(InFlight::blocks_switch)
            || self.data.as_ref().is_some_and(|d| !d.pending.is_empty())
    }
    fn load(&mut self, worker: &Worker, id: Uuid, ack: Option<(Box<Intent>, Value)>) {
        self.refresh = false;
        let workflow_page = self.page == Page::Workflow;
        let selected = self.workflow.selected.clone();
        let filter = self.workflow.search.clone();
        let waiting = if ack.is_some() {
            InFlight::Settling
        } else {
            InFlight::Reading
        };
        self.reply = Some(waiting(worker.schedule(move |workspace| {
            if let Some((intent, r)) = ack {
                workspace.acknowledge(&intent, &r)?
            }
            let pending = workspace.intents(id)?;
            let (snapshot, review) = if workflow_page && pending.is_empty() {
                workspace.review_snapshot(id, selected.as_deref())?
            } else {
                (workspace.snapshot(id)?, None)
            };
            Ok(Answer::Read(Box::new(Data {
                directory: if workflow_page && pending.is_empty() {
                    workflow::Directory::build(&snapshot, filter, selected.as_deref())
                } else {
                    Default::default()
                },
                issues: if workflow_page && pending.is_empty() {
                    workflow::Issues::build(&snapshot)
                } else {
                    Default::default()
                },
                board: std::sync::Arc::new(snapshot),
                pending,
                review,
            })))
        })))
    }
    fn submit(&mut self, worker: &Worker, intent: Intent, recovery: bool, retry: bool) {
        self.message = None;
        if !recovery {
            self.interrupted = None;
        }
        let interrupted = self.interrupted.clone();
        self.reply = Some(InFlight::Settling(worker.schedule(move |workspace| {
            let mut intent = intent;
            if !recovery {
                workflow::prepare(&mut intent);
            }
            let saved = if recovery {
                workspace.lookup(&intent)?
            } else {
                None
            };
            let r = if saved.is_none() && (!recovery || retry) {
                match workspace.submit(&intent) {
                    Ok(receipt) => Some(receipt),
                    Err(error) if !recovery => {
                        return Ok(Answer::Interrupted {
                            fingerprint: intent.journal_fingerprint().ok(),
                            message: detail(&error.to_string()),
                        });
                    }
                    Err(error) => return Err(error),
                }
            } else {
                saved
            };
            // A different window can also have an unacknowledged operation in
            // this product. Recover it without discarding the current editor.
            let apply_to_form = !recovery
                || interrupted.is_some_and(|saved| {
                    intent.journal_fingerprint().is_ok_and(|key| key == saved)
                });
            Ok(Answer::Decision {
                intent: Box::new(intent),
                receipt: r,
                apply_to_form,
            })
        })));
    }
    fn poll(&mut self, worker: &Worker, id: Uuid) {
        let Some(reply) = &self.reply else { return };
        let settling = reply.blocks_switch();
        let result = match reply.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                Err("背景作業中斷，請重開工作區並核對操作。".to_owned())
            }
            Ok(r) => r.map_err(|e| detail(&e.to_string())),
        };
        self.reply = None;
        match result {
            Err(error) => {
                self.message = Some((false, error));
                self.data = None;
                // Check the journal once after an interrupted submission. A
                // definitive rejection reopens the draft. A storage error may
                // leave a pending request, which must be reconciled first.
                self.refresh |= settling;
            }
            Ok(Answer::Interrupted {
                fingerprint,
                message,
            }) => {
                self.message = Some((false, message));
                self.data = None;
                self.interrupted = fingerprint;
                self.refresh = true;
            }
            Ok(Answer::Read(data)) if data.board.product.id == id => {
                if data.pending.is_empty() {
                    self.interrupted = None;
                }
                self.records.refresh();
                self.archive.refresh();
                self.data = Some(data)
            }
            Ok(Answer::Read(_)) => self.message = Some((false, "產品已切換，請重新整理。".into())),
            Ok(Answer::Decision {
                intent,
                receipt: None,
                ..
            }) => {
                self.message = Some((false, "查無回條，請核對內容再重試。".into()));
                self.retry = Some(*intent);
            }
            Ok(Answer::Decision {
                intent,
                receipt: Some(r),
                apply_to_form,
            }) => {
                self.retry = None;
                let accepted = r["accepted"] == true;
                let code = r["failure"]["error"]
                    .as_str()
                    .or(r["error"].as_str())
                    .unwrap_or_default();
                let rev = r["revision"]
                    .as_i64()
                    .map(|n| format!(" · 修訂 {n}"))
                    .unwrap_or_default();
                self.message = Some((
                    accepted,
                    if accepted {
                        format!("已確認{}{}", intent.label(), rev)
                    } else {
                        detail(code)
                    },
                ));
                if apply_to_form {
                    self.interrupted = None;
                    match &*intent {
                        Intent::Publish(_) => self.archive.decision(accepted),
                        Intent::Deliver(_) => self.delivery.decision(accepted, code),
                        Intent::Record { .. } | Intent::Restore { .. } => {
                            self.records.decision(&intent, accepted)
                        }
                        _ => self.workflow.decision(&intent, accepted, code),
                    }
                }
                self.load(worker, id, Some((intent, r)));
            }
        }
    }
    pub fn show(
        &mut self,
        ui: &mut Ui,
        id: Uuid,
        worker: &Worker,
        planning: &mut planning::Pane,
        has_pending: bool,
    ) {
        if self.product != Some(id) {
            *self = Self {
                product: Some(id),
                page: if has_pending {
                    Page::Workflow
                } else {
                    Page::Planning
                },
                refresh: true,
                ..Default::default()
            };
        }
        self.poll(worker, id);
        let prev = self.page;
        ui.add_enabled_ui(!self.editing() && !planning.editing(), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.page, Page::Planning, "需求規劃");
                ui.selectable_value(&mut self.page, Page::Workflow, "工作流與觀察");
                ui.selectable_value(&mut self.page, Page::Delivery, "交付追蹤");
                ui.selectable_value(&mut self.page, Page::Records, "工作紀錄");
                ui.selectable_value(&mut self.page, Page::Archive, "來源檔案");
            });
        });
        if self.page != prev {
            if self.previous.len() >= 24 {
                self.previous.remove(0);
            }
            self.previous.push(prev);
            if matches!(self.reply, Some(InFlight::Reading(_))) {
                self.reply = None
            }
            self.refresh = true;
            self.message = None;
            planning.refresh = true;
        }
        if self.page == Page::Planning {
            planning.show(ui, id, worker);
            if let Some(target) = planning.lanes.target.take() {
                self.page = Page::Delivery;
                self.delivery = deliveries::Tracker::follow(target);
                self.message = None;
                self.refresh = true;
                ui.ctx().request_repaint();
            }
            if let Some(target) = planning.support.target.take() {
                self.page = Page::Workflow;
                self.workflow = workflow::Flow::follow(target);
                self.message = None;
                self.refresh = true;
                ui.ctx().request_repaint();
            }
            return;
        }
        if self.refresh && self.reply.is_none() {
            self.load(worker, id, None)
        }
        if self.reply.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("讀取工作區…");
            });
            ui.ctx().request_repaint_after(Duration::from_millis(16));
            return;
        }
        status(ui, &self.message);
        let Some(mut data) = self.data.take() else {
            if ui.button("重新讀取並核對待確認操作").clicked() {
                self.load(worker, id, None)
            }
            return;
        };
        if let Some(intent) = data.pending.first() {
            panel(ui).show(ui, |ui| {
                ui.heading(format!(
                    "{} 筆待確認 · {}",
                    data.pending.len(),
                    intent.label()
                ));
                if let Ok((product, op)) = intent.target() {
                    ui.monospace(format!("產品 {product}\n操作 {op}"));
                }
                let retry = self.retry.as_ref() == Some(intent);
                if ui
                    .add(primary(if retry {
                        "原樣重送"
                    } else {
                        "查詢原回條"
                    }))
                    .clicked()
                {
                    self.submit(worker, intent.clone(), true, retry)
                }
            });
        } else {
            let intent = ScrollArea::vertical()
                .id_salt(("product", id, self.page as u8))
                .show(ui, |ui| match self.page {
                    Page::Workflow => self.workflow.show(ui, &mut data, &self.message, worker),
                    Page::Delivery => self.delivery.show(ui, &data.board, &self.message, worker),
                    Page::Records => self.records.show(ui, &data.board, &self.message, worker),
                    Page::Archive => self.archive.show(ui, &data.board, &self.message, worker),
                    Page::Planning => None,
                })
                .inner;
            if std::mem::take(&mut self.workflow.refresh) {
                self.refresh = true;
                self.message = None;
                ui.ctx().request_repaint();
            }
            if let Some(key) = self
                .delivery
                .open
                .take()
                .or_else(|| self.workflow.open.take())
                && let Some(card) = data
                    .board
                    .plan
                    .backlog
                    .items
                    .iter()
                    .find(|item| item.id == key)
            {
                self.page = Page::Planning;
                planning.go_to(id, card);
                ui.ctx().request_repaint();
            }
            if let Some(change) = intent {
                self.submit(worker, change, false, false)
            }
        }
        self.data = Some(data);
        if self.reply.is_some() {
            ui.ctx().request_repaint()
        }
    }
}
