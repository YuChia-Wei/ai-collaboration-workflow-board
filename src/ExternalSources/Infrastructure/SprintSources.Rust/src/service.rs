use crate::{
    Board, Connection, Fault, Fields, Item, Iteration, Mode, Parent, Result, Selection, Source,
    azure::{Azure, Endpoint},
    digest,
    mock::Sample,
    normalize,
};
use external_sources::source_observation::sprints::title_key;
use serde::Serialize;
use std::{
    fs::{self, File},
    path::PathBuf,
    time::Instant,
};

#[derive(Clone)]
pub enum Draft {
    Template {
        id: String,
        selection: Selection,
    },
    Edited {
        parent_revision: u32,
        fields: Vec<Fields>,
    },
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct PlannedTask {
    pub fields: Fields,
    pub existing_id: Option<u32>,
    pub needs_review: bool,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub scope: String,
    pub parent: Item,
    pub tasks: Vec<PlannedTask>,
    pub confirmation: String,
    pub can_write: bool,
}

impl Plan {
    pub fn edited(&self) -> Draft {
        Draft::Edited {
            parent_revision: self.parent.revision,
            fields: self.tasks.iter().map(|row| row.fields.clone()).collect(),
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    Created,
    Existing,
    NotSent,
    Rejected,
    Unknown,
}

#[derive(Debug, Serialize)]
pub struct Outcome {
    pub key: String,
    pub title: String,
    pub status: Status,
    pub id: Option<u32>,
    pub message: Option<String>,
}

impl Outcome {
    pub fn succeeded(&self) -> bool {
        matches!(self.status, Status::Existing | Status::Created)
    }
}

pub struct Client {
    pub(crate) connection: Connection,
    pub(crate) source: Box<dyn Source>,
    pub scope: String,
}

#[cfg(not(windows))]
struct Unsupported;
#[cfg(not(windows))]
impl crate::azure::Transport for Unsupported {
    fn exchange(
        &mut self,
        _: &str,
        _: Option<&[u8]>,
        _: crate::azure::Request,
    ) -> Result<(u16, Vec<u8>)> {
        Err("實際連線需要 Windows。".into())
    }
}

impl Connection {
    /// Construct and drop the transport on the calling worker thread.
    pub fn open(&self) -> Result<Client> {
        self.open_scoped(None)
    }

    /// A team selects the iteration calendar only. The desktop reads items across the project.
    pub fn open_board(&self, calendar: &str) -> Result<Client> {
        self.open_scoped(Some(calendar))
    }

    fn open_scoped(&self, calendar: Option<&str>) -> Result<Client> {
        self.unchanged()?;
        let source: Box<dyn Source> = if self.settings.mode == Mode::Mock {
            self.profile.record("AzureMock", Instant::now(), None, None);
            Box::new(Sample(self.profile.clone()))
        } else {
            let mut selection = self.settings.clone();
            if let Some(team) = calendar {
                selection.team = team.into();
            }
            let mut endpoint = Endpoint::new(&selection)?;
            endpoint.project_query |= calendar.is_some();
            let token = self.token()?;
            #[cfg(windows)]
            let transport = crate::windows::WinHttp::open(&endpoint, &token)?;
            #[cfg(not(windows))]
            let transport = {
                drop(token);
                Unsupported
            };
            Box::new(Azure {
                connection: self.clone(),
                endpoint,
                transport,
            })
        };
        Ok(Client {
            connection: self.clone(),
            source,
            scope: self.settings.scope()?,
        })
    }
}

impl Client {
    pub fn iterations(&mut self) -> Result<Vec<Iteration>> {
        self.source.iterations()
    }
    pub fn board(&mut self, id: Option<&str>) -> Result<(Board, Vec<Iteration>)> {
        let iterations = self.iterations()?;
        let sprint = iterations
            .iter()
            .find(|i| id.map_or(i.current, |id| i.id == id))
            .ok_or("找不到指定迭代或沒有當期，請先選擇迭代。")?
            .clone();
        Ok((self.load_iteration(sprint)?, iterations))
    }
    pub fn load_iteration(&mut self, sprint: Iteration) -> Result<Board> {
        let items = self.source.sprint(&sprint)?;
        Ok(Board {
            scope: self.scope.clone(),
            sprint,
            items,
        })
    }
    pub fn portfolio(&mut self) -> Result<Vec<Item>> {
        self.source.portfolio()
    }

    pub fn card(&mut self, id: u32) -> Result<crate::Card> {
        if !(1..=i32::MAX as u32).contains(&id) {
            return Err("請輸入正整數單號。".into());
        }
        self.source.card(id)
    }

    pub fn comments(&mut self, id: u32, cursor: Option<&str>) -> Result<crate::CommentPage> {
        if !(1..=i32::MAX as u32).contains(&id) || cursor.is_some_and(|v| v.len() > 1024) {
            return Err("查詢討論的單號或分頁無效。".into());
        }
        self.source.comments(id, cursor)
    }

    pub fn inspect(&mut self, id: u32) -> Result<Parent> {
        if id == 0 || id > i32::MAX as u32 {
            return Err("請輸入正整數單號。".into());
        }
        let p = self.source.parent(id)?;
        if p.item.id != id {
            return Err("查單回覆與指定的單號不一致。".into());
        }
        Ok(p)
    }

    pub fn parent(&mut self, id: u32) -> Result<Parent> {
        let p = self.inspect(id)?;
        if !p.item.accepts_tasks() {
            return Err("只能在指定的 User Story 或 Bug 下建立 Task。".into());
        }
        Ok(p)
    }

    // Namespace attempts by collection + project, not team or template. A task
    // remains a child even when a user changes teams or moves it to another sprint.
    fn marker(&self, id: u32, title: &str) -> Result<PathBuf> {
        let hash = digest(&(&self.scope.to_lowercase(), id, title_key(title)))?;
        self.connection.profile.path(&format!("pending-{hash}"))
    }

    pub fn preview(&mut self, id: u32, draft: &Draft) -> Result<Plan> {
        self.connection.unchanged()?;
        let parent = self.parent(id)?;
        let fields = match draft {
            Draft::Template { id, selection } => {
                let t = self
                    .connection
                    .profile
                    .templates()?
                    .into_iter()
                    .find(|t| &t.id == id)
                    .ok_or("查無指定範本。")?;
                let current = if selection.iteration.is_none() {
                    self.iterations()?
                        .into_iter()
                        .find(|i| i.current)
                        .map(|i| i.path)
                } else {
                    None
                };
                t.expand(&parent.item, current.as_deref(), selection)?
            }
            Draft::Edited {
                parent_revision,
                fields,
            } => {
                if *parent_revision != parent.item.revision {
                    return Err("父項已更新，請重新查單。".into());
                }
                normalize(fields.clone())?
            }
        };
        let mut tasks = Vec::with_capacity(fields.len());
        for fields in fields {
            let existing_id = parent.existing(&fields.title);
            let needs_review =
                existing_id.is_none() && self.marker(id, &fields.title)?.try_exists()?;
            tasks.push(PlannedTask {
                fields,
                existing_id,
                needs_review,
            });
        }
        let confirmation = digest(&(&self.scope, &self.connection.settings, &parent.item, &tasks))?;
        Ok(Plan {
            scope: self.scope.clone(),
            parent: parent.item,
            tasks,
            confirmation,
            can_write: self.connection.settings.writable(),
        })
    }

    fn verify(&mut self, id: u32, draft: &Draft, confirmation: &str) -> Result<Plan> {
        if !self.connection.settings.writable() {
            return Err("連線為唯讀，無法建立 Task。".into());
        }
        let plan = self.preview(id, draft)?;
        if plan.confirmation != confirmation {
            return Err("來源、父項或 Task 已變更，請重新預覽。".into());
        }
        Ok(plan)
    }

    /// Human acknowledgement only. The UI requires the user to check the server
    /// before releasing this one marker. This method never submits a creation.
    pub fn confirm_absent(&mut self, preview: &Plan, key: &str) -> Result<()> {
        let _lock = self.connection.profile.acquire()?;
        let id = preview.parent.id;
        let plan = self.verify(id, &preview.edited(), &preview.confirmation)?;
        let row = plan
            .tasks
            .iter()
            .find(|t| t.fields.key == key && t.needs_review)
            .ok_or("狀態已改變，請重新核對子項。")?;
        fs::remove_file(self.marker(id, &row.fields.title)?)?;
        Ok(())
    }

    pub fn apply(&mut self, id: u32, draft: &Draft, confirmation: &str) -> Result<Vec<Outcome>> {
        let _lock = self.connection.profile.acquire()?;
        let plan = self.verify(id, draft, confirmation)?;
        if plan.tasks.iter().any(|row| row.needs_review) {
            return Err(Fault {
                uncertain: true,
                ..Fault::from("有未確認的寫入。請先在 Azure DevOps 核對子項，勿重複送出。")
            });
        }
        // Validate the whole selection before creating anything. Remote creates
        // are independent, so keep individual receipts after any interruption.
        let mut missing = plan
            .tasks
            .iter()
            .filter(|t| t.existing_id.is_none())
            .peekable();
        if missing.peek().is_some() {
            for task in missing {
                self.source.validate(id, &task.fields)?;
            }
            self.verify(id, draft, confirmation)?;
        }
        let mut results = vec![];
        let mut stopped = false;
        for task in plan.tasks {
            let row = task.fields;
            let mut out = Outcome {
                key: row.key.clone(),
                title: row.title.clone(),
                status: Status::NotSent,
                id: task.existing_id,
                message: None,
            };
            if task.existing_id.is_some() {
                out.status = Status::Existing;
                if let Ok(path) = self.marker(id, &row.title) {
                    let _ = fs::remove_file(path);
                }
            } else if !stopped {
                match self.send_one(id, &row, &mut out) {
                    Ok(()) => stopped = !out.succeeded(),
                    Err(error) => {
                        stopped = true;
                        out.message = Some(error.to_string());
                    }
                }
            }
            results.push(out);
        }
        Ok(results)
    }

    fn send_one(&mut self, id: u32, row: &Fields, out: &mut Outcome) -> Result<()> {
        self.connection.unchanged()?;
        let marker = self.marker(id, &row.title)?;
        // An empty, non-identifying file survives crashes and holds no titles.
        File::create_new(&marker)?.sync_all()?;
        match self.source.create(id, row) {
            Ok(created) => {
                out.id = Some(created);
                out.status = Status::Created;
            }
            Err(error) => {
                out.message = Some(error.to_string());
                if error.uncertain {
                    out.status = Status::Unknown;
                    return Ok(());
                }
                out.status = Status::Rejected;
            }
        }
        fs::remove_file(marker)?;
        Ok(())
    }
}
