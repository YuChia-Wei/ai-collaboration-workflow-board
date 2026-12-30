//! Azure DevOps runs on demand, independently from the SQLite workspace.
mod board;
mod settings;
mod tasks;

use crate::{
    platform,
    views::{self, INK, MUTED, RED, TEAL, announce},
};
use board::List;
use eframe::egui::{self, Color32, Context, Key, RichText, TextEdit, Ui, ViewportCommand};
use settings::{Form, Templates};
use sprint_sources::{Board, Connection, Fault, Iteration, Mode, Outcome, Plan, Profile, Result};
use std::{
    ffi::OsString,
    path::PathBuf,
    process::ExitCode,
    sync::mpsc::{self, Receiver, TryRecvError},
};
use tasks::Editor;

enum Action {
    None,
    Exit,
    Clear,
    Error(Fault),
    Back,
    Load(Option<String>),
    Open(u32),
    Preview,
    Apply,
    Resolve(String),
    Settings,
    SaveSettings,
    Templates,
    SaveTemplates,
}

enum Page {
    List,
    Settings(Box<Form>),
    Templates(Templates),
    Tasks(Box<Editor>),
}

enum Response {
    Data(Option<Board>, Vec<Iteration>),
    Editor(Box<Editor>),
    Plan(Plan),
    Results(Vec<Outcome>),
    Resolved,
    Configured(Connection),
    Templates(String),
    Saved,
}

pub struct Pane {
    profile: Profile,
    connection: Connection,
    page: Page,
    list: List,
    pending: Option<Receiver<Result<Response>>>,
    applying: bool,
    error: Option<String>,
    notice: Option<String>,
    initial: bool,
    diagnostics: bool,
}

fn field(ui: &mut Ui, name: &str, content: &mut String, width: f32) -> egui::Response {
    let label = ui.label(name);
    ui.add(
        TextEdit::singleline(content)
            .desired_width(width)
            .char_limit(4096),
    )
    .labelled_by(label.id)
}

fn edit(ui: &mut Ui, name: &str, content: &mut String, height: usize) {
    let label = ui.strong(name);
    ui.add(
        TextEdit::multiline(content)
            .desired_rows(height)
            .desired_width(f32::INFINITY)
            .char_limit(256 * 1024),
    )
    .labelled_by(label.id);
}

impl Pane {
    pub fn open(directory: Option<PathBuf>) -> Result<Self> {
        let profile = Profile::open(directory)?;
        let connection = profile.connection()?;
        let initial = connection.settings().mode == Mode::Mock;
        Ok(Self {
            profile,
            connection,
            page: Page::List,
            list: List::default(),
            pending: None,
            applying: false,
            error: None,
            notice: None,
            initial,
            diagnostics: false,
        })
    }

    // No persistent worker or polling timer. One short-lived worker owns both
    // WinHTTP and the operation until it sends a single reply and wakes this view.
    fn run(
        &mut self,
        ctx: &Context,
        work: impl FnOnce(Connection) -> Result<Response> + Send + 'static,
    ) -> Result<()> {
        let (tx, rx) = mpsc::sync_channel(1);
        let mut connection = self.connection.clone();
        connection.diagnostics(self.diagnostics);
        let viewport = ctx.viewport_id();
        let ctx = ctx.clone();
        std::thread::Builder::new()
            .name("sprint".into())
            .spawn(move || {
                let _ = tx.send(work(connection));
                ctx.request_repaint_of(viewport);
            })?;
        self.pending = Some(rx);
        Ok(())
    }

    fn load(&mut self, ctx: &Context, iteration: Option<String>) -> Result<()> {
        self.run(ctx, move |connection| {
            let mut client = connection.open()?;
            let iterations = client.iterations()?;
            let selected = iterations
                .iter()
                .find(|i| iteration.as_ref().map_or(i.current, |id| id == &i.id))
                .cloned();
            let board = selected.map(|s| client.load_iteration(s)).transpose()?;
            Ok(Response::Data(board, iterations))
        })
    }

