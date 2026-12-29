//! Exercise the real eframe app in a new process. The AccessKit driver and the
//! ready/report protocol are confined to this measurement executable.
use board_desktop::{
    platform::{self, Desktop},
    workspace::Workspace,
};
use desktop_performance::fixture::{self, name, title};
use desktop_performance::{Result, TIMEOUT, TOTAL, WARMUP, footprint, latency, ms};
use eframe::egui::{
    self, Event, FullOutput, Plugin, RawInput, ViewportCommand,
    accesskit::{Action, ActionRequest, Node, NodeId, Role},
};
use serde_json::{Value, json};
use std::{
    env,
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

const READY: &str = "board-desktop-ready";
const LIMIT: Duration = Duration::from_secs(120);

mod drag;

pub(super) fn launch(root: &Path, mode: crate::Mode) -> Result<Value> {
    fixture::seed(&Workspace::open(root)?, mode.size());
    let mut command = Command::new(env::current_exe()?);
    command
        .arg(format!("--{}-worker", mode.name()))
        .arg(root)
        .stdout(Stdio::piped());
    let began = Instant::now();
    let mut child = command.spawn()?;
    let output = child.stdout.take().ok_or("missing window stream")?;
    let (send, receive) = mpsc::channel();
    let reader = thread::spawn(move || {
        for line in BufReader::new(output).lines() {
            if send.send((line, ms(began))).is_err() {
                break;
            }
        }
    });
    let result = (|| -> Result<Value> {
        let (first, startup_ms) = receive.recv_timeout(LIMIT)?;
        if first? != READY {
            return Err("window did not become ready".into());
        }
        let (report, _) = receive.recv_timeout(LIMIT.saturating_sub(began.elapsed()))?;
        let interaction: Value = serde_json::from_str(&report?)?;
        while child.try_wait()?.is_none() {
            if began.elapsed() >= LIMIT {
                return Err("window did not close".into());
            }
            thread::sleep(Duration::from_millis(10));
        }
        if !child.wait()?.success() {
            return Err("window process failed".into());
        }
        if mode == crate::Mode::Board {
            drag::check_reopened(&Workspace::open(root)?);
        }
        Ok(json!({"startupMs":startup_ms,"interaction":interaction}))
    })();
    if result.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    reader.join().map_err(|_| "window reader failed")?;
    result
}

struct Window {
    app: Desktop,
    done: Arc<AtomicBool>,
}
impl eframe::App for Window {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.app.update(ctx, frame);
        if self.done.load(Ordering::Acquire) {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        } else {
            ctx.request_repaint();
        }
    }
}

pub(super) fn run_child(root: &Path, mode: crate::Mode) -> Result<()> {
    if !root.is_absolute()
        || !root.is_dir()
        || root
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.strip_prefix("board-desktop-rust-"))
            .and_then(|id| id.parse::<uuid::Uuid>().ok())
            .is_none()
    {
        return Err("expected a benchmark directory".into());
    }
    let work = Workspace::open(root)?;
    let done = Arc::new(AtomicBool::new(false));
    let finished = done.clone();
    eframe::run_native(
        "Workflow Board",
        eframe::NativeOptions {
            viewport: platform::viewport(),
            ..Default::default()
        },
        Box::new(move |cc| {
            platform::style(&cc.egui_ctx);
            cc.egui_ctx.enable_accesskit();
            if mode == crate::Mode::Board {
                cc.egui_ctx.add_plugin(drag::Driver::new(finished.clone()));
            } else {
                cc.egui_ctx.add_plugin(Driver {
                    step: Step::Open,
                    started: Instant::now(),
                    queue: vec![],
                    selected: 1,
                    large: mode == crate::Mode::LargeWindow,
                    initial: Value::Null,
                    switches: vec![],
                    filters: vec![],
                    done: finished.clone(),
                });
            }
            Ok(platform::native(
                &cc.egui_ctx,
                Window {
                    app: Desktop::new(work),
                    done: finished,
                },
            ))
        }),
    )?;
    if !done.load(Ordering::Acquire) {
        return Err("window closed before completing all interactions".into());
    }
    Ok(())
}

fn label(node: &Node) -> &str {
    node.label().or(node.value()).unwrap_or_default()
}
fn action(target: NodeId, action: Action) -> Event {
    Event::AccessKitActionRequest(ActionRequest {
        action,
        target,
        data: None,
    })
}
#[derive(Debug, Clone, Copy)]
enum Step {
    Open,
    Switch(i32),
    Filter(i32),
}

