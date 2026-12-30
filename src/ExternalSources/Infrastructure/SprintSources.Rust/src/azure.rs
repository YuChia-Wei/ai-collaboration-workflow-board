use crate::{Connection, Fault, Fields, Item, Iteration, Mode, Parent, Result, Settings, Source};
use percent_encoding::percent_decode_str;
use serde_json::{Value, json};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    time::Instant,
};
use url::Url;
use uuid::Uuid;

const INVALID: &str = "來源資料不完整，無法安全判定工作項目或欄位。";
const CONFIG: &str =
    "請填完整的 HTTPS 集合網址、專案和團隊。不可含帳密、_apis、查詢、片段或相對路徑。";
const CHILD: &str = "System.LinkTypes.Hierarchy-Forward";
const ITERATIONS: &str = "_apis/work/teamsettings/iterations";
const MAX_ITEMS: usize = 10_000;
pub(super) const RESPONSE_LIMIT: usize = 8 * 1024 * 1024;

pub(super) struct Endpoint {
    pub root: Url,
    project: String,
    team: String,
}

fn segment(s: &str) -> bool {
    !s.is_empty()
        && s.trim() == s
        && s.len() <= 512
        && !matches!(s, "." | "..")
        && !s.eq_ignore_ascii_case("_apis")
        && !s.contains(['/', '\\', '?', '#', '%'])
        && !s.chars().any(char::is_control)
}

impl Endpoint {
    pub fn new(settings: &Settings) -> Result<Self> {
        let raw = settings.collection.trim_end_matches('/');
        let Some(rest) = raw.strip_prefix("https://") else {
            return Err(CONFIG.into());
        };
        let (server, path) = rest.split_once('/').ok_or(CONFIG)?;
        if settings.mode == Mode::Mock
            || !matches!(settings.version.as_str(), "6.0" | "7.0" | "7.1")
            || !segment(&settings.project)
            || !segment(&settings.team)
            || server.is_empty()
            || server.contains(['@', '%'])
            || server.chars().any(char::is_whitespace)
            || raw.len() > 2048
            || raw.contains(['\\', '?', '#'])
            || raw.chars().any(char::is_control)
        {
            return Err(CONFIG.into());
        }
        let mut root = Url::parse(&format!("https://{server}/")).map_err(|_| CONFIG)?;
        if root.host_str().is_none()
            || root.port() == Some(0)
            || root.password().is_some()
            || !root.username().is_empty()
        {
            return Err(CONFIG.into());
        }
        {
            let mut parts = root.path_segments_mut().map_err(|_| CONFIG)?;
            for part in path.split('/') {
                let decoded = percent_decode_str(part).decode_utf8().map_err(|_| CONFIG)?;
                if !segment(&decoded) {
                    return Err(CONFIG.into());
                }
                parts.push(&decoded);
            }
        }
        let mut scope = root.clone();
        scope
            .path_segments_mut()
            .map_err(|_| CONFIG)?
            .push(&settings.project);
        let project = scope.path().to_owned();
        scope
            .path_segments_mut()
            .map_err(|_| CONFIG)?
            .push(&settings.team);
        Ok(Self {
            root,
            project,
            team: scope.path().to_owned(),
        })
    }
    pub fn collection(&self) -> String {
        self.root.to_string()
    }
    pub fn scope(&self) -> String {
        format!(
            "{}{}",
            self.root.origin().ascii_serialization(),
            self.project
        )
    }
}

pub(super) trait Transport {
    // Relative paths only. No server-supplied link or redirect may change the destination.
    fn exchange(&mut self, path: &str, body: Option<&[u8]>, patch: bool) -> Result<(u16, Vec<u8>)>;
}

pub(super) struct Azure<T> {
    pub connection: Connection,
    pub endpoint: Endpoint,
    pub transport: T,
}

#[derive(Copy, Clone)]
enum Operation {
    Iterations,
    Sprint,
    Parent,
    Batch,
    Validate,
    Create,
}

impl Operation {
    fn label(self) -> &'static str {
        match self {
            Self::Iterations => "AzureIterations",
            Self::Sprint => "AzureSprint",
            Self::Parent => "AzureParent",
            Self::Batch => "AzureBatch",
            Self::Validate => "AzureValidate",
            Self::Create => "AzureCreate",
        }
    }
}

