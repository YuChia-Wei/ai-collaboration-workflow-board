//! DT-06 diagnostic. Compare the same native open/close sequence with and
//! without loading the workspace, keeping the renderer and fonts unchanged.
//! --early-worker reproduces the original diagnostic’s earlier thread start.
use crate::support;
use board_desktop::{
    platform, views,
    windows::{Task, Window, Worker},
    workspace::Workspace,
};
use eframe::egui::{self, ViewportClass, ViewportCommand, ViewportId};
use std::{
    path::Path,
    sync::{
        Arc, Weak,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

struct Life {
    system: support::WindowSystem,
    worker: Option<Worker>,
    main: Window,
    peer: Option<(platform::Secondary, Window)>,
    count: Arc<AtomicUsize>,
    cycles: usize,
    checkpoint: fn(&str, usize),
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
                (self.checkpoint)("cycle", seen + 1);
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
            let worker = self.worker.as_ref();
            let (slot, peer) = self.peer.get_or_insert_with(|| {
                let slot = platform::Secondary::open(ctx, []);
                let mut child = Window::default();
                if let Some(worker) = worker {
                    child.send(worker, Task::Refresh);
                }
                (slot, child)
            });
            let id = slot.id();
            let ready = slot.show(ctx, |ctx, class| {
                assert!(class == ViewportClass::Immediate);
                let loaded = render(ctx, peer, worker);
                loaded && self.system.is_native_peer(ctx)
            });
            #[cfg(any(windows, target_os = "macos"))]
            assert!(
                slot.reader_attached(),
                "secondary window missing system reader"
            );
            if ready {
                self.peer.take();
                self.closed = Some(id);
                self.last_change = Instant::now();
            }
        }
    }
}

// These probes only hold weak references. A live context after returning
// from run_native would keep the marker or the GL interface reachable.
struct Marker {
    _alive: Arc<()>,
}

impl egui::Plugin for Marker {
    fn debug_name(&self) -> &'static str {
        "context lifetime"
    }
}

#[derive(Default)]
struct Contexts {
    ui: Vec<Weak<()>>,
    gl: Vec<Weak<eframe::glow::Context>>,
}

impl Contexts {
    fn observe(&mut self, cc: &eframe::CreationContext<'_>) {
        let token = Arc::new(());
        self.ui.push(Arc::downgrade(&token));
        cc.egui_ctx.add_plugin(Marker { _alive: token });
        self.gl.push(Arc::downgrade(cc.gl.as_ref().expect("glow")));
    }

    fn report(&mut self, number: usize) {
        self.ui.retain(|ctx| ctx.strong_count() != 0);
        self.gl.retain(|ctx| ctx.strong_count() != 0);
        print!("session={number} ui={} gl={}", self.ui.len(), self.gl.len());
        #[cfg(target_os = "linux")]
        {
            let status = std::fs::read_to_string("/proc/self/status").unwrap();
            let read = |key: &str| {
                status
                    .lines()
                    .find_map(|s| s.strip_prefix(key))
                    .and_then(|s| s.split_ascii_whitespace().next())
                    .expect("process counter")
            };
            print!(
                " fds={} rss_kib={} threads={}",
                std::fs::read_dir("/proc/self/fd").unwrap().count(),
                read("VmRSS:"),
                read("Threads:")
            );
        }
        println!();
    }
}

fn session(
    mode: &str,
    cycles: usize,
    dir: &Path,
    contexts: &mut Contexts,
    checkpoint: fn(&str, usize),
) -> Result<(), Box<dyn std::error::Error>> {
    let (workspace, early_worker) = match mode {
        "--control" => (None, None),
        "--workspace" => (Some(Workspace::open(dir)?), None),
        "--early-worker" => (None, Some(Worker::start(Workspace::open(dir)?))),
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
            contexts.observe(cc);
            platform::style(&cc.egui_ctx);
            // Match the entry point. Open the database before creating a window,
            // but only start the worker after the graphics backend is ready.
            let worker = early_worker.or_else(|| workspace.map(Worker::start));
            let mut main = Window::default();
            if let Some(worker) = &worker {
                main.send(worker, Task::Refresh);
            }
            Ok(platform::native(
                &cc.egui_ctx,
                Life {
                    system: support::WindowSystem::detect(cc),
                    worker,
                    main,
                    peer: None,
                    count,
                    cycles,
                    checkpoint,
                    last_change: Instant::now(),
                    closed: None,
                },
            ))
        }),
    )?;
    assert_eq!(completed.load(Ordering::SeqCst), cycles);
    assert_eq!(Arc::strong_count(&completed), 1, "application still alive");
    if mode != "--control" {
        let reopened = Workspace::open(dir)?;
        assert!(reopened.pending()?.is_empty());
        assert!(reopened.products()?.is_empty());
    } else {
        assert_eq!(std::fs::read_dir(dir)?.count(), 0);
    }
    println!("finished {mode} cycles={cycles}");
    Ok(())
}

pub fn run(checkpoint: fn(&str, usize)) -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1).collect::<Vec<_>>();
    // Only the diagnostic supports a pause between main event loops. It
    // allows the external reader to check the bus before the process exits.
    let inspect = args.last().is_some_and(|arg| arg == "--inspect");
    if inspect {
        args.pop();
    }
    let (mode, n, sessions) = match args.as_slice() {
        [mode, n] => (mode, n, 1),
        [mode, n, flag, count] if flag == "--sessions" => (mode, n, count.parse::<usize>()?),
        _ => return Err("expected --control, --workspace or --early-worker, cycle count and optional --sessions N and --inspect".into()),
    };
    let cycles = n.parse::<usize>()?;
    if cycles == 0 || sessions == 0 {
        return Err("expected positive cycle and session counts".into());
    }
    let dir = tempfile::tempdir()?;
    let mut contexts = Contexts::default();
    for number in 1..=sessions {
        session(mode, cycles, dir.path(), &mut contexts, checkpoint)?;
        contexts.report(number);
        checkpoint("session", number);
        if inspect {
            use std::io::Write;
            std::io::stdout().flush()?;
            let mut reply = String::new();
            std::io::stdin().read_line(&mut reply)?;
            if reply.trim() != number.to_string() {
                return Err("No matching inspection acknowledgement".into());
            }
        }
    }
    assert!(contexts.ui.is_empty(), "egui context still alive");
    assert!(contexts.gl.is_empty(), "OpenGL interface still alive");
    Ok(())
}
