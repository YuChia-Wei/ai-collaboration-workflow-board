use super::text;
use serde_json::{Value, json};
use std::collections::HashMap;
fn canonical(task: &Value) -> bool {
    let path = task["path"]
        .as_str()
        .unwrap_or_else(|| text(&task["source_path"]))
        .replace('\\', "/");
    path.starts_with("tasks/") || path.contains("/tasks/")
}
fn recognized(item: &Value) -> bool {
    !text(item).trim().is_empty()
        || item.is_object()
            && item["unresolved"] != true
            && item["recognized"] != false
            && ["id", "task_id", "key", "title"]
                .into_iter()
                .any(|k| !text(&item[k]).trim().is_empty())
}
fn dedup(rows: Vec<Value>, keys: &[&str]) -> Vec<Value> {
    let mut found = HashMap::<String, usize>::new();
    let mut result = vec![];
    for item in rows {
        if let Some(id) = keys
            .iter()
            .find_map(|k| item[k].as_str().filter(|s| !s.trim().is_empty()))
        {
            if let Some(idx) = found.get(id) {
                if canonical(&item) && !canonical(&result[*idx]) {
                    result[*idx] = item
                }
                continue;
            }
            found.insert(id.to_owned(), result.len());
        }
        result.push(item);
    }
    result
}
fn declared(wf: &Value) -> Vec<Value> {
    let mut tasks = vec![];
    for key in ["steps", "tasks"] {
        match &wf[key] {
            Value::Array(arr) => tasks.extend(
                arr.iter()
                    .filter(|t| t.is_object() && recognized(t))
                    .cloned(),
            ),
            Value::Object(map) => {
                for (id, t) in map {
                    if !t.is_object() {
                        continue;
                    }
                    let mut t = t.clone();
                    if t["id"].is_null() {
                        t["id"] = t["task_id"].as_str().unwrap_or(id).into()
                    }
                    if recognized(&t) {
                        tasks.push(t)
                    }
                }
            }
            _ => {}
        }
    }
    dedup(tasks, &["task_id", "id", "key"])
}
fn action(v: &Value) -> bool {
    v.as_object().is_some_and(|m| !m.is_empty()) || !text(v).trim().is_empty()
}
pub(super) fn active(status: &str) -> bool {
    matches!(
        status.to_ascii_lowercase().as_str(),
        "in_progress" | "active" | "doing"
    )
}
fn from_item(t: &Value) -> Value {
    Value::Object(
        [
            "id",
            "task_id",
            "key",
            "title",
            "status",
            "path",
            "source_path",
        ]
        .into_iter()
        .filter_map(|k| t.get(k).map(|v| (k.to_owned(), v.clone())))
        .collect(),
    )
}

fn next(wf: &Value, tasks: &[Value], items: &[&Value]) -> Option<Value> {
    if let Some(a) = wf["handoffs"]
        .as_array()
        .and_then(|a| a.iter().find(|v| action(v)))
    {
        return Some(a.clone());
    }
    let mut best = 4;
    let mut result = None;
    let mut offer = |record: &Value, rank: i64, path: Option<&str>, doc: Option<&str>| {
        let v = if record["next_action"].is_null() {
            &record["next_step"]
        } else {
            &record["next_action"]
        };
        if rank >= best || !action(v) {
            return;
        }
        let mut selected = if v.is_object() {
            v.clone()
        } else {
            json!({"action":v})
        };
        if let Some(p) = path
            && selected["source_path"].is_null()
        {
            selected["source_path"] = p.into()
        }
        if let Some(id) = doc
            && selected["document_id"].is_null()
        {
            selected["document_id"] = id.into()
        }
        best = rank;
        result = Some(selected);
    };
    if let Some(docs) = wf["documents"].as_object() {
        for (key, d) in docs {
            let handoff = d["category"] == "handoff"
                || text(&d["name"]).to_ascii_lowercase().contains("handoff");
            offer(
                d,
                if handoff { 0 } else { 2 },
                d["source_path"].as_str(),
                Some(d["id"].as_str().unwrap_or(key)),
            );
        }
    }
    for t in tasks.iter().chain(items.iter().copied()) {
        offer(
            t,
            if active(text(&t["status"])) { 1 } else { 3 },
            t["source_path"].as_str().or(t["path"].as_str()),
            t["source_document_id"].as_str(),
        );
    }
    let saved = &wf["next_action"];
    let rank = saved["priority"]
        .as_i64()
        .filter(|n| (0..=3).contains(n))
        .unwrap_or(2);
    if rank < best && action(saved) {
        result = Some(saved.clone());
        best = rank
    }
    if best > 1
        && let Some(t) = items.iter().find(|t| active(text(&t["status"])))
    {
        return Some(from_item(t));
    }
    result.or_else(|| {
        items
            .iter()
            .find(|t| {
                !matches!(
                    text(&t["status"]).to_ascii_lowercase().as_str(),
                    "done" | "completed" | "closed" | "deferred"
                )
            })
            .map(|t| from_item(t))
    })
}

pub(super) fn project(wf: &mut Value) {
    let tasks = declared(wf);
    if wf.get("steps").is_some() || wf.get("tasks").is_some() {
        wf["task_count"] = tasks.len().into()
    }
    let mut count = 0;
    let mut has_items = false;

    if wf["work_items"].is_array() {
        let raw = wf["work_items"].as_array_mut().unwrap();
        *raw = dedup(std::mem::take(raw), &["id"]);
        has_items = !raw.is_empty();
        count = raw.iter().filter(|row| recognized(row)).count();
    }
    let items: Vec<_> = wf["work_items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|row| row.is_object() && recognized(row))
        .collect();
    let next = next(wf, &tasks, &items);
    wf["work_item_count"] = count.into();
    let empty = ["title", "goal", "workflow_kind", "owner_skill", "status"]
        .into_iter()
        .all(|k| text(&wf[k]).trim().is_empty())
        && wf["steps"].as_object().is_none_or(|s| s.is_empty())
        && !has_items
        && next.is_none();
    wf["projection_missing"] = (wf["projection_missing"] == true
        || wf["projection_available"] == false
        || wf["document_count"] != 0 && empty)
        .into();
    if let Some(next) = next {
        wf["next_action"] = next
    }
}
