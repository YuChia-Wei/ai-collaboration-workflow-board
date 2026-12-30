use super::*;

enum Event<'a> {
    Attempt(&'a Deployment),
    ReadBack(&'a Observation),
}

impl Event<'_> {
    fn time(&self) -> (&str, &str) {
        match self {
            Self::Attempt(a) => (&a.occurred_at, &a.recorded_at),
            Self::ReadBack(o) => (&o.event.occurred_at, &o.recorded_at),
        }
    }

    fn show(
        &self,
        ui: &mut Ui,
        env: &Environment,
        open: &mut Option<Uuid>,
        edit: &mut Option<Change>,
    ) {
        let a = match self {
            Self::ReadBack(o) => {
                ui.horizontal_wrapped(|ui| {
                    ui.label(format!("讀回 {} · {}", o.event.artifact, o.event.evidence));
                    tag(ui, &o.event.occurred_at);
                });
                return;
            }
            Self::Attempt(a) => *a,
        };
        let mode = match (a.mode.as_str(), a.effect.as_str()) {
            ("rollback", _) => "復原",
            ("retry", "restore") => "重試復原",
            ("retry", _) => "重試",
            _ => "部署",
        };
        let failed = a.result == "failed";
        ui.push_id(&a.attempt_id, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(
                    if failed { RED } else { TEAL },
                    format!(
                        "{mode}{} · {}",
                        if failed { "失敗" } else { "成功" },
                        a.artifact
                    ),
                );
                tag(ui, &a.occurred_at);
                let label = if failed {
                    "登錄重試"
                } else {
                    "登錄復原"
                };
                let button = ui.add_enabled(!env.retired, Button::new(label));
                ui.ctx().accesskit_node_builder(button.id, |n| {
                    n.set_label(format!("{label} · {} · {}", a.artifact, a.occurred_at));
                    n.set_description(a.attempt_id.clone());
                });
                if button.clicked() {
                    *edit = Some(attempt(&env.environment_id, None, Some(a)));
                }
            });
            ui.collapsing("嘗試證據與範圍", |ui| {
                ui.monospace(&a.attempt_id);
                ui.label(&a.evidence);
                if let Some(prior) = &a.previous_id {
                    tag(ui, &format!("依據 {prior}"))
                }
                if let Some(handoff) = &a.handoff_id {
                    tag(ui, &format!("交付 {handoff}"))
                }
                show_scope(ui, &a.scope, open);
            });
        });
    }
}

pub(super) fn show(
    ui: &mut Ui,
    d: &Delivery,
    env: &Environment,
    open: &mut Option<Uuid>,
    edit: &mut Option<Change>,
) {
    let mut events: Vec<_> = d
        .attempts
        .iter()
        .filter(|a| a.environment_id == env.environment_id)
        .map(Event::Attempt)
        .chain(
            d.observations
                .iter()
                .filter(|o| o.event.environment_id == env.environment_id)
                .map(Event::ReadBack),
        )
        .collect();
    events.sort_by(|a, b| b.time().cmp(&a.time()));
    let (recent, earlier) = events.split_at(events.len().min(3));
    for event in recent {
        event.show(ui, env, open, edit);
    }
    if !earlier.is_empty() {
        egui::CollapsingHeader::new(format!("較早的部署與環境讀回 · {} 筆", earlier.len()))
            .id_salt(("history", &env.environment_id))
            .show(ui, |ui| {
                for event in earlier {
                    event.show(ui, env, open, edit);
                }
            });
    }
}
