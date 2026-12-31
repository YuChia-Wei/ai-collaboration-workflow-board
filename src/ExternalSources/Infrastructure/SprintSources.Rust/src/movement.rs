use crate::{Client, Item, Iteration, Result};

pub(super) const CONFLICT: &str = "工作項目或移動目標已變更，請重新整理後再試。";

#[derive(Clone, Debug)]
pub enum Move {
    State(String),
    Iteration(Iteration),
    Parent(Option<Box<Item>>),
    Order {
        iteration: Iteration,
        neighbor: Box<Item>,
        after: bool,
    },
}

pub fn accepts(child: &Item, parent: &Item) -> bool {
    child.id != parent.id
        && match child.kind.as_str() {
            "Task" => parent.accepts_tasks(),
            "User Story" | "Bug" => parent.kind == "Feature",
            "Feature" => parent.kind == "Epic",
            _ => false,
        }
}

pub fn siblings(a: &Item, b: &Item) -> bool {
    a.id != b.id
        && a.parent == b.parent
        && a.iteration == b.iteration
        && (a.kind == b.kind || a.accepts_tasks() && b.accepts_tasks())
}

pub(super) fn check(expected: &Item, observed: Option<&Item>) -> Result<()> {
    let current = observed.ok_or(CONFLICT)?;
    if expected.id == 0
        || expected.revision == 0
        || expected.id != current.id
        || expected.revision != current.revision
        || expected.kind != current.kind
        || expected.iteration != current.iteration
        || expected.parent != current.parent
        || expected.state != current.state
    {
        return Err(CONFLICT.into());
    }
    Ok(())
}

pub(super) fn position(
    before: &Item,
    neighbor: &Item,
    after: bool,
    items: &[Item],
) -> Result<(u32, u32)> {
    check(before, items.iter().find(|i| i.id == before.id))?;
    check(neighbor, items.iter().find(|i| i.id == neighbor.id))?;
    // Keep rows excluded by filters and other lanes when resolving the two adjacent siblings.
    let mut previous = 0;
    for item in items.iter().filter(|i| siblings(before, i)) {
        if previous == neighbor.id || (!after && item.id == neighbor.id) {
            return Ok((previous, item.id));
        }
        previous = item.id;
    }
    if after && previous == neighbor.id {
        return Ok((previous, 0));
    }
    Err(CONFLICT.into())
}

impl Client {
    pub fn states(&mut self, kind: &str) -> Result<Vec<String>> {
        self.source.states(kind)
    }

    pub fn move_card(&mut self, before: &Item, change: &Move) -> Result<()> {
        if !self.connection.settings.writable() {
            return Err("此連線為唯讀。".into());
        }
        let valid = match change {
            Move::State(state) => {
                !state.trim().is_empty()
                    && state.chars().count() <= 256
                    && !state.chars().any(char::is_control)
                    && state != &before.state
            }
            Move::Iteration(target) => {
                !target.path.trim().is_empty() && target.path != before.iteration
            }
            Move::Parent(target) => {
                before.parent != target.as_deref().map(|i| i.id)
                    && target.as_deref().is_none_or(|p| accepts(before, p))
            }
            Move::Order {
                iteration,
                neighbor,
                ..
            } => {
                siblings(before, neighbor)
                    && before.state == neighbor.state
                    && iteration.path == before.iteration
            }
        };
        if !valid {
            return Err("移動目標無效。排序限同一迭代、狀態及父項下的同層項目。".into());
        }
        let _lock = self.connection.profile.acquire()?;
        self.connection.unchanged()?;
        self.source.move_card(before, change)
    }
}
