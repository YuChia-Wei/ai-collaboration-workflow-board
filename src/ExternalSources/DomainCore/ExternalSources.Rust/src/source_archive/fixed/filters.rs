use super::{Snapshot, actions::active, text};
use board_wire::{OrdinalQuery, ordinal_equal};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Filter {
    pub q: String,
    pub status: String,
    pub kind: String,
    pub skill: String,
    pub source: String,
    pub offset: Option<i32>,
    pub limit: Option<i32>,
}
fn includes(v: &Value, q: &OrdinalQuery) -> bool {
    match v {
        Value::String(s) => q.matches(s),
        Value::Array(a) => a.iter().any(|v| includes(v, q)),
        Value::Object(m) => m.values().any(|v| includes(v, q)),
        _ => false,
    }
}
fn matches(wf: &Value, f: &Filter, q: &OrdinalQuery) -> bool {
    let eq = |v: &Value, filter: &str| {
        let s = text(v);
        let filter = filter.trim();
        filter.is_empty()
            || if filter.eq_ignore_ascii_case("unrecorded") {
                s.trim().is_empty()
            } else {
                ordinal_equal(s, filter)
            }
    };
    let source = f.source.trim();
    if !eq(&wf["workflow_kind"], &f.kind)
        || !eq(&wf["owner_skill"], &f.skill)
        || !source.is_empty() && !ordinal_equal(text(&wf["source"]["repo"]), source)
    {
        return false;
    }
    let status = text(&wf["status"]);
    let filter = f.status.trim().to_ascii_lowercase();
    let ok = match filter.as_str() {
        "" => true,
        "unrecorded" => status.trim().is_empty() || status.eq_ignore_ascii_case(&filter),
        _ => {
            ordinal_equal(status, &filter)
                || ordinal_equal(text(&wf["mapped_status"]), &filter)
                || filter == "source_completed"
                    && matches!(status.to_ascii_lowercase().as_str(), "done" | "completed")
                || filter == "in_progress" && active(status)
        }
    };
    if !ok {
        return false;
    }
    q.is_empty()
        || [
            "id",
            "title",
            "goal",
            "workflow_kind",
            "owner_skill",
            "status",
            "work_items",
            "steps",
            "tasks",
            "referenced_work_items",
            "handoffs",
            "next_action",
        ]
        .iter()
        .any(|k| includes(&wf[k], q))
        || ["repo", "path"]
            .iter()
            .any(|k| includes(&wf["source"][k], q))
        || wf["documents"].as_object().is_some_and(|m| {
            m.iter().any(|(id, d)| {
                q.matches(d["id"].as_str().unwrap_or(id))
                    || includes(&d["name"], q)
                    || includes(&d["source_path"], q)
            })
        })
}
impl Snapshot {
    pub(super) fn list(&self, f: &Filter) -> Value {
        let limit = match f.limit.unwrap_or(30) {
            1..=100 => f.limit.unwrap_or(30),
            n if n <= 0 => 50,
            _ => 100,
        } as usize;
        let offset = f.offset.unwrap_or_default().max(0) as usize;
        let mut facets = json!({"status":{},"workflow_kind":{},"owner_skill":{},"source":{}});
        let q = OrdinalQuery::new(f.q.trim());
        let mut total = 0;
        let mut items = vec![];
        for row in &self.workflows {
            for key in ["status", "workflow_kind", "owner_skill", "source"] {
                let mut label = if key == "source" {
                    text(&row["source"]["repo"])
                } else {
                    text(&row[key])
                };
                if label.trim().is_empty() {
                    if key == "source" {
                        continue;
                    }
                    label = "unrecorded";
                }
                let prior = facets[key][label].as_u64().unwrap_or_default();
                facets[key][label] = (prior + 1).into();
            }
            if matches(row, f, &q) {
                if total >= offset && items.len() < limit {
                    let mut summary = row.clone();
                    summary.as_object_mut().unwrap().shift_remove("documents");
                    items.push(summary);
                }
                total += 1;
            }
        }
        json!({"dataset":self.dataset,"source_commit":self.dataset,"manifest_hash":self.hash,"available":true,
            "projection_available":self.available,"raw_fallback":!self.available,"total":total,"catalog_total":self.workflows.len(),
            "offset":offset,"limit":limit,"has_more":offset+items.len()<total,"facets":facets,"items":items})
    }
}
