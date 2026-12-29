use super::editor::text;
use crate::views::{RED, primary, tag};
use board_composition::product_backlog::{Change, Edge, Fault, Flow, FlowInput, Plan, State};
use eframe::egui::{Button, Ui};

pub(super) struct Editor {
    kind: String,
    flow: Flow,
    new_id: String,
    new_label: String,
    from: String,
}
impl Editor {
    pub fn new(kind: &str, flow: &Flow) -> Self {
        Self {
            kind: kind.into(),
            flow: flow.clone(),
            new_id: String::new(),
            new_label: String::new(),
            from: flow.initial.clone(),
        }
    }
    pub fn show(&mut self, ui: &mut Ui, plan: &Plan) -> Option<Change> {
        ui.heading(format!("{} · 階段設定", self.kind));
        tag(
            ui,
            "保留使用中階段的識別與分類。改名後舊歷程仍顯示當時名稱。",
        );
        let mut removed = None;
        let mut moved = None;
        let count = self.flow.states.len();
        for (i, state) in self.flow.states.iter_mut().enumerate() {
            ui.push_id(&state.id, |ui| {
                text(ui, &format!("階段名稱 {}", state.id), &mut state.label);
                ui.horizontal_wrapped(|ui| {
                    ui.radio_value(&mut self.flow.initial, state.id.clone(), "起始");
                    ui.selectable_value(&mut state.category, "open".into(), "開啟");
                    ui.selectable_value(&mut state.category, "closed".into(), "關閉");
                    if ui.add_enabled(i > 0, Button::new("上移")).clicked() {
                        moved = Some((i, i - 1))
                    }
                    if ui.add_enabled(i + 1 < count, Button::new("下移")).clicked() {
                        moved = Some((i, i + 1))
                    }
                    if ui.button("移除").clicked() {
                        removed = Some(i)
                    }
                });
            });
        }
        if let Some((a, b)) = moved {
            self.flow.states.swap(a, b);
        }
        if let Some(i) = removed {
            let state = self.flow.states.remove(i);
            self.flow
                .transitions
                .retain(|e| e.from != state.id && e.to != state.id);
            if self.from == state.id {
                self.from = self.flow.initial.clone()
            }
        }
        ui.collapsing("新增階段", |ui| {
            text(ui, "識別碼（以小寫字母開頭）", &mut self.new_id);
            text(ui, "顯示名稱", &mut self.new_label);
            if ui
                .add_enabled(
                    !self.new_id.trim().is_empty()
                        && !self.flow.states.iter().any(|s| s.id == self.new_id.trim()),
                    Button::new("加入階段"),
                )
                .clicked()
            {
                self.flow.states.push(State {
                    id: self.new_id.trim().into(),
                    label: std::mem::take(&mut self.new_label),
                    category: "open".into(),
                });
                self.new_id.clear();
            }
        });
        ui.separator();
        ui.strong("選擇起點並設定可前往的階段");
        ui.horizontal_wrapped(|ui| {
            for state in &self.flow.states {
                ui.selectable_value(&mut self.from, state.id.clone(), &state.label);
            }
        });
        for state in &self.flow.states {
            if state.id == self.from {
                continue;
            }
            let edges = &mut self.flow.transitions;
            let mut active = edges
                .iter()
                .any(|e| e.from == self.from && e.to == state.id);
            ui.horizontal_wrapped(|ui| {
                if ui
                    .checkbox(&mut active, format!("→ {}", state.label))
                    .changed()
                {
                    if active {
                        edges.push(Edge {
                            from: self.from.clone(),
                            to: state.id.clone(),
                            mode: "normal".into(),
                        });
                    } else {
                        edges.retain(|e| !(e.from == self.from && e.to == state.id));
                    }
                }
                if self.kind == "Bug"
                    && let Some(edge) = edges
                        .iter_mut()
                        .find(|e| e.from == self.from && e.to == state.id)
                {
                    let mut require = edge.mode == "bug_resolution";
                    if ui.checkbox(&mut require, "指定結案處置").changed() {
                        edge.mode = if require { "bug_resolution" } else { "normal" }.into();
                    }
                }
            });
        }
        let proposal = FlowInput::from(self.flow.clone());
        let valid = proposal.build(&self.kind, &plan.backlog.items);
        if let Err(Fault::Invalid(error) | Fault::Missing(error) | Fault::Conflict(error)) = valid {
            ui.colored_label(RED, error);
        }
        if ui.button("還原為預設流程").clicked()
            && let Some(default) = Flow::defaults().get(&self.kind)
        {
            *self = Self::new(&self.kind, default);
            return None;
        }
        ui.add_enabled(valid.is_ok(), primary("儲存流程"))
            .clicked()
            .then(|| Change::ConfigureFlow {
                kind: self.kind.clone(),
                flow: proposal,
            })
    }
}
