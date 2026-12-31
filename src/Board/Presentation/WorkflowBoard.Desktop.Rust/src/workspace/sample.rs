//! An optional example matching the existing desktop's seven-card onboarding path.
//! Each action is a real, independently recoverable command in the user's space.
use super::{Change, OpenError, Receipt, Result, Workspace};
use board_composition::{
    product_backlog::{self as backlog, Create, Operation, Request, Schedule},
    product_registry::Action,
};
use chrono::{Datelike, Local};
use uuid::Uuid;

impl Workspace {
    pub(crate) fn example(&self, product: &Change) -> Result<Receipt> {
        self.example_with_story(product).map(|(receipt, _)| receipt)
    }

    pub(super) fn example_with_story(&self, product: &Change) -> Result<(Receipt, Uuid)> {
        if !matches!(product.action, Action::Create)
            || !self.products()?.is_empty()
            || !self.session.pending_counts()?.is_empty()
        {
            return Err(OpenError::Conflict("工作區已有資料，請重新整理。").into());
        }
        let receipt = self.commit(product)?;
        let story = Uuid::new_v4();
        if !receipt.accepted {
            return Ok((receipt, story));
        }
        let epic = Uuid::new_v4();
        let feature = Uuid::new_v4();
        let task = Uuid::new_v4();
        let sprint = Uuid::new_v4();
        let today = Local::now().date_naive();
        let step = |item_id, to: &str| backlog::Change::Transition {
            item_id,
            to_state: to.into(),
            reason: String::new(),
            resolution: None,
            original_id: None,
        };
        let changes = [
            backlog::Change::CreateSprint(Schedule {
                sprint_id: sprint,
                name: "Sprint 01".into(),
                start_date: today,
                duration_weeks: Some(2),
                start_weekday: Some(today.weekday().number_from_monday() as i32),
                save_as_default: false,
                following: vec![],
            }),
            backlog::Change::CreateStoryWithParents {
                item_id: story,
                title: "查看本週可預約的時段".into(),
                feature_id: feature,
                feature_title: "線上掛號".into(),
                epic_id: epic,
                epic_title: Some("門診預約".into()),
                description: "讓病人先選日期，再查看可預約的醫師與時段。".into(),
                sprint_id: Some(sprint),
            },
            backlog::Change::Create(Create {
                item_id: task,
                kind: "Task".into(),
                title: "整理門診時段與剩餘名額".into(),
                parent_id: Some(story),
                sprint_id: Some(sprint),
                ..Default::default()
            }),
            backlog::Change::Create(Create {
                item_id: Uuid::new_v4(),
                kind: "Task".into(),
                title: "設計無空位的提示".into(),
                parent_id: Some(story),
                sprint_id: Some(sprint),
                ..Default::default()
            }),
            backlog::Change::Create(Create {
                item_id: Uuid::new_v4(),
                kind: "User Story".into(),
                title: "訂閱候補通知".into(),
                parent_id: Some(feature),
                ..Default::default()
            }),
            backlog::Change::Create(Create {
                item_id: Uuid::new_v4(),
                kind: "Bug".into(),
                title: "跨月時顯示前一日".into(),
                related_story_id: Some(story),
                expected_behavior: "顯示下個月一號".into(),
                actual_behavior: "仍顯示上個月最後一天".into(),
                ..Default::default()
            }),
            step(epic, "active"),
            step(feature, "active"),
            step(story, "active"),
            step(task, "active"),
            step(task, "done"),
        ];
        let mut revision = 0;
        for change in changes {
            let calendar = change.is_calendar();
            let op = Operation {
                product_id: product.product_id,
                operation_id: Uuid::new_v4(),
                actor: "local-owner".into(),
                request: Request {
                    expected_revision: if calendar { 0 } else { revision },
                    change,
                },
            };
            let result = self.submit_plan(&op)?;
            self.confirm_plan(&op, &result)?;
            if !result.accepted {
                return Err(OpenError::Conflict("範例未完整建立，已保存的部分仍可編輯。").into());
            }
            if !calendar {
                revision = result.revision
            }
        }
        Ok((receipt, story))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::windows::{Editor, Task, Worker};
    #[test]
    fn two_windows_opened_when_empty_cannot_seed_two_products() {
        let dir = tempfile::tempdir().unwrap();
        let worker = Worker::start(Workspace::open(dir.path()).unwrap());
        let send = || {
            worker.schedule(|ws| {
                ws.perform(Task::Example(
                    Editor {
                        name: "預約服務".into(),
                        ..Default::default()
                    }
                    .command(),
                ))
            })
        };
        let (first, second) = (send(), send());
        let result = first.recv().unwrap().decision.unwrap().unwrap();
        assert!(second.recv().unwrap().decision.is_err());
        drop(worker);
        let work = Workspace::open(dir.path()).unwrap();
        assert_eq!(work.products().unwrap().len(), 1);
        assert_eq!(work.plan(result.product_id).unwrap().backlog.items.len(), 7);
        let unconfirmed = work.pending().unwrap();
        assert_eq!(unconfirmed.len(), 1);
        assert_eq!(work.check(&unconfirmed[0]).unwrap(), Some(result));
    }
}