    fn poll(&mut self, ctx: &Context) {
        let Some(rx) = &self.pending else { return };
        let result = match rx.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err(Fault {
                uncertain: self.applying,
                ..Fault::from("操作意外中斷，請重新核對來源。")
            }),
        };
        self.pending = None;
        self.applying = false;
        match result {
            Ok(Response::Data(data, iterations)) => self.list.load(data, iterations),
            Ok(Response::Editor(editor)) => self.page = Page::Tasks(editor),
            Ok(Response::Configured(connection)) => {
                self.connection = connection;
                self.list = List::default();
                self.page = Page::List;
                self.notice = Some("連線設定已套用。".into());
                self.initial = self.connection.settings().mode == Mode::Mock;
            }
            Ok(Response::Plan(plan)) => {
                if let Page::Tasks(editor) = &mut self.page {
                    editor.plan = Some(plan);
                }
            }
            Ok(Response::Results(out)) => {
                if let Page::Tasks(editor) = &mut self.page {
                    editor.results = Some(out);
                }
            }
            Ok(Response::Resolved) => {
                if let Page::Tasks(editor) = &mut self.page {
                    editor.plan = None;
                    editor.checking = None;
                    self.notice = Some("已解除這一項的待核對標記，尚未開單。請重新預覽。".into());
                }
            }
            Ok(Response::Templates(text)) => self.page = Page::Templates(Templates::new(text)),
            Ok(Response::Saved) => {
                self.page = Page::List;
                self.notice = Some("範本已儲存。下次開單與 CLI 會使用新版本。".into());
            }
            Err(error) => {
                if let Page::Tasks(editor) = &mut self.page {
                    editor.plan = None;
                    editor.checking = None;
                }
                self.error = Some(error.to_string());
            }
        }
        ctx.data_mut(|d| d.remove_by_type::<egui::text_edit::TextEditState>());
        ctx.request_repaint();
    }

    fn handle(&mut self, ctx: &Context, action: Action) -> Result<()> {
        self.error = None;
        self.notice = None;
        match action {
            Action::Back => {
                let refresh = matches!(&self.page,Page::Tasks(e) if e.results.is_some());
                self.page = Page::List;
                if refresh {
                    self.load(ctx, self.list.selected())?
                }
            }
            Action::Error(e) => return Err(e),
            Action::Load(id) => self.load(ctx, id)?,
            Action::Open(id) => {
                if id == 0 || id > i32::MAX as u32 {
                    return Err("請輸入正整數單號。".into());
                }
                let profile = self.profile.clone();
                self.run(ctx, move |connection| {
                    let mut client = connection.open()?;
                    Ok(Response::Editor(Box::new(Editor::new(
                        client.parent(id)?,
                        client.iterations()?,
                        profile.templates()?,
                    )?)))
                })?;
            }
            Action::Settings => {
                self.page = Page::Settings(Box::new(Form::new(self.connection.settings())))
            }
            Action::SaveSettings => {
                if let Page::Settings(form) = &mut self.page {
                    let profile = self.profile.clone();
                    let settings = form.settings.clone();
                    let pat = std::mem::take(&mut form.password);
                    let remember = form.remember;
                    self.run(ctx, move |_| {
                        profile
                            .configure(settings, pat, remember)
                            .map(Response::Configured)
                    })?;
                }
            }
            Action::Templates => {
                let profile = self.profile.clone();
                self.run(ctx, move |_| {
                    profile.template_text().map(Response::Templates)
                })?;
            }
            Action::SaveTemplates => {
                if let Page::Templates(t) = &self.page {
                    let profile = self.profile.clone();
                    let original = t.original.clone();
                    let text = t.text.clone();
                    self.run(ctx, move |_| {
                        profile.save_templates(&text, &original)?;
                        Ok(Response::Saved)
                    })?;
                }
            }
            Action::Preview => {
                if let Page::Tasks(e) = &self.page {
                    let id = e.id();
                    let draft = e.draft()?;
                    self.run(ctx, move |conn| {
                        conn.open()?.preview(id, &draft).map(Response::Plan)
                    })?;
                }
            }
            Action::Apply => {
                if let Page::Tasks(e) = &self.page
                    && let Some(plan) = e.plan.clone()
                {
                    self.run(ctx, move |conn| {
                        conn.open()?
                            .apply(plan.parent.id, &plan.edited(), &plan.confirmation)
                            .map(Response::Results)
                    })?;
                    self.applying = true;
                }
            }
            Action::Resolve(key) => {
                if let Page::Tasks(e) = &self.page
                    && let Some(plan) = e.plan.clone()
                {
                    self.run(ctx, move |conn| {
                        conn.open()?.confirm_absent(&plan, &key)?;
                        Ok(Response::Resolved)
                    })?;
                }
            }
            Action::Exit | Action::None | Action::Clear => {}
        }
        ctx.data_mut(|d| d.remove_by_type::<egui::text_edit::TextEditState>());
        ctx.request_repaint();
        Ok(())
    }

    pub(crate) fn applying(&self) -> bool {
        self.applying
    }

    pub fn show(&mut self, ctx: &Context, embedded: bool) -> bool {
        self.poll(ctx);
        if self.initial {
            self.initial = false;
            if let Err(e) = self.load(ctx, None) {
                self.error = Some(e.to_string())
            }
        }
        let mut action = Action::None;
        let ready = self.pending.is_none();
        let mode = self.connection.settings().mode;
        let home = matches!(self.page, Page::List);
        if home && ready && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::F5)) {
            action = Action::Load(self.list.selected());
        }
        let id = ctx.viewport_id();
        egui::TopBottomPanel::top(egui::Id::new((id, "sprint-header")))
            .frame(egui::Frame::new().fill(INK).inner_margin(12))
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new("Sprint 看板")
                            .color(Color32::WHITE)
                            .size(20.)
                            .strong(),
                    );
                    ui.label(RichText::new("Azure DevOps").color(Color32::from_rgb(195, 213, 226)));
                    let (label, color) = match mode {
                        Mode::Mock => ("離線模擬", Color32::from_rgb(132, 232, 219)),
                        Mode::ReadOnly => ("實際連線 · 唯讀", Color32::WHITE),
                        Mode::Write => ("實際連線 · 可寫入", Color32::from_rgb(255, 210, 111)),
                    };
                    ui.label(RichText::new(label).color(color).strong());
                    if home {
                        ui.add_enabled_ui(ready, |ui| {
                            if ui.button("連線設定").clicked() {
                                action = Action::Settings
                            }
                            if ui.button("編輯範本").clicked() {
                                action = Action::Templates
                            }
                            if embedded && ui.button("回到工作區").clicked() {
                                action = Action::Exit
                            }
                        });
                    }
                    if !ready {
                        ui.spinner();
                        ui.colored_label(
                            Color32::WHITE,
                            if self.applying {
                                "建立中，請勿關閉"
                            } else {
                                "處理中"
                            },
                        );
                    }
                });
            });
        egui::TopBottomPanel::top(egui::Id::new((id, "sprint-actions")))
            .frame(egui::Frame::new().fill(Color32::WHITE).inner_margin(12))
            .show(ctx, |ui| {
                let s = self.connection.settings();
                if mode != Mode::Mock {
                    ui.colored_label(
                        TEAL,
                        format!(
                            "{}  /  {}  /  {}   ·   API {}",
                            s.collection, s.project, s.team, s.version
                        ),
                    );
                }
                ui.add_enabled_ui(ready, |ui| match &mut self.page {
                    Page::List => self.list.tools(ui, &mut action),
                    Page::Settings(form) => form.tools(ui, &mut action),
                    Page::Templates(form) => form.tools(ui, &mut action),
                    Page::Tasks(editor) => editor.tools(ui, &mut action),
                });
                if let Some(error) = &self.error {
                    announce(ui, error, true);
                } else if let Some(message) = &self.notice {
                    announce(ui, message, false);
                } else if home && mode == Mode::Mock {
                    ui.colored_label(
                        MUTED,
                        "可試 #101 Story、#102 Bug 或 #103 已有開發 Task。模擬開單只影響本機。",
                    );
                }
            });
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .inner_margin(14)
                    .fill(ctx.style().visuals.panel_fill),
            )
            .show(ctx, |ui| {
                let key = match &self.page {
                    Page::List => ("board", self.list.selected().unwrap_or_default()),
                    Page::Settings(_) => ("settings", String::new()),
                    Page::Templates(_) => ("templates", String::new()),
                    Page::Tasks(e) => (
                        if e.results.is_some() {
                            "results"
                        } else if e.plan.is_some() {
                            "preview"
                        } else {
                            "edit"
                        },
                        e.id().to_string(),
                    ),
                };
                egui::ScrollArea::vertical()
                    .id_salt((id, key))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add_enabled_ui(ready, |ui| match &mut self.page {
                            Page::List => self.list.rows(ui, &mut action),
                            Page::Settings(form) => {
                                form.show(ui, &self.profile, &mut self.diagnostics)
                            }
                            Page::Templates(t) => t.show(ui),
                            Page::Tasks(editor) => editor.show(ui, &mut action),
                        });
                    });
            });
        if ready && !matches!(action, Action::None) {
            if matches!(action, Action::Exit) {
                return true;
            }
            if let Err(e) = self.handle(ctx, action) {
                self.error = Some(e.to_string());
                ctx.request_repaint()
            }
        }
        false
    }
}

