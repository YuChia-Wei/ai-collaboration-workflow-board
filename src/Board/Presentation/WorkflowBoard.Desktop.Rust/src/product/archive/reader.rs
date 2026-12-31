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
    starts: Vec<usize>,
}

impl Preview {
    fn new(raw: Vec<u8>) -> Self {
        let length = raw.len();
        let digest = board_wire::digest(&raw);
        let text = String::from_utf8(raw).ok().filter(|s| !s.contains('\0'));
        let mut starts = vec![0];
        if let Some(body) = &text {
            // Render at most one small UTF-8 slice. Preserve line endings and the
            // exact byte sequence across pages, including very long single lines.
            let mut from = 0;
            while from + 8192 < body.len() {
                let end = body.floor_char_boundary(from + 8192);
                let latter = body.ceil_char_boundary(from + 4096);
                from = body[latter..end]
                    .rfind('\n')
                    .map_or(end, |n| latter + n + 1);
                starts.push(from);
            }
        }
        Self {
            length,
            digest,
            text,
            starts,
        }
    }

    fn section(&self, page: usize) -> Option<&str> {
        let start = self.starts.get(page)?;
        let end = self.starts.get(page + 1).copied().unwrap_or(self.length);
        self.text.as_deref()?.get(*start..end)
    }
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
        Ok(Preview::new(self.load(ws)?))
    }
}

pub(super) struct Reader {
    document: Document,
    data: Read<(), Preview>,
    page: usize,
    save: Chooser,
    pending: Option<Receiver<Result<PathBuf>>>,
    notice: Option<(bool, String)>,
}
impl Reader {
    pub fn new(document: Document) -> Self {
        Self {
            document,
            data: Read::default(),
            page: 0,
            save: Chooser::default(),
            pending: None,
            notice: None,
        }
    }
    pub fn refresh(&mut self) {
        self.data = Read::default();
    }
    pub fn can_close(&self) -> bool {
        self.pending.is_none()
    }
    pub fn show(&mut self, ctx: &egui::Context, worker: &Worker) -> bool {
        let mut closed = self.can_close()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        egui::Modal::new("source-file".into()).show(ctx, |ui| {
            ui.set_width(810f32.min(ctx.content_rect().width() - 48.));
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
                            ui.strong(path);
                            ui.collapsing("檔案來源", |ui| {
                                ui.label(format!(
                                    "{} · {} · {}",
                                    identity.source, identity.workflow, identity.version
                                ));
                            });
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
                    ui.collapsing("SHA-256", |ui| {
                        ui.monospace(&data.digest);
                    });
                    let count = data.starts.len();
                    self.page = self.page.min(count - 1);
                    if count > 1 {
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .add_enabled(self.page > 0, Button::new("上一段"))
                                .clicked()
                            {
                                self.page -= 1;
                            }
                            ui.label(format!("第 {} / {count} 段", self.page + 1));
                            if ui
                                .add_enabled(self.page + 1 < count, Button::new("下一段"))
                                .clicked()
                            {
                                self.page += 1;
                            }
                        });
                    }
                    if let Some(contents) = data.section(self.page) {
                        if contents.is_empty() {
                            tag(ui, "這份檔案沒有內容。");
                        }
                        panel(ui).show(ui, |ui| {
                            ScrollArea::vertical()
                                .id_salt(("raw", self.page))
                                .max_height((ctx.content_rect().height() * 0.42).clamp(140., 420.))
                                .show(ui, |ui| {
                                    ui.add(
                                        egui::Label::new(egui::RichText::new(contents).monospace())
                                            .wrap()
                                            .selectable(true),
                                    );
                                });
                        });
                    } else {
                        tag(ui, "二進位或非 UTF-8 原檔不提供文字預覽。");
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sections_reconstruct_multibyte_documents_even_without_a_newline() {
        for body in [
            "".into(),
            "文".repeat(8192),
            "😀\r\n".repeat(4000),
            "a".repeat(8192),
        ] {
            let preview = Preview::new(body.clone().into_bytes());
            let parts: Vec<_> = (0..preview.starts.len())
                .map(|i| preview.section(i).unwrap())
                .collect();
            assert!(parts.iter().all(|p| p.len() <= 8192));
            assert_eq!(parts.concat(), body);
            assert_eq!(preview.section(parts.len()), None);
        }
        for bytes in [vec![0xff], vec![0, 1]] {
            assert_eq!(Preview::new(bytes).section(0), None);
        }
    }
}
