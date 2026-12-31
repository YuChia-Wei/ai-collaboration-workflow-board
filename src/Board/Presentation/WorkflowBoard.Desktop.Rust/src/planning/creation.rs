//! Keep the hierarchy rules in product-planning. The adapter offers the nearest
//! missing parent first, or the existing atomic create-with-parents form.
use super::{Form, Pane};
use crate::views::{primary, tag};
use board_composition::product_backlog::{Backlog, parent_kind};
use eframe::egui::Ui;

fn missing(b: &Backlog, kind: &str) -> Option<&'static str> {
    parent_kind(kind).filter(|p| !b.items.iter().any(|i| i.kind == *p))
}

fn draft(b: &Backlog, kind: &str) -> Form {
    if kind == "User Story" && missing(b, kind).is_some() {
        return Form::hierarchy();
    }
    let parent = parent_kind(kind).and_then(|p| {
        let mut candidates = b.items.iter().filter(|i| i.kind == p);
        let first = candidates.next()?;
        candidates.next().is_none().then_some(first)
    });
    Form::create(kind, parent)
}

impl Pane {
    pub(super) fn add_card(&mut self, ui: &mut Ui, b: &Backlog, board: bool) {
        let kind = self.board_kind();
        let missing = missing(b, kind);
        let missing = missing.filter(|_| kind != "User Story");
        let (target, label) = match missing {
            Some(parent) => {
                tag(ui, &format!("新增 {} 前需要 {parent}", kind));
                (parent, format!("先新增 {parent}"))
            }
            None if board => (kind, format!("＋ 新增 {}", kind)),
            None => (kind, "＋ 新增卡片".to_owned()),
        };
        if ui.add(primary(&label)).clicked() {
            let mut next = draft(b, target);
            if self.sprint.active
                && let Some(period) = self.sprint.filters.chosen_period()
            {
                match &mut next {
                    Form::Card { data, .. } => data.sprint_id = period,
                    Form::Hierarchy { sprint, .. } => *sprint = period,
                    _ => (),
                }
            }
            self.form = Some(next);
            self.error = None;
        }
    }

    pub(super) fn first_cards(&mut self, ui: &mut Ui) {
        tag(ui, "新增 Epic 開始分解需求，或建立獨立的 Bug。");
        ui.horizontal_wrapped(|ui| {
            if ui.button("新增 Epic").clicked() {
                self.form = Some(Form::create("Epic", None));
            }
            if ui.button("連同上層新增 Story").clicked() {
                self.form = Some(Form::hierarchy());
            }
            if ui.button("新增 Bug").clicked() {
                self.form = Some(Form::create("Bug", None));
            }
        });
    }
}
