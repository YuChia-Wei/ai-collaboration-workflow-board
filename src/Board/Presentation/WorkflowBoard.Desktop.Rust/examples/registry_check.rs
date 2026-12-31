//! Drive the shipping multi-viewport app through its egui accessibility tree.
//! Runs with a real event loop, display and renderer, not an OS screen reader.
mod support;
use board_composition::product_registry::{Action as ProductAction, Change};
use board_desktop::{
    platform::{self, Desktop},
    workspace::Workspace,
};
use eframe::egui::{
    self, Event, FullOutput, Key, Modifiers, Plugin, RawInput, ViewportCommand, ViewportId,
    accesskit::{Action, ActionRequest, Node, NodeId, Role},
};
use serde_json::Value;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use uuid::Uuid;

fn scenario() -> Value {
    serde_json::from_str(include_str!(
        "../../../../Tests/Conformance/ProductRegistry/rename-recovery.json"
    ))
    .unwrap()
}

fn key(key: Key) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::COMMAND,
    }
}

fn text(node: &Node) -> &str {
    node.label().or(node.value()).unwrap_or_default()
}

fn click(id: NodeId) -> Event {
    Event::AccessKitActionRequest(ActionRequest {
        action: Action::Click,
        target: id,
        data: None,
    })
}

#[derive(Debug, Clone, Copy)]
enum Step {
    Create,
    Type,
    Save,
    OpenPeer,
    Select,
    Ready,
    Edit,
    Rename,
    OpenBlank,
    UndoBlank,
    CheckBlank,
    CloseBlank,
    Submit,
    Confirm,
    OtherEdit,
    OtherRename,
    OtherSubmit,
    Conflict,
    Dismiss,
    Reopen,
    Reopened,
    Fresh,
    UndoFresh,
    CloseFresh,
    Finish,
}
impl Step {
    fn peer(self) -> bool {
        matches!(
            self,
            Self::Select
                | Self::Ready
                | Self::OpenBlank
                | Self::UndoBlank
                | Self::CheckBlank
                | Self::CloseBlank
                | Self::OtherEdit
                | Self::OtherRename
                | Self::OtherSubmit
                | Self::Conflict
                | Self::Dismiss
                | Self::Reopened
                | Self::Fresh
                | Self::UndoFresh
                | Self::CloseFresh
        )
    }
}

struct Driver {
    system: support::WindowSystem,
    step: Step,
    data: Value,
    target: Option<Uuid>,
    native_peer: bool,
    slot: Option<ViewportId>,
    one_window: bool,
    queue: Option<(bool, Vec<Event>)>,
    last: Instant,
    done: Arc<AtomicBool>,
}

impl Driver {
    fn advance(&mut self, next: Step, events: Vec<Event>) {
        if !events.is_empty() {
            self.queue = Some((self.step.peer(), events))
        }
        self.step = next;
        self.last = Instant::now();
    }

