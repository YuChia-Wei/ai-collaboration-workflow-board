//! Azure DevOps runs on demand, independently from the SQLite workspace.
mod board;
pub(crate) mod chrome;
mod directory;
mod filters;
mod inspection;
mod moving;
use inspection::Inspection;
mod settings;
mod tasks;
mod templates;

use crate::{
    platform,
    views::{self, RED, TEAL, announce},
};
use board::List;
use eframe::egui::{self, Color32, Context, Key, TextEdit, Ui, ViewportCommand};
use settings::Form;
use sprint_sources::{
    Board, Connection, DirectoryEntry, Fault, Item, Iteration, Mode, Outcome, Plan, Profile, Result,
};
use std::{
    ffi::OsString,
    path::PathBuf,
    process::ExitCode,
    sync::mpsc::{self, Receiver, TryRecvError},
};
use tasks::Editor;
use templates::Templates;

enum Action {
    None,
    Exit,
    Local,
    Clear,
    Error(Fault),
    Back,
    Load(Option<String>),
    Calendar(String),
    Calendars,
    Portfolio,
    Open(u32),
    Inspect(u32),
    PreviousCard,
    Comments(usize),
    Move(Box<moving::Intent>),
    ConfirmMove,
    Preview,
    Apply,
    Resolve(String),
    Settings,
    SaveSettings,
    ClearSession,
    Templates,
    SaveTemplates,
}

enum Page {
    List,
    Settings(Box<Form>),
    Templates(Templates),
    Tasks(Box<Editor>),
    Details(Box<Inspection>),
    Move(Box<moving::Editor>),
}

enum Response {
    Data(Option<Board>, Vec<Iteration>),
    Calendars(Vec<DirectoryEntry>),
    Portfolio(Vec<Item>),
    Details(Box<sprint_sources::Card>, bool),
    Comments(Result<sprint_sources::CommentPage>),
    ChooseMove(Box<moving::Intent>, Result<Vec<String>>),
    Moved(u32),
    Editor(Box<Editor>),
    Plan(Plan),
    Results(Vec<Outcome>),
    Resolved,
    Configured(Connection),
    Templates(String),
    Saved,
}

pub enum Navigation {
    Stay,
    Local,
    Azure,
    Workspace,
    Back,
}

pub struct Pane {
    profile: Profile,
    connection: Connection,
    page: Page,
    visited: Vec<u32>,
    moved: Option<u32>,
    list: List,
    pending: Option<Receiver<Result<Response>>>,
    retiring_comments: Option<Receiver<Result<Response>>>,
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
            .margin(egui::Margin::symmetric(8, 6))
            .desired_width(width)
            .char_limit(4096),
    )
    .labelled_by(label.id)
}

fn edit(ui: &mut Ui, name: &str, content: &mut String, height: usize) -> egui::Response {
    let label = ui.strong(name);
    ui.add(
        TextEdit::multiline(content)
            .desired_rows(height)
            .desired_width(f32::INFINITY)
            .char_limit(256 * 1024),
    )
    .labelled_by(label.id)
}

impl Pane {
    pub fn open(directory: Option<PathBuf>) -> Result<Self> {
        Self::from_profile(Profile::open(directory)?)
    }

