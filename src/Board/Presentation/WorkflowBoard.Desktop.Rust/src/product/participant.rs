//! A supervised workstation launch opens one assigned workflow. An operator
//! must close it before signing in with another credential. That also drops
//! editor undo history, pending callbacks and any previously displayed text.
mod approval;

use super::*;
use crate::workspace::{Error, Participant, Workspace};
use chrono::{DateTime, Utc};
use egui::ViewportCommand;
use std::time::Instant;
use workflow::Execution;

const INACTIVITY: Duration = Duration::from_secs(300);
const RECHECK: Duration = Duration::from_secs(3);

// Instant can stop during platform suspend. Keep an independent UTC sample
// so a sleeping workstation cannot extend a credential session.
#[derive(Clone, Copy)]
pub(crate) struct Moment {
    pub ticks: Instant,
    pub utc: DateTime<Utc>,
}
impl Moment {
    pub fn now() -> Self {
        Self {
            ticks: Instant::now(),
            utc: Utc::now(),
        }
    }

    fn since(self, earlier: Self) -> Duration {
        self.ticks.saturating_duration_since(earlier.ticks).max(
            self.utc
                .signed_duration_since(earlier.utc)
                .to_std()
                .unwrap_or_default(),
        )
    }
}

pub struct ParticipantDesktop {
    identity: String,
    worker: Worker,
    chooser: chooser::Chooser,
    login: Option<(Moment, Receiver<Result<Participant>>)>,
    problem: Option<String>,
    session: Option<Box<Session>>,
    ended: bool,
    composing: bool,
    caption: &'static str,
}

impl ParticipantDesktop {
    pub fn new(work: Workspace) -> Self {
        Self {
            identity: work.identity().into(),
            worker: Worker::start(work),
            chooser: Default::default(),
            login: None,
            problem: None,
            session: None,
            ended: false,
            composing: false,
            caption: "",
        }
    }
    fn sign_in(&mut self, ui: &mut Ui, now: Moment) {
        ui.set_width(ui.available_width());
        ui.add_space(22.);
        ui.label(egui::RichText::new("Workflow Board").color(TEAL).strong());
        ui.heading("受託操作");
        ui.label("請選擇管理者核發的憑證檔。登入後只能處理指定的工作。");
        tag(
            ui,
            "離開前請關閉視窗。閒置五分鐘後會結束本次授權，未送出的草稿將捨棄。",
        );
        ui.add_space(16.);
        panel(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            tag(ui, "工作區識別");
            ui.monospace(&self.identity);
            ui.separator();
            if let Some(message) = &self.problem {
                crate::views::announce(ui, message, true);
            }
            if self.login.is_some() {
                ui.spinner();
                ui.label("正在核對系統授權…");
                ui.ctx().request_repaint_after(Duration::from_millis(16));
                return;
            }
            let path = self.chooser.show(ui, "憑證檔完整路徑", chooser::Mode::Open);
            if ui
                .add_enabled(path.is_some(), primary("驗證並開啟"))
                .clicked()
                && let Some(path) = path
            {
                self.login = Some((now, self.worker.schedule(move |work| work.sign_in(&path))));
                self.chooser = Default::default();
                self.problem = None;
                ui.ctx().request_repaint();
            }
        });
    }
    pub(crate) fn begin(&mut self, member: Participant, now: Moment) {
        if !self.ended && self.session.is_none() {
            self.session = Some(Box::new(Session::new(member, &self.worker, now)));
        }
    }
    pub fn show(&mut self, ctx: &egui::Context) {
        self.frame(ctx, Moment::now());
    }
    pub(crate) fn frame(&mut self, ctx: &egui::Context, now: Moment) {
        let editing = self.session.as_deref().is_some_and(Session::editing);
        let entering = self.login.is_none() && self.session.is_none() && !self.ended;
        let active = self.session.is_some();
        crate::views::handle_ime(ctx, &mut self.composing);
        crate::views::contrast_shortcut(ctx, self.composing);
        if self.session.is_none()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::W))
        {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        if let Some((started, reply)) = &self.login {
            match reply.try_recv() {
                Ok(Ok(member)) => {
                    self.begin(member, *started);
                    self.login = None;
                }
                Err(TryRecvError::Empty) => (),
                _ => {
                    self.problem = Some(Error::Access.to_string());
                    self.login = None;
                }
            }
        }
        if let Some(session) = &mut self.session
            && !session.poll(ctx, &self.worker, now)
        {
            self.session = None;
            self.ended = true;
        }
        // Keep the task switcher and accessibility title informative without
        // exposing a person's name, project, document or credential path.
        let caption = if self.ended {
            "授權已結束"
        } else if let Some(session) = &self.session {
            session.caption()
        } else if self.login.is_some() {
            "驗證中"
        } else if self.problem.is_some() {
            "請核對憑證"
        } else {
            "受託登入"
        };
        if self.caption != caption {
            self.caption = caption;
            ctx.send_viewport_cmd(ViewportCommand::Title(format!(
                "{caption} · Workflow Board"
            )));
        }
        egui::CentralPanel::default().show(ctx, |ui| {
            if self.ended {
                ui.heading("本次授權已結束");
                ui.label("已停止顯示工作內容。若有待確認的操作，請關閉視窗後以原身分重新開啟。");
                if ui.button("關閉視窗").clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            } else if let Some(session) = &mut self.session {
                session.show(ui, &self.worker);
            } else {
                ScrollArea::vertical().show(ui, |ui| {
                    let width = ui.available_width().min(610.);
                    let margin = ((ui.available_height() - 435.) * 0.35).max(0.);
                    ui.add_space(margin);
                    ui.vertical_centered(|ui| {
                        ui.allocate_ui_with_layout(
                            egui::vec2(width, 0.),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| self.sign_in(ui, now),
                        );
                    });
                });
            }
        });
        if (entering && self.login.is_some())
            || (active && self.ended)
            || (editing && !self.session.as_deref().is_some_and(Session::editing))
        {
            // This single-window session never needs the credential path or
            // the previous task draft in a newly opened editor.
            ctx.data_mut(|d| d.remove_by_type::<egui::text_edit::TextEditState>());
        }
    }
}
impl eframe::App for ParticipantDesktop {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        crate::platform::render_root(ctx, frame, || self.show(ctx));
    }
}