    fn act(&mut self, nodes: &[(NodeId, Node)]) -> Option<()> {
        use Step::*;
        let button = |caption: &str| {
            nodes
                .iter()
                .find(|(_, n)| n.role() == Role::Button && text(n) == caption && !n.is_disabled())
                .map(|(id, _)| click(*id))
        };
        let sees = |s: &str| nodes.iter().any(|(_, n)| text(n) == s);
        let created = self.data["expected"]["created"]["name"].as_str()?;
        let early = self.data["race"][0]["name"].as_str()?;
        let late = self.data["race"][1]["name"].as_str()?;
        let rev = self.data["expected"]["race"]["revision"].as_i64()?;
        let field = || {
            nodes
                .iter()
                .find(|(_, n)| {
                    n.role() == Role::TextInput
                        && !n.is_disabled()
                        && n.labelled_by().iter().any(|id| {
                            nodes
                                .iter()
                                .any(|(i, label)| i == id && text(label) == "產品名稱")
                        })
                })
                .map(|(_, n)| {
                    n.children()
                        .iter()
                        .filter_map(|id| nodes.iter().find(|(i, _)| i == id))
                        .map(|(_, child)| text(child))
                        .collect::<String>()
                })
        };
        match self.step {
            Create if sees("2 個") => self.advance(Type, vec![key(Key::N)]),
            Type if field().is_some() => self.advance(
                Save,
                vec![Event::Text(self.data["create"]["name"].as_str()?.into())],
            ),
            Save if field()?.trim() == created => self.advance(OpenPeer, vec![button("儲存")?]),
            OpenPeer if sees("3 個") && sees("核對操作  0") && sees(created) => {
                button("變更產品名稱")?;
                self.target = Some(
                    nodes
                        .iter()
                        .find_map(|(_, n)| Uuid::parse_str(text(n)).ok())?,
                );
                assert!(
                    !self.data["peers"]
                        .as_array()?
                        .iter()
                        .any(|id| id == &self.target.unwrap().to_string())
                );
                self.advance(Select, vec![button("另開視窗")?]);
            }
            Select if sees("3 個") => {
                let id = self.target?.to_string();
                self.advance(
                    Ready,
                    vec![button(&format!("{}\n{}…{}", created, &id[..8], &id[32..]))?],
                );
            }
            Ready if sees(&self.target?.to_string()) && sees(created) => self.advance(Edit, vec![]),
            Edit => self.advance(Rename, vec![button("變更產品名稱")?]),
            Rename if field()? == created => {
                self.advance(OpenBlank, vec![key(Key::A), Event::Text(early.into())])
            }
            OpenBlank if sees(created) => self.advance(UndoBlank, vec![key(Key::N)]),
            UndoBlank if field()?.is_empty() => self.advance(CheckBlank, vec![key(Key::Z)]),
            CheckBlank => {
                // The other window's rename and the previous creation are
                // both unrelated to this draft. Undo must start empty.
                assert_eq!(field()?, "");
                self.advance(CloseBlank, vec![button("取消")?])
            }
            CloseBlank if field().is_none() && sees(created) => self.advance(Submit, vec![]),
            Submit if field()? == early => self.advance(Confirm, vec![button("儲存")?]),
            Confirm
                if sees(early)
                    && sees(&format!("已確認操作 · 登錄修訂 {rev}"))
                    && button("變更產品名稱").is_some() =>
            {
                self.advance(OtherEdit, vec![])
            }
            OtherEdit if sees(&self.target?.to_string()) && sees(created) => {
                self.advance(OtherRename, vec![button("變更產品名稱")?])
            }
            OtherRename if field()? == created => {
                self.advance(OtherSubmit, vec![key(Key::A), Event::Text(late.into())])
            }
            OtherSubmit if field()? == late => self.advance(Conflict, vec![button("儲存")?]),
            Conflict
                if field()? == late
                    && sees(&format!("最新名稱「{early}」 · 修訂 {rev}"))
                    && button("儲存").is_none() =>
            {
                button("採用此修訂，保留我的輸入")?;
                self.advance(Dismiss, vec![button("取消")?]);
            }
            Dismiss if sees(early) && field().is_none() => self.advance(Reopen, vec![key(Key::W)]),
            Reopen if self.one_window && sees(early) && sees(&self.target?.to_string()) => {
                self.advance(Reopened, vec![button("另開視窗")?])
            }
            Reopened if sees("3 個") && sees("核對操作  0") => {
                assert!(field().is_none());
                self.advance(Fresh, vec![key(Key::N)])
            }
            Fresh if field()?.is_empty() => self.advance(UndoFresh, vec![key(Key::Z)]),
            UndoFresh => {
                assert_eq!(field()?, "");
                self.advance(CloseFresh, vec![button("取消")?])
            }
            CloseFresh if field().is_none() && sees("3 個") => {
                self.advance(Finish, vec![key(Key::W)])
            }
            Finish if self.one_window && sees(early) && sees(&self.target?.to_string()) => {
                self.done.store(true, Ordering::Release)
            }
            _ => return None,
        }
        Some(())
    }
}

