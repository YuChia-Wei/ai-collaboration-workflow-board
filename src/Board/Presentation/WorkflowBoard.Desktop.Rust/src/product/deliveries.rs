mod editor;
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

impl Tracker {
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
                edit = Some(Change::Environment(Environment {
                    environment_id: String::new(),
                    name: String::new(),
                    purpose: String::new(),
                    retired: false,
                }))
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
            ui.label("環境");
            if d.environments.is_empty() {
                tag(ui, "先新增驗收或正式環境，再記錄嘗試和讀回。");
            }
            for env in &d.environments {
                let suffix = if env.retired {
                    " · 停用"
                } else if d.policy.primary_environment_id.as_ref() == Some(&env.environment_id) {
                    " · 主要"
                } else {
                    ""
                };
                ui.selectable_value(
                    &mut self.environment,
                    Some(env.environment_id.clone()),
                    format!("{}{}", env.name, suffix),
                );
            }
        });
        let selected = self
            .environment
            .as_ref()
            .or(d.policy.primary_environment_id.as_ref());
        let env = d
            .environments
            .iter()
            .find(|e| Some(&e.environment_id) == selected)
            .or_else(|| d.environments.first());
        let eid = env.map(|e| e.environment_id.as_str());
        let who = (!self.recipient.is_empty()).then_some(self.recipient.as_str());
        let counts = d.milestones(who, eid);
        if let Some(env) = env {
            let env_id = &env.environment_id;
            ui.horizontal_wrapped(|ui| {
                ui.strong(&env.name);
                tag(ui, &format!("{} · {}", env_id, env.purpose));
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
                for a in d
                    .attempts
                    .iter()
                    .rev()
                    .filter(|a| a.environment_id == *env_id)
                {
                    let mode = match a.mode.as_str() {
                        "rollback" => "復原",
                        "retry" => "重試",
                        _ => "部署",
                    };
                    let failed = a.result == "failed";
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
                        if ui
                            .add_enabled(
                                !env.retired,
                                Button::new(if failed {
                                    "登錄重試"
                                } else {
                                    "登錄復原"
                                }),
                            )
                            .clicked()
                        {
                            edit = Some(attempt(env_id, None, Some(a)))
                        }
                    });
                    ui.push_id(&a.attempt_id, |ui| {
                        ui.collapsing("嘗試證據與範圍", |ui| {
                            ui.monospace(&a.attempt_id);
                            ui.label(&a.evidence);
                            if let Some(prior) = &a.previous_id {
                                tag(ui, &format!("依據 {prior}"))
                            }
                            show_scope(ui, &a.scope, &mut self.open);
                        });
                    });
                }
                for o in d
                    .observations
                    .iter()
                    .rev()
                    .filter(|o| o.event.environment_id == *env_id)
                {
                    ui.label(format!("讀回 {} · {}", o.event.artifact, o.event.evidence));
                    tag(ui, &o.event.occurred_at);
                }
            });
        }
        ui.horizontal_wrapped(|ui| {
            ui.heading("交付範圍");
            search(ui, &mut self.recipient, "按收件人篩選", 180.);
            tag(ui, "輸入完整收件人");
            if !self.recipient.is_empty() && ui.button("清除收件人").clicked() {
                self.recipient.clear();
            }
        });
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
                    if let Some(env) = env
                        && !env.retired
                        && !h.artifact.is_empty()
                        && ui.button("依此範圍登錄部署").clicked()
                    {
                        edit = Some(attempt(&env.environment_id, Some(h), None))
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
            self.form = Some(Editor::new(d.revision, change))
        }
        let mut result = None;
        if let Some(form) = &mut self.form {
            let closed = sheet(ui.ctx(), message, |ui| result = form.show(ui, data));
            if closed {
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
