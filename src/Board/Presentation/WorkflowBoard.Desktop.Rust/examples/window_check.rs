mod support;
use board_desktop::{
    platform, views,
    windows::{Task, Window, Worker},
    workspace::Workspace,
};
use eframe::egui::{self, ViewportCommand, ViewportId};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

struct Check {
    system: support::WindowSystem,
    worker: Worker,
    left: Window,
    right: Window,
    start: Instant,
    observed: Arc<AtomicBool>,
}
impl eframe::App for Check {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        views::show(ctx, &mut self.left, &self.worker);
        let native = ctx.show_viewport_immediate(
            ViewportId::from_hash_of("peer"),
            platform::viewport(),
            |ctx, class| {
                views::show(ctx, &mut self.right, &self.worker);
                class == egui::ViewportClass::Immediate && self.system.is_native_peer(ctx)
            },
        );
        if native && self.left.loaded && self.right.loaded {
            if !self.observed.swap(true, Ordering::SeqCst) {
                println!(
                    "PASS two native viewports with workspace loaded after {:?}",
                    self.start.elapsed()
                );
            }
            ctx.send_viewport_cmd(ViewportCommand::Close);
        } else if self.start.elapsed() > Duration::from_secs(20) {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        ctx.request_repaint();
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let start = Instant::now();
    let dir = tempfile::tempdir()?;
    let worker = Worker::start(Workspace::open(dir.path())?);
    let mut left = Window::default();
    let mut right = Window::default();
    left.send(&worker, Task::Refresh);
    right.send(&worker, Task::Refresh);
    let observed = Arc::new(AtomicBool::new(false));
    let complete = observed.clone();
    eframe::run_native(
        "Workflow Board window check",
        eframe::NativeOptions {
            viewport: platform::viewport(),
            ..Default::default()
        },
        Box::new(move |cc| {
            platform::style(&cc.egui_ctx);
            Ok(Box::new(Check {
                system: support::WindowSystem::detect(cc),
                worker,
                left,
                right,
                start,
                observed: complete,
            }))
        }),
    )?;
    assert!(
        observed.load(Ordering::SeqCst),
        "two native viewports did not load"
    );
    Ok(())
}