fn http_error(code: u16) -> Fault {
    let message = match code {
        300..=399 => "已拒絕轉址，請核對集合網址及驗證方式。",
        400 | 422 => "請核對必填欄位、父子關聯、指派人、Area、迭代與 API 版本。",
        401 | 403 => "請核對 PAT、有效期限及工作項目的讀寫權限。",
        404 => "請核對集合、專案、團隊、單號及 API 版本。",
        407 => "Proxy 需要驗證，請確認公司網路設定。",
        429 => "伺服器限制請求頻率，請稍後重試。",
        _ => "請確認伺服器狀態及連線設定。",
    };
    Fault {
        http: Some(code),
        ..message.into()
    }
}

fn required<'a>(row: &'a Value, name: &str) -> Result<&'a str> {
    row.get(name)
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| INVALID.into())
}
fn positive(value: &Value) -> Result<u32> {
    value
        .as_u64()
        .filter(|n| (1..=i32::MAX as u64).contains(n))
        .map(|n| n as u32)
        .ok_or_else(|| INVALID.into())
}
fn rows(value: &Value) -> Result<&[Value]> {
    value
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| INVALID.into())
}
fn iteration_rows(v: &Value) -> Result<&[Value]> {
    rows(v.get("value").or_else(|| v.get("values")).ok_or(INVALID)?)
}
fn guid(row: &Value) -> Result<String> {
    Ok(Uuid::parse_str(required(row, "id")?)
        .map_err(|_| INVALID)?
        .to_string())
}

impl<T: Transport> Azure<T> {
    fn send(&mut self, op: Operation, suffix: &str, body: Option<Value>) -> Result<Value> {
        let writes = matches!(op, Operation::Validate | Operation::Create);
        if writes && !self.connection.settings.writable() {
            return Err("此連線為唯讀。".into());
        }
        self.connection.unchanged()?;
        let base = if matches!(op, Operation::Iterations | Operation::Sprint) {
            &self.endpoint.team
        } else {
            &self.endpoint.project
        };
        let delimiter = if suffix.contains('?') { '&' } else { '?' };
        let path = format!(
            "{base}/{suffix}{delimiter}api-version={}",
            self.connection.settings.version
        );
        let bytes = body.as_ref().map(serde_json::to_vec).transpose()?;
        let start = Instant::now();
        let mut status = None;
        let result = (|| {
            let (code, reply) = self.transport.exchange(&path, bytes.as_deref(), writes)?;
            status = Some(code);
            if !(200..300).contains(&code) {
                return Err(http_error(code));
            }
            if reply.len() > RESPONSE_LIMIT {
                return Err(Fault::from("回覆過大，請改用單號查詢。"));
            }
            serde_json::from_slice::<Value>(&reply)
                .map_err(|_| Fault::from("回覆不是有效 JSON，請檢查集合網址、PAT 與登入設定。"))
        })()
        .map_err(|mut error| {
            error.uncertain =
                matches!(op, Operation::Create) && !matches!(status, Some(400..=407 | 409..=499));
            error
        });
        self.connection
            .profile
            .record(op.label(), start, status, result.as_ref().err());
        result
    }

    fn item(&self, row: &Value) -> Result<Item> {
        let f = &row["fields"];
        if required(f, "System.TeamProject")?.to_lowercase()
            != self.connection.settings.project.to_lowercase()
        {
            return Err("讀到其他專案的工作項目，請核對專案與父子關聯。".into());
        }
        let assigned = &f["System.AssignedTo"];
        let assigned_to = if assigned.is_null() {
            ""
        } else {
            assigned
                .as_str()
                .or_else(|| required(assigned, "uniqueName").ok())
                .or_else(|| required(assigned, "displayName").ok())
                .ok_or(INVALID)?
        };
        let parent = match &f["System.Parent"] {
            Value::Null => None,
            v => Some(positive(v)?),
        };
        Ok(Item {
            id: positive(&row["id"])?,
            revision: positive(&row["rev"])?,
            kind: required(f, "System.WorkItemType")?.into(),
            title: required(f, "System.Title")?.into(),
            state: required(f, "System.State")?.into(),
            assigned_to: assigned_to.into(),
            iteration: required(f, "System.IterationPath")?.into(),
            area: required(f, "System.AreaPath")?.into(),
            tags: f["System.Tags"].as_str().unwrap_or_default().into(),
            parent,
        })
    }

