use super::{Azure, INVALID, Operation, Transport, positive, required, rows, segment};
use crate::{
    Fault, Item, Iteration, Move, Result, Source,
    movement::{CONFLICT, check, position},
};
use serde_json::{Value, json};
use url::Url;
use uuid::Uuid;

const PARENT: &str = "System.LinkTypes.Hierarchy-Reverse";

impl<T: Transport> Azure<T> {
    pub(super) fn work_item_states(&mut self, kind: &str) -> Result<Vec<String>> {
        if !segment(kind) {
            return Err(INVALID.into());
        }
        let mut url = self.endpoint.root.clone();
        url.path_segments_mut().map_err(|_| INVALID)?.push(kind);
        let part = url
            .path_segments()
            .and_then(|mut parts| parts.next_back())
            .ok_or(INVALID)?;
        let data = self.send(
            Operation::States,
            &format!("_apis/wit/workitemtypes/{part}/states"),
            None,
        )?;
        rows(&data["value"])?
            .iter()
            .take(128)
            .map(|row| required(row, "name").map(str::to_owned))
            .collect()
    }

    fn recheck(&mut self, item: &Item) -> Result<Value> {
        let current = self.send(
            Operation::Parent,
            &format!("_apis/wit/workitems/{}?$expand=Relations", item.id),
            None,
        )?;
        check(item, Some(&self.item(&current)?))?;
        Ok(current)
    }

    fn verify_iteration(&mut self, target: &Iteration) -> Result<Uuid> {
        let id = Uuid::parse_str(&target.id).map_err(|_| INVALID)?;
        if target
            .path
            .split('\\')
            .next()
            .unwrap_or_default()
            .to_lowercase()
            != self.connection.settings.project.to_lowercase()
            || !self
                .iterations()?
                .iter()
                .any(|it| it.id == id.to_string() && it.path == target.path)
        {
            return Err(CONFLICT.into());
        }
        Ok(id)
    }

    pub(super) fn update_item(&mut self, before: &Item, change: &Move) -> Result<()> {
        if let Move::Order {
            iteration,
            neighbor,
            after,
        } = change
        {
            let id = self.verify_iteration(iteration)?;
            let items = self.project_sprint(id, &iteration.path, true)?;
            // Reorder lacks a test/validateOnly facility. Rebuild the full sibling order immediately before PATCH.
            let (previous, next) = position(before, neighbor, *after, &items)?;
            let request = json!({
                "parentId": before.parent.unwrap_or(0),
                "previousId": previous,
                "nextId": next,
                "ids": [before.id]
            });
            let data = self.send(
                Operation::Order,
                &format!("_apis/work/iterations/{id}/workitemsorder"),
                Some(request),
            )?;
            if !data["value"]
                .as_array()
                .is_some_and(|rows| rows.iter().any(|row| row["id"] == before.id))
            {
                return Err(uncertain());
            }
            return Ok(());
        }
        let current = self.recheck(before)?;
        let mut patch = vec![json!({"op":"test","path":"/rev","value":before.revision})];
        match change {
            Move::State(state) => {
                patch.push(json!({"op":"add","path":"/fields/System.State","value":state}))
            }
            Move::Iteration(target) => {
                self.verify_iteration(target)?;
                patch.push(
                    json!({"op":"add","path":"/fields/System.IterationPath","value":target.path}),
                );
            }
            Move::Parent(target) => {
                if let Some(index) = old_link(&current, before)? {
                    patch.push(json!({"op":"remove","path":format!("/relations/{index}")}));
                }
                if let Some(new) = target {
                    self.recheck(new)?;
                    let url = format!("{}/_apis/wit/workItems/{}", self.endpoint.root, new.id);
                    patch.push(
                        json!({"op":"add","path":"/relations/-","value":{"rel":PARENT,"url":url}}),
                    );
                }
            }
            Move::Order { .. } => unreachable!(),
        }
        let path = format!("_apis/wit/workitems/{}", before.id);
        let body = Value::Array(patch);
        let valid = self.send(
            Operation::ValidateMove,
            &format!("{path}?validateOnly=true"),
            Some(body.clone()),
        )?;
        if positive(&valid["id"])? != before.id {
            return Err(INVALID.into());
        }
        let result = self.send(Operation::Move, &path, Some(body))?;
        if result["id"] != before.id {
            return Err(uncertain());
        }
        Ok(())
    }
}

fn uncertain() -> Fault {
    Fault {
        uncertain: true,
        ..Fault::from("無法確認寫入結果，請重新整理並核對來源。")
    }
}

fn old_link(current: &Value, item: &Item) -> Result<Option<usize>> {
    let mut found = None;
    if !current["relations"].is_null() {
        for (index, link) in rows(&current["relations"])?.iter().enumerate() {
            if required(link, "rel")? != PARENT {
                continue;
            }
            let url = Url::parse(required(link, "url")?).map_err(|_| INVALID)?;
            let parent = url
                .path()
                .trim_end_matches('/')
                .rsplit('/')
                .next()
                .and_then(|n| n.parse::<u32>().ok())
                .ok_or(INVALID)?;
            if found.is_some() || item.parent != Some(parent) {
                return Err(CONFLICT.into());
            }
            found = Some(index);
        }
    }
    if found.is_none() && item.parent.is_some() {
        return Err(CONFLICT.into());
    }
    Ok(found)
}