enum Answer {
    View(Value),
    Pending(Vec<Intent>),
    Receipt(Box<Intent>, Option<Value>),
    Acknowledged,
}

struct Session {
    member: Participant,
    last_input: Moment,
    last_check: Moment,
    last_frame: Moment,
    concealed: bool,
    validation: Option<Receiver<Result<()>>>,
    call: Option<InFlight<Result<Answer>>>,
    view: Option<Value>,
    pending: Vec<Intent>,
    retry: bool,
    receipt: Option<(Box<Intent>, Value)>,
    message: Option<(bool, String)>,
    execution: Execution,
    approval: approval::Review,
    confirming_close: bool,
    close_approved: bool,
}

impl Session {
    fn new(member: Participant, worker: &Worker, now: Moment) -> Self {
        let mut state = Self {
            member,
            last_input: now,
            last_check: now,
            last_frame: now,
            concealed: false,
            validation: None,
            call: None,
            view: None,
            pending: vec![],
            retry: false,
            receipt: None,
            message: None,
            execution: Default::default(),
            approval: Default::default(),
            confirming_close: false,
            close_approved: false,
        };
        state.reload(worker);
        state
    }
    fn caption(&self) -> &'static str {
        if self.concealed {
            return "重新驗證中";
        }
        if self.confirming_close {
            return "確認關閉";
        }
        if self.call.is_some() {
            return "核對受託工作";
        }
        if self.receipt.is_some() {
            return "操作回條";
        }
        if !self.pending.is_empty() {
            return "待確認操作";
        }
        if self.view.is_none() {
            return "無法讀取工作";
        }
        if self.member.namespace().is_some() {
            self.approval.caption()
        } else {
            "受託執行"
        }
    }
    fn reload(&mut self, worker: &Worker) {
        self.retry = false;
        self.view = None;
        self.receipt = None;
        self.pending.clear();
        let member = self.member.clone();
        self.call = Some(InFlight::Reading(worker.schedule(move |work| {
            let pending = member.pending(work)?;
            if !pending.is_empty() {
                return Ok(Answer::Pending(pending));
            }
            member.view(work).map(Answer::View)
        })));
    }
    fn decide(&mut self, worker: &Worker, intent: Intent, recovery: bool) {
        let member = self.member.clone();
        let send = !recovery || self.retry;
        self.retry = false;
        self.message = None;
        self.call = Some(InFlight::Settling(worker.schedule(move |work| {
            let mut result = if recovery {
                member.lookup(work, &intent)?
            } else {
                None
            };
            if result.is_none() && send {
                result = Some(member.submit(work, &intent)?);
            }
            Ok(Answer::Receipt(Box::new(intent), result))
        })));
    }
    fn check_access(&mut self, ctx: &egui::Context, worker: &Worker, now: Moment) -> bool {
        if self.member.expires() <= now.utc || now.since(self.last_input) >= INACTIVITY {
            return false;
        }
        let resumed = now.since(self.last_frame) >= RECHECK
            || ctx.input(|i| {
                i.events
                    .iter()
                    .any(|e| matches!(e, egui::Event::WindowFocused(true)))
            });
        self.last_frame = now;
        if resumed {
            // Ignore a queued check that may predate the pause. Don't expose
            // a document or process input until a fresh check has completed.
            self.validation = None;
            self.concealed = true;
        }
        if !self.concealed
            && ctx.input(|i| {
                i.events.iter().any(|e| {
                    matches!(
                        e,
                        egui::Event::Key { .. }
                            | egui::Event::PointerButton { .. }
                            | egui::Event::MouseWheel { .. }
                            | egui::Event::AccessKitActionRequest(_)
                            | egui::Event::Text(_)
                            | egui::Event::Ime(_)
                    )
                })
            })
        {
            self.last_input = now;
        }
        if let Some(reply) = &self.validation {
            match reply.try_recv() {
                Ok(Ok(())) => {
                    self.validation = None;
                    self.concealed = false;
                }
                Err(TryRecvError::Empty) => (),
                _ => return false,
            }
        }
        if self.validation.is_none() && (self.concealed || now.since(self.last_check) >= RECHECK) {
            let member = self.member.clone();
            self.validation = Some(worker.schedule(move |work| member.check(work)));
            self.last_check = now;
        }
        ctx.request_repaint_after(if self.validation.is_some() {
            Duration::from_millis(50)
        } else {
            Duration::from_secs(1)
        });
        true
    }
    fn poll(&mut self, ctx: &egui::Context, worker: &Worker, now: Moment) -> bool {
        if !self.check_access(ctx, worker, now) {
            return false;
        }
        if self.concealed {
            return true;
        }
        let Some(call) = &self.call else {
            return true;
        };
        let settling = call.blocks_switch();
        let reply = match call.try_recv() {
            Ok(reply) => reply,
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(16));
                return true;
            }
            Err(TryRecvError::Disconnected) => return false,
        };
        self.call = None;
        match reply {
            Err(Error::Access) => return false,
            Err(e) => {
                self.message = Some((false, detail(&e.to_string())));
                if settling {
                    self.reload(worker);
                }
            }
            Ok(Answer::View(view)) => self.view = Some(view),
            Ok(Answer::Pending(pending)) => self.pending = pending,
            Ok(Answer::Receipt(_, None)) => {
                self.retry = true;
                self.message = Some((false, "查無回條，請核對原始內容後再決定是否重送。".into()));
            }
            Ok(Answer::Receipt(request, Some(r))) => {
                let accepted = r["accepted"] == true;
                let reason = text(&r["failure"]["error"]);
                self.execution.decision(accepted, reason);
                self.approval = Default::default();
                self.message = Some((
                    accepted,
                    if accepted {
                        format!("已接受 · 工作修訂 {}", r["revision"])
                    } else {
                        detail(reason)
                    },
                ));
                self.receipt = Some((request, r));
            }
            Ok(Answer::Acknowledged) => self.reload(worker),
        }
        ctx.request_repaint();
        true
    }
    fn editing(&self) -> bool {
        self.execution.editing() || self.approval.editing()
    }

    fn show(&mut self, ui: &mut Ui, worker: &Worker) {
        if self.close_approved {
            return;
        }
        let ctx = ui.ctx().clone();
        let editing = self.editing();
        let waiting = self.call.as_ref().is_some_and(InFlight::blocks_switch);
        let attention = editing || waiting || self.receipt.is_some() || !self.pending.is_empty();
        let shortcut = ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::W));
        if ctx.input(|i| i.viewport().close_requested()) && (attention || self.confirming_close) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.confirming_close = true;
        }
        if self.confirming_close || (shortcut && attention) {
            // Keep other modals and their accessibility actions out of this frame.
            self.confirming_close = true;
            self.confirm_exit(&ctx);
            return;
        }
        if shortcut {
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        if self.concealed {
            ui.spinner();
            ui.label("正在重新核對授權…");
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.heading(if self.member.namespace().is_some() {
                "獨立審閱"
            } else {
                "受託執行"
            });
            tag(ui, self.member.subject());
            if ui
                .add_enabled(
                    self.call.is_none() && !editing && self.receipt.is_none(),
                    Button::new("重新讀取"),
                )
                .clicked()
            {
                self.message = None;
                self.reload(worker);
            }
            if ui.button("登出並關閉").clicked() {
                if attention {
                    self.confirming_close = true;
                } else {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
        });
        if self.confirming_close {
            self.confirm_exit(&ctx);
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.strong(self.member.workflow());
            if let Some(ns) = self.member.namespace() {
                tag(ui, &format!("可攜紀錄 · {ns}"));
            }
            tag(ui, &format!("產品 · {}", self.member.product()));
            tag(
                ui,
                &format!(
                    "授權至 {} UTC",
                    self.member.expires().format("%Y-%m-%d %H:%M")
                ),
            );
        });
        ui.separator();
        if let Some((ok, msg)) = &self.message {
            crate::views::announce(ui, msg, !ok);
        }
        if self.call.is_some() {
            ui.spinner();
            ui.label(if waiting {
                "正在核對操作結果…"
            } else {
                "正在讀取工作…"
            });
            ctx.request_repaint_after(Duration::from_millis(16));
        } else if self.receipt.is_some() {
            self.decision(ui, worker);
        } else if !self.pending.is_empty() {
            self.recover(ui, worker);
        } else if let Some(view) = &self.view {
            let intent = ScrollArea::vertical()
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.heading(text(&view["title"]));
                        tag(ui, &format!("工作修訂 {}", view["revision"]));
                    });
                    ui.label(text(&view["goal"]));
                    if let Some(ns) = self.member.namespace() {
                        self.approval.show(ui, &self.member, ns, view)
                    } else {
                        self.execution
                            .show(ui, worker, view, &self.message, Some(&self.member))
                    }
                })
                .inner;
            if let Some(intent) = intent {
                self.decide(worker, intent, false);
                ctx.request_repaint();
            }
        }
    }

    fn confirm_exit(&mut self, ctx: &egui::Context) {
        egui::Modal::new("participant-end".into()).show(ctx, |ui| {
            ui.heading("結束受託操作？");
            ui.label(
                "未送出的草稿會捨棄。已送出的操作可能已生效，請用同一綁定重新開啟並核對回條。",
            );
            ui.horizontal(|ui| {
                if ui.button("回到工作").clicked() {
                    self.confirming_close = false;
                }
                if ui.button("確認關閉").clicked() {
                    self.close_approved = true;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            });
        });
    }

    fn decision(&mut self, ui: &mut Ui, worker: &Worker) {
        let Some((_, receipt)) = &self.receipt else {
            return;
        };
        let mut confirm = false;
        ScrollArea::vertical().show(ui, |ui| {
            ui.heading("操作回條");
            ui.monospace(text(&receipt["operation_id"]));
            confirm = ui.add(primary("確認回條並繼續")).clicked();
            ui.collapsing("完整回條", |ui| {
                ui.monospace(receipt.to_string());
            });
        });
        if confirm && let Some((intent, r)) = self.receipt.take() {
            let member = self.member.clone();
            self.call = Some(InFlight::Settling(worker.schedule(move |work| {
                member.acknowledge(work, &intent, &r)?;
                Ok(Answer::Acknowledged)
            })));
            ui.ctx().request_repaint();
        }
    }
    fn recover(&mut self, ui: &mut Ui, worker: &Worker) {
        let first = &self.pending[0];
        let mut resume = false;
        ScrollArea::vertical().show(ui, |ui| {
            ui.heading(format!("待確認操作 · {}", self.pending.len()));
            if let Ok((_, op)) = first.target() {
                ui.monospace(op);
            }
            tag(
                ui,
                "請先查回決定。原樣重送會沿用原操作識別及修訂，並再次核對回條。",
            );
            resume = ui
                .add(primary(if self.retry {
                    "原樣重送"
                } else {
                    "查回決定"
                }))
                .clicked();
            ui.collapsing("查看原始操作", |ui| {
                if let Ok(body) = serde_json::to_string_pretty(first) {
                    ui.monospace(body);
                }
            });
        });
        if resume {
            self.decide(worker, first.clone(), true);
            ui.ctx().request_repaint();
        }
    }
}