    fn batch(&mut self, ids: BTreeSet<u32>) -> Result<Vec<Item>> {
        let mut items = Vec::with_capacity(ids.len());
        let mut total = 0;
        for chunk in Vec::from_iter(ids).chunks(200) {
            let request = json!({"ids":chunk,"errorPolicy":"Fail","fields":[
                "System.TeamProject","System.WorkItemType","System.Title","System.State",
                "System.AssignedTo","System.IterationPath","System.AreaPath","System.Tags","System.Parent"]});
            let result = self.send(Operation::Batch, "_apis/wit/workitemsbatch", Some(request))?;
            let start = items.len();
            for row in rows(&result["value"])? {
                let item = self.item(row)?;
                total += item.title.len()
                    + item.area.len()
                    + item.iteration.len()
                    + item.tags.len()
                    + item.assigned_to.len()
                    + item.state.len()
                    + item.kind.len();
                if total > 16 * 1024 * 1024 {
                    return Err("迭代資料過大，請使用單號查詢。".into());
                }
                items.push(item);
            }
            items[start..].sort_unstable_by_key(|i| i.id);
            if !items[start..]
                .iter()
                .map(|i| i.id)
                .eq(chunk.iter().copied())
            {
                return Err(INVALID.into());
            }
        }
        Ok(items)
    }

    fn patch(&self, id: u32, task: &Fields) -> Value {
        let mut ops = vec![];
        let mut add = |key: &str, value: Value| {
            if !value.is_null() && value.as_str().is_none_or(|s| !s.trim().is_empty()) {
                ops.push(json!({"op":"add","path":format!("/fields/{key}"),"value":value}));
            }
        };
        add("System.Title", json!(task.title));
        add("System.AssignedTo", json!(task.assigned_to));
        add("System.IterationPath", json!(task.iteration));
        add("System.AreaPath", json!(task.area));
        add("System.Tags", json!(task.tags));
        add(
            "Microsoft.VSTS.Scheduling.RemainingWork",
            json!(task.remaining_work),
        );
        add("Microsoft.VSTS.Common.Activity", json!(task.activity));
        if let Some(description) = &task.description {
            let html = description
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
                .replace('"', "&quot;")
                .replace('\'', "&#39;")
                .replace("\r\n", "\n")
                .replace(['\r', '\n'], "<br>");
            add("System.Description", json!(html));
        }
        ops.push(json!({"op":"add","path":"/relations/-","value":{
            "rel":"System.LinkTypes.Hierarchy-Reverse",
            "url":format!("{}/_apis/wit/workItems/{id}",self.endpoint.root)}}));
        Value::Array(ops)
    }
}

impl<T: Transport> Source for Azure<T> {
    fn iterations(&mut self) -> Result<Vec<Iteration>> {
        let data = self.send(Operation::Iterations, ITERATIONS, None)?;
        let mut items = vec![];
        let mut seen = HashSet::new();
        let mut unknown = false;
        for row in iteration_rows(&data)? {
            let id = guid(row)?;
            if !seen.insert(id.clone()) {
                return Err(INVALID.into());
            }
            let a = &row["attributes"];
            let frame = a["timeFrame"].as_str().unwrap_or_default();
            unknown |= frame.is_empty();
            items.push(Iteration {
                id,
                name: required(row, "name")?.into(),
                path: row["path"].as_str().unwrap_or_default().into(),
                current: frame.eq_ignore_ascii_case("current"),
                start: a["startDate"].as_str().map(str::to_owned),
                finish: a["finishDate"].as_str().map(str::to_owned),
            });
        }
        // Let the team decide which sprint is current, including when the PC
        // is in a different time zone. Do not guess nested paths from names.
        if unknown && !items.iter().any(|i| i.current) {
            let filtered = self.send(
                Operation::Iterations,
                &format!("{ITERATIONS}?$timeframe=current"),
                None,
            )?;
            for row in iteration_rows(&filtered)? {
                let id = guid(row)?;
                items
                    .iter_mut()
                    .find(|i| i.id == id)
                    .ok_or(INVALID)?
                    .current = true;
            }
        }
        if items.iter().filter(|s| s.current).count() > 1 {
            return Err("團隊回傳多個當期迭代，請先核對團隊設定。".into());
        }
        if let Some(i) = items
            .iter_mut()
            .find(|i| i.current && i.path.trim().is_empty())
        {
            let detail = self.send(
                Operation::Iterations,
                &format!("{ITERATIONS}/{}", i.id),
                None,
            )?;
            if guid(&detail)? != i.id {
                return Err(INVALID.into());
            }
            i.path = required(&detail, "path")?.into();
        }
        Ok(items)
    }

