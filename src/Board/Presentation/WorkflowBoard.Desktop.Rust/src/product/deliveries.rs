mod editor;
mod entry;
mod history;
pub(super) mod lanes;
mod scope;
use super::*;
use board_composition::{Operation, delivery::*, now};
use editor::Editor;
use std::sync::Arc;
#[derive(PartialEq)]
struct Filter {
    product: Uuid,
    item: Uuid,
    backlog: i32,
    delivery: i32,
    environment: Option<String>,
    recipient: String,
}

#[derive(Default)]
pub(super) struct Tracker {
    environment: Option<String>,
    recipient: String,
    item: Option<Uuid>,
    search: String,
    form: Option<Editor>,
    request: Option<entry::Start>,
    prompt: Option<&'static str>,
    focus_item: bool,
    pub open: Option<Uuid>,
    detail: Read<Filter, ItemDelivery>,
}

fn selection(scope: &[Outcome]) -> Vec<Option<Selection>> {
    scope
        .iter()
        .map(|s| {
            Some(Selection {
                item_id: s.item_id,
                included: s.included,
                outcome: s.outcome.clone(),
                coverage: s.coverage.clone(),
            })
        })
        .collect()
}
fn attempt(env: &str, handoff: Option<&Handoff>, prior: Option<&Deployment>) -> Change {
    Change::Attempt(Attempt {
        attempt_id: Uuid::new_v4().to_string(),
        environment_id: env.into(),
        artifact: if let Some(p) = prior {
            if p.result == "failed" {
                p.artifact.clone()
            } else {
                String::new()
            }
        } else {
            handoff.map(|h| h.artifact.clone()).unwrap_or_default()
        },
        mode: prior
            .map_or("deploy", |p| {
                if p.result == "failed" {
                    "retry"
                } else {
                    "rollback"
                }
            })
            .into(),
        previous_id: prior.map(|p| p.attempt_id.clone()),
        result: String::new(),
        evidence: String::new(),
        occurred_at: now(),
        scope: prior
            .map(|p| selection(&p.scope))
            .or_else(|| handoff.map(|h| selection(&h.scope)))
            .unwrap_or_default(),
        handoff_id: handoff.map(|h| h.handoff_id.clone()),
    })
}

fn show_scope(ui: &mut Ui, scope: &[Outcome], open: &mut Option<Uuid>) {
    for s in scope {
        ui.horizontal_wrapped(|ui| {
            let coverage = if !s.included {
                "排除"
            } else if s.coverage == "full" {
                "完整"
            } else {
                "部分"
            };
            if ui
                .link(format!("{} · 版本 {}", s.title, s.source_version))
                .clicked()
            {
                *open = Some(s.item_id)
            }
            tag(ui, coverage);
            ui.label(&s.outcome);
        });
    }
}

fn show_reminders(
    ui: &mut Ui,
    data: &PlanningSnapshot,
    reminders: &ClosureReminders<'_>,
    environment: Option<&str>,
    open: &mut Option<Uuid>,
) {
    let visible = |id: &Uuid| {
        reminders
            .get(id)
            .filter(|checks| environment.is_none_or(|env| checks.contains_key(env)))
    };
    if !reminders.keys().any(|id| visible(id).is_some()) {
        return;
    }
    let backlog = &data.plan.backlog;
    let title = if environment.is_some() {
        "本環境未關單提醒"
    } else {
        "交付未關單提醒"
    };
    ui.strong(title);
    for card in &backlog.items {
        let Some(checks) = visible(&card.id) else {
            continue;
        };
        ui.push_id((title, card.id), |ui| {
            ui.horizontal_wrapped(|ui| {
                let stage = backlog
                    .flows
                    .get(&card.kind)
                    .and_then(|flow| flow.state(&card.state_id).ok())
                    .map_or(&card.state_id, |state| &state.label);
                let response = ui
                    .add(Button::new(format!("查看需求 · {}", card.title)).wrap())
                    .on_hover_text(card.id.to_string());
                ui.ctx().accesskit_node_builder(response.id, |node| {
                    node.set_description(format!("{title} · {} · {stage} · {}", card.kind, card.id))
                });
                if response.clicked() {
                    *open = Some(card.id);
                }
                tag(ui, &format!("{} · {stage}", card.kind));
                for (id, check) in checks {
                    if environment.is_none_or(|env| env == *id) {
                        ui.colored_label(
                            TEAL,
                            format!(
                                "{} · {}（{id}）",
                                check.environment_name, check.event.artifact
                            ),
                        );
                    }
                }
            });
        });
    }
}

fn environment_button(ui: &mut Ui, env: &Environment, policy: &Policy, selected: bool) -> bool {
    let id = &env.environment_id;
    let suffix = if env.retired {
        " · 停用"
    } else if policy.primary_environment_id.as_ref() == Some(id) {
        " · 主要"
    } else {
        ""
    };
    let response = ui.selectable_label(selected, format!("{}（{id}）{suffix}", env.name));
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_selected(selected);
        node.set_description(env.purpose.clone());
    });
    if !env.purpose.is_empty() {
        response.on_hover_text(&env.purpose).clicked()
    } else {
        response.clicked()
    }
}

