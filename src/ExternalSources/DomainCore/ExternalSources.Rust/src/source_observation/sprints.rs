//! Live work items have provider identifiers. They do not share revisions or
//! write authority with the local backlog, observations or immutable replicas.
mod filters;
pub use filters::{WorkItemFilter, identity};

use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: u32,
    pub revision: u32,
    #[serde(rename = "type")]
    pub kind: String,
    pub title: String,
    pub state: String,
    pub assigned_to: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub assigned_name: String,
    pub iteration: String,
    pub area: String,
    pub tags: String,
    pub parent: Option<u32>,
}

impl Item {
    pub fn accepts_tasks(&self) -> bool {
        matches!(self.kind.as_str(), "User Story" | "Bug")
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Parent {
    pub item: Item,
    pub children: Vec<Item>,
}

impl Parent {
    // Include closed tasks and tasks placed in other iterations.
    pub fn existing(&self, title: &str) -> Option<u32> {
        let key = title_key(title);
        self.children
            .iter()
            .find(|child| child.kind == "Task" && title_key(&child.title) == key)
            .map(|child| child.id)
    }
}

pub fn title_key(title: &str) -> String {
    title.trim().to_uppercase()
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Template {
    pub id: String,
    pub name: String,
    pub parent_types: Vec<String>,
    pub tasks: Vec<TemplateTask>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TemplateTask {
    pub key: String,
    pub title: String,
    #[serde(default)]
    pub tags: String,
    pub assigned_to: Option<String>,
    pub remaining_work: Option<f64>,
    pub activity: Option<String>,
    pub description: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Selection {
    pub assigned_to: Option<String>,
    pub area: Option<String>,
    pub iteration: Option<String>,
    pub only: Option<Vec<String>>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Fields {
    pub key: String,
    pub title: String,
    pub tags: String,
    pub assigned_to: String,
    pub iteration: String,
    pub area: String,
    pub remaining_work: Option<f64>,
    pub activity: Option<String>,
    pub description: Option<String>,
}

fn key(value: &str) -> bool {
    (1..=64).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

fn bad_hours(hours: Option<f64>) -> bool {
    hours.is_some_and(|n| !n.is_finite() || n < 0.)
}

fn valid_line(s: &str) -> bool {
    s.len() <= 4096 && !s.chars().any(char::is_control)
}

pub fn templates(json: &str) -> Result<Vec<Template>, &'static str> {
    let all: Vec<Template> =
        serde_json::from_str(json).map_err(|_| "範本 JSON 格式或欄位不正確。")?;
    let mut ids = HashSet::new();
    if !(1..=50).contains(&all.len())
        || all.iter().any(|t| {
            let mut keys = HashSet::new();
            !key(&t.id)
                || !ids.insert(&t.id)
                || t.name.trim().is_empty()
                || !valid_line(&t.name)
                || t.parent_types.is_empty()
                || t.parent_types
                    .iter()
                    .any(|k| !matches!(k.as_str(), "User Story" | "Bug"))
                || !(1..=20).contains(&t.tasks.len())
                || t.tasks.iter().any(|r| {
                    !key(&r.key)
                        || !keys.insert(&r.key)
                        || r.title.trim().is_empty()
                        || !valid_line(&r.title)
                        || bad_hours(r.remaining_work)
                })
        })
    {
        return Err(
            "請提供 1 至 50 份範本。代號須唯一，父項限 User Story 或 Bug，每份 1 至 20 個 Task。",
        );
    }
    Ok(all)
}

impl Template {
    pub fn expand(
        &self,
        parent: &Item,
        current: Option<&str>,
        select: &Selection,
    ) -> Result<Vec<Fields>, &'static str> {
        if !parent.accepts_tasks() || !self.parent_types.contains(&parent.kind) {
            return Err("此範本不適用於這類父項。");
        }
        if let Some(keys) = &select.only {
            let mut seen = HashSet::new();
            if keys.is_empty()
                || keys
                    .iter()
                    .any(|k| !seen.insert(k) || !self.tasks.iter().any(|t| &t.key == k))
            {
                return Err("請指定範本中存在且不重複的 Task 代號。");
            }
        }
        let render = |text: &str| {
            text.replace("{id}", &parent.id.to_string())
                .replace("{title}", &parent.title)
        };
        let rows = self
            .tasks
            .iter()
            .filter(|task| {
                select
                    .only
                    .as_ref()
                    .is_none_or(|keys| keys.contains(&task.key))
            })
            .map(|task| Fields {
                key: task.key.clone(),
                title: render(&task.title),
                tags: task.tags.clone(),
                assigned_to: select
                    .assigned_to
                    .as_ref()
                    .or(task.assigned_to.as_ref())
                    .unwrap_or(&parent.assigned_to)
                    .clone(),
                iteration: select
                    .iteration
                    .as_deref()
                    .or(current)
                    .unwrap_or(&parent.iteration)
                    .to_owned(),
                area: select.area.as_ref().unwrap_or(&parent.area).clone(),
                remaining_work: task.remaining_work,
                activity: task.activity.clone(),
                description: task.description.as_deref().map(render),
            })
            .collect();
        normalize(rows)
    }
}

pub fn normalize(mut rows: Vec<Fields>) -> Result<Vec<Fields>, &'static str> {
    if !(1..=20).contains(&rows.len()) {
        return Err("請勾選 1 至 20 個 Task。");
    }
    let mut keys = HashSet::new();
    let mut titles = HashSet::new();
    for row in &mut rows {
        if !key(&row.key)
            || row.title.trim().is_empty()
            || row.title.encode_utf16().count() > 255
            || row.iteration.trim().is_empty()
            || row.area.trim().is_empty()
            || bad_hours(row.remaining_work)
            || [
                &row.title,
                &row.tags,
                &row.assigned_to,
                &row.area,
                &row.iteration,
            ]
            .iter()
            .any(|s| !valid_line(s))
            || row.activity.as_ref().is_some_and(|s| !valid_line(s))
            || row
                .description
                .as_ref()
                .is_some_and(|s| s.len() > 65536 || s.contains('\0'))
        {
            return Err("請檢查標題（1 至 255 字）、Area、迭代、非負剩餘工時與欄位內容。");
        }
        if !keys.insert(&row.key) || !titles.insert(title_key(&row.title)) {
            return Err("同一批 Task 代號或標題重複。");
        }
        row.title = row.title.trim().into();
        row.assigned_to = row.assigned_to.trim().into();
        row.area = row.area.trim().into();
        row.iteration = row.iteration.trim().into();
        let mut tags = HashSet::new();
        row.tags = row
            .tags
            .split(';')
            .map(str::trim)
            .filter(|s| !s.is_empty() && tags.insert(s.to_uppercase()))
            .collect::<Vec<_>>()
            .join("; ");
    }
    Ok(rows)
}
