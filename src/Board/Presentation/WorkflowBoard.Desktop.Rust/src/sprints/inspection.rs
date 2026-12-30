use super::{Action, Page, Pane, Response, board, chrome};
use crate::views::{INK, MUTED, TEAL};
use eframe::egui::{Context, RichText, Ui};
use sprint_sources::{Card, CommentPage, Result};

pub(super) struct Inspection {
    card: Card,
    pub children: usize,
    pub loading: bool,
    page: Option<Result<CommentPage>>,
    cursors: Vec<Option<String>>,
    index: usize,
}

impl Inspection {
    pub fn new(card: Card) -> Self {
        Self {
            card,
            children: 0,
            loading: false,
            page: None,
            cursors: vec![None],
            index: 0,
        }
    }
    pub fn id(&self) -> u32 {
        self.card.parent.item.id
    }
    pub fn received(&mut self, page: Result<CommentPage>) {
        self.loading = false;
        self.cursors.truncate(self.index + 1);
        if let Ok(p) = &page
            && p.next.is_some()
            && self.index < 64
        {
            self.cursors.push(p.next.clone());
        }
        self.page = Some(page);
    }

    pub fn tools(&self, ui: &mut Ui, previous: Option<u32>, read_only: bool, action: &mut Action) {
        ui.horizontal_wrapped(|ui| {
            if let Some(n) = previous
                && ui.button(format!("返回 #{n}")).clicked()
            {
                *action = Action::PreviousCard;
            }
            if ui.button("回到看板").clicked() {
                *action = Action::Back;
            }
            if self.card.parent.item.accepts_tasks() {
                board::quick(ui, self.id(), read_only, false, action);
            }
        });
    }

    pub fn show(&mut self, ui: &mut Ui, action: &mut Action) {
        board::details(ui, &self.card.parent.item, action);
        ui.add_space(8.);
        chrome::surface(ui, 16).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            for (name, value) in [
                ("說明", &self.card.description),
                ("重現步驟", &self.card.repro_steps),
                ("驗收條件", &self.card.acceptance),
            ] {
                if name != "說明" && value.is_empty() {
                    continue;
                }
                ui.label(RichText::new(name).color(INK).strong().size(16.));
                ui.label(if value.is_empty() {
                    "尚無說明"
                } else {
                    value
                });
                ui.add_space(5.);
            }
        });
        ui.add_space(8.);
        chrome::surface(ui, 16).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("討論").color(INK).strong().size(16.));
                ui.colored_label(MUTED, format!("第 {} 頁", self.index + 1));
                if !self.loading && self.page.is_some() {
                    if self.index > 0 && ui.button("較新").clicked() {
                        *action = Action::Comments(self.index - 1);
                    }
                    if self.index + 1 < self.cursors.len() && ui.button("較早").clicked() {
                        *action = Action::Comments(self.index + 1);
                    }
                }
            });
            if self.loading || self.page.is_none() {
                ui.spinner();
                return;
            }
            match &self.page {
                Some(Ok(page)) => {
                    if page.comments.is_empty() {
                        ui.colored_label(MUTED, "此頁沒有可顯示的留言。");
                    }
                    for comment in &page.comments {
                        ui.separator();
                        ui.horizontal_wrapped(|ui| {
                            ui.colored_label(TEAL, &comment.author);
                            ui.colored_label(MUTED, &comment.created);
                        });
                        ui.label(&comment.text);
                    }
                }
                Some(Err(e)) => {
                    ui.label(format!("無法讀取此頁留言。{e}"));
                    if ui.button("重試").clicked() {
                        *action = Action::Comments(self.index);
                    }
                }
                None => {}
            }
        });
        ui.add_space(8.);
        board::children(ui, &self.card.parent, &mut self.children, action);
    }
}

impl Pane {
    // WinHTTP is synchronous on its worker. Never queue a worker for every
    // card visited while a slow server is still sending the first discussion.
    pub(super) fn pause_discussion(&mut self) {
        if let Page::Details(view) = &mut self.page
            && view.loading
        {
            self.retiring_comments = self.pending.take();
            view.page = None;
            view.loading = false;
        }
    }

    pub(super) fn resume_discussion(&mut self, ctx: &Context) {
        if let Some(old) = &self.retiring_comments {
            if matches!(old.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty)) {
                return;
            }
            self.retiring_comments = None;
        }
        if self.pending.is_none()
            && let Page::Details(view) = &self.page
            && view.page.is_none()
            && let Err(error) = self.discuss(ctx, view.index)
            && let Page::Details(view) = &mut self.page
        {
            view.received(Err(error));
        }
    }

    pub(super) fn inspect(&mut self, ctx: &Context, id: u32, previous: bool) -> Result<()> {
        let calendar = self.list.calendar.clone();
        self.run(ctx, move |connection| {
            let card = connection.open_board(&calendar)?.card(id)?;
            Ok(Response::Details(Box::new(card), previous))
        })
    }
    pub(super) fn discuss(&mut self, ctx: &Context, index: usize) -> Result<()> {
        let Page::Details(view) = &mut self.page else {
            return Ok(());
        };
        let Some(cursor) = view.cursors.get(index).cloned() else {
            return Ok(());
        };
        view.index = index;
        let id = view.id();
        let calendar = self.list.calendar.clone();
        self.run(ctx, move |connection| {
            Ok(Response::Comments(
                connection
                    .open_board(&calendar)
                    .and_then(|mut client| client.comments(id, cursor.as_deref())),
            ))
        })?;
        if let Page::Details(view) = &mut self.page {
            view.loading = true;
        }
        Ok(())
    }
}
