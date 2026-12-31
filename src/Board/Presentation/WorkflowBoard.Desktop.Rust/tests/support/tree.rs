//! Same-second names, hierarchy controls and invalid drops all go through
//! the real planner. No fixture mutates the database representation.
use super::*;

fn same_name(product_id: Uuid, item_id: Uuid, expected_revision: i32) -> backlog::Operation {
    backlog::Operation {
        product_id,
        operation_id: Uuid::new_v4(),
        actor: "local-owner".into(),
        request: backlog::Request {
            expected_revision,
            change: backlog::Change::Create(backlog::Create {
                item_id,
                kind: "Epic".into(),
                title: "候診通知".into(),
                ..Default::default()
            }),
        },
    }
}

#[test]
fn names_and_creation_order_survive_editing_and_sorting_cards_created_within_one_second() {
    use board_composition::desktop::Session;
    let (dir, work, id) = fixture();
    drop(work);
    let first = Uuid::new_v4();
    let second = Uuid::new_v4();
    let time = "2026-01-01T12:00:00.000Z";
    let plan = {
        let session = Session::open(dir.path()).unwrap();
        let planning = session.board().backlog();
        for (revision, item, at) in [
            (1, first, time),
            (2, second, "2026-01-01T12:00:00.999Z"),
            (3, Uuid::new_v4(), "2026-01-01T12:00:01.000Z"),
        ] {
            assert!(
                planning
                    .execute(&same_name(id, item, revision), at)
                    .unwrap()
                    .accepted
            );
        }
        planning.get(id).unwrap()
    };
    let worker = Worker::start(Workspace::open(dir.path()).unwrap());
    let mut ui = Screen::new(&worker);
    ui.sees("同秒第 1 筆");
    let titles = |ui: &Screen<'_>| {
        let mut rows = ui
            .nodes
            .iter()
            .filter_map(|(_, n)| {
                let name = Screen::name(n);
                (n.role() == Role::Button && name.starts_with("候診通知 · "))
                    .then(|| (n.bounds().unwrap().y0, name.to_owned()))
            })
            .collect::<Vec<_>>();
        rows.sort_by(|a, b| a.0.total_cmp(&b.0));
        rows.into_iter().map(|(_, s)| s).collect::<Vec<_>>()
    };
    let original = titles(&ui);
    assert_eq!(original.len(), 3);
    assert!(original[0].ends_with("建立（同秒第 1 筆）"));
    assert!(original[1].ends_with("建立（同秒第 2 筆）"));
    assert!(original[2].ends_with("建立"));
    ui.button(&original[0]);
    ui.button("編輯");
    let title = ui.field("標題");
    assert_eq!(
        ui.nodes
            .iter()
            .find(|(key, _)| *key == title)
            .unwrap()
            .1
            .value(),
        Some("候診通知")
    );
    ui.input("說明", "看診前十分鐘");
    ui.button("儲存卡片");
    ui.sees("待辦 5");
    ui.button("下移");
    ui.sees("待辦 6");
    let expected = [
        original[1].clone(),
        original[0].clone(),
        original[2].clone(),
    ];
    assert_eq!(titles(&ui), expected);
    ui.button("Sprint 排程");
    ui.sees("尚未排期 · 4 張卡");
    ui.button(&original[1]);
    ui.sees("Epic · 版本 3");
    ui.button("狀態看板");
    for name in &original {
        ui.sees(name);
    }
    drop(ui);
    drop(worker);

    let work = Workspace::open(dir.path()).unwrap();
    let after = work.plan(id).unwrap();
    assert_eq!(after.backlog.revision, 6);
    assert_eq!(after.calendar, plan.calendar);
    let a = &after.backlog.items[2];
    assert_eq!(a.id, first);
    assert_eq!(a.title, "候診通知");
    assert_eq!(a.description, "看診前十分鐘");
    assert_eq!(a.history, plan.backlog.items[1].history);
    assert_eq!(after.backlog.items[1], plan.backlog.items[2]);
    assert!(work.unfinished().unwrap().is_empty());
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    ui.sees("同秒第 2 筆");
    assert_eq!(titles(&ui), expected);
}

