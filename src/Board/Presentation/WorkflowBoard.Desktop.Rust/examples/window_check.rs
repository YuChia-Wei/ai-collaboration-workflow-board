mod support;
use board_desktop::{
    platform, views,
    windows::{Task, Window, Worker},
    workspace::Workspace,
};
use eframe::egui::{self, ViewportCommand};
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
    secondary: Option<platform::Secondary>,
    start: Instant,
    observed: Arc<AtomicBool>,
}
impl eframe::App for Check {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        views::show(ctx, &mut self.left, &self.worker);
        let peer = self
            .secondary
            .get_or_insert_with(|| platform::Secondary::open(ctx, []));
        let native = peer.show(ctx, |ctx, class| {
            views::show(ctx, &mut self.right, &self.worker);
            class == egui::ViewportClass::Immediate && self.system.is_native_peer(ctx)
        });
        #[cfg(any(windows, target_os = "macos"))]
        assert!(
            peer.reader_attached(),
            "secondary window missing system reader"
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
            Ok(platform::native(
                &cc.egui_ctx,
                Check {
                    system: support::WindowSystem::detect(cc),
                    worker,
                    left,
                    right,
                    secondary: None,
                    start,
                    observed: complete,
                },
            ))
        }),
    )?;
    assert!(
        observed.load(Ordering::SeqCst),
        "two native viewports did not load"
    );
    Ok(())
}
