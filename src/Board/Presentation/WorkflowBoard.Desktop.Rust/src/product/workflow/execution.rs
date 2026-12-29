mod editor;
mod plan;
mod report;
use super::*;
use board_composition::collaboration::PROFILE;
use editor::Draft;
pub(crate) use plan::prepare;
use serde_json::json;

#[derive(Default)]
pub(in crate::product) struct Execution {
    document: Read<Value, Value>,
    opened: Option<Value>,
    draft: Option<Draft>,
}

pub(super) fn state_name(status: &str) -> &str {
    match status {
        "draft" => "草稿",
        "active" => "進行中",
        "paused" => "暫停",
        "pending" => "待處理",
        "in_progress" => "已承接",
        "decided" => "已有結論",
        "waived" => "已豁免",
        "blocked" => "受阻",
        "completed" => "完成",
        "cancelled" => "取消",
        "released" => "已交回",
        v => v,
    }
}
fn joined(values: &Value) -> String {
    rows(values)
        .iter()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>()
        .join("、")
}
fn authored(ui: &mut Ui, kind: &str, body: &Value, date: &str, role: &str) {
    if !body.is_null() {
        ui.label(format!("{} · {}", kind, text(&body["summary"])));
        tag(
            ui,
            &format!(
                "{role} · {} · {}",
                text(&body["actor"]["subject_id"]),
                text(&body[date])
            ),
        );
    }
}
fn doc_label(reference: &Value) -> String {
    format!(
        "{} · 第 {} 版",
        text(&reference["document_id"]),
        reference["revision"]
    )
}
fn actions(ui: &mut Ui, view: &Value, draft: &mut Option<Draft>, rights: Option<&[&str]>) {
    let allowed = |name: &str| rights.is_none_or(|list| list.contains(&name));
    let status = text(&view["status"]);
    let plan = &view["plan"];
    ui.horizontal_wrapped(|ui| {
        ui.heading("執行計畫");
        tag(ui, state_name(status));
        if !plan.is_null() {
            tag(ui, &doc_label(plan))
        }
    });
    if !view["pause_reason"].is_null() {
        ui.label(text(&view["pause_reason"]));
    }
    if !plan.is_null() {
        ui.collapsing("目前計畫與結案要求", |ui| {
            ui.label(text(&view["plan_content"]));
            for req in rows(&view["completion_requirements"]) {
                ui.label(format!(
                    "{} · {} · {}",
                    text(&req["id"]),
                    text(&req["description"]),
                    joined(&req["task_ids"])
                ));
            }
            for disp in rows(&view["requirement_dispositions"]) {
                tag(
                    ui,
                    &format!(
                        "{} · {} · {}",
                        text(&disp["requirement_id"]),
                        text(&disp["kind"]),
                        text(&disp["reason"])
                    ),
                );
            }
        });
    }
    let terminal = matches!(status, "completed" | "cancelled");
    let mut button = |ui: &mut Ui, label: &str, name: &'static str| {
        if allowed(name) && ui.button(label).clicked() {
            *draft = Some(Draft::new(name, view, None))
        }
    };
    ui.horizontal_wrapped(|ui| {
        if !terminal {
            button(
                ui,
                if plan.is_null() {
                    "建立計畫"
                } else {
                    "修改計畫"
                },
                "plan.revise",
            );
            match status {
                "draft" if !plan.is_null() => button(ui, "開始工作流", "workflow.start"),
                "active" => button(ui, "暫停工作流", "workflow.pause"),
                "paused" => button(ui, "繼續工作流", "workflow.resume"),
                _ => (),
            }
            if matches!(status, "active" | "paused") {
                button(ui, "完成工作流", "workflow.complete")
            }
            button(ui, "新增決策", "decision.open");
            button(ui, "取消工作流", "workflow.cancel");
        }
        button(ui, "寫入文件", "document.append");
        button(ui, "工作交接", "handoff.record");
        button(ui, "記錄檢查點", "checkpoint.append");
    });
    if !view["result"].is_null() {
        let r = &view["result"];
        if status == "completed" {
            authored(ui, "工作成果", r, "completed_at", "提交者");
        } else {
            ui.label(format!(
                "取消原因 · {}　未完成 · {}",
                text(&r["reason"]),
                text(&r["remaining"])
            ));
        }
    }
    if rows(&view["tasks"]).is_empty() {
        tag(ui, "計畫需要至少一項可開始的任務，建立後即可開始工作流。");
    }
    for task in rows(&view["tasks"]) {
        ui.push_id(text(&task["id"]), |ui| {
            panel(ui).inner_margin(15).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.strong(format!("{} · {}", text(&task["id"]), text(&task["title"])));
                    tag(
                        ui,
                        &format!(
                            "{} · 定義 {}",
                            state_name(text(&task["status"])),
                            task["definition_revision"]
                        ),
                    );
                });
                let def = &task["definition"];
                ui.label(text(&def["description"]));
                if !rows(&def["dependencies"]).is_empty() {
                    tag(ui, &format!("前置任務 · {}", joined(&def["dependencies"])))
                }
                if !rows(&task["blocking_decision_ids"]).is_empty() {
                    ui.colored_label(
                        RED,
                        format!("等待決策 · {}", joined(&task["blocking_decision_ids"])),
                    );
                }
                if task["status"] == "blocked" {
                    ui.colored_label(RED, text(&task["block_reason"]));
                }
                if task["status"] == "cancelled" {
                    ui.label(text(&task["cancel_reason"]));
                }
                let assignment = &task["assignment"];
                if !assignment.is_null() {
                    tag(
                        ui,
                        &format!(
                            "{} · 第 {} 次承接 · {}",
                            text(&assignment["actor"]["subject_id"]),
                            assignment["ref"]["generation"],
                            text(&assignment["started_at"])
                        ),
                    )
                }
                authored(ui, "最新進度", &task["progress"], "at", "回報者");
                let evidence = joined(&task["progress"]["evidence_ids"]);
                if !evidence.is_empty() {
                    tag(ui, &format!("進度證據 · {evidence}"));
                }
                authored(ui, "成果", &task["result"], "completed_at", "提交者");
                ui.collapsing("核對條件與成果依據", |ui| {
                    for c in rows(&def["completion_criteria"]) {
                        ui.label(format!("• {}", text(c)));
                    }
                    for c in rows(&task["result"]["criterion_results"]) {
                        ui.label(format!("符合 · {}", text(&c["explanation"])));
                        let ids = joined(&c["evidence_ids"]);
                        if !ids.is_empty() {
                            tag(ui, &format!("判定證據 · {ids}"));
                        }
                    }
                    for d in rows(&task["result"]["artifacts"]) {
                        tag(ui, &doc_label(&d["ref"]))
                    }
                    if !def["plan_basis"].is_null() {
                        tag(ui, &format!("依據 {}", doc_label(&def["plan_basis"])))
                    }
                });
                if terminal || matches!(text(&task["status"]), "completed" | "cancelled") {
                    return;
                }
                if !assignment.is_null() && task["can_report"] == false {
                    tag(ui, "由其他人承接。僅承接者可回報進度與提交成果。");
                }
                ui.horizontal_wrapped(|ui| {
                    let mut action = |label: &str, kind: &'static str| {
                        if allowed(kind) && ui.button(label).clicked() {
                            *draft = Some(Draft::new(kind, view, Some(task)))
                        }
                    };
                    if task["claimable"] == true {
                        action("認領任務", "task.claim")
                    }
                    if !assignment.is_null() {
                        if task["can_report"] == true {
                            action("回報進度", "task.progress");
                            action("完成任務", "task.complete");
                        }
                        if task["can_release"] == true {
                            action("交回任務", "task.release");
                            action("標示受阻", "task.block");
                        }
                    } else if task["status"] == "blocked" {
                        action("解除阻礙", "task.unblock")
                    }
                    action("取消任務", "task.cancel");
                });
            });
        });
    }
    for decision in rows(&view["decisions"]) {
        ui.push_id(text(&decision["id"]), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.strong(format!(
                    "{} · {}",
                    text(&decision["id"]),
                    text(&decision["question"])
                ));
                tag(ui, state_name(text(&decision["status"])));
                if decision["status"] == "pending"
                    && !terminal
                    && allowed("decision.resolve")
                    && ui.button("作成決策").clicked()
                {
                    *draft = Some(Draft::new("decision.resolve", view, Some(decision)))
                }
            });
            if !decision["resolution"].is_null() {
                let r = &decision["resolution"];
                ui.label(format!(
                    "{}　{} · {}",
                    text(&r["value"]),
                    text(&r["reason"]),
                    text(&r["actor"]["subject_id"])
                ));
            }
        });
    }
}