#[test]
fn dropping_on_a_different_level_never_submits_an_operation() {
    let dir = tempfile::tempdir().unwrap();
    let worker = Worker::start(Workspace::open(dir.path()).unwrap());
    let mut ui = Screen::new(&worker);
    ui.create_example();
    ui.sees("清單 7 / 7 張");
    let id = ui.window.selected.unwrap();
    let before = worker
        .schedule(move |w| w.plan(id).unwrap())
        .recv()
        .unwrap();
    ui.drag_row("整理門診時段與剩餘名額", "線上掛號");
    ui.sees("只能移至同一父項目下的另一張卡之前。");
    drop(ui);
    drop(worker);
    let work = Workspace::open(dir.path()).unwrap();
    assert_eq!(work.plan(id).unwrap(), before);
    assert!(work.unfinished().unwrap().is_empty());
    let db = rusqlite::Connection::open(dir.path().join("desktop-rust.sqlite")).unwrap();
    assert_eq!(
        db.query_row("SELECT count(*) FROM planning_operations", [], |row| row
            .get::<_, i32>(0))
            .unwrap(),
        before.backlog.revision + before.calendar.calendar_revision
    );
}

#[test]
fn collapse_expand_and_add_a_child_from_the_parent_row() {
    let dir = tempfile::tempdir().unwrap();
    let worker = Worker::start(Workspace::open(dir.path()).unwrap());
    let mut ui = Screen::new(&worker);
    ui.create_example();
    ui.sees("清單 7 / 7 張");
    ui.button("全部收合");
    ui.sees("清單 2 / 7 張");
    ui.button("全部展開");
    ui.sees("清單 7 / 7 張");
    ui.button("全部收合");
    ui.button("在「門診預約」下新增 Feature");
    ui.input("標題", "候補通知");
    ui.button("儲存卡片");
    ui.sees("待辦 11");
    ui.sees("Feature · 版本 11");
    ui.sees("上層 · Epic · 門診預約");
    let id = ui.window.selected.unwrap();
    drop(ui);
    drop(worker);
    let work = Workspace::open(dir.path()).unwrap();
    let b = work.plan(id).unwrap().backlog;
    assert_eq!(b.revision, 11);
    let added = b.items.last().unwrap();
    assert_eq!((&*added.kind, &*added.title), ("Feature", "候補通知"));
    assert_eq!(added.parent_id, Some(b.items[0].id));
}

#[test]
fn filtered_parent_with_no_visible_children_keeps_focus_on_arrow_right() {
    let dir = tempfile::tempdir().unwrap();
    let worker = Worker::start(Workspace::open(dir.path()).unwrap());
    let mut ui = Screen::new(&worker);
    ui.create_example();
    ui.sees("清單 7 / 7 張");
    ui.input("篩選待辦", "User Story");
    ui.sees("符合 2 張");
    ui.sees("清單 4 / 7 張");
    let story = ui.locate("查看本週可預約的時段", |node| {
        node.role() == Role::Button && Screen::name(node) == "查看本週可預約的時段"
    });
    ui.act(story, Action::Focus);
    ui.arrow(egui::Key::ArrowRight);
    ui.frame(vec![]);
    assert_eq!(ui.focus(), Some(story));
    ui.arrow(egui::Key::ArrowDown);
    ui.sees("直屬子項 0 · 已關閉 0");
    let sibling = ui.locate("訂閱候補通知", |n| n.is_selected() == Some(true));
    assert_eq!(ui.focus(), Some(sibling));
}

#[test]
fn dropping_before_the_next_sibling_does_not_change_the_source_version() {
    let dir = tempfile::tempdir().unwrap();
    let worker = Worker::start(Workspace::open(dir.path()).unwrap());
    let mut ui = Screen::new(&worker);
    ui.create_example();
    ui.sees("清單 7 / 7 張");
    let id = ui.window.selected.unwrap();
    let before = worker
        .schedule(move |w| w.plan(id).unwrap())
        .recv()
        .unwrap();
    // The first Story has nested Tasks between it and the next Story.
    ui.drag_row("查看本週可預約的時段", "訂閱候補通知");
    let after = worker
        .schedule(move |w| w.plan(id).unwrap())
        .recv()
        .unwrap();
    assert_eq!(after.backlog.revision, before.backlog.revision);
    assert_eq!(after, before);
}