struct Standalone {
    result: Result<Pane>,
    composing: bool,
    confirm: bool,
}

impl eframe::App for Standalone {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        views::handle_ime(ctx, &mut self.composing);
        views::contrast_shortcut(ctx, self.composing);
        let Ok(pane) = &mut self.result else {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.heading("無法開啟外部 Sprint 看板");
                if let Err(e) = &self.result {
                    ui.colored_label(RED, e.to_string());
                }
                if ui.button("關閉").clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Close)
                }
            });
            return;
        };
        let close = ctx.input(|i| i.viewport().close_requested());
        let key = ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::W));
        if close || key {
            if pane.applying() || !matches!(pane.page, Page::List) {
                if close {
                    ctx.send_viewport_cmd(ViewportCommand::CancelClose)
                }
                self.confirm = !pane.applying();
            } else if key {
                ctx.send_viewport_cmd(ViewportCommand::Close)
            }
        }
        if self.confirm {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.heading("要關閉外部 Sprint 看板嗎？");
                ui.label("未送出的變更將捨棄。已送出的開單不會撤銷。");
                if ui.button("繼續操作").clicked() {
                    self.confirm = false
                }
                if ui.button("捨棄草稿並關閉").clicked() {
                    self.confirm = false;
                    pane.page = Page::List;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            });
        } else {
            pane.show(ctx, false);
        }
    }
}

pub fn standalone(args: Vec<OsString>) -> eframe::Result<ExitCode> {
    let result = match args.as_slice() {
        [] => Pane::open(None),
        [flag, path] if flag == "--profile" && !path.is_empty() => Pane::open(Some(path.into())),
        _ => Err("請使用 --sprints [--profile <本機資料夾>]。".into()),
    };
    let status = if result.is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    };
    eframe::run_native(
        "Workflow Board · 外部 Sprint",
        eframe::NativeOptions {
            viewport: platform::viewport().with_title("Workflow Board · 外部 Sprint"),
            ..Default::default()
        },
        Box::new(move |cc| {
            platform::style(&cc.egui_ctx);
            Ok(platform::native(
                &cc.egui_ctx,
                Standalone {
                    result,
                    composing: false,
                    confirm: false,
                },
            ))
        }),
    )?;
    Ok(status)
}