fn history(ui: &mut Ui, view: &Value) {
    for record in rows(&view["handoffs"]).iter().rev() {
        let h = &record["handoff"];
        ui.horizontal_wrapped(|ui| {
            ui.strong("交接");
            tag(
                ui,
                &format!(
                    "{} · {} · {}",
                    text(&record["actor"]["subject_id"]),
                    text(&record["task_id"]),
                    text(&record["created_at"])
                ),
            )
        });
        ui.label(format!(
            "已完成 · {}\n待處理 · {}\n下一步 · {}",
            text(&h["completed"]),
            text(&h["remaining"]),
            text(&h["next_step"])
        ));
        if !rows(&h["blockers"]).is_empty() {
            tag(ui, &format!("阻礙 · {}", joined(&h["blockers"])))
        }
        for r in rows(&h["artifact_refs"]) {
            tag(ui, &doc_label(&r["ref"]))
        }
    }
    for checkpoint in rows(&view["checkpoints"]).iter().rev() {
        ui.label(format!(
            "檢查點 · {}\n下一步 · {}",
            text(&checkpoint["observation"]),
            text(&checkpoint["next_step"])
        ));
        tag(ui, text(&checkpoint["created_at"]));
    }
    for e in rows(&view["evidence"]).iter().rev() {
        ui.label(format!(
            "證據 · {} · {}",
            report::outcome_label(text(&e["outcome"])),
            text(&e["summary"])
        ));
        tag(
            ui,
            &format!(
                "{} · {}",
                text(&e["id"]),
                e["observed_at"].as_str().unwrap_or("未指定觀察時間")
            ),
        );
        let restrictions = joined(&e["limitations"]);
        if !restrictions.is_empty() {
            tag(ui, &format!("限制 · {restrictions}"))
        }
        for r in rows(&e["artifact_refs"]) {
            if r["kind"] == "document" {
                tag(ui, &doc_label(&r["ref"]))
            }
        }
    }
    if !rows(&view["assignments"]).is_empty() {
        ui.collapsing("承接紀錄", |ui| {
            for e in rows(&view["assignments"]).iter().rev() {
                ui.label(format!(
                    "{} · 第 {} 代 · {} · {}",
                    text(&e["task_id"]),
                    e["ref"]["generation"],
                    text(&e["actor"]["subject_id"]),
                    state_name(text(&e["status"]))
                ));
                tag(ui, text(&e["ref"]["assignment_id"]));
            }
        });
    }
}

