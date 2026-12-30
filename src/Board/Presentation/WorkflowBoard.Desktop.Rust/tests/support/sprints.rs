//! Exercise the production controls through AccessKit against a fresh offline profile.
use super::{Action, Context, Controls, Duration, Event, Node, NodeId, RawInput, Role, egui};
use board_desktop::sprints::Pane;
use sprint_sources::Profile;
use tempfile::TempDir;

struct BoardWindow {
    ctx: Context,
    pane: Pane,
    focus: Option<NodeId>,
    nodes: Vec<(NodeId, Node)>,
    size: egui::Vec2,
}

impl BoardWindow {
    fn given() -> (TempDir, Self) {
        let folder = tempfile::tempdir().unwrap();
        let ctx = Context::default();
        ctx.enable_accesskit();
        board_desktop::platform::style(&ctx);
        let pane = Pane::open(Some(folder.path().into())).unwrap();
        (
            folder,
            Self {
                ctx,
                pane,
                focus: None,
                nodes: vec![],
                size: egui::vec2(1120., 750.),
            },
        )
    }
}

impl Controls for BoardWindow {
    fn nodes(&self) -> &[(NodeId, Node)] {
        &self.nodes
    }
    fn focus(&self) -> Option<NodeId> {
        self.focus
    }
    fn timeout(&self) -> Duration {
        Duration::from_secs(4)
    }
    fn frame(&mut self, events: Vec<Event>) {
        let input = RawInput {
            events,
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, self.size)),
            ..Default::default()
        };
        let output = self.ctx.run(input, |ctx| {
            self.pane.show(ctx, false);
        });
        let tree = output.platform_output.accesskit_update.unwrap();
        self.focus = Some(tree.focus);
        self.nodes = tree.nodes;
    }
}

#[test]
fn story_and_bug_use_the_real_preview_then_share_children_with_a_fresh_client() {
    let (dir, mut ui) = BoardWindow::given();
    ui.sees("離線模擬");
    ui.click("快速開 Task  #102");
    ui.replace("統一指派", "dev@example.test");
    ui.click("套用至所有列");
    ui.click("預覽 Task");
    ui.sees("指派給  dev@example.test");
    let profile = Profile::open(Some(dir.path().into())).unwrap();
    let mut client = profile.connection().unwrap().open().unwrap();
    assert!(client.parent(102).unwrap().children.is_empty());
    ui.click("確認建立 2 筆 Task");
    ui.sees("已建立 #203");
    ui.sees("已建立 #204");
    let saved = client.parent(102).unwrap().children;
    assert_eq!(saved.len(), 2);
    for i in saved {
        assert_eq!(i.assigned_to, "dev@example.test");
        assert_eq!(i.iteration, r"澄河\Sprint 24");
        assert_eq!(i.tags, "BE");
    }
    ui.click("回到看板");
    ui.click("快速開 Task  #103");
    ui.click("預覽 Task");
    ui.sees("略過 · 已有 #201");
    ui.click("確認建立 1 筆 Task");
    ui.sees("已建立 #205");
    assert_eq!(client.parent(103).unwrap().children.len(), 2);
    assert!(!dir.path().join("desktop-rust.sqlite").exists());
}

#[test]
fn compact_search_and_direct_lookup_can_open_a_different_iteration_without_writing() {
    let (dir, mut ui) = BoardWindow::given();
    ui.size = egui::vec2(760., 510.);
    ui.sees("快速開 Task  #101");
    ui.input("搜尋", "sam@");
    ui.sees("1 / 3 組");
    ui.input("單號", "104");
    ui.click("查單開 Task");
    ui.sees("匯出每日預約清單");
    ui.click("預覽 Task");
    ui.sees(r"迭代  澄河\Sprint 24");
    ui.click("返回修改");
    ui.click("回到看板");
    assert!(!dir.path().join("azure.mock.json").exists());
}

#[test]
fn write_access_needs_consent_and_the_accessibility_tree_does_not_expose_a_secret() {
    let (dir, mut ui) = BoardWindow::given();
    ui.click("連線設定");
    ui.click("實際連線 · 可建立 Task");
    ui.locate("套用連線設定", |node| {
        node.role() == Role::Button && node.is_disabled()
    });
    let field = ui.field("PAT");
    ui.act(field, Action::Focus);
    ui.frame(vec![Event::Text("fake-password".into())]);
    let input = &ui.nodes.iter().find(|(id, _)| *id == field).unwrap().1;
    assert_eq!(input.role(), Role::PasswordInput);
    assert!(!ui.nodes.iter().any(|(_, node)| {
        node.value().unwrap_or_default().contains("fake-password")
            || node.label().unwrap_or_default().contains("fake-password")
    }));
    ui.click("我確認此連線可建立 Task");
    ui.locate("套用連線設定", |node| {
        node.role() == Role::Button && !node.is_disabled()
    });
    ui.click("取消");
    ui.click("連線設定");
    ui.click("實際連線 · 唯讀");
    ui.field("PAT");
    assert!(!dir.path().join("azure.json").exists());
    assert!(!dir.path().join("sprint.log").exists());
}

#[test]
fn changing_the_destination_clears_the_typed_token_and_write_consent() {
    let (dir, mut ui) = BoardWindow::given();
    ui.click("連線設定");
    ui.click("實際連線 · 可建立 Task");
    ui.input("集合網址", "https://example.invalid/tfs/DefaultCollection");
    ui.input("專案", "Example");
    ui.input("團隊", "Team");
    let field = ui.field("PAT");
    ui.act(field, Action::Focus);
    ui.frame(vec![Event::Text("mock-token".into())]);
    ui.click("我確認此連線可建立 Task");
    ui.locate("套用連線設定", |node| {
        node.role() == Role::Button && !node.is_disabled()
    });
    ui.replace("團隊", "Other");
    ui.locate("套用連線設定", |node| {
        node.role() == Role::Button && node.is_disabled()
    });
    ui.click("我確認此連線可建立 Task");
    ui.click("套用連線設定");
    ui.sees("請輸入 PAT");
    assert!(!dir.path().join("azure.json").exists());
}

#[test]
fn status_lanes_link_the_same_parent_and_advance_after_offline_creation() {
    let (_dir, mut ui) = BoardWindow::given();
    ui.click("依 Task 狀態");
    ui.sees("本期無 Task");
    ui.sees("Active");
    ui.sees("Closed");
    ui.click("快速開 Task  #102");
    ui.click("預覽 Task");
    ui.click("確認建立 2 筆 Task");
    ui.sees("已建立 #204");
    ui.click("回到看板");
    ui.sees("New");
    ui.sees("Task  #203");
    assert!(
        !ui.nodes()
            .iter()
            .any(|(_, n)| BoardWindow::name(n) == "本期無 Task")
    );
    ui.click("依父項");
    ui.sees("Bug  #102");
}

#[test]
fn invalid_template_cannot_replace_the_active_template() {
    let (dir, mut ui) = BoardWindow::given();
    ui.click("編輯範本");
    ui.replace("範本 JSON", "[]");
    ui.click("驗證並儲存範本");
    ui.sees("請提供 1 至 50 份範本");
    assert_eq!(
        Profile::open(Some(dir.path().into()))
            .unwrap()
            .templates()
            .unwrap()[0]
            .id,
        "be"
    );
}