#[test]
fn first_card_shortcuts_and_initial_lane_respect_the_required_parent() {
    let (dir, work, id) = usage::empty_product();
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    ui.sees("新增 Epic 開始分解需求");
    ui.button("新增 Epic");
    ui.sees("儲存卡片");
    ui.button("取消");
    ui.button("新增 Bug");
    ui.sees("實際行為");
    ui.button("取消");
    ui.button("連同上層新增 Story");
    ui.sees("新 Epic 名稱");
    ui.button("取消");
    ui.button("狀態看板");
    let kind = ui.locate("Epic", |n| n.role() == Role::ComboBox);
    ui.act(kind, Action::Click);
    ui.button("Feature");
    ui.sees("新增 Feature 前需要 Epic");
    ui.button("先新增 Epic");
    ui.sees("新增 Epic");
    ui.input("標題", "復健療程");
    ui.button("儲存卡片");
    ui.sees("Epic · 版本 1");
    ui.button("狀態看板");
    ui.button("＋ 新增 Feature");
    ui.sees("復健療程");
    ui.input("標題", "預約");
    ui.button("儲存卡片");
    ui.sees("Feature · 版本 2");
    ui.sees("上層 · Epic · 復健療程");
    ui.button("狀態看板");
    let kind = ui.locate("Feature", |n| n.role() == Role::ComboBox);
    ui.act(kind, Action::Click);
    ui.button("Task");
    ui.sees("新增 Task 前需要 User Story");
    ui.button("先新增 User Story");
    ui.input("標題", "看到下週的時段");
    ui.button("儲存卡片");
    ui.sees("User Story · 版本 3");
    ui.button("狀態看板");
    ui.button("＋ 新增 Task");
    ui.input("標題", "載入可預約清單");
    ui.button("儲存卡片");
    ui.sees("Task · 版本 4");
    drop(ui);
    drop(worker);
    let work = Workspace::open(dir.path()).unwrap();
    let plan = work.plan(id).unwrap();
    let b = plan.backlog;
    assert_eq!(b.revision, 4);
    assert_eq!(
        b.items.iter().map(|i| i.kind.as_str()).collect::<Vec<_>>(),
        ["Epic", "Feature", "User Story", "Task"]
    );
    for pair in b.items.windows(2) {
        assert_eq!(pair[1].parent_id, Some(pair[0].id));
    }
    assert!(work.unfinished().unwrap().is_empty());
}

#[test]
fn two_available_parents_require_a_choice_before_save() {
    let (dir, work, id) = fixture();
    let other = Uuid::new_v4();
    let op = same_name(id, other, 1);
    let receipt = work.submit_plan(&op).unwrap();
    assert!(receipt.accepted);
    work.confirm_plan(&op, &receipt).unwrap();
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    let kind = ui.locate("Epic", |n| n.role() == Role::ComboBox);
    ui.act(kind, Action::Click);
    ui.button("Feature");
    ui.button("＋ 新增卡片");
    ui.sees("先選擇此卡片所屬的 Epic");
    ui.input("標題", "簡訊");
    ui.locate("儲存卡片", |n| {
        n.role() == Role::Button && n.is_disabled()
    });
    let parent = ui.field("Epic");
    ui.act(parent, Action::Click);
    ui.click("候診通知 · ");
    ui.button("儲存卡片");
    ui.sees("上層 · Epic · 候診通知");
    drop(ui);
    drop(worker);
    let plan = Workspace::open(dir.path()).unwrap().plan(id).unwrap();
    assert_eq!(plan.backlog.items.last().unwrap().parent_id, Some(other));
    assert_eq!(plan.backlog.revision, 3);
}
