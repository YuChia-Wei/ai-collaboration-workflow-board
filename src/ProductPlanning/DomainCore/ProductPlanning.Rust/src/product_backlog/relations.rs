//! A Bug may refer to a Story but remains at the root. Only the actual
//! hierarchical edges contribute to the selected parent's progress.
use super::{Backlog, Item};
use uuid::Uuid;

const LEVELS: [&str; 4] = ["Epic", "Feature", "User Story", "Task"];

pub fn parent_kind(kind: &str) -> Option<&'static str> {
    LEVELS
        .windows(2)
        .find(|pair| pair[1] == kind)
        .map(|pair| pair[0])
}

pub fn child_kind(kind: &str) -> Option<&'static str> {
    LEVELS
        .windows(2)
        .find(|pair| pair[0] == kind)
        .map(|pair| pair[1])
}

#[derive(Default)]
pub struct Relations<'a> {
    pub parent: Option<&'a Item>,
    pub children: Vec<&'a Item>,
    pub closed: usize,
    pub story: Option<&'a Item>,
    pub bugs: Vec<&'a Item>,
}

impl Backlog {
    pub fn relations(&self, id: Uuid) -> Option<Relations<'_>> {
        let card = self.items.iter().find(|item| item.id == id)?;
        let mut family = Relations::default();
        for item in &self.items {
            if card.parent_id == Some(item.id) {
                family.parent = Some(item);
            }
            if item.parent_id == Some(id) {
                family.children.push(item);
                family.closed += usize::from(item.status == "closed");
            }
            if card.related_story_id == Some(item.id) {
                family.story = Some(item);
            }
            if item.related_story_id == Some(id) {
                family.bugs.push(item);
            }
        }
        Some(family)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finishing_the_only_direct_child_does_not_close_the_story_or_its_root_bug() {
        use crate::product_backlog::{Change, Create, Plan};
        let id = Uuid::from_u128;
        let plan = Plan::default();
        let changes = [
            Change::CreateStoryWithParents {
                item_id: id(3),
                title: "看時段".into(),
                epic_id: id(1),
                epic_title: Some("掛號".into()),
                feature_id: id(2),
                feature_title: "預約".into(),
                description: String::new(),
                sprint_id: None,
            },
            Change::Create(Create {
                item_id: id(4),
                kind: "Task".into(),
                title: "顯示日期".into(),
                parent_id: Some(id(3)),
                ..Default::default()
            }),
            Change::Create(Create {
                item_id: id(5),
                kind: "Bug".into(),
                title: "日期錯誤".into(),
                expected_behavior: "本週".into(),
                actual_behavior: "上週".into(),
                related_story_id: Some(id(3)),
                ..Default::default()
            }),
            Change::Transition {
                item_id: id(4),
                to_state: "active".into(),
                reason: String::new(),
                resolution: None,
                original_id: None,
            },
            Change::Transition {
                item_id: id(4),
                to_state: "done".into(),
                reason: String::new(),
                resolution: None,
                original_id: None,
            },
        ];
        let board = changes
            .iter()
            .fold(plan, |plan, c| {
                let expected = plan.backlog.revision;
                plan.apply(c, expected, "2026-12-30T00:00:00.000Z", "owner")
                    .unwrap()
            })
            .backlog;
        let family = board.relations(id(3)).unwrap();
        assert_eq!(family.parent.unwrap().id, id(2));
        assert_eq!((family.children.len(), family.closed), (1, 1));
        assert_eq!(family.children[0].id, id(4));
        assert_eq!(family.bugs.len(), 1);
        assert_eq!(family.bugs[0].status, "open");
        let root = board.relations(id(5)).unwrap();
        assert!(root.parent.is_none() && root.children.is_empty());
        let story = root.story.unwrap();
        assert_eq!((story.id, story.status.as_str()), (id(3), "open"));
        assert_eq!(board.relations(id(2)).unwrap().closed, 0);
        assert!(board.relations(id(6)).is_none());
    }

    #[test]
    fn only_the_four_nested_kinds_have_hierarchy_edges() {
        for (parent, child) in [
            ("Epic", "Feature"),
            ("Feature", "User Story"),
            ("User Story", "Task"),
        ] {
            assert_eq!(parent_kind(child), Some(parent));
            assert_eq!(child_kind(parent), Some(child));
        }
        assert_eq!(parent_kind("Epic"), None);
        assert_eq!(child_kind("Task"), None);
        assert_eq!((parent_kind("Bug"), child_kind("Bug")), (None, None));
    }
}
