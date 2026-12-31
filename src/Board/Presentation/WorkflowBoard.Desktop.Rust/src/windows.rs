use crate::workspace::Workspace;
use board_composition::product_registry::{Action, Change, Product, Receipt, Request};
use std::{
    sync::mpsc::{self, Receiver, Sender, TryRecvError},
    thread,
};
use uuid::Uuid;

pub enum Task {
    Refresh,
    Submit(Change),
    Example(Change),
    Check(Change),
    Retry(Change),
}

#[derive(Default)]
pub struct Snapshot {
    pub products: Vec<Product>,
    pub pending: Vec<Change>,
    pub unfinished: std::collections::HashMap<Uuid, crate::workspace::Unconfirmed>,
}

impl Snapshot {
    pub fn pending_count(&self) -> usize {
        self.pending.len() + self.unfinished.values().map(|p| p.count()).sum::<usize>()
    }
}

pub struct Report {
    pub decision: Result<Option<Receipt>, String>,
    pub snapshot: Result<Snapshot, String>,
    pub checking: bool,
}

impl Workspace {
    pub fn perform(&self, task: Task) -> Report {
        let checking = matches!(task, Task::Check(_) | Task::Retry(_));
        let decision = (|| match task {
            Task::Refresh => Ok(None),
            Task::Submit(c) => self.commit(&c).map(Some),
            Task::Example(c) => self.example(&c).map(Some),
            Task::Check(c) => self.lookup_change(&c),
            Task::Retry(c) => match self.lookup_change(&c)? {
                Some(r) => Ok(Some(r)),
                None => self.commit(&c).map(Some),
            },
        })()
        .map_err(|err| err.to_string());
        let snapshot = (|| {
            Ok::<_, crate::workspace::Error>(Snapshot {
                products: self.products()?,
                pending: self.pending()?,
                unfinished: self.unfinished()?,
            })
        })()
        .map_err(|err| err.to_string());
        Report {
            decision,
            snapshot,
            checking,
        }
    }
}

/// Changing selection may detach a read. Keep writes, receipt lookups and
/// acknowledgements attached until their result is known or the window closes.
#[cfg(feature = "gui")]
pub(crate) enum InFlight<T> {
    Reading(Receiver<T>),
    Settling(Receiver<T>),
}

#[cfg(feature = "gui")]
impl<T> InFlight<T> {
    pub fn blocks_switch(&self) -> bool {
        matches!(self, Self::Settling(_))
    }
    pub fn try_recv(&self) -> Result<T, TryRecvError> {
        match self {
            Self::Reading(reply) | Self::Settling(reply) => reply.try_recv(),
        }
    }
}

type Call = Box<dyn FnOnce(&Workspace) + Send>;

pub struct Worker {
    #[cfg(feature = "gui")]
    sprint_profile: std::sync::OnceLock<sprint_sources::Profile>,
    #[cfg(feature = "gui")]
    sprint_path: Option<std::path::PathBuf>,
    queue: Option<Sender<Call>>,
    handle: Option<thread::JoinHandle<()>>,
}
impl Worker {
    pub fn start(work: Workspace) -> Self {
        #[cfg(feature = "gui")]
        let sprint_path = (crate::platform::default_dir().as_ref() != Some(&work.directory))
            .then(|| work.directory.join("sprints"));
        let (queue, calls) = mpsc::channel::<Call>();
        let handle = thread::spawn(move || {
            for call in calls {
                call(&work);
            }
        });
        Self {
            #[cfg(feature = "gui")]
            sprint_profile: std::sync::OnceLock::new(),
            #[cfg(feature = "gui")]
            sprint_path,
            queue: Some(queue),
            handle: Some(handle),
        }
    }
    #[cfg(feature = "gui")]
    pub(crate) fn open_sprints(&self) -> sprint_sources::Result<crate::sprints::Pane> {
        let profile = match self.sprint_profile.get() {
            Some(profile) => profile,
            None => {
                let profile = sprint_sources::Profile::open(self.sprint_path.clone())?;
                self.sprint_profile.get_or_init(|| profile)
            }
        };
        crate::sprints::Pane::from_profile(profile.clone())
    }

