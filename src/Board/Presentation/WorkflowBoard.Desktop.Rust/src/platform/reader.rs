//! The platform adapter can call us during or after window teardown.
//! Only the owning window holds a strong reference to its event queue.
use eframe::egui::{self, ViewportId, accesskit};
use std::sync::{Arc, Mutex, Weak};

#[derive(Default)]
struct Requests {
    initialize: bool,
    actions: Vec<egui::Event>,
}

pub(super) struct Inbox {
    pub(super) ctx: egui::Context,
    pub(super) id: ViewportId,
    requests: Mutex<Requests>,
}

impl Inbox {
    pub(super) fn new(ctx: &egui::Context, id: ViewportId) -> Arc<Self> {
        Arc::new(Self {
            ctx: ctx.clone(),
            id,
            requests: Mutex::default(),
        })
    }

    pub(super) fn callback(self: &Arc<Self>) -> Callback {
        Callback(Arc::downgrade(self))
    }

    /// Return whether a new reading session has started. Release the
    /// queue lock before calling the adapter, which may in turn call us.
    pub(super) fn receive(&self, input: &mut egui::RawInput) -> bool {
        if input.viewport_id != self.id {
            return false;
        }
        let mut requests = self.requests.lock().unwrap();
        input.events.append(&mut requests.actions);
        std::mem::take(&mut requests.initialize)
    }
}

#[derive(Clone)]
pub(super) struct Callback(Weak<Inbox>);

impl accesskit::ActivationHandler for Callback {
    fn request_initial_tree(&mut self) -> Option<accesskit::TreeUpdate> {
        if let Some(inbox) = self.0.upgrade() {
            inbox.requests.lock().unwrap().initialize = true;
            // AT-SPI activates the entire application. UIA and AppKit
            // request each window independently, including secondary ones.
            if !cfg!(target_os = "linux") || inbox.id == ViewportId::ROOT {
                inbox.ctx.enable_accesskit();
            }
            inbox.ctx.request_repaint_of(ViewportId::ROOT);
        }
        None
    }
}

impl accesskit::ActionHandler for Callback {
    fn do_action(&mut self, request: accesskit::ActionRequest) {
        if let Some(inbox) = self.0.upgrade() {
            inbox
                .requests
                .lock()
                .unwrap()
                .actions
                .push(egui::Event::AccessKitActionRequest(request));
            inbox.ctx.request_repaint_of(ViewportId::ROOT);
        }
    }
}

#[cfg(target_os = "linux")]
impl accesskit::DeactivationHandler for Callback {
    fn deactivate_accessibility(&mut self) {
        if let Some(inbox) = self.0.upgrade() {
            *inbox.requests.lock().unwrap() = Requests::default();
            if inbox.id == ViewportId::ROOT {
                inbox.ctx.disable_accesskit();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use accesskit::{Action, ActionHandler, ActionRequest, ActivationHandler};

    #[test]
    fn another_window_and_a_reopened_slot_cannot_consume_an_earlier_action() {
        let ctx = egui::Context::default();
        let id = ViewportId::from_hash_of(1);
        let first = Inbox::new(&ctx, id);
        let mut callback = first.callback();
        let mut input = egui::RawInput::default();
        let click = || ActionRequest {
            action: Action::Click,
            target: 5.into(),
            data: None,
        };
        assert!(callback.request_initial_tree().is_none());
        callback.do_action(click());
        assert!(!first.receive(&mut input));
        assert!(input.events.is_empty());
        input.viewport_id = id;
        assert!(first.receive(&mut input));
        assert_eq!(input.events, [egui::Event::AccessKitActionRequest(click())]);
        input.events.clear();
        assert!(!first.receive(&mut input));
        assert!(input.events.is_empty());
        callback.do_action(click());
        drop(first);
        let replacement = Inbox::new(&ctx, id);
        callback.do_action(click());
        assert!(!replacement.receive(&mut input));
        assert!(input.events.is_empty());
    }
}
