//! UI Automation and AppKit use a native window subclass on the GUI
//! thread. eframe attaches the root, but does not expose the raw handle
//! of an immediate viewport. Bind the child before its first show.
use super::reader::{Callback, Inbox};
use eframe::egui::{self, ViewportClass, ViewportCommand, ViewportId, accesskit};
use std::sync::{Arc, Weak};

#[cfg(windows)]
#[path = "peer/windows.rs"]
mod system;
#[cfg(target_os = "macos")]
#[path = "peer/macos.rs"]
mod system;

pub(super) struct Reader {
    inbox: Arc<Inbox>,
    marker: Option<String>,
    adapter: Option<system::Adapter>,
}

impl Reader {
    pub(super) fn new(ctx: &egui::Context, id: ViewportId) -> Self {
        Self {
            inbox: Inbox::new(ctx, id),
            marker: Some(format!("Workflow Board · {}", uuid::Uuid::new_v4())),
            adapter: None,
        }
    }

    pub(super) fn attached(&self) -> bool {
        self.adapter.is_some()
    }

    pub(super) fn show<T>(
        &mut self,
        ctx: &egui::Context,
        mut render: impl FnMut(&egui::Context, ViewportClass) -> T,
    ) -> T {
        let mut builder = super::viewport();
        if let Some(marker) = &self.marker {
            // Keep the normal show-and-activate behavior for the first
            // visible frame. The hidden window is never focused.
            builder = builder.with_title(marker).with_visible(false);
        } else {
            // Leave the title chosen by the application unchanged.
            builder.title = None;
        }
        let pass = ctx.plugin_or_default::<Pass>();
        pass.lock().inbox = Arc::downgrade(&self.inbox);
        let result = ctx.show_viewport_immediate(self.inbox.id, builder, |ctx, class| {
            let first = self.marker.take();
            if let Some(marker) = &first
                && class == ViewportClass::Immediate
            {
                self.adapter = system::attach(marker, self.inbox.callback());
                ctx.send_viewport_cmd(ViewportCommand::Title("Workflow Board · 本機工作區".into()));
            }
            if class == ViewportClass::Immediate && self.adapter.is_none() {
                egui::TopBottomPanel::top("reader-warning").show(ctx, |ui| {
                    crate::views::announce(ui, "此視窗無法使用系統讀屏工具，請使用主視窗。", true);
                });
            }
            let result = render(ctx, class);
            if first.is_some() && class == ViewportClass::Immediate {
                ctx.send_viewport_cmd(ViewportCommand::Visible(true));
            }
            result
        });
        // Never hold the plugin lock when raising native events: those
        // events may synchronously request a new tree or a user action.
        let completed = std::mem::take(&mut *pass.lock());
        if let Some(adapter) = &mut self.adapter {
            if let Some(tree) = completed.tree
                && let Some(events) = adapter.update_if_active(|| tree)
            {
                events.raise();
            }
            #[cfg(target_os = "macos")]
            if let Some(events) = adapter.update_view_focus_state(completed.focused) {
                events.raise();
            }
        }
        result
    }
}

// Only a single immediate child is painted at any one time. Capture
// its output synchronously. Never consume a parent or sibling's tree.
#[derive(Default)]
struct Pass {
    inbox: Weak<Inbox>,
    current: bool,
    tree: Option<accesskit::TreeUpdate>,
    #[cfg(target_os = "macos")]
    focused: bool,
}

impl egui::Plugin for Pass {
    fn debug_name(&self) -> &'static str {
        "Native secondary window"
    }

    fn input_hook(&mut self, input: &mut egui::RawInput) {
        if let Some(inbox) = self.inbox.upgrade() {
            inbox.receive(input);
        }
    }

    fn on_end_pass(&mut self, ctx: &egui::Context) {
        self.current = self
            .inbox
            .upgrade()
            .is_some_and(|inbox| inbox.id == ctx.viewport_id());
        #[cfg(target_os = "macos")]
        if self.current {
            self.focused = ctx.input(|i| i.viewport().focused.unwrap_or(i.focused));
        }
    }

    fn output_hook(&mut self, output: &mut egui::FullOutput) {
        if self.current {
            self.tree = output.platform_output.accesskit_update.take();
        }
    }
}
