use super::*;
use crate::workspace::RecordSet;
use serde_json::json;

#[derive(Default)]
pub(super) struct Review {
    selected: Option<String>,
    confirming: bool,
}

impl Review {
    pub(super) fn caption(&self) -> &'static str {
        if self.confirming {
            "確認獨立審閱"
        } else if self.selected.is_some() {
            "核對文件版本"
        } else {
            "獨立審閱"
        }
    }

    pub(super) fn editing(&self) -> bool {
        self.confirming
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        member: &Participant,
        namespace: &str,
        view: &Value,
    ) -> Option<Intent> {
        let authors = rows(&view["document_authors"]);
        if authors.iter().any(|author| author == member.subject()) {
            ui.colored_label(RED, detail("independent_approval_required"));
        }
        let Some(docs) = view["documents"]
            .as_object()
            .filter(|list| !list.is_empty())
        else {
            tag(ui, "這份工作還沒有文件。");
            return None;
        };
        tag(
            ui,
            &format!(
                "文件作者 · {}",
                authors.iter().map(text).collect::<Vec<_>>().join("、")
            ),
        );
        ui.horizontal_wrapped(|ui| {
            for (id, doc) in docs {
                if ui
                    .add(
                        Button::new(format!("{} · {}", id, text(&doc["name"])))
                            .selected(self.selected.as_ref() == Some(id)),
                    )
                    .clicked()
                {
                    self.selected = Some(id.clone());
                    self.confirming = false;
                }
            }
        });
        let Some((id, doc)) = self.selected.as_deref().and_then(|s| docs.get_key_value(s)) else {
            tag(ui, "選擇文件以核對最新原文、修訂及定稿狀態。");
            return None;
        };
        let revision = rows(&doc["revisions"]).last()?;
        let number = &revision["revision"];
        let label = if revision["final"] == true {
            "定稿"
        } else {
            "草稿"
        };
        let mut signed = false;
        panel(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.strong(format!("{id} · 第 {number} 版 · {label}"));
                if doc["deleted"] == true {
                    ui.colored_label(RED, "已封存");
                }
                tag(ui, text(&revision["created_at"]));
                if ui.button("複製原文").clicked() {
                    ui.ctx().copy_text(text(&revision["content"]).into());
                }
            });
            ui.monospace(text(&revision["hash"]));
            ui.separator();
            ScrollArea::vertical()
                .id_salt(("review", id))
                .max_height((ui.ctx().content_rect().height() - 440.).max(100.))
                .show(ui, |ui| {
                    ui.monospace(text(&revision["content"]));
                });
            ui.separator();
            for approval in rows(&view["approvals"])
                .iter()
                .filter(|row| row["document_id"] == id.as_str())
            {
                let who = text(&approval["principal"]);
                signed |= who == member.subject() && approval["revision"] == *number;
                tag(
                    ui,
                    &format!(
                        "已核准第 {} 版 · {who} · {}",
                        approval["revision"],
                        text(&approval["at"])
                    ),
                );
            }
            if signed {
                ui.strong("您已核准此版本");
            } else if doc["can_approve"] == true {
                if ui.add(primary("核准定稿")).clicked() {
                    self.confirming = true;
                }
            } else if revision["final"] != true {
                tag(ui, "最新版本仍是草稿，尚不能核准。");
            }
        });
        let mut submit = None;
        if self.confirming && !signed && doc["can_approve"] == true {
            egui::Modal::new("review-sign".into()).show(ui.ctx(),|ui|{
                ui.set_width(480f32.min(ui.ctx().content_rect().width()-50.));
                ui.heading("確認獨立審閱");
                ui.label(format!("{} 將核准 {} / {} 的文件 {id} 第 {number} 版。",member.subject(),namespace,member.workflow()));
                ui.label(format!("工作修訂 {} · 僅核准目前核對的定稿，日後的版本需另行審閱。",view["revision"]));
                ui.monospace(text(&revision["hash"]));
                ui.horizontal(|ui|{
                    if ui.button("返回核對").clicked(){ self.confirming=false; }
                    if ui.add(primary("確認核准")).clicked(){
                        self.confirming=false;
                        submit=Some(Intent::Record{
                            product:member.product(),set:RecordSet::Portable(namespace.into()),
                            body:json!({"type":"approve","namespace":namespace,"workflow_id":member.workflow(),
                                "expected_revision":view["revision"],"operation_id":Uuid::new_v4(),
                                "payload":{"document_id":id}}).into(),
                        })
                    }
                });
            });
        }
        submit
    }
}