    fn sprint(&mut self, iteration: &Iteration) -> Result<Vec<Item>> {
        let id = Uuid::parse_str(&iteration.id).map_err(|_| INVALID)?;
        let data = self.send(
            Operation::Sprint,
            &format!("{ITERATIONS}/{id}/workitems"),
            None,
        )?;
        let mut ids = BTreeSet::new();
        let mut parents = HashMap::new();
        for link in rows(&data["workItemRelations"])? {
            let target = positive(&link["target"]["id"])?;
            ids.insert(target);
            if !link["source"].is_null() {
                let parent = positive(&link["source"]["id"])?;
                ids.insert(parent);
                if link["rel"] == CHILD {
                    parents.insert(target, parent);
                }
            }
            if ids.len() > MAX_ITEMS {
                return Err("迭代超過一萬張，請改用單號查詢。".into());
            }
        }
        let mut items = self.batch(ids)?;
        for item in &mut items {
            if item.parent.is_none() {
                item.parent = parents.get(&item.id).copied();
            }
        }
        Ok(items)
    }

    fn parent(&mut self, id: u32) -> Result<Parent> {
        let data = self.send(
            Operation::Parent,
            &format!("_apis/wit/workitems/{id}?$expand=Relations"),
            None,
        )?;
        let item = self.item(&data)?;
        if item.id != id || !item.accepts_tasks() {
            return Err("請選取此專案的 User Story 或 Bug。".into());
        }
        let mut ids = BTreeSet::new();
        if !data["relations"].is_null() {
            for link in rows(&data["relations"])? {
                if required(link, "rel")? != CHILD {
                    continue;
                }
                // Rebuild every batch URL locally. A relation might point at another host.
                let url = Url::parse(required(link, "url")?).map_err(|_| INVALID)?;
                let child = url
                    .path()
                    .trim_end_matches('/')
                    .rsplit('/')
                    .next()
                    .and_then(|id| id.parse::<u32>().ok())
                    .filter(|n| *n > 0 && *n <= i32::MAX as u32 && *n != id)
                    .ok_or(INVALID)?;
                ids.insert(child);
                if ids.len() > 2000 {
                    return Err("子項超過兩千筆，無法完整核對，已停止開單。".into());
                }
            }
        }
        let mut children = self.batch(ids)?;
        for child in &mut children {
            if child.parent.is_some_and(|p| p != id) {
                return Err(INVALID.into());
            }
            child.parent = Some(id);
        }
        Ok(Parent { item, children })
    }

    fn validate(&mut self, parent: u32, task: &Fields) -> Result<()> {
        let result = self.send(
            Operation::Validate,
            "_apis/wit/workitems/$Task?validateOnly=true",
            Some(self.patch(parent, task)),
        )?;
        if result["fields"]["System.WorkItemType"] != "Task" {
            return Err(INVALID.into());
        }
        Ok(())
    }

    fn create(&mut self, parent: u32, task: &Fields) -> Result<u32> {
        let result = self.send(
            Operation::Create,
            "_apis/wit/workitems/$Task",
            Some(self.patch(parent, task)),
        )?;
        positive(&result["id"]).map_err(|_| {
            let fault = Fault {
                uncertain: true,
                ..Fault::from("未取得有效 Task 編號，請先核對子項。")
            };
            self.connection.profile.record(
                "AzureMissingTaskId",
                Instant::now(),
                None,
                Some(&fault),
            );
            fault
        })
    }
}
