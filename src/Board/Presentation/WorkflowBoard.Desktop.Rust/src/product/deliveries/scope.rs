use super::*;
use board_composition::product_backlog::Item;
use std::collections::HashMap;

pub(super) enum Basis<'a> {
    Draft,
    Deploy,
    Linked(&'a Handoff),
    Retry,
}

#[derive(Default)]
pub(super) struct Outline {
    search: String,
    // Swapping an included outcome for a deferral must not erase either draft.
    alternate: HashMap<Uuid, (String, String)>,
    skipped: Vec<Uuid>,
}

impl Outline {
    pub fn prepare(&mut self, change: &mut Change, d: &Delivery) {
        if let Change::Attempt(a) = change {
            a.scope.retain(|row| {
                let Some(row) = row else {
                    return true;
                };
                if !row.included {
                    return a.mode != "rollback";
                }
                if d.deployable(row.item_id) {
                    return true;
                }
                self.skipped.push(row.item_id);
                false
            });
        }
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        data: &PlanningSnapshot,
        scope: &mut Vec<Option<Selection>>,
        basis: Basis<'_>,
    ) -> bool {
        let items = &data.plan.backlog.items;
        let deploy = !matches!(basis, Basis::Draft);
        let fixed = matches!(basis, Basis::Linked(_) | Basis::Retry);
        for id in &self.skipped {
            if let Some(item) = items.iter().find(|item| item.id == *id) {
                tag(ui, &format!("已略過不需部署的需求 · {}", item.title));
            }
        }
        if fixed && !scope.iter().flatten().any(|r| r.included) {
            ui.colored_label(RED, "目前沒有可部署的需求，請先核對部署設定。");
            return false;
        }
        if !fixed {
            ui.label("選取要記錄的成果（含明確排除，最多 30 項）");
            search(ui, &mut self.search, "尋找需求", 200.);
        }
        let filter = self.search.trim().to_lowercase();
        let matched = |item: &Item| {
            item.title.to_lowercase().contains(&filter) || item.id.to_string().contains(&filter)
        };
        let mut valid = true;
        ScrollArea::vertical()
            .id_salt("scope")
            .max_height(230.)
            .show(ui, |ui| {
                for item in items {
                    let mut active = scope.iter().flatten().any(|s| s.item_id == item.id);
                    let available = !deploy || data.delivery.deployable(item.id);
                    if (!active && (fixed || !available))
                        || (!fixed && !filter.is_empty() && !matched(item))
                    {
                        continue;
                    }
                    ui.push_id(item.id, |ui| {
                        let label = format!(
                            "{} · {} · 版本 {}",
                            item.kind, item.title, item.source_version
                        );
                        if !fixed {
                            let choice = ui
                                .add_enabled(
                                    active || scope.len() < 30,
                                    egui::Checkbox::new(&mut active, &label),
                                )
                                .on_hover_text(item.id.to_string());
                            if choice.changed() {
                                if active {
                                    scope.push(Some(entry::choose(item.id)));
                                } else {
                                    scope.retain(|row| {
                                        row.as_ref().is_some_and(|s| s.item_id != item.id)
                                    });
                                    self.alternate.remove(&item.id);
                                }
                            }
                        }
                        let Some(row) = scope.iter_mut().flatten().find(|s| s.item_id == item.id)
                        else {
                            return;
                        };
                        if !available && row.included {
                            ui.colored_label(
                                RED,
                                format!("{} 不適用部署，請重新核對範圍。", item.title),
                            );
                            valid = false;
                            return;
                        }
                        let original = match &basis {
                            Basis::Linked(h) => h.scope.iter().find(|s| s.item_id == item.id),
                            Basis::Retry => {
                                let coverage = if !row.included {
                                    "延期"
                                } else if row.coverage == "full" {
                                    "完整"
                                } else {
                                    "部分"
                                };
                                ui.label(format!("{coverage} · {} · {}", item.title, row.outcome));
                                return;
                            }
                            _ => None,
                        };
                        if let Some(outcome) = original {
                            if !outcome.included {
                                ui.label(format!("延期 · {} · {}", outcome.title, outcome.outcome));
                                return;
                            }
                            ui.strong(&label);
                            if outcome.source_version != item.source_version {
                                tag(
                                    ui,
                                    &format!(
                                        "原交付 · {} · 版本 {}",
                                        outcome.title, outcome.source_version
                                    ),
                                );
                            }
                        }
                        let limited = original.is_some_and(|s| s.coverage == "partial");
                        let included = row.included;
                        if limited && included {
                            ui.label(format!("沿用部分成果 · {}", row.outcome));
                        } else {
                            let caption = if included {
                                "成果說明"
                            } else {
                                "延期原因"
                            };
                            field(ui, &format!("{caption} · {}", item.title), &mut row.outcome);
                        }
                        controls(ui, item, row, limited);
                        if included != row.included {
                            let saved = self
                                .alternate
                                .entry(item.id)
                                .or_insert_with(|| ("partial".into(), String::new()));
                            std::mem::swap(&mut row.coverage, &mut saved.0);
                            std::mem::swap(&mut row.outcome, &mut saved.1);
                        }
                    });
                }
            });
        valid && validate_scope(scope).is_ok()
    }
}

fn controls(ui: &mut Ui, item: &Item, row: &mut Selection, limited: bool) {
    ui.horizontal_wrapped(|ui| {
        let identify = |response: egui::Response, action: &str| {
            response.ctx.accesskit_node_builder(response.id, |node| {
                node.set_label(format!(
                    "{action} · {} · 版本 {}",
                    item.title, item.source_version
                ));
                node.set_description(format!("{} · {}", item.kind, item.id));
            });
        };
        for (included, label) in [(true, "納入"), (false, "排除")] {
            identify(
                ui.selectable_value(&mut row.included, included, label),
                label,
            );
        }
        if row.included && !limited {
            for (coverage, label) in [("partial", "部分範圍"), ("full", "完整範圍")] {
                identify(
                    ui.selectable_value(&mut row.coverage, coverage.into(), label),
                    label,
                );
            }
        }
    });
}
