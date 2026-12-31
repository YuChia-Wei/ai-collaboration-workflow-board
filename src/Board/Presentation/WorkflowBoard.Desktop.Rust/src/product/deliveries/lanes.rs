use super::*;
use crate::planning::drag;
use board_composition::{
    DeliveryBoard,
    product_backlog::{Backlog, Item},
};
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Action {
    Inspect,
    Draft,
    Attempt,
}

pub(crate) struct Target {
    pub(super) action: Action,
    pub item: Uuid,
    pub recipient: String,
    pub environment: Option<String>,
}

#[derive(Default)]
pub(crate) struct Lanes {
    expanded: bool,
    board: Read<Uuid, Box<DeliveryBoard>>,
    environment: Option<String>,
    recipient: String,
    pub target: Option<Target>,
}

impl Lanes {
    pub fn actions(&mut self, ui: &mut Ui, item: Uuid) {
        ui.horizontal_wrapped(|ui| {
            for (text, action) in [
                ("查看交付與環境", Action::Inspect),
                ("草擬交付", Action::Draft),
                ("記錄此卡部署", Action::Attempt),
            ] {
                if ui.button(text).clicked() {
                    self.target = Some(Target {
                        item,
                        action,
                        recipient: self.recipient.clone(),
                        environment: self.environment.clone(),
                    });
                }
            }
        });
    }
    pub fn invalidate(&mut self) {
        self.board = Read::default();
    }
    pub fn show(
        &mut self,
        ui: &mut Ui,
        worker: &Worker,
        id: Uuid,
        backlog: &Backlog,
        kind: &str,
        origin: drag::Origin,
    ) {
        if ui
            .toggle_value(&mut self.expanded, "交付與部署狀態")
            .changed()
        {
            self.invalidate();
        }
        if !self.expanded {
            return;
        }
        let Some(board) = self.board.get(ui, worker, id, move |work| {
            work.delivery_board(id).map(Box::new)
        }) else {
            return;
        };
        if board.backlog_revision != backlog.revision {
            ui.colored_label(
                RED,
                "另一個視窗已更新待辦，請按 F5 同時重讀看板與交付狀態。",
            );
            return;
        }
        let d = &board.delivery;
        ui.horizontal_wrapped(|ui| {
            ui.label("交付對象");
            search(ui, &mut self.recipient, "篩選交付對象", 154.);
            if !self.recipient.is_empty() && ui.button("全部對象").clicked() {
                self.recipient.clear();
            }
            tag(ui, &format!("交付修訂 {}", d.revision));
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("部署環境");
            let active = self
                .environment
                .as_ref()
                .or(d.policy.primary_environment_id.as_ref());
            let mut next = None;
            for env in &d.environments {
                if environment_button(ui, env, &d.policy, active == Some(&env.environment_id)) {
                    next = Some(env.environment_id.clone());
                }
            }
            if next.is_some() {
                self.environment = next;
            }
            if d.environments.is_empty() {
                tag(ui, "尚未建立環境");
            }
        });
        let environment = self
            .environment
            .as_deref()
            .or(d.policy.primary_environment_id.as_deref());
        let recipient = (!self.recipient.is_empty()).then_some(self.recipient.as_str());
        let counts = d.milestones(recipient, environment);
        if counts.awaiting_observation {
            ui.colored_label(RED, "尚待環境讀回");
        }
        let reminders = environment
            .map(|env| board.closure_reminders(recipient, Some(env)))
            .unwrap_or_default();
        let cards = backlog.items.iter().filter(|i| i.kind == kind);
        let mut jump = None;
        let mut draw = |ui: &mut Ui, deployed: bool| {
            let label = if deployed { "已部署" } else { "已交付" };
            let ids = if deployed {
                &counts.deployed
            } else {
                &counts.delivered
            };
            let visible: HashSet<_> = ids.iter().copied().collect();
            let rows = cards
                .clone()
                .filter(|i| visible.contains(&i.id))
                .collect::<Vec<_>>();
            if let Some((item, action)) =
                lane(ui, label, &rows, deployed.then_some(&reminders), origin)
                && cards.clone().any(|card| card.id == item)
            {
                jump = Some((item, action));
            }
        };
        tag(ui, "拖入下方欄位開啟表單。確認前不會寫入紀錄或變更需求。");
        if ui.available_width() >= 500. {
            ui.columns(2, |columns| {
                draw(&mut columns[0], false);
                draw(&mut columns[1], true);
            });
        } else {
            draw(ui, false);
            draw(ui, true);
        }
        if let Some((item, action)) = jump {
            self.target = Some(Target {
                action,
                item,
                recipient: self.recipient.clone(),
                environment: environment.map(str::to_owned),
            });
        }
    }
}

fn lane(
    ui: &mut Ui,
    label: &str,
    rows: &[&Item],
    reminders: Option<&ClosureReminders<'_>>,
    origin: drag::Origin,
) -> Option<(Uuid, Action)> {
    let mut target = None;
    let (_, item) = ui.dnd_drop_zone::<drag::Card, _>(panel(ui).inner_margin(12), |ui| {
        ui.set_width(ui.available_width());
        ui.strong(format!("{label} · {}", rows.len()));
        if rows.is_empty() {
            tag(ui, "尚無符合條件的項目");
        }
        let height = ui.spacing().interact_size.y.max(32.);
        ScrollArea::vertical()
            .id_salt(("milestone", label))
            .min_scrolled_height(height * 3. + ui.spacing().item_spacing.y * 2.)
            .max_height(height * 5. + ui.spacing().item_spacing.y * 4.)
            .auto_shrink([false, true])
            .show_rows(ui, height, rows.len(), |ui, range| {
                for item in &rows[range] {
                    ui.push_id((label, item.id), |ui| {
                        let remind = reminders.is_some_and(|m| m.contains_key(&item.id));
                        let text = if remind {
                            format!("尚未關閉 · {}", item.title)
                        } else {
                            item.title.clone()
                        };
                        let response = ui
                            .add_sized(
                                [ui.available_width(), height],
                                Button::new(&text).truncate(),
                            )
                            .on_hover_text(format!("{} · {}\n{}", item.kind, item.title, item.id));
                        ui.ctx().accesskit_node_builder(response.id, |node| {
                            node.set_label(format!("{label} · {text}"));
                            node.set_description(format!("{} · {}", item.kind, item.id));
                        });
                        if response.clicked() {
                            target = Some((item.id, Action::Inspect));
                        }
                    });
                }
            });
    });
    if let Some(card) = item
        && let Some(item) = origin.resolve(&card)
    {
        let action = if reminders.is_some() {
            Action::Attempt
        } else {
            Action::Draft
        };
        return Some((item, action));
    }
    target
}
