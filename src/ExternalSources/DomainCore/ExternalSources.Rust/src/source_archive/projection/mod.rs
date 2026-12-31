mod cards;
mod yaml;
use super::{PAGE, PAGE_BYTES};
use board_wire::{Fault, Result, canonical};
use serde_json::{Value, json};
use std::collections::HashMap;

const MAX_TASKS: usize = 5_000;
const MAX_TEXT: usize = 1_048_576;
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tier {
    Canonical,
    Inline,
    Manifest,
}
#[derive(Default)]
struct Projection {
    ids: HashMap<String, Tier>,
    cards: Vec<Value>,
    issues: Vec<Value>,
    count: usize,
    offset: usize,
    limit: usize,
}
fn scalar(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(_) | Value::Bool(_) => Some(v.to_string()),
        _ => None,
    }
}
fn trim(s: &str, max: usize, truncated: &mut bool) -> String {
    let mut width = 0;
    for (index, c) in s.char_indices() {
        width += c.len_utf16();
        if width > max {
            *truncated = true;
            return s[..index].to_owned();
        }
    }
    s.to_owned()
}
pub fn project(
    info: Value,
    manifest: &Value,
    files: &HashMap<&str, Vec<u8>>,
    offset: usize,
    limit: usize,
) -> Result<Value> {
    if !(1..=PAGE).contains(&limit) {
        return Err(Fault::invalid("invalid_limit"));
    }
    let mut result = Projection {
        offset,
        limit,
        ..Default::default()
    };
    let mut entries = vec![];
    if let Some(arr) = manifest["files"].as_array() {
        for f in arr {
            if let Some(path) = f["path"].as_str().filter(|s| !s.is_empty()) {
                entries.push((
                    path,
                    f["mode"].as_str().unwrap_or("100644"),
                    f["size"].as_u64(),
                ));
            } else {
                result.issue(
                    "manifest",
                    if f.is_object() {
                        "invalid_manifest_file_path"
                    } else {
                        "invalid_manifest_file_entry"
                    },
                )
            }
        }
    } else if !manifest["files"].is_null() {
        result.issue("manifest", "invalid_manifest_files");
    } else {
        entries.extend(files.keys().map(|k| (*k, "100644", None)));
        entries.sort_by(|a, b| a.0.encode_utf16().cmp(b.0.encode_utf16()));
    }
    // Resolve precedence before allocating display cards. Only the requested page is kept.
    entries.sort_by_key(|e| !e.0.starts_with("tasks/"));
    for (path, mode, size) in entries {
        let file = files.get(path);
        if let Err(code) = result.extract(path, mode, size, file) {
            result.issue(path, code)
        }
    }
    result.containers("manifest", "", manifest);
    result.page(info)
}
impl Projection {
    fn issue(&mut self, path: &str, code: &str) {
        self.count += 1;
        if self.issues.len() >= 50 {
            return;
        }
        self.issues
            .push(json!({"code":code,"path":(path!="manifest").then_some(path)}));
        if canonical(&json!(self.issues)).len() > 32_768 {
            self.issues.pop();
        }
    }
    fn add(&mut self, path: &str, card: Value) {
        let tier = if path == "manifest" {
            Tier::Manifest
        } else if path.starts_with("tasks/") {
            Tier::Canonical
        } else {
            Tier::Inline
        };
        let id = card["id"].as_str().unwrap();
        if let Some(old) = self.ids.get(id) {
            if *old == tier {
                self.issue(path, "duplicate_task_id")
            }
            return;
        }
        if self.ids.len() > MAX_TASKS {
            return;
        }
        if self.ids.len() == MAX_TASKS {
            self.issue("manifest", "task_limit_exceeded");
        }
        if self.ids.len() >= self.offset
            && self.cards.len() < self.limit
            && self.ids.len() < MAX_TASKS
        {
            self.ids.insert(id.to_owned(), tier);
            self.cards.push(card);
        } else {
            self.ids.insert(id.to_owned(), tier);
        }
    }
    fn page(self, mut out: Value) -> Result<Value> {
        let total = self.ids.len().min(MAX_TASKS);
        out["projection_version"] = "source-board/1".into();
        out["total"] = total.into();
        out["offset"] = self.offset.into();
        out["has_more"] = false.into();
        out["projection_complete"] = (self.count == 0).into();
        out["issue_count"] = self.count.into();
        out["issues"] = Value::Array(self.issues);
        out["tasks"] = json!([]);
        let mut remaining = PAGE_BYTES.saturating_sub(canonical(&out).len());
        let mut page = vec![];
        for mut card in self.cards {
            let mut size = canonical(&card).len() + usize::from(!page.is_empty());
            if size > remaining {
                if !page.is_empty() {
                    break;
                }
                for key in ["title", "description", "result_summary", "deferred_reason"] {
                    card[key] = trim(card[key].as_str().unwrap_or(""), 1000, &mut false).into();
                }
                card["details_truncated"] = true.into();
                size = canonical(&card).len();
                if size > remaining {
                    return Err(Fault::invalid("invalid_board_size"));
                }
            }
            page.push(card);
            remaining -= size;
        }
        out["has_more"] = (self.offset.saturating_add(page.len()) < total).into();
        out["tasks"] = Value::Array(page);
        Ok(out)
    }