impl Tracker {
    pub fn follow(target: lanes::Target) -> Self {
        Self {
            item: Some(target.item),
            request: Some(entry::Start::Card(target.item, target.action)),
            focus_item: true,
            recipient: target.recipient,
            environment: target.environment,
            ..Default::default()
        }
    }

    pub fn editing(&self) -> bool {
        self.form.is_some()
    }
    pub fn decision(&mut self, accepted: bool, code: &str) {
        if accepted {
            if let Some(Editor {
                change: Change::Environment(e),
                ..
            }) = &self.form
            {
                self.environment = (!e.retired).then(|| e.environment_id.clone());
            }
            self.form = None
        } else if let Some(form) = &mut self.form {
            form.stale = code == "revision_conflict"
        }
    }
    pub fn show(
        &mut self,
        ui: &mut Ui,
        data: &Arc<PlanningSnapshot>,
        message: &Option<(bool, String)>,
        worker: &Worker,
    ) -> Option<Intent> {
        let d = &data.delivery;
        let mut edit = None;
        ui.horizontal_wrapped(|ui| {
            ui.heading("交付追蹤");
            tag(ui, &format!("修訂 {}", d.revision));
            if ui.button("新增環境").clicked() {
                edit = Some(entry::new_environment())
            }
            if ui.button("交付政策").clicked() {
                edit = Some(Change::Policy(d.policy.clone()))
            }
            if ui.add(primary("建立交付草案")).clicked() {
                edit = Some(Change::Draft {
                    handoff_id: Uuid::new_v4().to_string(),
                    artifact: String::new(),
                    recipient: d.policy.recipient.clone(),
                    scope: vec![],
                })
            }
        });
        tag(ui, "只登錄已發生的事實，不會對環境執行部署。");
        ui.horizontal_wrapped(|ui| {
            ui.label("交付對象");
            search(ui, &mut self.recipient, "按收件人篩選", 180.);
            tag(ui, "輸入完整收件人");
            if !self.recipient.is_empty() && ui.button("清除收件人").clicked() {
                self.recipient.clear();
            }
        });

        let who = (!self.recipient.is_empty()).then_some(self.recipient.as_str());
        let reminders = data.closure_reminders(who, None);
        show_reminders(ui, data, &reminders, None, &mut self.open);
        let mut env = self
            .environment
            .as_ref()
            .or(d.policy.primary_environment_id.as_ref())
            .and_then(|key| d.environments.iter().find(|e| &e.environment_id == key))
            .or_else(|| d.environments.first());
        ui.horizontal_wrapped(|ui| {
            ui.label("環境");
            if d.environments.is_empty() {
                tag(ui, "先新增驗收或正式環境，再記錄嘗試和讀回。");
            }
            for candidate in &d.environments {
                if environment_button(ui, candidate, &d.policy, env == Some(candidate)) {
                    self.environment = Some(candidate.environment_id.clone());
                    env = Some(candidate);
                }
            }
        });
        let eid = env.map(|e| e.environment_id.as_str());
        let counts = d.milestones(who, eid);
        if let Some(request) = self.open_form(data, env) {
            edit = Some(request);
        }
        if let Some(message) = self.prompt {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(RED, message);
                if ui.button("關閉提示").clicked() {
                    self.prompt = None;
                }
            });
        }
        if let Some(env) = env {
            let env_id = &env.environment_id;
            ui.horizontal_wrapped(|ui| {
                ui.strong(&env.name);
                if env.purpose.is_empty() {
                    tag(ui, env_id)
                } else {
                    tag(ui, &format!("{} · {}", env_id, env.purpose));
                }
                if ui.button("編輯環境").clicked() {
                    edit = Some(Change::Environment(env.clone()))
                }
                if ui
                    .add_enabled(!env.retired, Button::new("登錄部署嘗試"))
                    .clicked()
                {
                    edit = Some(attempt(env_id, None, None))
                }
                if ui.button("記錄環境讀回").clicked() {
                    edit = Some(Change::Observe(Observe {
                        observation_id: Uuid::new_v4().to_string(),
                        environment_id: env_id.clone(),
                        artifact: String::new(),
                        evidence: String::new(),
                        occurred_at: now(),
                    }))
                }
            });
            panel(ui).inner_margin(14).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(format!(
                        "完整交付 {} 項　核對部署 {} 項",
                        counts.delivered.len(),
                        counts.deployed.len()
                    ));
                    if counts.awaiting_observation {
                        ui.colored_label(RED, "尚待環境讀回");
                    }
                    if let Some(latest) = &counts.last_observation {
                        ui.label(format!("最後讀回 · {}", latest.event.artifact));
                        tag(ui, &latest.event.occurred_at);
                    } else {
                        tag(ui, "此環境尚無讀回證據")
                    }
                });
                show_reminders(ui, data, &reminders, eid, &mut self.open);
                history::show(ui, d, env, &mut self.open, &mut edit);
            });
        }
        ui.heading("交付範圍");
        let mut handoffs = d
            .handoffs
            .iter()
            .rev()
            .filter(|h| self.recipient.is_empty() || h.recipient == self.recipient)
            .peekable();
        if d.handoffs.is_empty() {
            tag(ui, "尚無交付草案。選取需求，填入要交付的成果與範圍。");
        } else if handoffs.peek().is_none() {
            tag(ui, "沒有符合此收件人的交付紀錄。");
        }
        for h in handoffs {
            ui.push_id(&h.handoff_id, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(format!(
                        "{} · {} · {}",
                        if h.status == "draft" {
                            "草案"
                        } else {
                            "已交付"
                        },
                        h.artifact,
                        h.recipient
                    ));
                    if h.status == "draft" && ui.button("登錄交付").clicked() {
                        edit = Some(Change::Record {
                            handoff_id: h.handoff_id.clone(),
                            artifact: h.artifact.clone(),
                            recipient: h.recipient.clone(),
                            evidence_kind: d.policy.evidence_kind.clone(),
                            evidence: String::new(),
                            occurred_at: now(),
                        })
                    }
                    if !h.artifact.is_empty() && ui.button("依此範圍登錄部署").clicked() {
                        self.request = Some(entry::Start::Handoff(h.handoff_id.clone()));
                        ui.ctx().request_repaint();
                    }
                });
                tag(
                    ui,
                    &format!(
                        "{} · {}",
                        h.handoff_id,
                        h.occurred_at.as_deref().unwrap_or(&h.created_at)
                    ),
                );
                show_scope(ui, &h.scope, &mut self.open);
                if let Some(proof) = &h.evidence {
                    ui.label(format!(
                        "{} · {}",
                        h.evidence_kind.as_deref().unwrap_or_default(),
                        proof
                    ));
                }
                ui.separator();
            });
        }
        if let Some(action) = self.item_panel(ui, data, eid, worker) {
            edit = Some(action)
        }
        if let Some(change) = edit {
            self.form = Some(Editor::new(d, change))
        }
        let mut result = None;
        if let Some(form) = &mut self.form {
            let closed = sheet(ui.ctx(), message, |ui| {
                if self.request.is_some() {
                    ui.label("尚未建立可用的環境。確認後會接續開啟原部署表單。");
                }
                result = form.show(ui, data)
            });
            if closed {
                self.request = None;
                self.form = None
            }
        }
        result
    }
    fn item_panel(
        &mut self,
        ui: &mut Ui,
        data: &Arc<PlanningSnapshot>,
        env: Option<&str>,
        worker: &Worker,
    ) -> Option<Change> {
        ui.strong("依需求核對");
        search(ui, &mut self.search, "篩選需求", 220.);
        let filter = self.search.trim().to_lowercase();
        let backlog = &data.plan.backlog;
        ScrollArea::vertical()
            .id_salt("delivery-items")
            .max_height(122.)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for card in backlog
                        .items
                        .iter()
                        .filter(|i| i.title.to_lowercase().contains(&filter))
                    {
                        ui.selectable_value(&mut self.item, Some(card.id), &card.title);
                    }
                });
            });
        let item = self.item?;
        if let Some(card) = backlog.items.iter().find(|i| i.id == item) {
            ui.strong(format!("核對 {} · {}", card.kind, card.title));
            tag(ui, &format!("版本 {} · {}", card.source_version, card.id));
        }
        let product = data.product.id;
        let recipient = self.recipient.clone();
        let env = env.map(str::to_owned);
        let key = Filter {
            product,
            item,
            backlog: backlog.revision,
            delivery: data.delivery.revision,
            environment: env.clone(),
            recipient: recipient.clone(),
        };
        let snapshot = Arc::clone(data);
        let detail = self.detail.get(ui, worker, key, move |_| {
            Ok(snapshot.item_delivery(item, Some(&recipient), env.as_deref())?)
        })?;
        if std::mem::take(&mut self.focus_item) {
            ui.scroll_to_cursor(Some(egui::Align::Center));
        }
        let mut change = None;
        ui.horizontal_wrapped(|ui| {
            ui.label(if detail.delivered {
                "已完整交付"
            } else if detail.partial {
                "已部分交付"
            } else {
                "尚未確認交付"
            });
            ui.label(if !detail.deployable {
                "不適用部署"
            } else if detail.awaiting_observation {
                "未確認部署"
            } else if detail.deployed {
                "已核對部署"
            } else if detail.partial_deployment {
                "已部分部署"
            } else {
                "尚未核對到產物"
            });
            if ui
                .button(if detail.deployable {
                    "設為不適用部署"
                } else {
                    "允許部署"
                })
                .clicked()
            {
                change = Some(Change::Applicability {
                    item_id: item,
                    deployable: !detail.deployable,
                })
            }
            if ui.button("返回需求卡").clicked() {
                self.open = Some(item)
            }
        });
        change
    }
}
