//! Two fresh processes exercise the same pending journal and pinned selection.
//! The driver sends actions through the native app's egui accessibility tree.
//! Only the test parent prepares data and inspects the database after exit.
#[path = "../tests/support/selection.rs"]
mod selection;
use board_desktop::{
    platform::{self, Desktop},
    workspace::Workspace,
};
use eframe::egui::{
    self, Event, FullOutput, Plugin, RawInput, ViewportCommand,
    accesskit::{Action, ActionRequest, Node, NodeId, Role},
};
use raw_window_handle::HasWindowHandle;
use serde_json::Value;
use std::{
    env, fs,
    path::Path,
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use uuid::Uuid;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Debug, Clone, Copy)]
enum Step {
    Stale,
    Accepted,
    ReadCatalog,
    Compare,
    OpenWorkflows,
    Unlink,
    SelectNative,
    SelectNotice,
    Review,
    Confirm,
    History,
    ReadHistory,
}

struct Journey {
    step: Step,
    data: Value,
    queued: Option<NodeId>,
    began: Instant,
    done: Arc<AtomicBool>,
}

fn label(n: &Node) -> &str {
    n.label().or(n.value()).unwrap_or_default()
}

impl Journey {
    fn act(&mut self, nodes: &[(NodeId, Node)]) -> Option<()> {
        use Step::*;
        let sees = |part: &str| nodes.iter().any(|(_, n)| label(n).contains(part));
        let action = |part: &str| {
            nodes
                .iter()
                .find(|(_, n)| {
                    matches!(
                        n.role(),
                        Role::Button | Role::CheckBox | Role::RadioButton | Role::ComboBox
                    ) && !n.is_disabled()
                        && label(n).contains(part)
                })
                .map(|(id, _)| *id)
        };
        let data = &self.data;
        let expected = &data["expected"];
        let pinned = &expected["recovered"]["linked"];
        let current = &data["observation"]["versions"][2];
        let selected = |i: usize| {
            let p = &pinned[i];
            nodes.iter().any(|(_, n)| {
                label(n).starts_with(p["title"].as_str().unwrap())
                    && label(n)
                        .ends_with(&format!("版本 {}", p["source_version"].as_str().unwrap()))
            })
        };
        let (next, target) = match self.step {
            Stale if sees("2 筆待確認") && sees("操作 outdated") => {
                assert!(action("原樣重送").is_none());
                (Accepted, action("查詢原回條")?)
            }
            Accepted
                if sees("1 筆待確認")
                    && sees("需求或觀察版本已更新")
                    && sees(data["operation_id"].as_str()?) =>
            {
                assert!(action("原樣重送").is_none());
                (ReadCatalog, action("查詢原回條")?)
            }
            ReadCatalog
                if sees(&format!(
                    "已確認需求關聯 · 修訂 {}",
                    expected["recovered"]["revision"]
                )) && sees("已固定 2 項") =>
            {
                assert!(
                    selected(0) && selected(1),
                    "歷史選取的 source_version 或標題不符。預期 {pinned}，畫面 {:?}",
                    nodes
                        .iter()
                        .map(|(_, n)| label(n))
                        .filter(|s| s.contains("版本 "))
                        .collect::<Vec<_>>()
                );
                (Compare, action("外部觀察 · 完整")?)
            }
            Compare
                if sees(&format!(
                    "{} · {}",
                    current["title"].as_str()?,
                    current["source_version"].as_str()?
                )) && selected(0)
                    && selected(1) =>
            {
                self.done.store(true, Ordering::Release);
                return Some(());
            }
            OpenWorkflows if sees(data["product"].as_str()?) && sees("核對操作  0") => {
                (Unlink, action("工作流與觀察")?)
            }
            Unlink if sees("已固定 2 項") && selected(0) && selected(1) => {
                (SelectNative, action("解除關聯")?)
            }
            SelectNative if sees("從已固定的版本選取") => {
                (SelectNotice, action(pinned[0]["title"].as_str()?)?)
            }
            SelectNotice if sees("已選 1 / 30") => {
                (Review, action(pinned[1]["title"].as_str()?)?)
            }
            Review if sees("已選 2 / 30") => (Confirm, action("核對所選版本")?),
            Confirm if sees("核對選取的 2 項") && selected(0) && selected(1) => {
                (History, action("確認解除關聯")?)
            }
            History
                if sees("已固定 0 項")
                    && sees(&format!(
                        "{} · 修訂 {}",
                        data["workflow_id"].as_str()?,
                        expected["unlinked"]["revision"]
                    )) =>
            {
                assert!(action("解除關聯").is_none());
                (ReadHistory, action("歷次選取")?)
            }
            ReadHistory
                if sees("建立 · 修訂 1") && sees("解除 · 修訂 2") && selected(0) && selected(1) =>
            {
                self.done.store(true, Ordering::Release);
                return Some(());
            }
            _ => return None,
        };
        self.queued = Some(target);
        self.step = next;
        self.began = Instant::now();
        Some(())
    }
}
impl Plugin for Journey {
    fn debug_name(&self) -> &'static str {
        "DT-07 pinned selections"
    }
    fn input_hook(&mut self, input: &mut RawInput) {
        if let Some(target) = self.queued.take() {
            input
                .events
                .push(Event::AccessKitActionRequest(ActionRequest {
                    action: Action::Click,
                    target,
                    data: None,
                }));
        }
    }
    fn output_hook(&mut self, output: &mut FullOutput) {
        if self.done.load(Ordering::Acquire) {
            return;
        }
        let nodes = &output
            .platform_output
            .accesskit_update
            .as_ref()
            .expect("accessibility tree")
            .nodes;
        self.act(nodes);
        assert!(
            self.began.elapsed() < Duration::from_secs(12),
            "stalled at {:?}: {:?}",
            self.step,
            nodes
                .iter()
                .filter(|(_, n)| !label(n).is_empty())
                .map(|(_, n)| (n.role(), label(n), n.is_disabled()))
                .collect::<Vec<_>>()
        );
    }
}

