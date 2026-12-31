//! egui's drag-and-drop plugin is shared by every native viewport. Card
//! identifiers are only product-local. Bind a gesture to the pane that read
//! the card and to that snapshot, even if a viewport slot is later reused.
use super::{Pane, Tab};
use uuid::Uuid;

pub(super) struct Instance(Uuid);

impl Default for Instance {
    fn default() -> Self {
        Self(Uuid::new_v4())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Origin {
    pane: Uuid,
    product: Uuid,
    tab: Tab,
    sprint: bool,
    revision: i32,
}

#[derive(Clone, Copy, Hash)]
pub(crate) struct Card {
    origin: Origin,
    item: Uuid,
}

impl Card {
    pub(super) fn attach(self, response: &eframe::egui::Response) {
        if response.drag_started_by(eframe::egui::PointerButton::Primary) {
            response.dnd_set_drag_payload(self);
        }
    }
}

impl Pane {
    pub(super) fn drag_origin(&self, product: Uuid, revision: i32) -> Origin {
        Origin {
            pane: self.instance.0,
            product,
            tab: self.tab,
            sprint: self.sprint.active,
            revision,
        }
    }
}

impl Origin {
    pub(super) fn card(self, item: Uuid) -> Card {
        Card { origin: self, item }
    }

    pub(super) fn preview(
        self,
        ui: &eframe::egui::Ui,
        items: &[board_composition::product_backlog::Item],
    ) {
        if let Some(card) = eframe::egui::DragAndDrop::payload::<Card>(ui.ctx())
            && let Some(id) = self.resolve(&card)
            && let Some(item) = items.iter().find(|item| item.id == id)
        {
            crate::card_ui::preview(ui.ctx(), &item.kind, &id.to_string()[..8], &item.title);
        }
    }

    pub(crate) fn resolve(self, card: &Card) -> Option<Uuid> {
        (self == card.origin).then_some(card.item)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drag_cannot_follow_a_tab_product_revision_or_window_change() {
        let product = Uuid::new_v4();
        let item = Uuid::new_v4();
        let mut pane = Pane::default();
        let card = pane.drag_origin(product, 3).card(item);
        assert_eq!(pane.drag_origin(product, 3).resolve(&card), Some(item));
        assert_eq!(pane.drag_origin(Uuid::new_v4(), 3).resolve(&card), None);
        assert_eq!(pane.drag_origin(product, 4).resolve(&card), None);
        assert_eq!(Pane::default().drag_origin(product, 3).resolve(&card), None);
        pane.tab = Tab::Board;
        assert_eq!(pane.drag_origin(product, 3).resolve(&card), None);
    }
}