    pub(crate) fn from_profile(profile: Profile) -> Result<Self> {
        let connection = profile.connection()?;
        let initial = connection.settings().mode == Mode::Mock || profile.has_session();
        Ok(Self {
            profile,
            connection,
            page: Page::List,
            visited: Vec::new(),
            moved: None,
            list: List::default(),
            pending: None,
            retiring_comments: None,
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
        let calendar = self.list.calendar.clone();
        self.run(ctx, move |connection| {
            let mut client = connection.open_board(&calendar)?;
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
            Ok(Response::Data(data, iterations)) => {
                self.list.load(data, iterations);
                self.after_reload();
            }
            Ok(Response::ChooseMove(intent, states)) => {
                self.page = Page::Move(Box::new(moving::Editor::new(*intent, states, &self.list)));
            }
            Ok(Response::Moved(id)) => {
                self.page = Page::List;
                self.moved = Some(id);
                let reload = if self.list.portfolio {
                    self.run(ctx, |conn| {
                        conn.open()?.portfolio().map(Response::Portfolio)
                    })
                } else {
                    self.load(ctx, self.list.selected())
                };
                if reload.is_err() {
                    self.error = Some("已寫入，但重新整理失敗。請先核對來源。".into());
                    self.moved = None;
                }
            }
            Ok(Response::Calendars(rows)) => {
                if rows.is_empty() {
                    self.notice = Some("專案沒有可見的其他迭代來源。".into());
                }
                self.list.calendars = Some(rows);
            }
            Ok(Response::Portfolio(rows)) => {
                self.list.load_portfolio(rows);
                self.after_reload();
            }
            Ok(Response::Details(card, previous)) => {
                if previous {
                    self.visited.pop();
                } else if let Page::Details(old) = &self.page {
                    if self.visited.len() >= 24 {
                        self.visited.remove(0);
                    }
                    self.visited.push(old.id());
                }
                self.page = Page::Details(Box::new(Inspection::new(*card)));
            }
            Ok(Response::Comments(page)) => {
                if let Page::Details(view) = &mut self.page {
                    view.received(page);
                }
            }
            Ok(Response::Editor(mut editor)) => {
                if let Page::Details(view) = std::mem::replace(&mut self.page, Page::List) {
                    editor.origin = Some(view);
                } else {
                    self.visited.clear();
                }
                self.page = Page::Tasks(editor);
            }
            Ok(Response::Configured(connection)) => {
                self.connection = connection;
                self.list = List::default();
                self.page = Page::List;
                self.notice = Some("連線設定已套用。".into());
                self.initial = true;
            }
            Ok(Response::Plan(plan)) => {
                if let Page::Tasks(editor) = &mut self.page {
                    editor.plan = Some(plan);
                }
            }
            Ok(Response::Results(out)) => {
                if let Page::Tasks(editor) = &mut self.page {
                    editor.origin = None;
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
                if let Page::Move(_) = self.page {
                    self.page = Page::List;
                }
                self.error = Some(if let Some(id) = self.moved.take() {
                    format!("#{id} 已送出，重新整理失敗。請核對來源。")
                } else if error.uncertain {
                    format!("{error} 請先到來源核對，勿重複送出。")
                } else {
                    error.to_string()
                });
            }
        }
        ctx.data_mut(|d| d.remove_by_type::<egui::text_edit::TextEditState>());
        ctx.request_repaint();
    }

    fn after_reload(&mut self) {
        if let Some(id) = self.moved.take() {
            self.list.take_reset();
            self.notice = Some(format!("已移動 #{id}"));
        }
    }

    fn handle(&mut self, ctx: &Context, action: Action) -> Result<()> {
        self.error = None;
        self.notice = None;
        match action {
            Action::Move(intent) => self.start_move(ctx, intent)?,
            Action::ConfirmMove => self.confirm_move(ctx)?,
            Action::PreviousCard => {
                if let Some(&id) = self.visited.last() {
                    self.inspect(ctx, id, true)?;
                }
            }
            Action::Inspect(id) => self.inspect(ctx, id, false)?,
            Action::Comments(index) => self.discuss(ctx, index)?,
            Action::Back => {
                if let Page::Tasks(editor) = &mut self.page
                    && let Some(view) = editor.origin.take()
                {
                    self.page = Page::Details(view);
                    ctx.request_repaint();
                    return Ok(());
                }
                self.visited.clear();
                let refresh = matches!(&self.page,Page::Tasks(e) if e.results.is_some());
                self.page = Page::List;
                if refresh {
                    if self.list.portfolio {
                        self.run(ctx, |conn| {
                            conn.open()?.portfolio().map(Response::Portfolio)
                        })?;
                    } else {
                        self.load(ctx, self.list.selected())?;
                    }
                }
            }
            Action::Error(e) => return Err(e),
            Action::Load(id) => self.load(ctx, id)?,
            Action::Calendars => self.run(ctx, |conn| conn.calendars().map(Response::Calendars))?,
            Action::Calendar(team) => {
                self.list.switch_calendar(team);
                self.load(ctx, None)?;
            }
            Action::Portfolio => self.run(ctx, |conn| {
                conn.open()?.portfolio().map(Response::Portfolio)
            })?,
            Action::Open(id) => {
                if id == 0 || id > i32::MAX as u32 {
                    return Err("請輸入正整數單號。".into());
                }
                let profile = self.profile.clone();
                let calendar = self.list.calendar.clone();
                self.run(ctx, move |connection| {
                    let mut client = connection.open_board(&calendar)?;
                    let parent = client.parent(id)?;
                    Ok(Response::Editor(Box::new(Editor::new(
                        parent,
                        client.iterations()?,
                        profile.templates()?,
                    )?)))
                })?;
            }
            Action::Settings => {
                self.page = Page::Settings(Box::new(Form::new(self.connection.settings())))
            }
            Action::ClearSession => {
                self.profile.clear_session()?;
                self.list = List::default();
                self.connection = self.profile.connection()?;
                self.notice = Some("已清除本次 PAT，請在連線設定重新登入。".into());
            }
            Action::SaveSettings => {
                if let Page::Settings(form) = &mut self.page {
                    let profile = self.profile.clone();
                    let settings = form.draft()?;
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
                    let text = t.content()?;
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
            Action::Exit | Action::Local | Action::None | Action::Clear => {}
        }
        ctx.data_mut(|d| d.remove_by_type::<egui::text_edit::TextEditState>());
        ctx.request_repaint();
        Ok(())
    }

    pub(crate) fn editing(&self) -> bool {
        matches!(
            self.page,
            Page::Tasks(_) | Page::Move(_) | Page::Templates(_) | Page::Settings(_)
        )
    }

    pub(crate) fn applying(&self) -> bool {
        self.applying
    }

    pub fn show(&mut self, ctx: &Context, embedded: bool) -> Navigation {
        self.poll(ctx);
        self.resume_discussion(ctx);
        if self.initial {
            self.initial = false;
            if let Err(e) = self.load(ctx, None) {
                self.error = Some(e.to_string())
            }
        }
        let mut action = Action::None;
        let ready = self.pending.is_none() || matches!(&self.page, Page::Details(x) if x.loading);
        let mode = self.connection.settings().mode;
        let home = matches!(self.page, Page::List);
        let returning = ready && views::back_requested(ctx);
        if returning {
            match &mut self.page {
                Page::Details(_) if !self.visited.is_empty() => action = Action::PreviousCard,
                Page::List if self.list.portfolio => action = self.list.resume(),
                Page::List if embedded => action = Action::Exit,
                Page::List => {}
                Page::Tasks(editor) => editor.back(&mut action),
                Page::Templates(editor) => editor.back(&mut action),
                _ => action = Action::Back,
            }
            ctx.request_repaint();
        }
        if home && ready && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::F5)) {
            action = self.list.refresh();
        }
        let id = ctx.viewport_id();
        let wide = self.navigation(ctx, embedded, ready, &mut action);
        egui::TopBottomPanel::top(egui::Id::new((id, "sprint-actions")))
            .frame(
                egui::Frame::new()
                    .fill(Color32::WHITE)
                    .inner_margin(egui::Margin::symmetric(if wide { 22 } else { 14 }, 12)),
            )
            .show(ctx, |ui| {
                let s = self.connection.settings();
                chrome::tune(ui);
                if !ready {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.strong(if self.applying {
                            "寫入中，請勿關閉"
                        } else {
                            "正在讀取資料…"
                        });
                    });
                }
                if mode != Mode::Mock && (!wide || !home) {
                    ui.colored_label(
                        TEAL,
                        format!("{}  /  {}   ·   API {}", s.collection, s.project, s.version),
                    );
                }
                ui.add_enabled_ui(ready, |ui| match &mut self.page {
                    Page::List => self.list.tools(ui, &mut action, mode != Mode::Mock, wide),
                    Page::Move(view) => {
                        ui.heading(format!("移動 #{}", view.id()));
                    }
                    Page::Details(view) => view.tools(
                        ui,
                        self.visited.last().copied(),
                        mode == Mode::ReadOnly,
                        &mut action,
                    ),
                    Page::Settings(form) => form.tools(ui, &mut action),
                    Page::Templates(form) => form.tools(ui, &mut action),
                    Page::Tasks(editor) => editor.tools(ui, &mut action),
                });
                if let Some(error) = &self.error {
                    announce(ui, error, true);
                } else if let Some(message) = &self.notice {
                    announce(ui, message, false);
                }
            });
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(if wide { 22 } else { 14 }, 14))
                    .fill(if platform::high_contrast(ctx) {
                        Color32::WHITE
                    } else {
                        chrome::SURFACE
                    }),
            )
            .show(ctx, |ui| {
                chrome::tune(ui);
                let key = match &self.page {
                    Page::List => ("board", self.list.scroll_key()),
                    Page::Move(view) => ("move", view.id().to_string()),
                    Page::Details(view) => ("inspect", format!("{}-{}", view.id(), view.children)),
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
                let mut area = egui::ScrollArea::vertical();
                if home && self.list.take_reset() {
                    area = area.vertical_scroll_offset(0.);
                }
                area.id_salt((id, key))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add_enabled_ui(ready, |ui| match &mut self.page {
                            Page::List => self.list.rows(ui, &mut action, mode == Mode::ReadOnly),
                            Page::Details(view) => view.show(ui, &mut action),
                            Page::Move(view) => view.show(ui, &self.list, mode, &mut action),
                            Page::Settings(form) => form.show(
                                ui,
                                &self.profile,
                                &self.connection,
                                &mut self.diagnostics,
                            ),
                            Page::Templates(t) => t.show(ui),
                            Page::Tasks(editor) => editor.show(ui, &mut action),
                        });
                    });
            });
        moving::preview(ctx);
        if ready && !matches!(action, Action::None) {
            if matches!(action, Action::Local) && embedded && home {
                return Navigation::Local;
            }
            if matches!(action, Action::Exit) {
                return if returning {
                    Navigation::Back
                } else {
                    Navigation::Workspace
                };
            }
            self.pause_discussion();
            if let Err(e) = self.handle(ctx, action) {
                self.error = Some(e.to_string());
                ctx.request_repaint()
            }
        }
        Navigation::Stay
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
                ui.heading("無法開啟Sprint 看板");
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
                ui.heading("要關閉Sprint 看板嗎？");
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
        "Workflow Board · Sprint 看板",
        eframe::NativeOptions {
            viewport: platform::viewport().with_title("Workflow Board · Sprint 看板"),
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
