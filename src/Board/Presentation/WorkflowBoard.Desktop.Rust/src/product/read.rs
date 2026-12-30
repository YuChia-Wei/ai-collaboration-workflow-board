use super::*;
use crate::workspace::Workspace;

/// A one-shot receiver belongs to just one selection. Dropping it also invalidates
/// late reads from a previously selected product, record or document.
pub(super) struct Read<K, T> {
    target: Option<K>,
    pending: Option<Receiver<Result<T>>>,
    value: Option<std::result::Result<T, String>>,
}
impl<K, T> Default for Read<K, T> {
    fn default() -> Self {
        Self {
            target: None,
            pending: None,
            value: None,
        }
    }
}
impl<K: PartialEq, T: Send + 'static> Read<K, T> {
    pub fn get(
        &mut self,
        ui: &mut Ui,
        worker: &Worker,
        key: K,
        read: impl FnOnce(&Workspace) -> Result<T> + Send + 'static,
    ) -> Option<&T> {
        if self.target.as_ref() != Some(&key) {
            self.target = Some(key);
            self.pending = Some(worker.schedule(read));
            self.value = None;
        }
        if let Some(rx) = &self.pending {
            let result = match rx.try_recv() {
                Ok(r) => r.map_err(|e| detail(&e.to_string())),
                Err(TryRecvError::Disconnected) => Err("工作區已關閉，請重新開啟。".into()),
                Err(TryRecvError::Empty) => {
                    ui.spinner();
                    ui.ctx().request_repaint_after(Duration::from_millis(16));
                    return None;
                }
            };
            self.pending = None;
            self.value = Some(result)
        }
        match self.value.as_ref()? {
            Ok(data) => Some(data),
            Err(msg) => {
                ui.colored_label(RED, msg);
                tag(ui, "可以按 F5 重新讀取最新資料。");
                None
            }
        }
    }
}
