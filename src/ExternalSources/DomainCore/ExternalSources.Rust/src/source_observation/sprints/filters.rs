use super::Item;
use std::collections::BTreeSet;

pub fn identity(item: &Item) -> String {
    match (item.assigned_to.as_str(), item.assigned_name.as_str()) {
        ("", "") => "未指派".into(),
        ("", name) => name.into(),
        (account, name) if name.is_empty() || account == name => account.into(),
        (account, name) => format!("{name} <{account}>"),
    }
}

#[derive(Default)]
pub struct WorkItemFilter {
    pub query: String,
    pub area: String,
    pub assignee: String,
    pub kind: String,
    pub areas: Vec<String>,
    pub people: Vec<String>,
    pub kinds: Vec<String>,
}

impl WorkItemFilter {
    pub fn index(&mut self, items: &[Item]) {
        let mut areas = BTreeSet::new();
        let mut people = BTreeSet::new();
        let mut kinds = BTreeSet::new();
        for item in items {
            let mut path = item.area.as_str();
            // Include intermediate nodes even when they have no work items of their own.
            while !path.is_empty() && areas.insert(path) {
                let Some((parent, _)) = path.rsplit_once('\\') else {
                    break;
                };
                path = parent;
            }
            people.insert(identity(item));
            kinds.insert(item.kind.as_str());
        }
        self.areas = areas.into_iter().map(str::to_owned).collect();
        self.people = people.into_iter().collect();
        self.kinds = ["Epic", "Feature", "User Story", "Bug", "Task"]
            .into_iter()
            .map(str::to_owned)
            .collect();
        self.kinds.extend(
            kinds
                .into_iter()
                .filter(|k| !matches!(*k, "Epic" | "Feature" | "User Story" | "Bug" | "Task"))
                .map(str::to_owned),
        );
    }

    pub fn active(&self) -> bool {
        [&self.query, &self.area, &self.assignee, &self.kind]
            .into_iter()
            .any(|s| !s.trim().is_empty())
    }

    pub fn clear(&mut self) {
        self.query.clear();
        self.area.clear();
        self.assignee.clear();
        self.kind.clear();
    }

    pub fn predicate(&self) -> impl Fn(&Item) -> bool + '_ {
        let area = self.area.trim().to_lowercase();
        let exact = !area.is_empty() && self.areas.iter().any(|v| v.to_lowercase() == area);
        let assignee = self.assignee.trim().to_lowercase();
        let account =
            !assignee.is_empty() && self.people.iter().any(|v| v.to_lowercase() == assignee);
        let term = self.query.trim().to_lowercase();
        move |item| {
            if !self.kind.is_empty() && !self.kind.eq_ignore_ascii_case(&item.kind) {
                return false;
            }
            if !area.is_empty() {
                let path = item.area.to_lowercase();
                let matches = if exact {
                    path == area
                        || path
                            .strip_prefix(&area)
                            .is_some_and(|suffix| suffix.starts_with('\\'))
                } else {
                    path.contains(&area)
                };
                if !matches {
                    return false;
                }
            }
            if !assignee.is_empty() {
                let who = identity(item).to_lowercase();
                if (account && who != assignee) || !who.contains(&assignee) {
                    return false;
                }
            }
            term.is_empty()
                || format!(
                    "#{} {} {} {} {} {} {}",
                    item.id,
                    item.kind,
                    item.title,
                    item.state,
                    identity(item),
                    item.tags,
                    item.area
                )
                .to_lowercase()
                .contains(&term)
        }
    }
}
