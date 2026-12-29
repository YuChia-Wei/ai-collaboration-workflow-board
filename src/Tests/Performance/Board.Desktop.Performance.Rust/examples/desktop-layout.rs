//! Rust-only diagnostic. Measure egui layout, accessibility output and tessellation
//! without a window or GPU. The paired native measurement has a different scope.
use board_composition::product_registry::{Action as ProductAction, Change, Request};
use board_desktop::{
    platform, views,
    windows::{Task, Window, Worker},
    workspace::Workspace,
};
use desktop_performance::{
    Result, SAMPLES, TIMEOUT, TOTAL, WARMUP,
    fixture::{self, Size, id, name, title},
    latency, ms,
};
use eframe::egui::{
    self, Context, Event, RawInput,
    accesskit::{Action, ActionRequest, Node, NodeId, Role},
};
use serde_json::{Value, json};
use std::{hint::black_box, time::Instant};

const COUNT: i32 = 1000;
type Tree = Vec<(NodeId, Node)>;
fn label(node: &Node) -> &str {
    node.label().or(node.value()).unwrap_or_default()
}

struct Driver {
    ctx: Context,
    state: Window,
    worker: Worker,
}
impl Driver {
    fn frame(&mut self, events: Vec<Event>) -> (f64, Tree) {
        let input = RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280., 800.),
            )),
            events,
            ..Default::default()
        };
        let start = Instant::now();
        let out = self.ctx.run(input, |ctx| {
            views::show(ctx, &mut self.state, &self.worker);
        });
        let tree = out.platform_output.accesskit_update.unwrap().nodes;
        let shapes = self.ctx.tessellate(out.shapes, out.pixels_per_point);
        let duration = ms(start);
        assert!(!black_box(&shapes).is_empty());
        (duration, tree)
    }
    fn ready(&mut self, caption: &str) -> Tree {
        let start = Instant::now();
        loop {
            let (_, tree) = self.frame(vec![]);
            if tree
                .iter()
                .any(|(_, n)| label(n) == caption && !n.is_disabled())
            {
                return tree;
            }
            assert!(start.elapsed() < TIMEOUT, "Timed out waiting for {caption}");
            std::thread::yield_now();
        }
    }
    fn click(&mut self, caption: &str) {
        let tree = self.ready(caption);
        let (target, _) = tree
            .iter()
            .find(|(_, n)| label(n) == caption && !n.is_disabled() && n.role() == Role::Button)
            .unwrap();
        self.frame(vec![Event::AccessKitActionRequest(ActionRequest {
            target: *target,
            action: Action::Click,
            data: None,
        })]);
    }
    fn sample(&mut self, caption: &str, first: &str) -> Value {
        self.ready(caption);
        let mut elapsed = Vec::new();
        let mut nodes = Vec::new();
        for i in 0..TOTAL {
            let (duration, tree) = self.frame(vec![]);
            assert!(tree.iter().any(|(_, n)| label(n) == caption), "{caption}");
            assert!(
                tree.iter().any(|(_, n)| label(n).starts_with(first)),
                "{first}"
            );
            assert_eq!(self.state.selected, Some(id(1)));
            assert_eq!(self.state.data.products.len(), COUNT as usize);
            if i >= WARMUP {
                elapsed.push(duration);
                nodes.push(tree.len());
            }
        }
        json!({"frame":latency(&elapsed),"maxAccessibleNodes":nodes.iter().max()})
    }
}

fn main() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let work = Workspace::open(dir.path())?;
    fixture::seed(
        &work,
        Size {
            products: 1,
            cards: COUNT,
        },
    );
    for product in 2..=COUNT {
        let receipt = work.change(&Change {
            product_id: id(product),
            action: ProductAction::Create,
            request: Request {
                operation_id: id(2000 + product),
                expected_revision: 0,
                name: name(product),
            },
        })?;
        assert!(receipt.accepted);
    }
    let mut elapsed = Vec::new();
    for i in 0..TOTAL {
        let start = Instant::now();
        let products = work.products()?;
        let duration = ms(start);
        fixture::check_directory(&products, COUNT);
        if i >= WARMUP {
            elapsed.push(duration)
        }
    }
    let ctx = Context::default();
    platform::style(&ctx);
    ctx.enable_accesskit();
    let worker = Worker::start(work);
    let mut state = Window::default();
    state.send(&worker, Task::Refresh);
    let mut ui = Driver { ctx, state, worker };
    let first = title(1, 1);
    let backlog = ui.sample("清單 1000 / 1000 張", &first);
    ui.click("Sprint 排程");
    let calendar = ui.sample("尚未排期 · 1000 張卡", &first);
    ui.click("工作流與觀察");
    ui.click("建立工作流");
    let selection = ui.sample("已選 0 / 30", &first);
    ui.click("取消編輯");
    drop(ui);
    let work = Workspace::open(dir.path())?;
    fixture::check_directory(&work.products()?, COUNT);
    fixture::check_snapshot(1, fixture::read(&work, 1), COUNT);
    assert!(work.unfinished()?.is_empty());
    assert!(work.snapshot(id(1))?.workflows.is_empty());
    println!(
        "{}",
        json!({
            "version":"board-egui-layout-v1","platform":std::env::consts::OS,"architecture":std::env::consts::ARCH,
            "configuration":if cfg!(debug_assertions){"Debug"}else{"Release"},
            "products":COUNT,"firstProductCards":COUNT,"warmup":WARMUP,"samples":SAMPLES,
            "viewport":[1280,800],"directory":latency(&elapsed),"backlog":backlog,"calendar":calendar,"selection":selection
        })
    );
    Ok(())
}
