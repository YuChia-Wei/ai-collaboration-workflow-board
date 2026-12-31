//! eframe 0.33 only initializes its root adapter. Publish the complete
//! application to AT-SPI here instead, with one adapter per native window.
use super::reader::Inbox;
use accesskit_unix::Adapter;
use eframe::egui::{self, ViewportId, accesskit};
use std::sync::{Arc, Weak};

struct Host<A> {
    app: A,
    _root: Registration,
}

impl<A: eframe::App> eframe::App for Host<A> {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.app.update(ctx, frame);
    }
}

pub(super) fn host(ctx: &egui::Context, app: impl eframe::App + 'static) -> Box<dyn eframe::App> {
    Box::new(Host {
        app,
        _root: Registration::new(ctx, ViewportId::ROOT),
    })
}

pub(super) struct Registration(Arc<Inbox>);

impl Registration {
    pub(super) fn new(ctx: &egui::Context, id: ViewportId) -> Self {
        let inbox = Inbox::new(ctx, id);
        let callback = inbox.callback();
        let adapter = Adapter::new(callback.clone(), callback.clone(), callback);
        ctx.plugin_or_default::<Readers>()
            .lock()
            .windows
            .push(Window {
                id,
                inbox: Arc::downgrade(&inbox),
                adapter,
                pending: None,
                has_focus: false,
                root: None,
                positioned: false,
            });
        Self(inbox)
    }
}

impl Drop for Registration {
    fn drop(&mut self) {
        self.0
            .ctx
            .plugin::<Readers>()
            .lock()
            .windows
            .retain(|window| window.id != self.0.id);
    }
}

struct Window {
    id: ViewportId,
    inbox: Weak<Inbox>,
    adapter: Adapter,
    pending: Option<accesskit::TreeUpdate>,
    has_focus: bool,
    positioned: bool,
    root: Option<accesskit::NodeId>,
}

impl Window {
    fn publish(&mut self) -> bool {
        let Some(update) = self.pending.take() else {
            return false;
        };
        let mut accepted = false;
        self.adapter.update_if_active(|| {
            accepted = true;
            self.root = update.tree.as_ref().map(|tree| tree.root);
            update
        });
        if accepted {
            // Set focus after publishing the window. Otherwise AccessKit emits
            // only a focused-node event and omits Window.Activate, which
            // readers use to register their keyboard shortcuts.
            self.adapter.update_window_focus_state(self.has_focus);
            // An X11 window manager can move an immediate child without
            // scheduling another parent frame. Refresh its screen coordinates
            // even when the user reads without touching the keyboard.
            if self.id != ViewportId::ROOT
                && self.positioned
                && let Some(inbox) = self.inbox.upgrade()
            {
                inbox
                    .ctx
                    .request_repaint_after_for(std::time::Duration::from_secs(1), ViewportId::ROOT);
            }
        }
        accepted
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // Dropping just the adapter leaves defunct objects on the bus.
        // A focused root stays exposed even when marked as hidden.
        if let Some(root) = self.root {
            self.adapter.update_window_focus_state(false);
            self.adapter.update_if_active(|| {
                let mut window = accesskit::Node::new(accesskit::Role::Window);
                window.set_hidden();
                accesskit::TreeUpdate {
                    tree: Some(accesskit::Tree::new(root)),
                    nodes: vec![(root, window)],
                    focus: root,
                }
            });
        }
    }
}

#[derive(Default)]
struct Readers {
    windows: Vec<Window>,
    finished: ViewportId,
}

impl Readers {
    fn find(&mut self, id: ViewportId) -> Option<&mut Window> {
        self.windows.iter_mut().find(|window| window.id == id)
    }
}

impl egui::Plugin for Readers {
    fn debug_name(&self) -> &'static str {
        "AT-SPI native windows"
    }

    fn input_hook(&mut self, input: &mut egui::RawInput) {
        if let Some(window) = self.find(input.viewport_id)
            && let Some(inbox) = window.inbox.upgrade()
            && inbox.receive(input)
        {
            // Unix preserves the last window focus during disconnect.
            // Reset it before creating the replacement tree, outside
            // the lock needed by the reader thread during activation.
            window.adapter.update_window_focus_state(false);
        }
    }

    fn on_end_pass(&mut self, ctx: &egui::Context) {
        // Capture the ID before egui restores the parent viewport.
        self.finished = ctx.viewport_id();
        if let Some(Window {
            adapter,
            has_focus,
            positioned,
            ..
        }) = self.find(self.finished)
        {
            let (focused, outer, inner) = ctx.input(|i| {
                let info = i.viewport();
                (
                    info.focused.unwrap_or(i.focused),
                    info.outer_rect,
                    info.inner_rect,
                )
            });
            // Wayland doesn't expose the global position of a window.
            *positioned = outer.is_some() && inner.is_some();
            if let (Some(outer), Some(inner)) = (outer, inner) {
                let scale = ctx.pixels_per_point();
                let pixels = |r: egui::Rect| {
                    accesskit::Rect::new(
                        (r.min.x * scale).into(),
                        (r.min.y * scale).into(),
                        (r.max.x * scale).into(),
                        (r.max.y * scale).into(),
                    )
                };
                adapter.set_root_window_bounds(pixels(outer), pixels(inner));
            }
            *has_focus = focused;
        }
    }

    fn output_hook(&mut self, output: &mut egui::FullOutput) {
        if let Some(window) = self.find(self.finished) {
            window.pending = output.platform_output.accesskit_update.take();
        }
        // Immediate children finish before the root. AccessKit searches
        // registered windows by increasing adapter ID, so publish them in
        // creation order, waiting if the bus hasn't activated a window yet.
        if self.finished == ViewportId::ROOT {
            for window in &mut self.windows {
                if !window.publish() {
                    break;
                }
            }
        }
    }
}
