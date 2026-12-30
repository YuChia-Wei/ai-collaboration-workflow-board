use super::{
    Azure, INVALID, ITERATIONS, MAX_ITEMS, Operation, Transport, guid, positive, required, rows,
};
use crate::{Item, Result};
use serde_json::json;
use std::collections::{BTreeSet, HashMap, HashSet};
use uuid::Uuid;

const TOO_MANY: &str = "查詢超過 10,000 張，請改用單號查詢。";

impl<T: Transport> Azure<T> {
    pub(super) fn project_sprint(
        &mut self,
        id: Uuid,
        path: &str,
        require_rank: bool,
    ) -> Result<Vec<Item>> {
        let detail;
        let path = if path.trim().is_empty() {
            detail = self.send(Operation::Iterations, &format!("{ITERATIONS}/{id}"), None)?;
            if guid(&detail)? != id.to_string() {
                return Err(INVALID.into());
            }
            required(&detail, "path")?
        } else {
            path
        };
        // WIQL accepts double-quoted literals. Never substitute search text or an untrusted quote.
        if path.len() > 4096
            || path.contains('"')
            || path.chars().any(char::is_control)
            || path.split('\\').any(|s| s.trim().is_empty())
            || path.split('\\').next().unwrap_or_default().to_lowercase()
                != self.connection.settings.project.to_lowercase()
        {
            return Err("迭代路徑無效或屬於其他專案。".into());
        }
        let clause = format!(r#"[System.IterationPath] = "{path}""#);
        self.query_items(&clause, Some(path), require_rank)
    }

    pub(super) fn query_items(
        &mut self,
        clause: &str,
        iteration: Option<&str>,
        require_rank: bool,
    ) -> Result<Vec<Item>> {
        let query = format!(
            "SELECT [System.Id] FROM WorkItems WHERE [System.TeamProject] = @project AND {clause}"
        );
        let mut send = |order: &str| {
            self.send(
                Operation::Query,
                "_apis/wit/wiql?$top=10001",
                Some(json!({"query":format!("{query}{order}")})),
            )
        };
        // Agile and Scrum have different ordering fields. Preserve reads on custom processes.
        let response = match send(" ORDER BY [Microsoft.VSTS.Common.StackRank], [System.Id]") {
            Err(e) if e.http == Some(400) => {
                match send(" ORDER BY [Microsoft.VSTS.Common.BacklogPriority], [System.Id]") {
                    Err(e) if e.http == Some(400) && require_rank => {
                        return Err(
                            "無法確認專案排序欄位，未送出排序。請在 Azure DevOps 檢查流程設定。"
                                .into(),
                        );
                    }
                    Err(e) if e.http == Some(400) => send("")?,
                    other => other?,
                }
            }
            other => other?,
        };
        let matches = rows(&response["workItems"])?;
        if matches.len() > MAX_ITEMS {
            return Err(TOO_MANY.into());
        }
        let mut ids = BTreeSet::new();
        let mut rank = HashMap::new();
        for (n, row) in matches.iter().enumerate() {
            let id = positive(&row["id"])?;
            rank.insert(id, n);
            if !ids.insert(id) {
                return Err(INVALID.into());
            }
        }
        let mut items = self.batch(ids)?;
        items.sort_unstable_by_key(|i| rank[&i.id]);
        if let Some(path) = iteration {
            let expected = path.to_lowercase();
            if items.iter().any(|i| i.iteration.to_lowercase() != expected) {
                return Err("迭代項目已變更，請重新整理。".into());
            }
            // Task → Story/Bug → Feature → Epic. Visit a shared ancestor only once.
            let mut seen: HashSet<_> = items.iter().map(|i| i.id).collect();
            let mut start = 0;
            for _ in 0..3 {
                let parents: BTreeSet<_> = items[start..]
                    .iter()
                    .filter_map(|i| i.parent)
                    .filter(|id| seen.insert(*id))
                    .collect();
                if parents.is_empty() {
                    break;
                }
                if seen.len() > MAX_ITEMS {
                    return Err(TOO_MANY.into());
                }
                start = items.len();
                items.extend(self.read_batch(parents, true)?);
            }
        } else if items
            .iter()
            .any(|i| !matches!(i.kind.as_str(), "Epic" | "Feature"))
        {
            return Err(INVALID.into());
        }
        Ok(items)
    }
}