struct Window(Desktop, Arc<AtomicBool>);
impl eframe::App for Window {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.0.update(ctx, frame);
        if self.1.load(Ordering::Acquire) {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        ctx.request_repaint();
    }
}

fn drive(path: &Path, step: Step) -> Result<()> {
    let workspace = Workspace::open(path)?;
    let data: Value = serde_json::from_str(selection::DATA)?;
    let done = Arc::new(AtomicBool::new(false));
    let complete = done.clone();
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
            cc.egui_ctx.add_plugin(Journey {
                step,
                data,
                queued: None,
                began: Instant::now(),
                done: complete.clone(),
            });
            Ok(platform::native(
                &cc.egui_ctx,
                Window(Desktop::new(workspace), complete),
            ))
        }),
    )?;
    assert!(
        done.load(Ordering::Acquire),
        "window closed during {step:?}"
    );
    Ok(())
}

fn child(path: &Path, task: &str) {
    // Avoid opening an unrelated directory on a mistaken invocation.
    let marker = Uuid::new_v4().to_string();
    fs::write(path.join(".selection-check"), &marker).unwrap();
    let status = Command::new(env::current_exe().unwrap())
        .args([task, &marker])
        .arg(path)
        .status()
        .unwrap();
    assert!(status.success(), "{task} did not complete: {status}");
}

fn main() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    match args.as_slice() {
        [] => {
            selection::run(
                |path, _, _| child(path, "recover"),
                |path, _, _| child(path, "unlink"),
            );
            println!(
                "PASS DT-07 native rejection, pinned selection, process restart, unlink and history"
            );
            Ok(())
        }
        [task, marker, path] => {
            let path = Path::new(path);
            assert_eq!(
                fs::read_to_string(path.join(".selection-check"))?,
                marker.to_str().unwrap()
            );
            let step = match task.to_str() {
                Some("recover") => Step::Stale,
                Some("unlink") => Step::OpenWorkflows,
                _ => return Err("unknown test stage".into()),
            };
            drive(path, step)
        }
        _ => Err("Run selection_window without arguments".into()),
    }
}
