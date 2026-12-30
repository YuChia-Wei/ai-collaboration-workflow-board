use super::*;
use crate::product::chooser::{Chooser, Mode};
use base64::{Engine, engine::general_purpose::STANDARD};
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Clone)]
pub(super) enum Kind {
    New,
    Edit,
    Step,
    Lifecycle(Option<String>),
    Document(&'static str, String),
    Log,
    Evidence,
    Handoff,
}
impl Kind {
    fn name(&self) -> &str {
        match self {
            Self::New => "新增紀錄",
            Self::Edit => "編輯紀錄",
            Self::Step => "新增紀錄任務",
            Self::Lifecycle(Some(_)) => "變更任務狀態",
            Self::Lifecycle(None) => "變更整體狀態",
            Self::Log => "寫工作日誌",
            Self::Handoff => "新增交接",
            Self::Evidence => "新增證據",
            Self::Document(a, _) => match *a {
                "create" => "建立文件",
                "revise" => "修訂文件",
                "rename" => "更改文件名稱",
                _ => "封存文件",
            },
        }
    }
}
fn lines(value: &str) -> Vec<&str> {
    value
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect()
}
#[derive(Default)]
struct Fields(BTreeMap<&'static str, String>);
impl Fields {
    fn get(&self, key: &'static str) -> &str {
        self.0.get(key).map_or("", String::as_str)
    }
    fn set(&mut self, key: &'static str, value: &str) {
        self.0.insert(key, value.into());
    }
    fn bind(&mut self, key: &'static str) -> &mut String {
        self.0.entry(key).or_default()
    }
    fn input(&mut self, ui: &mut Ui, fields: &[(&'static str, &str)]) {
        for &(key, label) in fields {
            if let Some(multiline) = label.strip_prefix('+') {
                area(ui, multiline, self.bind(key));
            } else {
                field(ui, label, self.bind(key));
            }
        }
    }
    fn subset(&self, keys: &[&'static str]) -> Value {
        Value::Object(
            keys.iter()
                .map(|k| ((*k).into(), self.get(k).into()))
                .collect(),
        )
    }
}
pub(super) struct Form {
    kind: Kind,
    version: i64,
    workflow: String,
    fields: Fields,
    selected: Vec<String>,
    successor: String,
    required: bool,
    final_version: bool,
    human: bool,
    chooser: Chooser,
    attachment: Read<PathBuf, String>,
    bytes: Option<String>,
}
fn toggle(ui: &mut Ui, selected: &mut Vec<String>, id: &str, label: &str) {
    let mut chosen = selected.iter().any(|s| s == id);
    if ui.checkbox(&mut chosen, label).changed() {
        if chosen {
            selected.push(id.to_owned())
        } else {
            selected.retain(|v| v != id)
        }
    }
}
impl Form {
    pub fn new(kind: Kind, human: bool, w: &Value) -> Self {
        let mut fields = Fields::default();
        for key in [
            "owner_skill",
            "workflow_kind",
            "title",
            "goal",
            "authorized_scope",
            "next_step",
            "next_owner",
        ] {
            fields.set(key, text(&w[key]));
        }
        for key in ["repo", "branch", "commit"] {
            fields.set(key, text(&w["source"][key]));
        }
        let mut selected = vec![];
        match &kind {
            Kind::New => {
                fields.set("workflow_kind", "manual");
                fields.set("policy_version", "1");
                fields.set("template_version", "1");
            }
            Kind::Step => {
                fields.set("title", "");
                fields.set("id", &format!("T{}", values(&w["steps"]).count() + 1));
            }
            Kind::Evidence => fields.set("id", &format!("E{}", values(&w["evidence"]).count() + 1)),
            Kind::Handoff => {
                fields.set("next_step", "");
                fields.set("next_owner", "");
            }
            Kind::Lifecycle(id) => {
                let row = match id {
                    Some(id) => &w["steps"][id],
                    None => w,
                };
                selected = rows(&row["evidence_ids"])
                    .iter()
                    .map(|v| text(v).to_owned())
                    .collect()
            }
            Kind::Document(action, id) => {
                fields.set("id", id);
                fields.set(
                    "name",
                    if *action == "rename" {
                        text(&w["documents"][id]["name"])
                    } else {
                        ""
                    },
                );
            }
            _ => (),
        }
        Self {
            workflow: if matches!(&kind, Kind::New) {
                String::new()
            } else {
                text(&w["id"]).to_owned()
            },
            version: w["revision"].as_i64().unwrap_or_default(),
            kind,
            fields,
            selected,
            successor: String::new(),
            required: false,
            final_version: false,
            human,
            chooser: Chooser::default(),
            attachment: Read::default(),
            bytes: None,
        }
    }
    pub fn creating(&self) -> bool {
        matches!(self.kind, Kind::New)
    }
    fn status(&mut self, ui: &mut Ui, w: &Value, target: Option<&str>) {
        let f = &mut self.fields;
        let row = target.map_or(w, |id| &w["steps"][id]);
        ui.strong(format!(
            "{} · 目前{}",
            text(&row["title"]),
            state(text(&row["status"]))
        ));
        if self.human {
            pick(
                ui,
                f.bind("status"),
                &[
                    ("pending", "待處理"),
                    ("in_progress", "進行中"),
                    ("completed", "完成"),
                    ("deferred", "延後"),
                ],
            );
            if f.get("status") == "deferred" {
                f.input(
                    ui,
                    &[
                        ("deferred_reason", "延後原因"),
                        ("resume_condition", "恢復條件"),
                    ],
                );
            }
            if f.get("status") == "completed" {
                f.input(ui, &[("result_summary", "+完成摘要")]);
                pick(
                    ui,
                    f.bind("finding_status"),
                    &[
                        ("no_findings", "無發現事項"),
                        ("addressed", "已處理發現事項"),
                    ],
                );
            }
            if target.is_some()
                && row["status"] == "in_progress"
                && f.get("status") != "in_progress"
            {
                ui.label("任務結束後");
                ui.selectable_value(&mut self.successor, String::new(), "此工作暫無執行中任務");
                for task in values(&w["steps"])
                    .filter(|t| matches!(text(&t["status"]), "pending" | "deferred"))
                {
                    ui.selectable_value(
                        &mut self.successor,
                        text(&task["id"]).to_owned(),
                        format!("接著執行 {}", text(&task["title"])),
                    );
                }
            }
        } else {
            if row["status"] == "active" {
                pick(
                    ui,
                    f.bind("status"),
                    &[("blocked", "受阻"), ("completed", "完成")],
                );
            } else {
                pick(ui, f.bind("status"), &[("active", "開始執行")]);
            }
            if f.get("status") == "blocked" {
                f.input(ui, &[("blockers", "+阻礙，每行一項")]);
            }
            if target.is_some() && f.get("status") == "completed" {
                f.input(ui, &[("result", "+工作結果")]);
            }
        }
        if target.is_some() {
            ui.label(if self.human {
                "引用證據"
            } else {
                "引用證據（完成時必填）"
            });
            for e in values(&w["evidence"]) {
                toggle(
                    ui,
                    &mut self.selected,
                    text(&e["id"]),
                    &format!("{} · {}", text(&e["id"]), text(&e["result"])),
                )
            }
        }
    }
    fn controls(&mut self, ui: &mut Ui, worker: &Worker, w: &Value) -> bool {
        let create = self.creating();
        let f = &mut self.fields;
        match self.kind.clone() {
            Kind::New | Kind::Edit => {
                if create {
                    field(ui, "工作識別碼", &mut self.workflow);
                }
                if self.human || create {
                    f.input(
                        ui,
                        &[
                            ("title", "紀錄標題"),
                            ("goal", "工作目標"),
                            ("authorized_scope", "授權範圍"),
                        ],
                    );
                    if self.human {
                        f.input(
                            ui,
                            &[("workflow_kind", "工作類別"), ("owner_skill", "負責技能")],
                        );
                    } else {
                        f.input(
                            ui,
                            &[
                                ("policy_version", "政策版本"),
                                ("template_version", "範本版本"),
                                ("repo", "來源倉庫"),
                                ("branch", "來源分支"),
                                ("commit", "來源提交"),
                            ],
                        );
                    }
                }
                f.input(ui, &[("next_step", "下一步"), ("next_owner", "接手人")]);
                if self.human {
                    ui.collapsing("來源資訊（選填）", |ui| {
                        f.input(
                            ui,
                            &[
                                ("repo", "HTTPS 倉庫網址"),
                                ("branch", "分支"),
                                ("commit", "提交"),
                            ],
                        )
                    });
                }
            }
            Kind::Step => {
                f.input(
                    ui,
                    &[
                        ("id", "任務識別碼"),
                        ("title", "任務標題"),
                        ("owner_skill", "負責技能"),
                    ],
                );
                if self.human {
                    for t in values(&w["steps"]) {
                        toggle(
                            ui,
                            &mut self.selected,
                            text(&t["id"]),
                            &format!("前置 · {}", text(&t["title"])),
                        )
                    }
                }
            }
            Kind::Lifecycle(id) => {
                self.status(ui, w, id.as_deref());
                return !self.fields.get("status").is_empty();
            }
            Kind::Log => f.input(ui, &[("text", "+日誌內容")]),
            Kind::Handoff => f.input(
                ui,
                &[
                    ("next_step", "下一步"),
                    ("next_owner", "接手人"),
                    ("blockers", "阻礙（選填）"),
                    ("failures", "失敗（選填）"),
                    ("limitations", "限制（選填）"),
                ],
            ),
            Kind::Evidence => {
                f.input(
                    ui,
                    &[
                        ("id", "證據識別碼"),
                        ("command", "核對方式或命令"),
                        ("result", "檢查結果"),
                        ("commit", "來源提交"),
                        ("environment", "作業環境"),
                    ],
                );
                pick(
                    ui,
                    f.bind("outcome"),
                    &[
                        ("passed", "通過"),
                        ("failed", "失敗"),
                        ("interrupted", "中斷"),
                        ("blocked", "受阻"),
                    ],
                );
                if self.human {
                    ui.selectable_value(f.bind("outcome"), "not_run".into(), "未執行");
                } else {
                    self.bytes = None;
                    if let Some(path) =
                        self.chooser
                            .show(ui, "附加檔案（選填，最多 1 MiB）", Mode::Open)
                    {
                        let Some(content) =
                            self.attachment.get(ui, worker, path.clone(), move |_| {
                                Ok(STANDARD
                                    .encode(crate::workspace::files::read(&path, 1_048_576)?))
                            })
                        else {
                            return false;
                        };
                        self.bytes = Some(content.clone());
                    } else if !self.chooser.empty() {
                        return false;
                    }
                }
                return !f.get("outcome").is_empty();
            }
            Kind::Document(action, id) => {
                if action == "create" {
                    f.input(ui, &[("id", "文件識別碼")]);
                    ui.checkbox(&mut self.required, "列為必要文件");
                } else {
                    ui.strong(format!("文件 · {id}"));
                }
                if matches!(action, "create" | "rename") {
                    f.input(ui, &[("name", "文件名稱")]);
                }
                if matches!(action, "create" | "revise") {
                    if action == "revise" {
                        pick(
                            ui,
                            f.bind("relation"),
                            &[
                                ("erratum", "勘誤"),
                                ("addendum", "補充"),
                                ("successor", "後繼版本"),
                            ],
                        );
                    }
                    f.input(ui, &[("content", "+文件原文")]);
                    ui.checkbox(&mut self.final_version, "定稿");
                    return !f.get("id").trim().is_empty() && !f.get("content").is_empty();
                }
                if action == "archive" {
                    ui.label("封存後仍可核對歷史版本，無法再編輯此文件。");
                }
            }
        }
        true
    }

    fn lifecycle(&self, w: &Value, target: Option<&str>) -> (&'static str, Value) {
        let f = &self.fields;
        let status = f.get("status");
        if !self.human {
            let mut p = json!({"status":status,"blockers":lines(f.get("blockers"))});
            if let Some(id) = target {
                p["id"] = id.into();
                p["evidence_ids"] = json!(self.selected);
                if status == "completed" {
                    p["result"] = f.get("result").into()
                }
                return ("update_step", p);
            }
            return ("update_workflow", p);
        }
        let mut p = json!({});
        if status == "deferred" {
            p = f.subset(&["deferred_reason", "resume_condition"])
        }
        if let Some(id) = target {
            p["task_id"] = id.into();
            p["status"] = status.into();
            p["evidence_ids"] = json!(self.selected);
            if status == "completed" {
                p["result_summary"] = f.get("result_summary").into();
                p["finding_status"] = f.get("finding_status").into()
            }
            if w["steps"][id]["status"] == "in_progress" && status != "in_progress" {
                if self.successor.is_empty() {
                    p["workflow_status"] = if status == "deferred" {
                        "deferred"
                    } else {
                        "pending"
                    }
                    .into();
                } else {
                    p["next_task_id"] = self.successor.clone().into()
                }
            }
        } else {
            p["workflow_status"] = status.into();
            if status == "completed" {
                p["workflow_result"] = f.get("result_summary").into();
                p["workflow_finding_status"] = f.get("finding_status").into()
            }
        }
        ("transition", p)
    }
    fn payload(&self, w: &Value) -> (&'static str, Value) {
        let f = &self.fields;
        match &self.kind {
            Kind::New | Kind::Edit => {
                let mut p = f.subset(&["next_step", "next_owner"]);
                if self.human || self.creating() {
                    for k in ["title", "goal", "authorized_scope"] {
                        p[k] = f.get(k).into()
                    }
                    if self.human {
                        p["workflow_kind"] = f.get("workflow_kind").into();
                        p["owner_skill"] = f.get("owner_skill").into();
                    } else {
                        p["template_version"] = f.get("template_version").into();
                        p["policy_version"] = f.get("policy_version").into()
                    }
                    p["source"] = f.subset(&["repo", "branch", "commit"]);
                }
                (
                    if self.creating() {
                        "create_workflow"
                    } else {
                        "update_workflow"
                    },
                    p,
                )
            }
            Kind::Step => {
                let mut p = f.subset(&["id", "owner_skill", "title"]);
                if self.human {
                    p["dependencies"] = json!(self.selected);
                    ("add_task", p)
                } else {
                    p["order"] = (values(&w["steps"]).count() + 1).into();
                    ("add_step", p)
                }
            }
            Kind::Lifecycle(id) => self.lifecycle(w, id.as_deref()),
            Kind::Log => ("log", f.subset(&["text"])),
            Kind::Handoff => {
                let mut p = f.subset(&["next_step", "next_owner"]);
                for key in ["blockers", "failures", "limitations"] {
                    p[key] = json!(lines(f.get(key)))
                }
                ("handoff", p)
            }
            Kind::Document(action, _) => {
                let mut p = json!({"id":f.get("id"),"action":action});
                if matches!(*action, "create" | "rename") && !f.get("name").is_empty() {
                    p["name"] = f.get("name").into()
                }
                if *action == "create" {
                    p["required"] = self.required.into()
                }
                if matches!(*action, "create" | "revise") {
                    p["content"] = f.get("content").into();
                    p["final"] = self.final_version.into();
                    if !f.get("relation").is_empty() {
                        p["relation"] = f.get("relation").into()
                    }
                }
                ("document", p)
            }
            Kind::Evidence => {
                let mut p = f.subset(&["id", "command", "result", "outcome"]);
                p["source_commit"] = f.get("commit").into();
                p["environment"] = json!({"platform":f.get("environment")});
                if let Some(ref bytes) = self.bytes {
                    p["blob_base64"] = bytes.clone().into()
                }
                ("evidence", p)
            }
        }
    }
    pub fn show(
        &mut self,
        ui: &mut Ui,
        worker: &Worker,
        product: Uuid,
        set: &RecordSet,
        w: &Value,
    ) -> Option<Intent> {
        ui.heading(self.kind.name());
        if !self.creating() {
            tag(ui, &format!("{} · 修訂 {}", self.workflow, self.version));
        }
        let stale = !self.creating() && (w["id"] != self.workflow || w["revision"] != self.version);
        if stale {
            ui.colored_label(RED, "此工作已更新，請保留所需文字並重新核對最新修訂。");
        }
        let valid = self.controls(ui, worker, w) && !self.workflow.trim().is_empty() && !stale;
        if !ui
            .add_enabled(valid, primary(&format!("確認{}", self.kind.name())))
            .clicked()
        {
            return None;
        }
        let (kind, payload) = self.payload(w);
        let mut body = json!({"workflow_id":self.workflow,"expected_revision":self.version,"operation_id":Uuid::new_v4(),
            "type":kind,"payload":payload});
        match set {
            RecordSet::Human => body["service_contract_version"] = work_records::HUMAN.into(),
            RecordSet::Portable(ns) => {
                body["namespace"] = ns.clone().into();
                body["client"] = "rust-desktop".into();
            }
        }
        Some(Intent::Record {
            product,
            set: set.clone(),
            body: body.into(),
        })
    }
}
