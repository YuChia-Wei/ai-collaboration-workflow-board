use super::*;
fn first(v: &Value, keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|k| scalar(&v[k]).filter(|s| !s.is_empty()))
}
fn raw<'a>(value: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    [value, &value["metadata"]]
        .into_iter()
        .find_map(|v| keys.iter().filter_map(|k| v.get(k)).find(|v| !v.is_null()))
}
impl Projection {
    pub(super) fn build(
        &mut self,
        path: &str,
        selector: &str,
        v: &Value,
        map_key: Option<&str>,
        title: Option<&str>,
        description: Option<&str>,
    ) {
        if self.ids.len() > MAX_TASKS {
            return;
        }
        let metadata = &v["metadata"];
        let ids = &["id", "task_id", "key"];
        let (id, basis) = if let Some(s) = first(v, ids) {
            (s, "explicit_id")
        } else if let Some(s) = first(metadata, ids) {
            (s, "metadata_id")
        } else if let Some(k) = map_key.filter(|k| !k.trim().is_empty()) {
            (k.to_owned(), "map_key")
        } else if let Some(s) = first(metadata, &["name"]) {
            (s, "metadata_name")
        } else if matches!(selector, "root" | "frontmatter" | "markdown_body") {
            let file = path.rsplit('/').next().unwrap_or(path);
            (
                file.rsplit_once('.')
                    .map(|(name, _)| name)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(file)
                    .to_owned(),
                "path_fallback",
            )
        } else {
            (format!("{path}#{selector}"), "selector_fallback")
        };
        let field = |keys: &[&str]| first(v, keys).or_else(|| first(metadata, keys));
        let heading = field(&["title", "name", "summary", "subject"]).unwrap_or_else(|| {
            title
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(&id)
                .to_owned()
        });
        let body = field(&["description", "details", "body", "notes"])
            .unwrap_or_else(|| description.unwrap_or_default().to_owned());
        let status = raw(v, &["status", "state"]).and_then(|v| {
            let s = scalar(v);
            if s.is_none() {
                self.issue(path, "invalid_task_status")
            }
            s
        });
        let mut truncated = false;
        let mut deps = vec![];
        if let Some(value) = raw(v, &["dependencies", "depends_on", "blocked_by", "requires"]) {
            if let Some(values) = value.as_array() {
                for entry in values {
                    if deps.len() == 50 {
                        truncated = true;
                        break;
                    }
                    if let Some(s) =
                        scalar(entry).or_else(|| first(entry, &["id", "task_id", "name"]))
                    {
                        if !s.trim().is_empty() {
                            deps.push(trim(&s, 200, &mut truncated))
                        }
                    } else {
                        self.issue(path, "invalid_dependency_entry")
                    }
                }
            } else if let Some(s) = scalar(value).filter(|s| !s.trim().is_empty()) {
                deps.push(trim(&s, 200, &mut truncated))
            } else {
                self.issue(path, "invalid_dependencies_field")
            }
        }
        let result = field(&["result_summary", "result", "outcome"]);
        let summary = result.as_deref().or_else(|| {
            [v, metadata].into_iter().find_map(|task| {
                task["result"]["summary"]
                    .as_str()
                    .filter(|text| !text.trim().is_empty())
            })
        });
        let mut display = |s: &str| trim(s, 4000, &mut truncated);
        let mut card = json!({
            "id":display(&id),"title":display(&heading),"status":status.as_deref().map(&mut display),
            "description":display(&body),"result_summary":display(summary.unwrap_or_default()),
            "owner_skill":field(&["owner_skill"]).as_deref().map(&mut display),
            "deferred_reason":display(&field(&["deferred_reason"]).unwrap_or_default()),
            "dependencies":deps,"source_path":(path!="manifest").then_some(path),"source_selector":display(selector),
            "identity_basis":basis
        });
        card["details_truncated"] = truncated.into();
        self.add(path, card);
    }
}
