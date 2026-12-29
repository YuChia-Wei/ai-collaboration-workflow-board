use super::*;
use scope::{Basis, Outline};
pub(super) struct Editor {
    revision: i32,
    pub change: Change,
    pub stale: bool,
    outline: Outline,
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
impl Editor {
    pub fn new(d: &Delivery, mut change: Change) -> Self {
        let revision = d.revision;
        let mut outline = Outline::default();
        outline.prepare(&mut change, d);
        let modifying = matches!(&change,Change::Environment(e) if !e.environment_id.is_empty());
        Self {
            revision,
            change,
            stale: false,
            outline,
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
        for line in scope.iter().flatten() {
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
                                format!("{}（{}）", env.name, env.environment_id),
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
                    self.outline.show(ui, data, scope, Basis::Draft)
                }
                Change::Record {
                    artifact,
                    recipient,
                    evidence_kind,
                    evidence,
                    occurred_at,
                    handoff_id,
                } => {
                    if d.version_locked(handoff_id) {
                        tag(ui, "此草案已有部署紀錄，版本已鎖定");
                        ui.strong(artifact.as_str());
                    } else {
                        field(ui, "產物與固定版本", artifact);
                    }
                    if d.policy.recipient.is_empty() {
                        field(ui, "收件人", recipient);
                    } else {
                        if let Some(original) =
                            d.handoffs.iter().find(|h| h.handoff_id == *handoff_id)
                            && !original.recipient.is_empty()
                            && original.recipient != d.policy.recipient
                        {
                            tag(
                                ui,
                                &format!("草案原列 {}，請核對實際收件人。", original.recipient),
                            );
                        }
                        recipient.clone_from(&d.policy.recipient);
                    }
                    evidence_kind.clone_from(&d.policy.evidence_kind);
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
                    let basis = if a.mode == "retry" {
                        ui.strong(format!("重試沿用前次版本與範圍 · {}", a.artifact));
                        Basis::Retry
                    } else if let Some(h) = a
                        .handoff_id
                        .as_ref()
                        .and_then(|id| d.handoffs.iter().find(|h| h.handoff_id == *id))
                    {
                        ui.strong(format!("沿用交付版本 · {}", a.artifact));
                        tag(ui, &format!("交付 {} · {}", h.handoff_id, h.recipient));
                        Basis::Linked(h)
                    } else {
                        field(ui, "產物與固定版本", &mut a.artifact);
                        Basis::Deploy
                    };
                    pick(
                        ui,
                        &mut a.result,
                        &[("succeeded", "嘗試成功"), ("failed", "嘗試失敗")],
                    );
                    let has_proof = proof(ui, &mut a.evidence, &mut a.occurred_at);
                    self.outline.show(ui, data, &mut a.scope, basis)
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
