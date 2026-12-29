use super::*;
use crate::workspace::{Error, Workspace, files::save_new};
use base64::{Engine, engine::general_purpose::STANDARD};

#[derive(Clone)]
pub(super) enum Document {
    Copy {
        product: Uuid,
        identity: Identity,
        path: String,
    },
    Fixed {
        root: PathBuf,
        dataset: String,
        repo: String,
        workflow: String,
        document: String,
        revision: i32,
        hash: String,
    },
}

struct Preview {
    length: usize,
    digest: String,
    text: Option<String>,
    truncated: bool,
}

impl Document {
    fn load(&self, ws: &Workspace) -> Result<Vec<u8>> {
        match self {
            Self::Copy {
                product,
                identity,
                path,
            } => ws.version_file(*product, identity, path),
            Self::Fixed {
                root,
                dataset,
                repo,
                workflow,
                document,
                revision,
                hash,
            } => {
                let verified = fixed_catalog(Some(root.clone()))
                    .document(dataset, repo, workflow, document, *revision, hash)?;
                let raw = STANDARD
                    .decode(text(&verified["content_base64"]))
                    .map_err(|_| Error::Mismatch)?;
                if board_wire::digest(&raw) != text(&verified["hash"]) {
                    return Err(Error::Mismatch);
                }
                Ok(raw)
            }
        }
    }
    fn preview(&self, ws: &Workspace) -> Result<Preview> {
        let raw = self.load(ws)?;
        let digest = board_wire::digest(&raw);
        let mut truncated = false;
        let text = std::str::from_utf8(&raw).ok().map(|s| {
            let end = s.floor_char_boundary(8192.min(s.len()));
            truncated = end < s.len();
            s[..end].to_owned()
        });
        Ok(Preview {
            length: raw.len(),
            digest,
            text,
            truncated,
        })
    }
}

pub(super) struct Reader {
    document: Document,
    data: Read<(), Preview>,
    save: Chooser,
    pending: Option<Receiver<Result<PathBuf>>>,
    notice: Option<(bool, String)>,
}
impl Reader {
    pub fn new(document: Document) -> Self {
        Self {
            document,
            data: Read::default(),
            save: Chooser::default(),
            pending: None,
            notice: None,
        }
    }
    pub fn refresh(&mut self) {
        self.data = Read::default();
    }
    pub fn show(&mut self, ctx: &egui::Context, worker: &Worker) -> bool {
        let mut closed = false;
        egui::Modal::new("source-file".into()).show(ctx, |ui| {
            ui.set_width(590f32.min(ctx.content_rect().width() - 48.));
            ui.horizontal_wrapped(|ui| {
                ui.heading("唯讀原檔");
                if ui
                    .add_enabled(self.pending.is_none(), Button::new("關閉原檔"))
                    .clicked()
                {
                    closed = true;
                }
            });
            ScrollArea::vertical()
                .max_height((ctx.content_rect().height() - 140.).max(100.))
                .show(ui, |ui| {
                    match &self.document {
                        Document::Copy { identity, path, .. } => {
                            ui.label(format!(
                                "{} · {} · {}\n{path}",
                                identity.source, identity.workflow, identity.version
                            ));
                        }
                        Document::Fixed {
                            dataset,
                            repo,
                            workflow,
                            document,
                            revision,
                            ..
                        } => {
                            ui.label(format!(
                                "{repo} · {workflow} · {document} · 修訂 {revision}"
                            ));
                            ui.monospace(dataset);
                        }
                    }
                    if let Some(reply) = &self.pending {
                        self.notice = Some(match reply.try_recv() {
                            Ok(Ok(path)) => (true, format!("已另存原檔 · {}", path.display())),
                            Ok(Err(e)) => (false, detail(&e.to_string())),
                            Err(TryRecvError::Empty) => {
                                ui.spinner();
                                ctx.request_repaint_after(Duration::from_millis(16));
                                return;
                            }
                            Err(TryRecvError::Disconnected) => (false, "工作區已關閉。".into()),
                        });
                        self.pending = None;
                    }
                    let doc = self.document.clone();
                    let Some(data) = self.data.get(ui, worker, (), move |ws| doc.preview(ws))
                    else {
                        return;
                    };
                    ui.colored_label(TEAL, format!("已驗證原檔 · {} 位元組", data.length));
                    ui.monospace(&data.digest);
                    if let Some(contents) = &data.text {
                        if data.truncated {
                            tag(ui, "僅預覽開頭 8 KiB，另存會使用完整原始位元組。");
                        }
                        panel(ui).show(ui, |ui| {
                            ScrollArea::vertical()
                                .id_salt("raw")
                                .max_height(225.)
                                .show(ui, |ui| {
                                    ui.monospace(contents);
                                });
                        });
                    } else {
                        tag(ui, "二進位原檔不提供文字預覽。");
                    }
                    status(ui, &self.notice);
                    if let Some(path) =
                        self.save
                            .show(ui, "原檔另存位置", Mode::Save("original.bin"))
                        && ui.add(primary("核對並另存")).clicked()
                    {
                        let doc = self.document.clone();
                        let checked = data.digest.clone();
                        self.pending = Some(worker.schedule(move |ws| {
                            let raw = doc.load(ws)?;
                            if board_wire::digest(&raw) != checked {
                                return Err(Error::Mismatch);
                            }
                            save_new(&path, &raw)?;
                            Ok(path)
                        }));
                        ctx.request_repaint();
                    }
                });
        });
        closed
    }
}