    fn extract(
        &mut self,
        path: &str,
        mode: &str,
        size: Option<u64>,
        data: Option<&Vec<u8>>,
    ) -> std::result::Result<(), &'static str> {
        let task = path.starts_with("tasks/");
        let ext = path
            .rsplit_once('.')
            .map_or(String::new(), |(_, e)| e.to_ascii_lowercase());
        let known = matches!(ext.as_str(), "json" | "yaml" | "yml" | "md" | "markdown");
        if !task && !known {
            return Ok(());
        }
        if !mode.starts_with("100")
            || mode.len() != 6
            || !mode.bytes().all(|c| matches!(c, b'0'..=b'7'))
        {
            return Err("non_regular_file");
        }
        if !known {
            return Err("unsupported_file_type");
        }
        let bytes = data.ok_or("missing_file_bytes")?;
        if size.is_some_and(|n| n != bytes.len() as u64) {
            return Err("file_size_mismatch");
        }
        if bytes.len() > MAX_TEXT {
            return Err("file_too_large");
        }
        let text = std::str::from_utf8(bytes)
            .map_err(|_| "invalid_utf8")?
            .trim_start_matches('\u{feff}');
        let mut md = None;
        let root: Value = match ext.as_str() {
            "json" => board_wire::parse_archive_document(text).map_err(|_| "malformed_json")?,
            "yaml" | "yml" => yaml::parse(text).ok_or("malformed_yaml")?,
            _ => {
                let (header, body) = split(text)?;
                let value = match header {
                    Some(y) => yaml::parse(y).ok_or("malformed_frontmatter")?,
                    None => Value::Null,
                };
                let heading = body
                    .lines()
                    .map(str::trim)
                    .filter(|l| l.starts_with('#'))
                    .map(|l| l.trim_start_matches('#').trim())
                    .find(|s| !s.is_empty());
                if value.is_null() {
                    if task {
                        if body.trim().is_empty() {
                            return Err(if header.is_some() {
                                "empty_frontmatter"
                            } else {
                                "empty_task_definition"
                            });
                        }
                        self.build(
                            path,
                            "markdown_body",
                            &json!({}),
                            None,
                            heading,
                            Some(body.trim()),
                        );
                    }
                    return Ok(());
                }
                if !value.is_object() {
                    return Err("invalid_frontmatter");
                }
                md = Some((heading, body.trim()));
                value
            }
        };
        if let Some(arr) = root.as_array() {
            if task {
                self.array(path, "$", arr)
            }
        } else if root.is_object() {
            let has = self.containers(path, if md.is_some() { "frontmatter." } else { "" }, &root);
            let declares = |keys: &[&str]| keys.iter().any(|k| root.get(k).is_some());
            let explicit = scalar(&root["task_id"]).is_some_and(|s| !s.is_empty())
                || ["type", "kind"].iter().any(|k| {
                    root[k]
                        .as_str()
                        .is_some_and(|s| s.eq_ignore_ascii_case("task"))
                })
                || ["id", "task_id"]
                    .iter()
                    .any(|k| root["metadata"].get(k).is_some())
                || md.is_some() && declares(&["id", "task_id", "status"]);
            if !has && (task || explicit)
                || task && md.is_none() && declares(&["id", "title", "status"])
            {
                if let Some((heading, body)) = md {
                    self.build(path, "frontmatter", &root, None, heading, Some(body))
                } else {
                    self.build(path, "root", &root, None, None, None)
                }
            }
        } else if task {
            return Err(if root.is_null() {
                "empty_task_definition"
            } else {
                "invalid_task_root"
            });
        }
        Ok(())
    }
    fn containers(&mut self, path: &str, prefix: &str, root: &Value) -> bool {
        let mut found = false;
        for (base, node) in [
            ("", root),
            ("metadata.", &root["metadata"]),
            ("workflow.", &root["workflow"]),
            ("workflow.metadata.", &root["workflow"]["metadata"]),
        ] {
            for kind in ["tasks", "steps"] {
                let selector = format!("{prefix}{base}{kind}");
                match &node[kind] {
                    Value::Null => continue,
                    Value::Array(arr) => self.array(path, &selector, arr),
                    Value::Object(items) => {
                        for (key, item) in items {
                            let name = format!("{selector}.{key}");
                            if item.is_object() {
                                self.build(path, &name, item, Some(key), Some(key), None);
                            } else if let Some(s) = scalar(item) {
                                self.build(
                                    path,
                                    &name,
                                    &json!({"id":key,"title":s}),
                                    Some(key),
                                    Some(&s),
                                    None,
                                );
                            } else {
                                self.issue(
                                    path,
                                    if kind == "tasks" {
                                        "invalid_task_entry"
                                    } else {
                                        "invalid_step_entry"
                                    },
                                )
                            }
                        }
                    }
                    _ => {
                        self.issue(
                            path,
                            if kind == "tasks" {
                                "invalid_tasks_container"
                            } else {
                                "invalid_steps_container"
                            },
                        );
                        continue;
                    }
                }
                found = true;
            }
        }
        found
    }
    fn array(&mut self, path: &str, selector: &str, arr: &[Value]) {
        for (index, item) in arr.iter().enumerate() {
            let name = format!("{selector}[{index}]");
            if item.is_object() {
                self.build(path, &name, item, None, None, None)
            } else if let Some(s) = scalar(item).filter(|s| !s.trim().is_empty()) {
                self.build(path, &name, &json!({"title":s}), None, None, None);
            } else {
                self.issue(path, "invalid_task_entry")
            }
        }
    }
}

fn split(text: &str) -> std::result::Result<(Option<&str>, &str), &'static str> {
    let mut lines = text.split_inclusive('\n');
    let fence = |s: &str| s.trim_end_matches([' ', '\t', '\r', '\n']) == "---";
    let first = lines.next().unwrap_or("");
    if !fence(first) {
        return Ok((None, text));
    }
    let mut pos = first.len();
    for line in lines {
        if fence(line) {
            return Ok((Some(&text[first.len()..pos]), &text[pos + line.len()..]));
        }
        pos += line.len();
    }
    Err("unterminated_frontmatter")
}
