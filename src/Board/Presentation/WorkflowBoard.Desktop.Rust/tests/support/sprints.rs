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
    ui.sees("1 / 5 組");
    ui.input("單號", "104");
    ui.click("查單");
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
fn test_connection_rejects_insecure_urls_before_network_or_save() {
    let (dir, mut ui) = BoardWindow::given();
    ui.click("連線設定");
    ui.click("實際連線 · 唯讀");
    ui.input("集合網址", "http://example.invalid/tfs");
    ui.input("Collection", "DefaultCollection");
    ui.input("PAT", "offline-only");
    ui.click("測試連線");
    #[cfg(windows)]
    ui.sees("HTTPS 集合網址");
    #[cfg(not(windows))]
    ui.sees("實際連線需要 Windows");
    ui.click("手動輸入");
    ui.input("專案", "Project");
    ui.click("測試連線");
    #[cfg(windows)]
    ui.sees("HTTPS 集合網址");
    ui.click("取消");
    assert!(!dir.path().join("azure.json").exists());
}

#[test]
fn changing_the_destination_clears_the_typed_token_and_write_consent() {
    let (dir, mut ui) = BoardWindow::given();
    ui.click("連線設定");
    ui.click("實際連線 · 可建立 Task");
    ui.input("集合網址", "https://example.invalid/tfs/DefaultCollection");
    ui.click("手動輸入");
    ui.input("專案", "Example");
    assert!(
        !ui.nodes()
            .iter()
            .any(|(_, n)| BoardWindow::name(n) == "團隊")
    );
    let field = ui.field("PAT");
    ui.act(field, Action::Focus);
    ui.frame(vec![Event::Text("mock-token".into())]);
    ui.click("我確認此連線可建立 Task");
    ui.locate("套用連線設定", |node| {
        node.role() == Role::Button && !node.is_disabled()
    });
    ui.replace("集合網址", "https://other.invalid/tfs/DefaultCollection");
    ui.input("專案", "Example");
    assert!(
        !ui.nodes()
            .iter()
            .any(|(_, n)| BoardWindow::name(n) == "團隊")
    );
    ui.locate("套用連線設定", |node| {
        node.role() == Role::Button && node.is_disabled()
    });
    ui.click("我確認此連線可建立 Task");
    ui.click("套用連線設定");
    ui.sees("請輸入 PAT");
    assert!(!dir.path().join("azure.json").exists());
}

#[test]
fn area_and_assignee_must_match_the_same_work_item_in_both_layouts() {
    let (_dir, mut ui) = BoardWindow::given();
    ui.sees("快速開 Task  #101");
    ui.input("Area", "前端");
    ui.sees("[FE] 時段選擇器");
    ui.sees("1 / 5 組");
    ui.input("指派人", "陳小明");
    ui.sees("沒有符合的工作項目");
    ui.replace("指派人", "LEE@");
    ui.sees("1 / 5 組");
    ui.click("依 Task 狀態");
    ui.sees("Task  #202");
    assert!(
        !ui.nodes()
            .iter()
            .any(|(_, n)| BoardWindow::name(n).contains("Task  #201"))
    );
    ui.click("清除篩選");
    ui.sees("Task  #201");
    ui.input("指派人", "未指派");
    ui.sees("Epic  #90");
}

#[test]
fn choosing_a_type_and_cross_iteration_scope_updates_the_cards() {
    let (_folder, mut ui) = BoardWindow::given();
    ui.sees("快速開 Task  #101");
    ui.click("全部類型");
    ui.button("Feature");
    ui.sees("Feature  #91");
    ui.sees("1 / 5 組");
    ui.click("Sprint 24");
    ui.button("跨迭代 Epic / Feature");
    ui.sees("2 / 2 組");
    ui.click("查看 #90");
    ui.sees("直接子項  ·  1");
    ui.click("回到看板");
    ui.click("跨迭代 Epic / Feature");
    ui.click("Sprint 24");
    ui.sees("快速開 Task  #101");
}

#[test]
fn a_long_area_dropdown_shows_multiple_rows_and_a_whole_path_excludes_similar_siblings() {
    let (folder, mut ui) = BoardWindow::given();
    let mut items = Vec::new();
    for i in 1..=80 {
        let area = match i {
            1 => r"澄河\00\Child".to_owned(),
            2 => r"澄河\00X".to_owned(),
            _ => format!(r"澄河\{:02}", i),
        };
        items.push(serde_json::json!({"id":i, "title":format!("Issue {i}"),"revision":1, "type":"Bug", "area":area,
            "state":"Active", "tags":"", "iteration":r"澄河\Sprint 24", "assignedTo":"", "parent":null}));
    }
    std::fs::write(
        folder.path().join("azure.mock.json"),
        serde_json::to_vec(&items).unwrap(),
    )
    .unwrap();
    ui.sees("80 / 80 組");
    let first = ui.locate("Area", |n| n.role() == Role::ComboBox);
    ui.act(first, Action::Click);
    ui.sees(r"澄河\06");
    let visible = ui
        .nodes()
        .iter()
        .filter(|(_, n)| {
            n.role() == Role::Button
                && BoardWindow::name(n).starts_with(r"澄河\")
                && n.bounds().is_some_and(|b| b.y0 >= 0. && b.y1 <= 750.)
        })
        .count();
    assert!(
        (8..=19).contains(&visible),
        "visible dropdown rows: {visible}"
    );
    ui.button(r"澄河\00");
    ui.sees("1 / 80 組");
    ui.sees("快速開 Task  #1");
}

#[test]
fn features_and_epics_can_be_queried_without_offering_task_creation() {
    let (folder, mut ui) = BoardWindow::given();
    ui.sees("快速開 Task  #101");
    ui.input("單號", "91");
    ui.click("查單");
    ui.sees("Feature  #91");
    ui.sees("直接子項");
    assert!(
        !ui.nodes()
            .iter()
            .any(|(_, n)| BoardWindow::name(n).contains("快速開 Task  #91"))
    );
    ui.click("回到看板");
    ui.input("搜尋", "線上預約體驗");
    ui.sees("Epic  #90");
    ui.sees("1 / 5 組");
    assert!(!folder.path().join("azure.mock.json").exists());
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
