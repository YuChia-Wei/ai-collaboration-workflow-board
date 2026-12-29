use super::*;

fn populated() -> (tempfile::TempDir, Workspace, Uuid, Vec<Uuid>) {
    let (dir, work, id) = usage::empty_product();
    let mut items = vec![];
    for n in 0..31 {
        let item = Uuid::new_v4();
        let op = backlog::Operation {
            product_id: id,
            operation_id: Uuid::new_v4(),
            actor: "local-owner".into(),
            request: backlog::Request {
                expected_revision: n,
                change: backlog::Change::Create(backlog::Create {
                    item_id: item,
                    kind: "Epic".into(),
                    title: format!("門診查詢 {n:02}"),
                    ..Default::default()
                }),
            },
        };
        let receipt = work.submit_plan(&op).unwrap();
        assert!(receipt.accepted);
        work.confirm_plan(&op, &receipt).unwrap();
        items.push(item);
    }
    publish(&work, id, 0, "v3");
    (dir, work, id, items)
}

#[test]
fn choosing_across_pages_and_search_keeps_the_correct_native_and_external_versions() {
    let (dir, work, id, items) = populated();
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    ui.size = egui::vec2(760., 510.);
    ui.click("工作流與觀察");
    ui.click("建立工作流");
    ui.input("工作名稱", "假日門診");
    ui.input("目的", "核對所有公開時段");
    ui.sees("第 1 / 4 頁");
    assert_eq!(
        ui.nodes
            .iter()
            .filter(|(_, n)| n.role() == Role::CheckBox)
            .count(),
        10
    );
    ui.click("門診查詢 00");
    for _ in 0..3 {
        ui.button("需求下一頁");
    }
    ui.sees("第 4 / 4 頁");
    ui.click("公告 v3");
    ui.click("門診查詢 30");
    ui.search("搜尋來源與標題", &items[15].to_string());
    ui.click("門診查詢 15");
    ui.sees("已選 4 / 30");
    ui.button("清除需求篩選");
    ui.sees("第 1 / 4 頁");
    ui.search("搜尋來源與標題", "不存在");
    ui.sees("沒有符合篩選的需求");
    ui.button("核對所選版本");
    ui.sees("核對選取的 4 項");
    ui.button("確認建立工作流");
    ui.sees("已固定 4 項");
    drop(ui);
    drop(worker);
    let work = Workspace::open(dir.path()).unwrap();
    let board = work.snapshot(id).unwrap();
    let pins = board.workflows[0]["pbis"].as_array().unwrap();
    assert_eq!(pins.len(), 4);
    assert_eq!(pins[0]["item_id"], items[0].to_string());
    assert_eq!(pins[1]["source_version"], "v3");
    assert_eq!(pins[1]["issue_id"], "sun");
    assert_eq!(pins[2]["item_id"], items[30].to_string());
    assert_eq!(pins[3]["item_id"], items[15].to_string());
    assert!(work.unfinished().unwrap().is_empty());
}

#[test]
fn removing_one_of_thirty_selections_enables_another_without_clearing_other_pages() {
    let (_dir, work, _id, _) = populated();
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    ui.click("工作流與觀察");
    ui.click("建立工作流");
    ui.input("工作名稱", "臨時門診");
    ui.input("目的", "挑選對應報表");
    for n in 0..30 {
        if n > 0 && n % 10 == 0 {
            ui.button("需求下一頁");
        }
        ui.click(&format!("門診查詢 {n:02}"));
    }
    ui.sees("已選 30 / 30");
    ui.button("需求下一頁");
    ui.sees("已達選取上限");
    assert!(ui.nodes.iter().any(|(_, n)| n.role() == Role::CheckBox
        && Screen::name(n).contains("公告 v3")
        && n.is_disabled()));
    ui.button("需求上一頁");
    ui.click("門診查詢 23");
    ui.sees("已選 29 / 30");
    ui.button("需求下一頁");
    ui.click("公告 v3");
    ui.button("核對所選版本");
    ui.sees("核對選取的 30 項");
    ui.sees("公告 v3");
    assert!(
        !ui.nodes
            .iter()
            .any(|(_, n)| Screen::name(n).contains("門診查詢 23"))
    );
    ui.button("取消編輯");
    ui.sees("尚未建立工作流");
    assert_eq!(
        worker
            .schedule(|w| w.unfinished().unwrap().len())
            .recv()
            .unwrap(),
        0
    );
}

#[test]
fn a_long_unscheduled_list_can_be_paged_and_opened_after_searching_for_the_last_card() {
    let (dir, work, id, items) = populated();
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    ui.size = egui::vec2(760., 510.);
    ui.button("Sprint 排程");
    ui.sees("尚未排期 · 31 張卡");
    ui.sees("第 1 / 4 頁");
    ui.sees("門診查詢 00");
    assert!(
        !ui.nodes
            .iter()
            .any(|(_, n)| Screen::name(n) == "門診查詢 30")
    );
    ui.button("排程下一頁");
    ui.sees("門診查詢 15");
    ui.search("搜尋排程卡片", "門診查詢 30");
    ui.sees("符合 1 / 31 張");
    ui.button("門診查詢 30");
    ui.sees("Epic · 版本 31");
    ui.button("Sprint 排程");
    ui.sees("符合 1 / 31 張");
    ui.button("清除排程篩選");
    ui.sees("第 1 / 4 頁");
    ui.search("搜尋排程卡片", &items[15].to_string());
    ui.sees("符合 1 / 31 張");
    ui.button("門診查詢 15");
    ui.sees("Epic · 版本 16");
    drop(ui);
    drop(worker);
    let work = Workspace::open(dir.path()).unwrap();
    let plan = work.plan(id).unwrap();
    assert_eq!(plan.backlog.revision, 31);
    assert_eq!(plan.calendar.calendar_revision, 0);
    assert!(work.unfinished().unwrap().is_empty());
}
