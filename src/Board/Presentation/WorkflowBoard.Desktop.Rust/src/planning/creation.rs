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
        candidates.next().is_none().then_some(first.id)
    });
    Form::create(kind, parent)
}

impl Pane {
    pub(super) fn add_card(&mut self, ui: &mut Ui, b: &Backlog, board: bool) {
        let missing = missing(b, &self.kind);
        let missing = missing.filter(|_| self.kind != "User Story");
        let (target, label) = match missing {
            Some(parent) => {
                tag(ui, &format!("新增 {} 前需要 {parent}", self.kind));
                (parent, format!("先新增 {parent}"))
            }
            None if board => (self.kind.as_str(), format!("＋ 新增 {}", self.kind)),
            None => (self.kind.as_str(), "＋ 新增卡片".to_owned()),
        };
        if ui.add(primary(&label)).clicked() {
            self.form = Some(draft(b, target));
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
