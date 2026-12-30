use super::{Decision, Fault, Item};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct State {
    pub id: String,
    pub label: String,
    pub category: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Edge {
    pub from: String,
    pub to: String,
    pub mode: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Flow {
    pub initial: String,
    pub states: Vec<State>,
    pub transitions: Vec<Edge>,
}

impl Flow {
    pub fn defaults() -> BTreeMap<String, Self> {
        [
            ("Epic", vec!["new", "active", "done"]),
            ("Feature", vec!["new", "active", "validating", "done"]),
            ("User Story", vec!["new", "active", "testing", "done"]),
            ("Task", vec!["new", "active", "done"]),
            ("Bug", vec!["new", "triaged", "active", "retesting", "done"]),
        ]
        .into_iter()
        .map(|(kind, path)| {
            let states = path
                .iter()
                .map(|id| {
                    let mut label = id.to_string();
                    label[..1].make_ascii_uppercase();
                    State {
                        id: id.to_string(),
                        label,
                        category: if *id == "done" { "closed" } else { "open" }.into(),
                    }
                })
                .collect();
            let normal = |from: &str, to: &str| Edge {
                from: from.into(),
                to: to.into(),
                mode: "normal".into(),
            };
            let mut transitions: Vec<_> = path
                .windows(2)
                .map(|pair| normal(pair[0], pair[1]))
                .collect();
            transitions.push(normal("done", "active"));
            if path.len() > 3 {
                transitions.push(normal(path[path.len() - 2], "active"))
            }
            if kind == "Bug" {
                transitions.push(Edge {
                    mode: "bug_resolution".into(),
                    ..normal("triaged", "done")
                })
            }
            (
                kind.into(),
                Self {
                    initial: "new".into(),
                    states,
                    transitions,
                },
            )
        })
        .collect()
    }

    pub fn state(&self, id: &str) -> Decision<&State> {
        self.states
            .iter()
            .find(|s| s.id == id)
            .ok_or(Fault::Invalid("找不到指定的工作階段。"))
    }
    pub fn targets<'a>(&'a self, from: &'a str) -> impl Iterator<Item = &'a Edge> {
        self.transitions.iter().filter(move |e| e.from == from)
    }

    fn connected(&self, reverse: bool) -> bool {
        let mut reached: HashSet<&str> = self
            .states
            .iter()
            .filter(|s| {
                if reverse {
                    s.category == "closed"
                } else {
                    s.id == self.initial
                }
            })
            .map(|s| s.id.as_str())
            .collect();
        loop {
            let count = reached.len();
            for edge in &self.transitions {
                let (a, b) = if reverse {
                    (&edge.to, &edge.from)
                } else {
                    (&edge.from, &edge.to)
                };
                if reached.contains(a.as_str()) {
                    reached.insert(b.as_str());
                }
            }
            if count == reached.len() {
                return count == self.states.len();
            }
        }
    }

    fn validate_graph(&self, kind: &str, items: &[Item]) -> Decision<()> {
        if !self.connected(false) || !self.connected(true) {
            return Err(Fault::Invalid(
                "每個階段都必須能從初始階段抵達並可走到結束階段。",
            ));
        }
        for state in &self.states {
            if state.category == "closed"
                && !self
                    .targets(&state.id)
                    .any(|edge| self.state(&edge.to).is_ok_and(|s| s.category == "open"))
            {
                return Err(Fault::Invalid(
                    "每個結束階段都需要直接重開至 open 階段的轉換。",
                ));
            }
        }
        if items.iter().any(|i| {
            i.kind == kind
                && !self
                    .state(&i.state_id)
                    .is_ok_and(|s| s.category == i.status)
        }) {
            return Err(Fault::Conflict("使用中的階段必須保留原識別碼及分類。"));
        }
        Ok(())
    }
}

/// A missing row is a business decision and belongs in the original operation.
/// Only complete, validated states and transitions can reach the backlog.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct FlowInput {
    pub initial: String,
    pub states: Vec<Option<State>>,
    pub transitions: Vec<Option<Edge>>,
}

impl From<Flow> for FlowInput {
    fn from(flow: Flow) -> Self {
        Self {
            initial: flow.initial,
            states: flow.states.into_iter().map(Some).collect(),
            transitions: flow.transitions.into_iter().map(Some).collect(),
        }
    }
}

impl FlowInput {
    pub fn build(&self, kind: &str, items: &[Item]) -> Decision<Flow> {
        use Fault::Invalid;
        if !(2..=32).contains(&self.states.len()) || self.transitions.len() > 256 {
            return Err(Invalid("流程需要 2–32 個階段及至多 256 個轉換。"));
        }
        let bad_state = Invalid("流程階段的識別碼、顯示名稱或分類無效。");
        let mut flow = Flow {
            initial: self.initial.clone(),
            states: self
                .states
                .iter()
                .cloned()
                .collect::<Option<Vec<_>>>()
                .ok_or(bad_state)?,
            transitions: Vec::with_capacity(self.transitions.len()),
        };
        let mut ids = HashSet::new();
        for state in &flow.states {
            let id = state.id.as_str();
            if id.len() > 64
                || !id.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
                || !id
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
                || matches!(id, "constructor" | "prototype")
                || !ids.insert(id)
                || state.label.trim().is_empty()
                || state.label.encode_utf16().count() > 100
                || !matches!(state.category.as_str(), "open" | "closed")
            {
                return Err(bad_state);
            }
        }
        if !flow
            .states
            .iter()
            .any(|s| s.id == self.initial && s.category == "open")
            || !flow.states.iter().any(|s| s.category == "closed")
        {
            return Err(Invalid(
                "初始階段須為 open，且流程至少需要一個 closed 階段。",
            ));
        }
        let mut seen = HashSet::new();
        let bad_edge = Invalid("流程包含無效或重複的轉換。");
        for entry in &self.transitions {
            let e = entry.as_ref().ok_or(bad_edge)?;
            if e.from == e.to
                || !seen.insert((&e.from, &e.to))
                || !ids.contains(e.from.as_str())
                || !ids.contains(e.to.as_str())
            {
                return Err(bad_edge);
            }
            if e.mode != "normal"
                && !(kind == "Bug"
                    && e.mode == "bug_resolution"
                    && flow.state(&e.from)?.category == "open"
                    && flow.state(&e.to)?.category == "closed")
            {
                return Err(Invalid("此轉換的處置方式無效。"));
            }
            flow.transitions.push(e.clone());
        }
        flow.validate_graph(kind, items)?;
        Ok(flow)
    }
}
