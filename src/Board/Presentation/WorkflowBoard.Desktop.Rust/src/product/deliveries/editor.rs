use super::*;
pub(super) struct Editor {
    revision: i32,
    pub change: Change,
    pub stale: bool,
    search: String,
    review: bool,
    modifying: bool,
}
fn proof(ui: &mut Ui, evidence: &mut String, at: &mut String) -> bool {
    area(ui, "證據或原始紀錄位置", evidence);
    field(ui, "發生時間（UTC）", at);
    if ui.button("使用目前時間").clicked() {
        *at = now()
    }
    !evidence.trim().is_empty() && !at.is_empty()
}
fn outline(
    ui: &mut Ui,
    snapshot: &PlanningSnapshot,
    scope: &mut Vec<Selection>,
    filter: &mut String,
) -> bool {
    ui.label("選取要記錄的成果（含明確排除，最多 30 項）");
    ui.add(
        TextEdit::singleline(filter)
            .hint_text("尋找需求")
            .desired_width(200.),
    );
    let search = filter.trim().to_lowercase();
    ScrollArea::vertical()
        .id_salt("scope")
        .max_height(230.)
        .show(ui, |ui| {
            for item in &snapshot.plan.backlog.items {
                if !item.title.to_lowercase().contains(&search) {
                    continue;
                }
                ui.push_id(item.id, |ui| {
                    let mut active = scope.iter().any(|s| s.item_id == item.id);
                    let label = format!(
                        "{} · {} · 版本 {}",
                        item.kind, item.title, item.source_version
                    );
                    if ui.checkbox(&mut active, label).changed() {
                        if active {
                            scope.push(Selection {
                                item_id: item.id,
                                outcome: String::new(),
                                coverage: "partial".into(),
                                included: true,
                            });
                        } else {
                            scope.retain(|s| s.item_id != item.id)
                        }
                    }
                    if let Some(row) = scope.iter_mut().find(|s| s.item_id == item.id) {
                        field(ui, &format!("成果說明 · {}", item.title), &mut row.outcome);
                        ui.horizontal_wrapped(|ui| {
                            ui.selectable_value(&mut row.included, true, "納入");
                            ui.selectable_value(&mut row.included, false, "排除");
                            pick(
                                ui,
                                &mut row.coverage,
                                &[("partial", "部分範圍"), ("full", "完整範圍")],
                            );
                        });
                    }
                });
            }
        });
    scope.len() <= 30
        && scope.iter().any(|s| s.included)
        && scope.iter().all(|s| !s.outcome.trim().is_empty())
}
impl Editor {
    pub fn new(revision: i32, change: Change) -> Self {
        let modifying = matches!(&change,Change::Environment(e) if !e.environment_id.is_empty());
        Self {
            revision,
            change,
            stale: false,
            search: String::new(),
            review: false,
            modifying,
        }
    }
    fn review_scope(&self, ui: &mut Ui, data: &PlanningSnapshot) {
        let scope = match &self.change {
            Change::Draft {
                scope,
                artifact,
                recipient,
                ..
            } => {
                ui.label(format!("草案 · {artifact} · {recipient}"));
                scope
            }
            Change::Attempt(a) => {
                ui.label(format!(
                    "{} · {} · {}",
                    a.environment_id,
                    a.artifact,
                    if a.result == "succeeded" {
                        "成功"
                    } else {
                        "失敗"
                    }
                ));
                ui.label(&a.evidence);
                &a.scope
            }
            _ => return,
        };
        for line in scope {
            if let Some(card) = data
                .plan
                .backlog
                .items
                .iter()
                .find(|i| i.id == line.item_id)
            {
                ui.label(format!(
                    "{} · 版本 {} · {} · {}",
                    card.title,
                    card.source_version,
                    if !line.included {
                        "排除"
                    } else if line.coverage == "full" {
                        "完整"
                    } else {
                        "部分"
                    },
                    line.outcome
                ));
            }
        }
    }
    pub fn show(&mut self, ui: &mut Ui, data: &PlanningSnapshot) -> Option<Intent> {
        let d = &data.delivery;
        let title = match &self.change {
            Change::Environment(_) => "環境設定",
            Change::Policy(_) => "交付政策",
            Change::Applicability { .. } => "部署適用性",
            Change::Draft { .. } => "交付草案",
            Change::Record { .. } => "交付紀錄",
            Change::Attempt(_) => "部署紀錄",
            Change::Observe(_) => "環境讀回",
        };
        ui.heading(title);
        tag(
            ui,
            &format!("交付修訂 {} · 僅登錄，不會發出部署請求", self.revision),
        );
        if self.stale {
            ui.colored_label(
                RED,
                format!("最新修訂 {}，請核對政策、嘗試和範圍。", d.revision),
            );
            if ui.button("使用最新交付修訂，重新核對草稿").clicked() {
                self.stale = false;
                self.revision = d.revision;
                self.review = false;
            }
        }
        if self.review {
            self.review_scope(ui, data);
            if ui.button("返回修改範圍").clicked() {
                self.review = false;
            }
        } else {
            let ready = match &mut self.change {
                Change::Environment(e) => {
                    ui.add_enabled_ui(!self.modifying, |ui| {
                        field(ui, "環境識別碼", &mut e.environment_id);
                    });
                    field(ui, "環境名稱", &mut e.name);
                    field(ui, "用途（選填）", &mut e.purpose);
                    if self.modifying {
                        ui.checkbox(&mut e.retired, "停用此環境");
                    }
                    board_wire::identifier(&e.environment_id) && !e.name.trim().is_empty()
                }
                Change::Policy(p) => {
                    ui.label("主要環境");
                    ui.horizontal_wrapped(|ui| {
                        ui.selectable_value(&mut p.primary_environment_id, None, "不指定");
                        for env in d.environments.iter().filter(|e| !e.retired) {
                            ui.selectable_value(
                                &mut p.primary_environment_id,
                                Some(env.environment_id.clone()),
                                &env.name,
                            );
                        }
                    });
                    field(ui, "指定收件人（選填）", &mut p.recipient);
                    field(ui, "證據類型", &mut p.evidence_kind);
                    !p.evidence_kind.trim().is_empty()
                }
                Change::Applicability {
                    item_id,
                    deployable,
                } => {
                    if let Some(item) = data.plan.backlog.items.iter().find(|i| i.id == *item_id) {
                        ui.label(&item.title);
                    }
                    ui.strong(if *deployable {
                        "允許部署"
                    } else {
                        "設為不適用部署"
                    });
                    true
                }
                Change::Draft {
                    scope,
                    artifact,
                    recipient,
                    ..
                } => {
                    field(ui, "產物與固定版本（可稍後補上）", artifact);
                    field(ui, "收件人", recipient);
                    outline(ui, data, scope, &mut self.search)
                }
                Change::Record {
                    artifact,
                    recipient,
                    evidence_kind,
                    evidence,
                    occurred_at,
                    ..
                } => {
                    field(ui, "產物與固定版本", artifact);
                    field(ui, "收件人", recipient);
                    field(ui, "證據類型", evidence_kind);
                    tag(
                        ui,
                        &format!(
                            "目前政策 · 收件人 {} · 證據 {}",
                            d.policy.recipient, d.policy.evidence_kind
                        ),
                    );
                    proof(ui, evidence, occurred_at)
                        && !artifact.trim().is_empty()
                        && !recipient.trim().is_empty()
                }
                Change::Attempt(a) => {
                    let mode = match a.mode.as_str() {
                        "rollback" => "復原",
                        "retry" => "重試",
                        _ => "部署",
                    };
                    ui.strong(format!("{} · {mode}", a.environment_id));
                    if let Some(p) = &a.previous_id {
                        tag(ui, &format!("前次嘗試 {p}"))
                    }
                    field(ui, "產物與固定版本", &mut a.artifact);
                    pick(
                        ui,
                        &mut a.result,
                        &[("succeeded", "嘗試成功"), ("failed", "嘗試失敗")],
                    );
                    let has_proof = proof(ui, &mut a.evidence, &mut a.occurred_at);
                    outline(ui, data, &mut a.scope, &mut self.search)
                        && !a.artifact.trim().is_empty()
                        && !a.result.is_empty()
                        && has_proof
                }
                Change::Observe(o) => {
                    ui.strong(format!("環境 · {}", o.environment_id));
                    field(ui, "實際讀回的產物與固定版本", &mut o.artifact);
                    proof(ui, &mut o.evidence, &mut o.occurred_at) && !o.artifact.trim().is_empty()
                }
            };
            if matches!(self.change, Change::Draft { .. } | Change::Attempt(_)) {
                if ui
                    .add_enabled(ready && !self.stale, primary("核對交付範圍"))
                    .clicked()
                {
                    self.review = true;
                }
                return None;
            }
            if !ready {
                return None;
            }
        }
        if ui
            .add_enabled(!self.stale, primary(&format!("確認{title}")))
            .clicked()
        {
            return Some(Intent::Deliver(Operation {
                product_id: data.product.id,
                operation_id: Uuid::new_v4(),
                expected_revision: self.revision,
                actor: "local-owner".into(),
                change: self.change.clone(),
            }));
        }
        None
    }
}