struct Driver {
    step: Step,
    started: Instant,
    queue: Vec<Event>,
    selected: i32,
    large: bool,
    initial: Value,
    switches: Vec<f64>,
    filters: Vec<f64>,
    done: Arc<AtomicBool>,
}

struct Screen<'a>(&'a [(NodeId, Node)]);
impl Screen<'_> {
    fn button(&self, caption: &str) -> Option<NodeId> {
        self.0
            .iter()
            .find(|(_, n)| {
                n.role() == Role::Button
                    && !n.is_disabled()
                    && label(n).lines().next() == Some(caption)
            })
            .map(|(id, _)| *id)
    }
    fn filter(&self) -> Option<NodeId> {
        let (caption, _) = self
            .0
            .iter()
            .find(|(_, n)| n.role() == Role::Label && label(n) == "篩選待辦")?;
        self.0
            .iter()
            .find(|(_, n)| !n.is_disabled() && n.labelled_by().contains(caption))
            .map(|(id, _)| *id)
    }
    fn loaded(&self, product: i32, narrow: bool, large: bool) -> bool {
        let size = if large {
            fixture::LARGE
        } else {
            fixture::STANDARD
        };
        let products = format!("{} 個", size.products);
        let count = format!(
            "清單 {} / {} 張",
            if narrow { 1 } else { size.cards },
            size.cards
        );
        self.0.iter().any(|(_, n)| label(n) == products)
            && self.button("＋ 新增卡片").is_some()
            && self.filter().is_some()
            && self.button(&name(product)).is_some()
            && self.0.iter().any(|(_, n)| label(n) == count)
            && if large {
                // The full list is virtualized. Require the correct first rows and the actual last row on search.
                self.button(&title(product, 1)).is_some() != narrow
                    && self.button(&title(product, 2)).is_some() != narrow
                    && self.button(&title(product, size.cards)).is_some() == narrow
            } else {
                (1..=size.cards).all(|card| {
                    self.button(&title(product, card)).is_some() == (!narrow || card == 2)
                })
            }
    }
}

impl Plugin for Driver {
    fn debug_name(&self) -> &'static str {
        "desktop performance"
    }
    fn input_hook(&mut self, input: &mut RawInput) {
        input.events.append(&mut self.queue);
    }
    fn output_hook(&mut self, output: &mut FullOutput) {
        if self.done.load(Ordering::Acquire) || !self.queue.is_empty() {
            return;
        }
        let tree = output
            .platform_output
            .accesskit_update
            .as_ref()
            .expect("missing AccessKit frame");
        let screen = Screen(&tree.nodes);
        assert!(
            self.started.elapsed() < TIMEOUT,
            "no matching frame for {:?}, visible labels {:?}",
            self.step,
            tree.nodes
                .iter()
                .map(|(_, n)| (n.role(), label(n)))
                .filter(|(_, s)| !s.is_empty())
                .collect::<Vec<_>>()
        );
        let narrow = matches!(self.step,Step::Filter(i) if i%2==0);
        if !screen.loaded(self.selected, narrow, self.large) {
            return;
        }
        let elapsed = ms(self.started);
        match self.step {
            Step::Open => {
                println!("{READY}");
                std::io::stdout().flush().unwrap();
                self.initial = footprint();
                self.step = Step::Switch(0);
            }
            Step::Switch(i) => {
                if i >= WARMUP {
                    self.switches.push(elapsed);
                }
                self.step = if i + 1 == TOTAL {
                    Step::Filter(0)
                } else {
                    Step::Switch(i + 1)
                };
            }
            Step::Filter(i) => {
                if i >= WARMUP {
                    self.filters.push(elapsed);
                }
                if i + 1 == TOTAL {
                    println!(
                        "{}",
                        json!({"initial":self.initial,"after":footprint(),
                        "selectProduct":latency(&self.switches),"filterItems":latency(&self.filters)})
                    );
                    self.done.store(true, Ordering::Release);
                    return;
                }
                self.step = Step::Filter(i + 1);
            }
        }
        self.started = Instant::now();
        match self.step {
            Step::Switch(i) => {
                self.selected = if i % 2 == 0 { 2 } else { 1 };
                self.queue.push(action(
                    screen.button(&name(self.selected)).unwrap(),
                    Action::Click,
                ));
            }
            Step::Filter(i) if i % 2 == 0 => {
                self.queue
                    .push(action(screen.filter().unwrap(), Action::Focus));
                self.queue.push(Event::Text(title(
                    self.selected,
                    if self.large { fixture::LARGE.cards } else { 2 },
                )));
            }
            Step::Filter(_) => self
                .queue
                .push(action(screen.button("清除").unwrap(), Action::Click)),
            Step::Open => unreachable!(),
        }
    }
}
