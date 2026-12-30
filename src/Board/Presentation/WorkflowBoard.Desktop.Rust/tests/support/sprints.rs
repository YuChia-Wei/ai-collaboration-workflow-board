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
fn board_navigation_and_keyboard_targets_stay_available_after_a_resize() {
    let (dir, mut ui) = BoardWindow::given();
    ui.sees("快速開 Task  #102");
    ui.button("跨迭代總覽");
    ui.sees("2 / 2 組");
    ui.button("Sprint 看板");
    ui.sees("快速開 Task  #102");
    for size in [egui::vec2(1120., 750.), egui::vec2(760., 510.)] {
        ui.size = size;
        ui.frame(vec![]);
        ui.keypress(egui::Key::F, egui::Modifiers::COMMAND);
        let query = ui.field("搜尋");
        assert_eq!(ui.focus(), Some(query));
        ui.replace("搜尋", "no-results-here");
        ui.button("顯示全部項目");
        ui.sees("5 / 5 組");
        ui.keypress(egui::Key::G, egui::Modifiers::COMMAND);
        let lookup = ui.field("單號");
        assert_eq!(ui.focus(), Some(lookup));
    }
    assert!(!dir.path().join("azure.mock.json").exists());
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
    ui.click("快速開 Task  #104");
    ui.click("預覽 Task");
    ui.sees(r"迭代  澄河\Sprint 24");
    ui.click("返回修改");
    ui.click("返回工作項目");
    ui.sees("匯出每日預約清單");
    ui.click("回到看板");
    ui.sees("1 / 5 組");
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
    ui.click("選擇Area");
    ui.input("篩選 Area", "前端");
    ui.button("包含「前端」");
    ui.sees("[FE] 時段選擇器");
    ui.sees("1 / 5 組");
    ui.click("選擇指派人");
    ui.input("篩選指派人", "陳小明");
    ui.button("包含「陳小明」");
    ui.sees("沒有符合的工作項目");
    ui.click("選擇指派人");
    ui.input("篩選指派人", "LEE@");
    ui.button("包含「LEE@」");
    ui.sees("1 / 5 組");
    ui.click("狀態看板");
    ui.sees("Task  #202");
    assert!(
        !ui.nodes()
            .iter()
            .any(|(_, n)| BoardWindow::name(n).contains("Task  #201"))
    );
    ui.click("清除篩選");
    ui.sees("Task  #201");
    ui.click("選擇指派人");
    ui.button("未指派");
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
fn area_person_and_task_iteration_are_full_width_combo_boxes() {
    let (_folder, mut ui) = BoardWindow::given();
    ui.sees("快速開 Task  #101");
    for name in ["選擇Area", "選擇指派人"] {
        let id = ui.locate(name, |n| n.role() == Role::ComboBox);
        let b = ui
            .nodes
            .iter()
            .find(|n| n.0 == id)
            .unwrap()
            .1
            .bounds()
            .unwrap();
        assert!(b.x1 - b.x0 >= 120., "{name} must be one dropdown");
    }
    ui.button("快速開 Task  #101");
    ui.click("Task 迭代");
    ui.button(r"澄河\Sprint 25");
    ui.click("預覽 Task");
    ui.sees(r"迭代  澄河\Sprint 25");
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
fn a_long_task_list_is_paged_and_search_resets_the_parent_to_the_first_matching_row() {
    let (folder, mut ui) = BoardWindow::given();
    let items: Vec<_> = (100..=107)
        .map(|id| {
            serde_json::json!({
                "id": id, "revision": 1, "type": if id == 100 { "Bug" } else { "Task" },
                "title": format!("項目 {id}"), "state": "Active", "area": "澄河",
                "tags": "", "iteration": r"澄河\Sprint 24", "assignedTo": "",
                "parent": (id != 100).then_some(100)
            })
        })
        .collect();
    std::fs::write(
        folder.path().join("azure.mock.json"),
        serde_json::to_vec(&items).unwrap(),
    )
    .unwrap();
    ui.sees("Task  #101");
    ui.sees("1–3 / 7");
    assert!(
        !ui.nodes()
            .iter()
            .any(|(_, n)| BoardWindow::name(n) == "Task  #107")
    );
    ui.click("下一組 Task");
    ui.sees("Task  #104");
    ui.click("下一組 Task");
    ui.sees("Task  #107");
    ui.click("上一組 Task");
    ui.sees("4–6 / 7");
    ui.input("搜尋", "項目 102");
    ui.sees("Task  #102");
    assert!(
        !ui.nodes()
            .iter()
            .any(|(_, n)| BoardWindow::name(n) == "下一組 Task")
    );
}

#[test]
fn drag_a_card_to_a_new_state_then_move_it_to_another_sprint_using_a_menu() {
    let (dir, mut ui) = BoardWindow::given();
    ui.size = egui::vec2(1450., 850.);
    ui.sees("快速開 Task  #101");
    ui.click("狀態看板");
    ui.sees("移動 #102");
    let point = |ui: &BoardWindow, label: &str| {
        ui.nodes
            .iter()
            .find_map(|(_, n)| {
                let b = n.bounds()?;
                (BoardWindow::name(n) == label)
                    .then(|| egui::pos2(((b.x0 + b.x1) / 2.) as f32, ((b.y0 + b.y1) / 2.) as f32))
            })
            .unwrap_or_else(|| panic!("missing {label}"))
    };
    let start = point(&ui, "移動 #102");
    let end = point(&ui, "Active");
    let mouse = |pos, pressed| Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    ui.frame(vec![Event::PointerMoved(start)]);
    ui.frame(vec![mouse(start, true)]);
    for n in 1..=6 {
        ui.frame(vec![Event::PointerMoved(start.lerp(end, n as f32 / 6.))]);
    }
    ui.frame(vec![mouse(end, false)]);
    ui.sees("已移動 #102");
    let profile = Profile::open(Some(dir.path().into())).unwrap();
    let mut client = profile.connection().unwrap().open().unwrap();
    assert_eq!(client.inspect(102).unwrap().item.state, "Active");
    ui.button("移動 #102");
    ui.button("移至 Sprint");
    ui.button("取消移動");
    assert!(client.inspect(102).unwrap().item.iteration.ends_with("24"));
    ui.button("移動 #102");
    ui.button("移至 Sprint");
    ui.button("確認移動");
    ui.sees("已移動 #102");
    assert!(client.inspect(102).unwrap().item.iteration.ends_with("25"));
}

#[test]
fn dropping_a_title_on_a_sibling_or_parent_edits_only_the_dragged_item() {
    let (dir, mut ui) = BoardWindow::given();
    ui.size = egui::vec2(1440., 1200.);
    let profile = Profile::open(Some(dir.path().into())).unwrap();
    let mut client = profile.connection().unwrap().open().unwrap();
    let sibling = client.inspect(103).unwrap().item;
    client
        .move_card(&sibling, &sprint_sources::Move::State("New".into()))
        .unwrap();
    ui.sees("移動 #103");
    let drag = |ui: &mut BoardWindow, from: &str, to: &str| {
        ui.sees(from);
        ui.frame(vec![]);
        let point = |text: &str| {
            ui.nodes
                .iter()
                .find_map(|(_, node)| {
                    let b = node.bounds()?;
                    (node.role() == Role::Button && BoardWindow::name(node) == text).then(|| {
                        egui::pos2(((b.x0 + b.x1) / 2.) as f32, ((b.y0 + b.y1) / 2.) as f32)
                    })
                })
                .unwrap_or_else(|| panic!("cannot find {text}"))
        };
        let (a, b) = (point(from), point(to));
        let mouse = |pos, pressed| Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        ui.frame(vec![Event::PointerMoved(a)]);
        ui.frame(vec![mouse(a, true)]);
        ui.frame(vec![Event::PointerMoved(a + egui::vec2(14., 0.))]);
        ui.frame(vec![Event::PointerMoved(b)]);
        ui.frame(vec![mouse(b, false)]);
    };
    drag(&mut ui, "寄送預約確認通知", "移動 #102");
    ui.sees("已移動 #103");
    let order: Vec<_> = client
        .board(None)
        .unwrap()
        .0
        .items
        .iter()
        .map(|i| i.id)
        .collect();
    assert!(order.iter().position(|&id| id == 103) < order.iter().position(|&id| id == 102));
    drag(&mut ui, "[FE] 時段選擇器", "移動 #102");
    ui.sees("已移動 #202");
    assert_eq!(client.inspect(202).unwrap().item.parent, Some(102));
    assert_eq!(client.inspect(101).unwrap().item.revision, 3);
}

#[test]
fn status_lanes_link_the_same_parent_and_advance_after_offline_creation() {
    let (_dir, mut ui) = BoardWindow::given();
    ui.click("狀態看板");
    ui.sees("本期無 Task");
    ui.sees("Active");
    ui.sees("Closed");
    ui.button("Task  #202");
    ui.sees("查看上層 #101");
    ui.click("回到看板");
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
    ui.click("進階 JSON");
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

#[test]
fn a_draft_survives_a_cancelled_exit_and_preview_does_not_create_anything() {
    let (dir, mut ui) = BoardWindow::given();
    ui.click("快速開 Task  #102");
    ui.replace("統一指派", "test@example.test");
    ui.click("套用至所有列");
    ui.click("回到看板");
    ui.button("繼續編輯");
    ui.click("預覽 Task");
    ui.sees("指派給  test@example.test");
    ui.sees("新增 2");
    ui.click("回到看板");
    ui.button("捨棄草稿");
    ui.sees("快速開 Task  #102");
    let profile = Profile::open(Some(dir.path().into())).unwrap();
    let mut client = profile.connection().unwrap().open().unwrap();
    assert!(client.parent(102).unwrap().children.is_empty());
}

#[test]
fn story_and_bug_open_details_and_comments_without_starting_a_task_draft() {
    let (dir, mut ui) = BoardWindow::given();
    ui.button("查看 #101");
    ui.sees("顧客選擇日期後");
    ui.sees("驗收條件");
    ui.sees("已補上額滿提示");
    ui.button("快速開 Task  #101");
    ui.click("預覽 Task");
    ui.sees("返回修改");
    mouse_back(&mut ui);
    ui.sees("預覽 Task");
    mouse_back(&mut ui);
    ui.sees("驗收條件");
    ui.sees("已補上額滿提示");
    ui.click("查看 #202");
    ui.sees("依本地時間排列時段");
    ui.click("返回 #101");
    ui.sees("驗收條件");
    ui.click("回到看板");
    ui.button("查看 #102");
    ui.sees("重現步驟");
    ui.sees("重新整理後仍可重現");
    ui.click("回到看板");
    assert!(!dir.path().join("azure.mock.json").exists());
}

fn mouse_back(ui: &mut impl Controls) {
    for pressed in [true, false] {
        ui.frame(vec![Event::PointerButton {
            button: egui::PointerButton::Extra1,
            pos: egui::pos2(20., 20.),
            pressed,
            modifiers: egui::Modifiers::NONE,
        }]);
    }
}

#[test]
fn extra_mouse_button_uses_the_same_history_and_task_discard_guard() {
    let (_dir, mut ui) = BoardWindow::given();
    ui.button("查看 #101");
    ui.button("查看 #202");
    ui.sees("查看上層 #101");
    mouse_back(&mut ui);
    ui.sees("驗收條件");
    ui.keypress(egui::Key::ArrowLeft, egui::Modifiers::ALT);
    ui.button("快速開 Task  #102");
    ui.replace("統一指派", "new@example.test");
    mouse_back(&mut ui);
    ui.sees("繼續編輯");
    ui.button("捨棄草稿");
    ui.sees("快速開 Task  #101");
}

#[test]
fn a_workspace_retains_each_side_and_mouse_back_returns_to_the_last_view() {
    use super::{Screen, Worker, Workspace};
    let folder = tempfile::tempdir().unwrap();
    let worker = Worker::start(Workspace::open(folder.path()).unwrap());
    let mut ui = Screen::new(&worker);
    ui.click("建立範例產品");
    ui.click("工作流與觀察");
    ui.sees("建立工作流");
    ui.click("外部 Sprint");
    ui.input("搜尋", "取消預約");
    ui.button("查看 #102");
    ui.sees("重現步驟");
    ui.click("AI 工作區");
    ui.sees("建立工作流");
    ui.click("外部 Sprint");
    ui.sees("重現步驟");
    mouse_back(&mut ui);
    ui.sees("1 / 5 組");
    mouse_back(&mut ui);
    ui.sees("建立工作流");
    mouse_back(&mut ui);
    ui.sees("新增卡片");
    ui.click("外部 Sprint");
    ui.sees("1 / 5 組");
    ui.click("AI 工作區");
    ui.click("工作流與觀察");
    mouse_back(&mut ui);
    ui.sees("新增卡片");
    ui.click("外部 Sprint");
    ui.click("AI 工作區");
    mouse_back(&mut ui);
    ui.sees("1 / 5 組");
}

#[test]
fn a_task_opens_from_its_parent_row_in_read_only_details() {
    let (dir, mut ui) = BoardWindow::given();
    ui.button("Task  #202");
    ui.sees("直接子項  ·  0");
    ui.sees("查看上層 #101");
    ui.click("回到看板");
    ui.sees("快速開 Task  #101");
    assert!(!dir.path().join("azure.mock.json").exists());
}

#[test]
fn template_fields_round_trip_with_advanced_options_and_the_quick_task_preview() {
    let (folder, mut ui) = BoardWindow::given();
    let path = folder.path().join("templates.json");
    let initial = r#"[{"id":"svc","name":"維運","parentTypes":["Bug"],"tasks":[
        {"key":"review","title":"核對","tags":"QA","remainingWork":1.5,
         "activity":"Testing","description":"確認 {id}","assignedTo":""}]}]"#;
    std::fs::write(&path, initial).unwrap();
    ui.click("編輯範本");
    ui.replace("Task 標題 1", "檢查 {id}");
    ui.click("新增 Task 列");
    ui.replace("Task 標題 2", "補測");
    ui.replace("標籤 2", "BE");
    ui.click("進階 JSON");
    ui.click("表單編輯");
    ui.sees("檢查 {id}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), initial);
    ui.click("驗證並儲存範本");
    ui.sees("範本已儲存");
    let profile = Profile::open(Some(folder.path().into())).unwrap();
    let forms = profile.templates().unwrap();
    let first = &forms[0].tasks[0];
    assert_eq!(first.key, "review");
    assert_eq!(first.assigned_to.as_deref(), Some(""));
    assert_eq!(first.remaining_work, Some(1.5));
    assert_eq!(first.activity.as_deref(), Some("Testing"));
    assert_eq!(first.description.as_deref(), Some("確認 {id}"));
    assert_eq!(forms[0].tasks[1].assigned_to, None);
    ui.click("快速開 Task  #102");
    ui.click("預覽 Task");
    ui.sees("檢查 102");
    ui.sees("補測");
    assert!(!folder.path().join("azure.mock.json").exists());
}
