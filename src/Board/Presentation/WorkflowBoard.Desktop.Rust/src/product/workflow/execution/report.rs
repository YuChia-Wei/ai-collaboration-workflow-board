//! The author chooses which observations support each criterion. A new
//! observation never changes a previously recorded one during a handoff.
use super::*;
use editor::{filled, lines, toggle};

const OUTCOMES: &[(&str, &str)] = &[
    ("not_run", "未執行"),
    ("passed", "通過"),
    ("failed", "失敗"),
    ("blocked", "受阻"),
    ("interrupted", "中斷"),
];

pub(super) fn outcome_label(code: &str) -> &str {
    OUTCOMES
        .iter()
        .find_map(|(id, label)| (*id == code).then_some(*label))
        .unwrap_or(code)
}

struct Criterion {
    label: String,
    explanation: String,
    existing: Vec<String>,
    include_new: bool,
}
impl Criterion {
    fn show(&mut self, ui: &mut Ui, existing: &[Value]) {
        field(ui, &self.label, &mut self.explanation);
        if existing.is_empty() {
            return;
        }
        egui::CollapsingHeader::new(format!("引用已存證據 · 已選 {} 筆", self.existing.len()))
            .id_salt("references")
            .show(ui, |ui| {
                ScrollArea::vertical().max_height(132.).show(ui, |ui| {
                    for item in existing.iter().rev() {
                        let id = text(&item["id"]);
                        let label = format!(
                            "{id} · {} · {}",
                            outcome_label(text(&item["outcome"])),
                            text(&item["summary"])
                        );
                        toggle(ui, &mut self.existing, id, &label);
                    }
                });
            });
    }
    fn result(&self, index: usize, new: Option<&Value>) -> Value {
        let mut ids: Vec<_> = self.existing.iter().map(String::as_str).collect();
        if self.include_new
            && let Some(id) = new.and_then(|e| e["id"].as_str())
            && !ids.contains(&id)
        {
            ids.push(id)
        }
        json!({"criterion_index":index,"explanation":self.explanation,
            "outcome":"satisfied","evidence_ids":ids})
    }
}

#[derive(Default)]
struct Observation {
    summary: String,
    id: String,
    outcome: String,
    observed_at: String,
    limits: String,
}
impl Observation {
    fn show(&mut self, ui: &mut Ui) -> bool {
        field(ui, "證據摘要（選填）", &mut self.summary);
        if !filled(&self.summary) {
            return true;
        }
        pick(ui, &mut self.outcome, OUTCOMES);
        field(ui, "證據識別碼（留空自動產生）", &mut self.id);
        let valid_id = self.id.is_empty() || board_wire::identifier(&self.id);
        if !valid_id {
            ui.colored_label(RED, "請以英數開頭，可加 . _ -，最多 160 字元。");
        }
        field(ui, "觀察時間（UTC，未指定請留空）", &mut self.observed_at);
        if ui.button("填入現在時間").clicked() {
            self.observed_at = board_composition::now();
        }
        let valid_time =
            self.observed_at.is_empty() || board_composition::timestamp(&self.observed_at);
        if !valid_time {
            ui.colored_label(RED, detail("invalid_occurrence_time"));
        }
        field(ui, "證據限制（選填）", &mut self.limits);
        valid_id && valid_time
    }
    fn value(&self, artifacts: &[Value]) -> Value {
        let id = if self.id.is_empty() {
            Uuid::new_v4().to_string()
        } else {
            self.id.clone()
        };
        json!({"id":id,"summary":self.summary,"outcome":self.outcome,
            "observed_at":(!self.observed_at.is_empty()).then_some(&self.observed_at),
            "artifact_refs":artifacts,"limitations":lines(&self.limits)})
    }
}

pub(super) struct Report {
    summary: String,
    observation: Observation,
    criteria: Option<Vec<Criterion>>,
    limits: String,
}
impl Report {
    pub(super) fn new(command: &str, task: &Value) -> Option<Self> {
        if !matches!(command, "task.progress" | "task.complete") {
            return None;
        }
        let criteria = (command == "task.complete").then(|| {
            rows(&task["definition"]["completion_criteria"])
                .iter()
                .map(|label| Criterion {
                    label: text(label).to_owned(),
                    explanation: String::new(),
                    existing: vec![],
                    include_new: true,
                })
                .collect()
        });
        Some(Self {
            summary: String::new(),
            observation: Observation {
                outcome: "not_run".into(),
                ..Default::default()
            },
            criteria,
            limits: String::new(),
        })
    }
    pub(super) fn with_documents(&self) -> bool {
        self.criteria.is_some() || filled(&self.observation.summary)
    }
    pub(super) fn show(&mut self, ui: &mut Ui, state: &Value) -> bool {
        area(
            ui,
            if self.criteria.is_some() {
                "成果摘要"
            } else {
                "最新進度"
            },
            &mut self.summary,
        );
        let mut ready = filled(&self.summary);
        if let Some(criteria) = &mut self.criteria {
            ui.strong("說明每一項條件如何達成");
            for (index, c) in criteria.iter_mut().enumerate() {
                ui.push_id(index, |ui| c.show(ui, rows(&state["evidence"])));
                ready &= filled(&c.explanation);
            }
        }
        ready &= self.observation.show(ui);
        if let Some(criteria) = &mut self.criteria {
            if filled(&self.observation.summary) {
                for c in criteria.iter_mut() {
                    ui.checkbox(&mut c.include_new, format!("引用新證據 · {}", c.label));
                }
            }
            field(ui, "成果限制（選填）", &mut self.limits);
        }
        ready
    }
    pub(super) fn payload(&self, target: &Value, artifacts: &[Value]) -> Value {
        let evidence = filled(&self.observation.summary)
            .then(|| self.observation.value(artifacts))
            .into_iter()
            .collect::<Vec<_>>();
        let id = &target["id"];
        let assignment = &target["assignment"]["ref"];
        if let Some(criteria) = &self.criteria {
            let results = criteria
                .iter()
                .enumerate()
                .map(|(index, c)| c.result(index, evidence.first()))
                .collect::<Vec<_>>();
            json!({"task_id":id,"assignment":assignment,"result":{"summary":self.summary,"criterion_results":results,
                "artifacts":artifacts,"evidence":evidence,"limitations":lines(&self.limits)}})
        } else {
            json!({"task_id":id,"assignment":assignment,"summary":self.summary,"evidence":evidence})
        }
    }
}
