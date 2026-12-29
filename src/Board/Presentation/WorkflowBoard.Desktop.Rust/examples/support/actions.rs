//! Supply one real eframe update per requested test frame. Never wait on the UI thread.
use crate::usage::Controls;
use board_desktop::{
    platform::{self, Desktop},
    workspace::Workspace,
};
use eframe::egui::{
    self, Event, FullOutput, Plugin, RawInput, ViewportCommand,
    accesskit::{Node, NodeId, TreeUpdate},
};
use raw_window_handle::HasWindowHandle;
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender, TryRecvError},
    },
    thread,
    time::{Duration, Instant},
};

pub struct Window {
    requests: Sender<Vec<Event>>,
    replies: Receiver<TreeUpdate>,
    current: Option<TreeUpdate>,
}

impl Controls for Window {
    fn frame(&mut self, events: Vec<Event>) {
        self.requests
            .send(events)
            .expect("window closed before input");
        self.current = Some(
            self.replies
                .recv_timeout(Duration::from_secs(20))
                .expect("no native frame"),
        );
    }
    fn nodes(&self) -> &[(NodeId, Node)] {
        &self.current.as_ref().unwrap().nodes
    }
    fn focus(&self) -> Option<NodeId> {
        self.current.as_ref().map(|tree| tree.focus)
    }
    fn timeout(&self) -> Duration {
        Duration::from_secs(12)
    }
}

struct Actions {
    requests: Mutex<Receiver<Vec<Event>>>,
    replies: Sender<TreeUpdate>,
    pending: bool,
    finished: Arc<AtomicBool>,
}
impl Plugin for Actions {
    fn debug_name(&self) -> &'static str {
        "DT-11 controls"
    }
    fn input_hook(&mut self, input: &mut RawInput) {
        match self.requests.get_mut().unwrap().try_recv() {
            Ok(events) => {
                self.pending = true;
                input.events.extend(events);
            }
            Err(TryRecvError::Disconnected) => self.finished.store(true, Ordering::Release),
            Err(TryRecvError::Empty) => {}
        }
    }
    fn output_hook(&mut self, output: &mut FullOutput) {
        if std::mem::take(&mut self.pending) {
            let tree = output
                .platform_output
                .accesskit_update
                .as_ref()
                .expect("native tree");
            self.replies.send(tree.clone()).expect("test driver closed");
        }
    }
}

struct App(Desktop, Arc<AtomicBool>, Option<Instant>);
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.0.update(ctx, frame);
        if let Some(start) = self.2 {
            assert!(
                start.elapsed() < Duration::from_secs(5),
                "native window did not close"
            );
        } else if self.1.load(Ordering::Acquire) {
            self.2 = Some(Instant::now());
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        ctx.request_repaint();
    }
}

pub fn run(
    workspace: Workspace,
    script: impl FnOnce(&mut Window) + Send + 'static,
) -> eframe::Result {
    let (requests, input) = mpsc::channel();
    let (output, replies) = mpsc::channel();
    let finished = Arc::new(AtomicBool::new(false));
    let complete = finished.clone();
    let driver = thread::spawn(move || {
        script(&mut Window {
            requests,
            replies,
            current: None,
        })
    });
    eframe::run_native(
        "Workflow Board",
        eframe::NativeOptions {
            viewport: platform::viewport(),
            ..Default::default()
        },
        Box::new(move |cc| {
            cc.window_handle().expect("native window");
            platform::style(&cc.egui_ctx);
            cc.egui_ctx.enable_accesskit();
            cc.egui_ctx.add_plugin(Actions {
                requests: Mutex::new(input),
                replies: output,
                pending: false,
                finished: complete.clone(),
            });
            Ok(platform::native(
                &cc.egui_ctx,
                App(Desktop::new(workspace), complete, None),
            ))
        }),
    )?;
    driver.join().unwrap();
    assert!(
        finished.load(Ordering::Acquire),
        "native window closed early"
    );
    Ok(())
}