    fn run(&self, task: Task) -> Receiver<Report> {
        self.schedule(move |workspace| workspace.perform(task))
    }
    pub fn schedule<T: Send + 'static>(
        &self,
        job: impl FnOnce(&Workspace) -> T + Send + 'static,
    ) -> Receiver<T> {
        let (reply, receiver) = mpsc::channel();
        if let Some(queue) = &self.queue {
            let _ = queue.send(Box::new(move |work| {
                let _ = reply.send(job(work));
            }));
        }
        receiver
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        #[cfg(feature = "gui")]
        if let Some(profile) = self.sprint_profile.get() {
            let _ = profile.clear_session();
        }
        self.queue.take();
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

#[derive(Default)]
pub struct Editor {
    pub target: Option<Product>,
    pub name: String,
    pub conflict: bool,
    pub focus: bool,
    pub name_error: Option<String>,
}
impl Editor {
    pub fn command(&self) -> Change {
        let (product_id, action, expected_revision) = match &self.target {
            None => (Uuid::new_v4(), Action::Create, 0),
            Some(p) => (p.id, Action::Rename, p.revision),
        };
        Change {
            product_id,
            action,
            request: Request {
                operation_id: Uuid::new_v4(),
                expected_revision,
                name: self.name.clone(),
            },
        }
    }
}

#[derive(Default)]
pub struct Window {
    #[cfg(feature = "gui")]
    pub(crate) sprints: Option<Box<crate::sprints::Pane>>,
    #[cfg(feature = "gui")]
    pub(crate) sprint_visible: bool,
    #[cfg(feature = "gui")]
    pub(crate) local_source: bool,
    #[cfg(feature = "gui")]
    pub(crate) previous_source: Option<bool>,
    #[cfg(feature = "gui")]
    pub(crate) from_sprint: bool,
    #[cfg(feature = "gui")]
    pub(crate) widgets: Option<eframe::egui::util::IdTypeMap>,
    #[cfg(feature = "gui")]
    pub planning: crate::planning::Pane,
    #[cfg(feature = "gui")]
    pub(crate) composing: bool,
    #[cfg(feature = "gui")]
    pub(crate) picker: bool,
    #[cfg(feature = "gui")]
    pub(crate) focus_product: bool,
    #[cfg(feature = "gui")]
    pub(crate) caption: String,
    #[cfg(all(feature = "gui", target_os = "macos"))]
    pub(crate) secondary_number: usize,
    #[cfg(feature = "gui")]
    pub(crate) confirming_close: bool,
    #[cfg(feature = "gui")]
    pub(crate) close_approved: bool,
    #[cfg(feature = "gui")]
    pub product: crate::product::Pane,
    #[cfg(feature = "gui")]
    pub(crate) overview: Option<crate::views::overview::Model>,
    #[cfg(feature = "gui")]
    pub(crate) directory: crate::views::products::Directory,
    pub data: Snapshot,
    pub selected: Option<Uuid>,
    pub search: String,
    pub editor: Option<Editor>,
    pub error: Option<String>,
    pub notice: String,
    pub loaded: bool,
    pub focus_search: bool,
    pub recovery: bool,
    pub retry: Option<Change>,
    response: Option<Receiver<Report>>,
    submitted: Option<Change>,
    confirming: Option<(Change, Receiver<crate::workspace::Result<()>>)>,
}

impl Window {
    #[cfg(feature = "gui")]
    pub(crate) fn loading(worker: &Worker, local_source: bool) -> Self {
        let mut window = Self {
            local_source,
            ..Self::default()
        };
        window.send(worker, Task::Refresh);
        window
    }

    pub fn busy(&self) -> bool {
        self.response.is_some() || self.confirming.is_some()
    }
    pub fn current(&self) -> Option<&Product> {
        self.data
            .products
            .iter()
            .find(|p| Some(p.id) == self.selected)
    }
    pub fn edit(&mut self, target: Option<Product>) {
        #[cfg(feature = "gui")]
        {
            self.overview = None;
        }
        self.error = None;
        self.notice.clear();
        self.editor = Some(Editor {
            name: target.as_ref().map(|p| p.name.clone()).unwrap_or_default(),
            target,
            focus: true,
            conflict: false,
            name_error: None,
        });
    }
    pub fn reload_editor(&mut self) {
        if let Some(current) = self.current().cloned()
            && let Some(editor) = &mut self.editor
            && editor.target.as_ref().map(|p| p.id) == Some(current.id)
        {
            editor.target = Some(current);
            editor.conflict = false;
            editor.focus = true;
            self.error = None;
        }
    }
    pub fn send(&mut self, worker: &Worker, task: Task) {
        if self.busy() {
            return;
        }
        self.error = None;
        self.notice.clear();
        if let Task::Check(change) = &task {
            self.retry = Some(change.clone())
        }
        if let Task::Submit(change)
        | Task::Example(change)
        | Task::Check(change)
        | Task::Retry(change) = &task
        {
            self.submitted = Some(change.clone())
        }
        #[cfg(feature = "gui")]
        if matches!(task, Task::Refresh) {
            if self.overview.is_some() {
                self.overview = Some(Default::default());
            }
            self.planning.refresh = true;
            self.product.refresh = true;
        }
        self.response = Some(worker.run(task));
    }
    pub fn poll(&mut self, worker: &Worker) {
        if let Some((change, reply)) = &self.confirming {
            match reply.try_recv() {
                Ok(Ok(())) => {
                    self.data.pending.retain(|c| c != change);
                    self.recovery = !self.data.pending.is_empty();
                }
                Err(TryRecvError::Empty) => return,
                _ => {
                    self.error = Some("回條已收到，待確認標記尚未清除。請再次核對。".into());
                    self.recovery = true
                }
            }
            self.confirming = None;
        }
        if let Some(channel) = &self.response {
            match channel.try_recv() {
                Ok(report) => {
                    if let Some(change) = self.submitted.take()
                        && let Ok(Some(r)) = &report.decision
                        && r.operation_id == change.request.operation_id
                        && r.product_id == change.product_id
                    {
                        // Only acknowledge a decision delivered to the originating window.
                        // A closed receiver leaves the durable intent available on restart.
                        let saved = change.clone();
                        let receipt = r.clone();
                        self.confirming = Some((
                            change,
                            worker.schedule(move |w| w.confirm(&saved, &receipt)),
                        ));
                    }
                    self.apply(report);
                }
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    self.error = Some("工作區連線中斷，請重新啟動並核對操作。".into())
                }
            }
            self.response = None;
        }
    }

    pub fn apply(&mut self, report: Report) {
        self.error = None;
        self.notice.clear();
        match report.decision {
            Ok(Some(r)) => {
                self.retry = None;
                if r.accepted {
                    self.selected = Some(r.product_id);
                    #[cfg(feature = "gui")]
                    {
                        self.focus_product = self.editor.is_some();
                    }
                    self.editor = None;
                    self.search.clear();
                    self.notice = format!("已確認操作 · 登錄修訂 {}", r.revision);
                } else {
                    if let Some(editor) = &mut self.editor {
                        editor.conflict = true;
                    }
                    self.error = Some(format!(
                        "未儲存 · 產品已變更或不存在（修訂 {}）。請核對最新名稱。",
                        r.revision
                    ));
                }
            }
            Ok(None) if report.checking => self.notice = "查無回條，請確認是否重送原請求。".into(),
            Ok(None) => {}
            Err(message) => {
                if let Some(editor) = &mut self.editor {
                    editor.focus = true;
                }
                self.error = Some(message);
                self.retry = None;
            }
        }
        match report.snapshot {
            Ok(snapshot) => {
                #[cfg(feature = "gui")]
                {
                    self.directory = Default::default();
                }
                self.data = snapshot;
                if !self.loaded && self.selected.is_none() {
                    self.selected = self.data.products.first().map(|p| p.id)
                }
                self.loaded = true;
                // Keep the durable intent while its acknowledgement is in flight.
                // Only a different intent or an acknowledgement failure requires
                // the recovery dialog during an ordinary submit.
                self.recovery |= self.data.pending.iter().any(|pending| {
                    self.confirming
                        .as_ref()
                        .is_none_or(|(confirming, _)| confirming != pending)
                });
                if !self.recovery {
                    self.retry = None
                }
            }
            Err(message) => {
                self.loaded = false;
                self.error = Some(format!("無法重讀工作區 · {message}"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(all(windows, feature = "gui"))]
    #[test]
    fn sprint_window_reentry_reuses_the_workspace_session_until_shutdown() {
        use sprint_sources::{Mode, Profile, Settings};
        let dir = tempfile::tempdir().unwrap();
        let worker = Worker::start(Workspace::open(dir.path()).unwrap());
        let session_dir = tempfile::tempdir().unwrap();
        let profile = Profile::open(Some(session_dir.path().into())).unwrap();
        assert!(worker.sprint_profile.set(profile.clone()).is_ok());
        let first = worker.open_sprints().unwrap();
        let settings = Settings {
            mode: Mode::ReadOnly,
            collection: "https://example.invalid/tfs/collection".into(),
            project: "P".into(),
            ..Default::default()
        };
        profile
            .configure(
                settings,
                zeroize::Zeroizing::new("synthetic-only".into()),
                false,
            )
            .unwrap();
        drop(first);
        let reopened = worker.open_sprints().unwrap();
        assert!(profile.has_session());
        drop(reopened);
        drop(worker);
        assert!(!profile.has_session());
    }

    #[test]
    fn stale_window_keeps_draft_until_user_accepts_new_revision() {
        let dir = tempfile::tempdir().unwrap();
        let work = Workspace::open(dir.path()).unwrap();
        let create = Editor {
            name: "門診".into(),
            ..Editor::default()
        }
        .command();
        let product = work.change(&create).unwrap().product.unwrap();
        let mut right = Window::default();
        right.apply(work.perform(Task::Refresh));
        right.edit(Some(product.clone()));
        right.editor.as_mut().unwrap().name = "晚診".into();
        let stale = right.editor.as_ref().unwrap().command();
        let left = Editor {
            target: Some(product),
            name: "早診".into(),
            ..Editor::default()
        }
        .command();
        assert!(work.change(&left).unwrap().accepted);
        right.apply(work.perform(Task::Submit(stale.clone())));
        assert_eq!(right.current().unwrap().name, "早診");
        assert!(right.editor.as_ref().unwrap().conflict);
        assert_eq!(right.editor.as_ref().unwrap().name, "晚診");
        right.reload_editor();
        let next = right.editor.as_ref().unwrap().command();
        assert_eq!(next.request.expected_revision, 2);
        assert_ne!(next.request.operation_id, stale.request.operation_id);
        right.apply(work.perform(Task::Submit(next)));
        assert_eq!(right.current().unwrap().name, "晚診");
        assert!(right.editor.is_none());
    }
}

#[cfg(test)]
mod lifecycle {
    use super::*;

    #[test]
    fn closing_a_window_does_not_discard_an_undelivered_result() {
        let dir = tempfile::tempdir().unwrap();
        let worker = Worker::start(Workspace::open(dir.path()).unwrap());
        let create = Editor {
            name: "預約服務".into(),
            ..Editor::default()
        }
        .command();
        drop(worker.run(Task::Submit(create.clone())));
        drop(worker);
        let work = Workspace::open(dir.path()).unwrap();
        assert_eq!(work.pending().unwrap(), std::slice::from_ref(&create));
        assert!(work.check(&create).unwrap().unwrap().accepted);
        assert!(work.pending().unwrap().is_empty());
        assert_eq!(work.products().unwrap().len(), 1);
    }
}

#[cfg(test)]
mod recovery {
    use super::*;
    #[test]
    fn a_lost_result_while_checking_or_retrying_a_saved_write_remains_pending() {
        let dir = tempfile::tempdir().unwrap();
        let work = Workspace::open(dir.path()).unwrap();
        let command = Editor {
            name: "早診".into(),
            ..Editor::default()
        }
        .command();
        let receipt = work.commit(&command).unwrap();
        drop(work);
        for task in [Task::Check(command.clone()), Task::Retry(command.clone())] {
            let worker = Worker::start(Workspace::open(dir.path()).unwrap());
            drop(worker.run(task));
            drop(worker);
            let work = Workspace::open(dir.path()).unwrap();
            assert_eq!(work.pending().unwrap(), std::slice::from_ref(&command));
            assert_eq!(
                work.receipt(command.product_id, command.request.operation_id)
                    .unwrap(),
                Some(receipt.clone())
            );
        }
    }
}