impl Execution {
    pub fn editing(&self) -> bool {
        self.draft.is_some() || self.opened.is_some()
    }
    pub fn decision(&mut self, accepted: bool, reason: &str) {
        if accepted {
            self.draft = None
        } else if let Some(d) = &mut self.draft {
            d.reject(reason)
        }
    }
    pub fn show(
        &mut self,
        ui: &mut Ui,
        worker: &Worker,
        state: &Value,
        message: &Option<(bool, String)>,
        participant: Option<&crate::workspace::Participant>,
    ) -> Option<Intent> {
        let rights = participant.map(crate::workspace::Participant::commands);
        actions(ui, state, &mut self.draft, rights.as_deref());
        if !rows(&state["documents"]).is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.strong("文件原文");
                for d in rows(&state["documents"]).iter().rev() {
                    let r = &d["ref"];
                    if ui.button(doc_label(r)).clicked() {
                        self.opened = Some(r.clone())
                    }
                }
            });
        }
        history(ui, state);
        if let Some(r) = self.opened.clone() {
            let mut close = false;
            egui::Modal::new("original".into()).show(ui.ctx(), |ui| {
                ui.set_width(550.);
                ui.heading(doc_label(&r));
                let request=json!({"service_contract_version":PROFILE,"schema_version":"2.0","query":"document.read","payload":{"workflow_ref":state["workflow_ref"],"document_ref":r}});
                let member=participant.cloned();
                if let Some(doc) = self.document.get(ui,worker,request.clone(),move |w| {
                    match member {
                        None => w.query(&request),
                        Some(p)=> p.task_document(w,&request["payload"]["document_ref"])
                    }
                }) {
                    tag(ui,text(&r["content_hash"]));
                    if ui.button("複製原文").clicked(){ui.ctx().copy_text(text(&doc["content"]).into())}
                    ScrollArea::vertical().max_height(ui.ctx().content_rect().height()-220.).show(ui,|ui|{ui.monospace(text(&doc["content"]));});
                }
                close=ui.button("關閉文件").clicked();
            });
            if close {
                self.opened = None
            }
        }
        let draft = self.draft.as_mut()?;
        match editor_sheet(ui.ctx(), message, |ui| Some(draft.show(ui, state))) {
            EditorAction::Submit => Some(draft.intent(state)),
            EditorAction::Editing => None,
            EditorAction::Cancel => {
                self.draft = None;
                None
            }
        }
    }
}
