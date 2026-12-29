//! DT-06 diagnostic. Compare the same native open/close sequence with and
//! without loading the workspace, keeping the renderer and fonts unchanged.
//! --early-worker reproduces the original diagnostic’s earlier thread start.
mod support;
use board_desktop::{
    platform, views,
    windows::{Task, Window, Worker},
    workspace::Workspace,
};
use eframe::egui::{self, ViewportClass, ViewportCommand, ViewportId};
use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

struct Life {
    system: support::WindowSystem,
    worker: Option<Worker>,
    main: Window,
    peer: Option<Window>,
    count: Arc<AtomicUsize>,
    cycles: usize,
    last_change: Instant,
    closed: Option<ViewportId>,
}

fn render(ctx: &egui::Context, state: &mut Window, worker: Option<&Worker>) -> bool {
    if let Some(worker) = worker {
        views::show(ctx, state, worker);
        assert!(state.error.is_none(), "{:?}", state.error);
        state.loaded && !state.busy()
    } else {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.label("對照視窗");
        });
        true
    }
}

impl eframe::App for Life {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        assert!(
            self.last_change.elapsed() < Duration::from_secs(180),
            "native window transition timed out"
        );
        ctx.request_repaint();
        if !render(ctx, &mut self.main, self.worker.as_ref()) {
            return;
        }
        let seen = self.count.load(Ordering::SeqCst);
        if let Some(id) = self.closed {
            // Skip the child until the OS window has disappeared from winit input.
            if !ctx.input(|i| i.raw.viewports.contains_key(&id)) {
                self.closed = None;
                self.last_change = Instant::now();
                self.count.fetch_add(1, Ordering::SeqCst);
                #[cfg(target_os = "linux")]
                println!(
                    "cycle={} fds={}",
                    seen + 1,
                    std::fs::read_dir("/proc/self/fd").unwrap().count()
                );
            }
        } else if seen == self.cycles {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        } else {
            let id = ViewportId::from_hash_of(("probe", seen));
            let worker = self.worker.as_ref();
            let peer = self.peer.get_or_insert_with(|| {
                let mut child = Window::default();
                if let Some(worker) = worker {
                    child.send(worker, Task::Refresh);
                }
                child
            });
            let ready = ctx.show_viewport_immediate(id, platform::viewport(), |ctx, class| {
                assert!(class == ViewportClass::Immediate);
                let loaded = render(ctx, peer, worker);
                loaded && self.system.is_native_peer(ctx)
            });
            if ready {
                self.peer.take();
                self.closed = Some(id);
                self.last_change = Instant::now();
            }
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let [mode, n] = args.as_slice() else {
        return Err(
            "expected --control, --workspace or --early-worker and a positive cycle count".into(),
        );
    };
    let cycles = n.parse::<usize>()?;
    if cycles == 0 {
        return Err("expected a positive cycle count".into());
    }
    let dir = tempfile::tempdir()?;
    let (workspace, early_worker) = match mode.as_str() {
        "--control" => (None, None),
        "--workspace" => (Some(Workspace::open(dir.path())?), None),
        "--early-worker" => (None, Some(Worker::start(Workspace::open(dir.path())?))),
        _ => return Err("expected --control, --workspace or --early-worker".into()),
    };
    let completed = Arc::new(AtomicUsize::new(0));
    let count = completed.clone();
    eframe::run_native(
        "Window lifetime",
        eframe::NativeOptions {
            viewport: platform::viewport(),
            ..Default::default()
        },
        Box::new(move |cc| {
            platform::style(&cc.egui_ctx);
            // Match the entry point. Open the database before creating a window,
            // but only start the worker after the graphics backend is ready.
            let worker = early_worker.or_else(|| workspace.map(Worker::start));
            let mut main = Window::default();
            if let Some(worker) = &worker {
                main.send(worker, Task::Refresh);
            }
            Ok(Box::new(Life {
                system: support::WindowSystem::detect(cc),
                worker,
                main,
                peer: None,
                count,
                cycles,
                last_change: Instant::now(),
                closed: None,
            }))
        }),
    )?;
    assert_eq!(completed.load(Ordering::SeqCst), cycles);
    if mode != "--control" {
        let reopened = Workspace::open(dir.path())?;
        assert!(reopened.pending()?.is_empty());
        assert!(reopened.products()?.is_empty());
    } else {
        assert_eq!(std::fs::read_dir(dir.path())?.count(), 0);
    }
    println!("finished {mode} cycles={cycles}");
    Ok(())
}
