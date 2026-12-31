use eframe::egui::{self, Ui};
use sprint_sources::{Connection, DirectoryEntry, Profile, Result, Settings};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver, TryRecvError},
};
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

enum Request {
    Projects,

    Test,
}

enum Reply {
    Projects(Vec<DirectoryEntry>),

    Test(usize),
}

struct Pending {
    response: Receiver<Result<Reply>>,
    cancelled: Arc<AtomicBool>,
}

impl Drop for Pending {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
    }
}

#[derive(Default)]
pub(super) struct Directory {
    projects: Vec<DirectoryEntry>,
    next: Option<(Instant, Request)>,
    pending: Option<Pending>,
    message: String,
    error: bool,
}

impl Directory {
    pub fn reset(&mut self) {
        self.invalidate();
        self.projects.clear();
    }

    pub fn invalidate(&mut self) {
        if let Some(job) = &self.pending {
            job.cancelled.store(true, Ordering::Release);
        }
        self.next = None;
        self.message.clear();
        self.error = false;
    }

    pub fn projects(&mut self, draft: &mut Settings, delay: bool) {
        self.reset();
        draft.project.clear();
        draft.team.clear();
        let delay = if delay {
            Duration::from_millis(900)
        } else {
            Duration::ZERO
        };
        self.next = Some((Instant::now() + delay, Request::Projects));
        self.message = "準備讀取專案…".into();
    }

    pub fn test(&mut self, draft: &mut Settings, manual: bool) {
        if draft.project.is_empty() && !manual {
            self.projects(draft, false);
            return;
        }
        self.invalidate();
        self.next = Some((Instant::now(), Request::Test));
    }

    fn choose(&mut self, draft: &mut Settings, project: DirectoryEntry) {
        self.invalidate();
        draft.project.clone_from(&project.name);
        draft.team.clear();
    }

    pub fn selectors(&mut self, ui: &mut Ui, draft: &mut Settings) -> bool {
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            let label = ui.label("專案");
            let mut selected = None;
            ui.add_enabled_ui(!self.projects.is_empty(), |ui| {
                egui::ComboBox::from_id_salt("azure-projects")
                    .width(360.)
                    .height(444.)
                    .truncate()
                    .selected_text(if draft.project.is_empty() {
                        "請選擇專案"
                    } else {
                        &draft.project
                    })
                    .show_ui(ui, |ui| {
                        super::filters::options(ui, self.projects.len(), |ui, i| {
                            let entry = &self.projects[i];
                            if ui
                                .selectable_label(draft.project == entry.name, &entry.name)
                                .clicked()
                            {
                                selected = Some(entry.clone());
                            }
                        });
                    })
                    .response
                    .labelled_by(label.id);
            });
            if let Some(entry) = selected {
                self.choose(draft, entry);
                changed = true;
            }
        });
        changed
    }

    pub fn busy(&self) -> bool {
        self.next.is_some()
            || self
                .pending
                .as_ref()
                .is_some_and(|p| !p.cancelled.load(Ordering::Acquire))
    }

    fn accept(&mut self, reply: Result<Reply>) {
        self.error = reply.is_err();
        self.message = match reply {
            Ok(Reply::Projects(rows)) => {
                self.projects = rows;
                match self.projects.len() {
                    0 => "集合可連線，沒有可見專案。".into(),
                    n => format!("集合連線成功 · {n} 個專案。選取後可測試迭代。"),
                }
            }
            Ok(Reply::Test(0)) => "連線成功 · 專案尚無預設迭代。".into(),
            Ok(Reply::Test(n)) => format!("連線成功 · 可讀取 {n} 個迭代。"),
            Err(e) => e.to_string(),
        };
    }

    fn receive(&mut self) {
        if let Some(job) = &self.pending {
            let reply = match job.response.try_recv() {
                Ok(reply) => reply,
                Err(TryRecvError::Disconnected) => Err("無法完成連線查詢。".into()),
                Err(TryRecvError::Empty) => return,
            };
            let cancelled = job.cancelled.load(Ordering::Acquire);
            self.pending = None;
            if !cancelled {
                self.accept(reply);
            }
        }
    }

    pub fn tick(
        &mut self,
        ui: &mut Ui,
        profile: &Profile,
        connection: &Connection,
        draft: &Settings,
        pat: &str,
        diagnostics: bool,
    ) {
        let waiting = self.pending.is_some();
        self.receive();
        if waiting && self.pending.is_none() {
            // Selectors and the Apply button were drawn before the reply became available.
            ui.ctx().request_repaint();
        }
        if self.pending.is_none()
            && let Some((due, _)) = &self.next
        {
            if *due > Instant::now() {
                ui.ctx()
                    .request_repaint_after(due.saturating_duration_since(Instant::now()));
            } else if let Some((_, request)) = self.next.take() {
                self.message = match request {
                    Request::Projects => "讀取專案…",
                    Request::Test => "測試中 · 讀取迭代…",
                }
                .into();
                let (tx, response) = mpsc::sync_channel(1);
                let cancelled = Arc::new(AtomicBool::new(false));
                let flag = cancelled.clone();
                let secret = Zeroizing::new(pat.to_owned());
                let profile = profile.clone();
                let connection = connection.clone();
                let draft = draft.clone();
                let ctx = ui.ctx().clone();
                let viewport = ctx.viewport_id();
                let started = std::thread::Builder::new()
                    .name("azure-directory".into())
                    .spawn(move || {
                        let stop = || flag.load(Ordering::Acquire);
                        if !stop() {
                            let result = match request {
                                Request::Projects => profile
                                    .directory(&draft, &secret, None, diagnostics, stop)
                                    .map(Reply::Projects),
                                Request::Test => connection
                                    .test_azure(&draft, &secret, diagnostics)
                                    .map(Reply::Test),
                            };
                            let _ = tx.send(result);
                        }
                        drop(tx);
                        ctx.request_repaint_of(viewport);
                    });
                if started.is_ok() {
                    self.pending = Some(Pending {
                        response,
                        cancelled,
                    });
                } else {
                    self.error = true;
                    self.message = "無法啟動連線查詢。".into();
                }
            }
        }
        if !self.message.is_empty() {
            ui.colored_label(
                if self.error {
                    crate::views::RED
                } else {
                    crate::views::TEAL
                },
                &self.message,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: u128, name: &str) -> DirectoryEntry {
        DirectoryEntry {
            id: uuid::Uuid::from_u128(id),
            name: name.into(),
        }
    }

    #[test]
    fn choosing_a_project_cancels_stale_probes_without_loading_teams() {
        let mut picker = Directory::default();
        let mut draft = Settings {
            team: "legacy".into(),
            ..Default::default()
        };
        let a = row(1, "A");
        let b = row(2, "B");
        picker.accept(Ok(Reply::Projects(vec![a.clone(), b.clone()])));
        assert!(draft.project.is_empty());
        picker.choose(&mut draft, a);
        assert!(!picker.busy() && draft.team.is_empty());
        let (tx, response) = mpsc::channel();
        picker.pending = Some(Pending {
            response,
            cancelled: Arc::new(AtomicBool::new(false)),
        });
        picker.choose(&mut draft, b);
        assert!(tx.send(Ok(Reply::Test(19))).is_ok());
        picker.receive();
        assert_eq!(draft.project, "B");
        assert!(picker.message.is_empty() && !picker.busy());
        picker.projects(&mut draft, true);
        assert!(picker.projects.is_empty() && draft.project.is_empty());
    }
}