impl Plugin for Driver {
    fn debug_name(&self) -> &'static str {
        "native registry journey"
    }
    fn input_hook(&mut self, input: &mut RawInput) {
        if let Some((peer, _)) = &self.queue
            && *peer == (input.viewport_id != ViewportId::ROOT)
        {
            input.events.extend(self.queue.take().unwrap().1);
        }
    }
    fn on_end_pass(&mut self, ctx: &egui::Context) {
        self.native_peer = self.system.is_native_peer(ctx);
        if self.native_peer {
            let id = ctx.viewport_id();
            assert_eq!(
                id,
                *self.slot.get_or_insert(id),
                "unused viewport should be reused"
            );
        }
        self.one_window =
            ctx.viewport_id() == ViewportId::ROOT && ctx.input(|i| i.raw.viewports.len() == 1);
    }
    fn output_hook(&mut self, out: &mut FullOutput) {
        if self.done.load(Ordering::Acquire) {
            return;
        }
        let nodes = &out
            .platform_output
            .accesskit_update
            .as_ref()
            .expect("missing accessibility tree")
            .nodes;
        if self.queue.is_none() && self.native_peer == self.step.peer() {
            self.act(nodes);
        }
        assert!(
            self.last.elapsed() < Duration::from_secs(12),
            "step {:?}, peer {}, labels {:?}",
            self.step,
            self.native_peer,
            nodes
                .iter()
                .map(|(_, n)| (n.role(), text(n), n.value(), n.is_disabled()))
                .filter(|(role, _, _, _)| matches!(role, Role::TextInput | Role::Label))
                .collect::<Vec<_>>()
        );
    }
}

struct App(Desktop, Arc<AtomicBool>);
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.0.update(ctx, frame);
        if self.1.load(Ordering::Acquire) {
            ctx.send_viewport_cmd(ViewportCommand::Close)
        }
        ctx.request_repaint();
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let workspace = Workspace::open(dir.path())?;
    let data = scenario();
    let peers: Vec<Uuid> = serde_json::from_value(data["peers"].clone())?;
    for &product_id in &peers {
        let change = Change {
            product_id,
            action: ProductAction::Create,
            request: serde_json::from_value(data["create"].clone())?,
        };
        assert!(workspace.change(&change)?.accepted);
    }
    let done = Arc::new(AtomicBool::new(false));
    let complete = done.clone();
    eframe::run_native(
        "Workflow Board",
        eframe::NativeOptions {
            viewport: platform::viewport(),
            ..Default::default()
        },
        Box::new(move |cc| {
            platform::style(&cc.egui_ctx);
            cc.egui_ctx.enable_accesskit();
            cc.egui_ctx.add_plugin(Driver {
                system: support::WindowSystem::detect(cc),
                step: Step::Create,
                data: scenario(),
                target: None,
                native_peer: false,
                slot: None,
                one_window: true,
                queue: None,
                last: Instant::now(),
                done: complete.clone(),
            });
            Ok(platform::native(
                &cc.egui_ctx,
                App(Desktop::new(workspace), complete),
            ))
        }),
    )?;
    assert!(done.load(Ordering::Acquire), "registry journey incomplete");
    let reopened = Workspace::open(dir.path())?;
    let products = reopened.products()?;
    assert_eq!(products.len(), peers.len() + 1);
    assert!(reopened.pending()?.is_empty());
    for product in products {
        if peers.contains(&product.id) {
            assert_eq!(data["expected"]["created"]["name"], product.name);
            assert_eq!(data["expected"]["created"]["revision"], product.revision);
        } else {
            assert_eq!(data["race"][0]["name"], product.name);
            assert_eq!(data["expected"]["race"]["revision"], product.revision);
        }
        let plan = reopened.plan(product.id)?;
        assert_eq!(
            (plan.backlog.revision, plan.calendar.calendar_revision),
            (0, 0)
        );
    }
    println!("PASS native creation, same-name selection, stale draft and restart");
    Ok(())
}
