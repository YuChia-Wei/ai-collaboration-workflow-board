use super::{Calendar, Flow, FlowInput, Reschedule, Schedule, Settings, State, parent_kind};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fault {
    Invalid(&'static str),
    Conflict(&'static str),
    /// The conflicting period is useful for an interactive preview. Receipts
    /// keep the standard conflict status and text.
    SprintConflict(Uuid, &'static str),
    Missing(&'static str),
}
impl Fault {
    pub fn message(self) -> &'static str {
        match self {
            Self::Invalid(m)
            | Self::Conflict(m)
            | Self::Missing(m)
            | Self::SprintConflict(_, m) => m,
        }
    }
}
pub type Decision<T> = Result<T, Fault>;
use Fault::{Conflict, Invalid, Missing};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct History {
    pub revision: i32,
    pub at: String,
    pub actor: String,
    pub from: Option<State>,
    pub to: State,
    pub reason: String,
    pub resolution: Option<String>,
    pub original_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: Uuid,
    pub kind: String,
    pub title: String,
    pub description: String,
    pub parent_id: Option<Uuid>,
    pub related_story_id: Option<Uuid>,
    pub expected_behavior: String,
    pub actual_behavior: String,
    pub sprint_id: Option<Uuid>,
    pub state_id: String,
    pub status: String,
    pub source_version: String,
    pub updated_at: String,
    pub history: Vec<History>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Backlog {
    pub revision: i32,
    pub items: Vec<Item>,
    pub flows: BTreeMap<String, Flow>,
}
impl Default for Backlog {
    fn default() -> Self {
        Self {
            revision: 0,
            items: vec![],
            flows: Flow::defaults(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct Plan {
    #[serde(flatten)]
    pub backlog: Backlog,
    #[serde(flatten)]
    pub calendar: Calendar,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Create {
    pub item_id: Uuid,
    pub kind: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    pub parent_id: Option<Uuid>,
    pub related_story_id: Option<Uuid>,
    #[serde(default)]
    pub expected_behavior: String,
    #[serde(default)]
    pub actual_behavior: String,
    pub sprint_id: Option<Uuid>,
}

// Missing keeps the assignment. An explicit null clears it.
fn assignment<'de, D: Deserializer<'de>>(de: D) -> Result<Option<Option<Uuid>>, D::Error> {
    Option::<Uuid>::deserialize(de).map(Some)
}
fn nullable_id<'de, D: Deserializer<'de>>(de: D) -> Result<Option<Uuid>, D::Error> {
    Option::<Uuid>::deserialize(de)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Edit {
    pub item_id: Uuid,
    pub title: String,
    pub description: String,
    #[serde(deserialize_with = "nullable_id")]
    pub related_story_id: Option<Uuid>,
    pub expected_behavior: String,
    pub actual_behavior: String,
    #[serde(
        default,
        deserialize_with = "assignment",
        skip_serializing_if = "Option::is_none"
    )]
    pub sprint_id: Option<Option<Uuid>>,
    pub status: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(
    tag = "type",
    content = "data",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Change {
    Create(Create),
    CreateStoryWithParents {
        item_id: Uuid,
        title: String,
        feature_id: Uuid,
        feature_title: String,
        epic_id: Uuid,
        epic_title: Option<String>,
        #[serde(default)]
        description: String,
        sprint_id: Option<Uuid>,
    },
    Edit(Edit),
    Move {
        item_id: Uuid,
        #[serde(deserialize_with = "nullable_id")]
        before_id: Option<Uuid>,
    },
    ConfigureSprints(Settings),
    CreateSprint(Schedule),
    RescheduleSprint(Reschedule),
    ConfigureFlow {
        kind: String,
        flow: FlowInput,
    },
    Transition {
        item_id: Uuid,
        to_state: String,
        #[serde(default)]
        reason: String,
        resolution: Option<String>,
        original_id: Option<Uuid>,
    },
}
impl Change {
    pub(super) fn stale_revision(&self) -> Fault {
        Conflict(if self.is_calendar() {
            "Sprint 行事曆已更新，請重新讀取。"
        } else {
            "待辦已更新，請重新讀取。"
        })
    }
    pub fn is_calendar(&self) -> bool {
        matches!(
            self,
            Self::CreateSprint(_) | Self::RescheduleSprint(_) | Self::ConfigureSprints(_)
        )
    }
}

fn validate(
    items: &[Item],
    kind: &str,
    title: &str,
    description: &str,
    expected: &str,
    actual: &str,
    story: Option<Uuid>,
) -> Decision<()> {
    if title.trim().is_empty()
        || title.encode_utf16().count() > 300
        || [description, expected, actual]
            .iter()
            .any(|s| s.encode_utf16().count() > 4000)
    {
        return Err(Invalid("請提供標題（最多 300 字），其餘文字各限 4000 字。"));
    }
    if kind == "Bug" {
        if expected.trim().is_empty() || actual.trim().is_empty() {
            return Err(Invalid("Bug 需要預期及實際行為。"));
        }
        if let Some(id) = story
            && !items.iter().any(|i| i.id == id && i.kind == "User Story")
        {
            return Err(Invalid("請選擇此產品的 User Story。"));
        }
    } else if !expected.is_empty() || !actual.is_empty() || story.is_some() {
        return Err(Invalid("僅 Bug 可填寫預期、實際行為與關聯 Story。"));
    }
    Ok(())
}

impl Backlog {
    fn index(&self, id: Uuid) -> Decision<usize> {
        self.items
            .iter()
            .position(|i| i.id == id)
            .ok_or(Missing("找不到此產品的工作項目。"))
    }
    fn create(&mut self, c: &Create, calendar: &Calendar, at: &str, actor: &str) -> Decision<()> {
        let flow = self
            .flows
            .get(&c.kind)
            .filter(|_| !c.item_id.is_nil())
            .ok_or(Invalid("工作項目需要識別碼及有效的類型。"))?;
        if self.items.iter().any(|i| i.id == c.item_id) {
            return Err(Conflict("工作項目識別碼已使用。"));
        }
        match (parent_kind(&c.kind), c.parent_id) {
            (None, None) => {}
            (Some(kind), Some(id)) if self.items.iter().any(|i| i.id == id && i.kind == kind) => {}
            _ => return Err(Invalid("請選擇同一產品中符合類型的父項目。")),
        }
        validate(
            &self.items,
            &c.kind,
            &c.title,
            &c.description,
            &c.expected_behavior,
            &c.actual_behavior,
            c.related_story_id,
        )?;
        let initial = flow.state(&flow.initial)?;
        let history = History {
            revision: self.revision,
            at: at.into(),
            actor: actor.into(),
            from: None,
            to: initial.clone(),
            reason: String::new(),
            resolution: None,
            original_id: None,
        };
        self.items.push(Item {
            id: c.item_id,
            kind: c.kind.clone(),
            title: c.title.trim().into(),
            description: c.description.clone(),
            parent_id: c.parent_id,
            related_story_id: c.related_story_id,
            expected_behavior: c.expected_behavior.clone(),
            actual_behavior: c.actual_behavior.clone(),
            sprint_id: calendar.assign(c.sprint_id)?,
            state_id: initial.id.clone(),
            status: initial.category.clone(),
            source_version: self.revision.to_string(),
            updated_at: at.into(),
            history: vec![history],
        });
        Ok(())
    }
    fn update(&mut self, id: Uuid, at: &str) -> Decision<&mut Item> {
        let index = self.index(id)?;
        let item = &mut self.items[index];
        item.source_version = self.revision.to_string();
        item.updated_at = at.into();
        Ok(item)
    }

    fn edit(&mut self, c: &Edit, calendar: &Calendar, at: &str) -> Decision<()> {
        let current = &self.items[self.index(c.item_id)?];
        if c.status.as_ref().is_some_and(|s| s != &current.status) {
            return Err(Conflict("工作階段須以轉換操作變更。"));
        }
        let sprint_id = match c.sprint_id {
            Some(id) => calendar.assign(id)?,
            None => current.sprint_id,
        };
        validate(
            &self.items,
            &current.kind,
            &c.title,
            &c.description,
            &c.expected_behavior,
            &c.actual_behavior,
            c.related_story_id,
        )?;
        let item = self.update(c.item_id, at)?;
        item.title = c.title.trim().into();
        item.description = c.description.clone();
        item.related_story_id = c.related_story_id;
        item.expected_behavior = c.expected_behavior.clone();
        item.actual_behavior = c.actual_behavior.clone();
        item.sprint_id = sprint_id;
        Ok(())
    }

    fn placement(&self, id: Uuid, before: Option<Uuid>) -> Decision<(usize, usize)> {
        let from = self.index(id)?;
        let to = if let Some(target) = before {
            let next = self.index(target)?;
            if self.items[next].parent_id != self.items[from].parent_id {
                return Err(Conflict("只能移至同一父項目下的另一張卡之前。"));
            }
            next
        } else {
            self.items.len()
        };
        Ok((from, to))
    }

    /// A preview avoids sending no-op gestures. A submitted command still
    /// checks placement against its own revision and produces a receipt.
    pub fn would_move_before(&self, id: Uuid, before: Uuid) -> Decision<bool> {
        let (from, to) = self.placement(id, Some(before))?;
        Ok(from > to
            || (from < to
                && self.items[from + 1..to]
                    .iter()
                    .any(|sibling| sibling.parent_id == self.items[from].parent_id)))
    }

    fn reorder(&mut self, id: Uuid, before: Option<Uuid>, at: &str) -> Decision<()> {
        let (from, to) = self.placement(id, before)?;
        self.update(id, at)?;
        match from.cmp(&to) {
            std::cmp::Ordering::Less => self.items[from..to].rotate_left(1),
            std::cmp::Ordering::Greater => self.items[to..=from].rotate_right(1),
            std::cmp::Ordering::Equal => (),
        }
        Ok(())
    }

    fn transition(&mut self, c: &Change, at: &str, actor: &str) -> Decision<()> {
        let Change::Transition {
            item_id,
            to_state,
            reason,
            resolution,
            original_id,
        } = c
        else {
            unreachable!()
        };
        let item = &self.items[self.index(*item_id)?];
        let flow = self
            .flows
            .get(&item.kind)
            .ok_or(Invalid("請指定有效的工作類型與流程。"))?;
        let from = flow.state(&item.state_id)?;
        let to = flow.state(to_state)?.clone();
        let edge = flow
            .targets(&from.id)
            .find(|e| e.to == to.id)
            .ok_or(Conflict("此階段不允許指定的轉換。"))?;
        if reason.encode_utf16().count() > 4000 {
            return Err(Invalid("處置原因最多 4000 字。"));
        }
        if edge.mode == "bug_resolution" {
            if reason.trim().is_empty()
                || !matches!(resolution.as_deref(), Some("duplicate" | "wont_fix"))
            {
                return Err(Invalid("Bug 分流結案需指定處置及原因。"));
            }
            if resolution.as_deref() == Some("duplicate")
                && !self
                    .items
                    .iter()
                    .any(|i| Some(i.id) == *original_id && i.id != *item_id && i.kind == "Bug")
            {
                return Err(Invalid("請指定此產品的另一張 Bug 作為原單。"));
            }
            if resolution.as_deref() == Some("wont_fix") && original_id.is_some() {
                return Err(Invalid("不修處置不可指定原單。"));
            }
        } else if resolution.is_some() || original_id.is_some() {
            return Err(Invalid("此轉換不接受 Bug 分流處置。"));
        }
        let history = History {
            revision: self.revision,
            at: at.into(),
            actor: actor.into(),
            from: Some(from.clone()),
            to: to.clone(),
            reason: reason.clone(),
            resolution: resolution.clone(),
            original_id: *original_id,
        };
        let next = self.update(*item_id, at)?;
        next.status = to.category;
        next.state_id = to.id;
        next.history.push(history);
        Ok(())
    }
}

impl Plan {
    pub fn revision_for(&self, change: &Change) -> i32 {
        if change.is_calendar() {
            self.calendar.calendar_revision
        } else {
            self.backlog.revision
        }
    }

    /// Consume a private candidate. A failed batch cannot expose a partial tree or schedule.
    pub fn apply(
        mut self,
        change: &Change,
        expected: i32,
        at: &str,
        actor: &str,
    ) -> Decision<Self> {
        if self.revision_for(change) != expected {
            return Err(change.stale_revision());
        }
        let b = &mut self.backlog;
        let cal = &mut self.calendar;
        if !change.is_calendar() {
            b.revision = expected.checked_add(1).ok_or(Invalid("無效修訂。"))?;
        }
        match change {
            Change::ConfigureSprints(_) | Change::CreateSprint(_) | Change::RescheduleSprint(_) => {
                cal.update(change)?
            }
            Change::Create(c) => b.create(c, cal, at, actor)?,
            Change::CreateStoryWithParents {
                item_id,
                title,
                epic_id,
                epic_title,
                feature_id,
                feature_title,
                description,
                sprint_id,
            } => {
                if let Some(name) = epic_title {
                    b.create(
                        &Create {
                            item_id: *epic_id,
                            kind: "Epic".into(),
                            title: name.clone(),
                            ..Default::default()
                        },
                        cal,
                        at,
                        actor,
                    )?;
                }
                b.create(
                    &Create {
                        item_id: *feature_id,
                        kind: "Feature".into(),
                        title: feature_title.clone(),
                        parent_id: Some(*epic_id),
                        ..Default::default()
                    },
                    cal,
                    at,
                    actor,
                )?;
                b.create(
                    &Create {
                        item_id: *item_id,
                        kind: "User Story".into(),
                        title: title.clone(),
                        description: description.clone(),
                        parent_id: Some(*feature_id),
                        sprint_id: *sprint_id,
                        ..Default::default()
                    },
                    cal,
                    at,
                    actor,
                )?;
            }
            Change::Edit(c) => b.edit(c, cal, at)?,
            Change::Move { item_id, before_id } => b.reorder(*item_id, *before_id, at)?,
            Change::Transition { .. } => b.transition(change, at, actor)?,
            Change::ConfigureFlow { kind, flow } => {
                if !b.flows.contains_key(kind) {
                    return Err(Invalid("請指定有效的工作類型與流程。"));
                }
                b.flows.insert(kind.clone(), flow.build(kind, &b.items)?);
            }
        }
        Ok(self)
    }
}
