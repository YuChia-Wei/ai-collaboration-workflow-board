use super::*;
use serde_json::json;

fn link(work: &Workspace, id: Uuid, workflow: &str, payload: serde_json::Value) {
    let command = Intent::Link {
        product: id,
        workflow: workflow.into(),
        operation: Uuid::new_v4().to_string(),
        payload,
    };
    let receipt = work.submit(&command).unwrap();
    assert_eq!(receipt["accepted"], true, "{receipt}");
    work.acknowledge(&command, &receipt).unwrap();
}

fn revise(work: &Workspace, id: Uuid, item: Uuid) {
    let edit=backlog::Operation{
        product_id:id,operation_id:Uuid::new_v4(),actor:"local-owner".into(),
        request:serde_json::from_value(json!({"type":"edit","expectedRevision":1,
            "data":{"itemId":item,"title":"假日排班","description":"","relatedStoryId":null,"expectedBehavior":"","actualBehavior":""}})).unwrap()
    };
    let r = work.submit_plan(&edit).unwrap();
    assert!(r.accepted);
    work.confirm_plan(&edit, &r).unwrap();
}

#[test]
fn both_directions_keep_the_right_card_and_same_name_work_after_another_window_unlinks() {
    let (dir, work, id) = fixture();
    let item = work.plan(id).unwrap().backlog.items[0].id;
    let pin = json!({"source":"native","item_id":item,"source_version":"1"});
    for (name, goal) in [("first", "核對時段"), ("second", "聯繫院方")] {
        link(
            &work,
            id,
            name,
            json!({"type":"workflow.create","expectedRevision":0,"title":"門診","goal":goal,"pbis":[pin]}),
        );
    }
    revise(&work, id, item);
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    ui.button("假日排班");
    ui.sees("支援這張卡的工作流 2 筆");
    ui.sees("固定版本 1 · 目前版本 2");
    ui.button("開啟工作流 · 門診（同名第 2 筆）");
    ui.sees("聯繫院方");
    ui.sees("已固定 1 項");
    ui.button("返回需求 · 假日排班");
    ui.sees("支援這張卡的工作流 2 筆");
    worker
        .schedule(move |work| {
            link(
                work,
                id,
                "first",
                json!({"type":"workflow.unlink","expectedRevision":1,"pbis":[pin]}),
            )
        })
        .recv()
        .unwrap();
    ui.button("開啟工作流 · 門診（同名第 1 筆）");
    ui.sees("核對時段");
    ui.sees("已固定 0 項");
    ui.sees("這份工作已不再關聯原需求");
    ui.button("返回需求 · 假日排班");
    ui.sees("支援這張卡的工作流 1 筆");
    ui.button("開啟工作流 · 門診");
    ui.sees("聯繫院方");
    ui.button("返回工作流");
    ui.sees("門診 · first");
    ui.sees("門診 · second");
    ui.button("開啟需求 · 假日排班");
    ui.sees("Epic · 版本 2");
    ui.sees("支援這張卡的工作流 1 筆");
    drop(ui);
    drop(worker);
    let work = Workspace::open(dir.path()).unwrap();
    let snap = work.snapshot(id).unwrap();
    assert_eq!(snap.plan.backlog.revision, 2);
    assert_eq!(snap.workflows[0]["revision"], 2);
    assert_eq!(snap.workflows[1]["revision"], 1);
    assert_eq!(snap.workflows[1]["pbis"][0]["title"], "排班");
    assert!(work.intents(id).unwrap().is_empty());
}

#[test]
fn quick_creation_returns_to_the_original_card_without_double_linking() {
    let (dir, work, id) = fixture();
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    usage::quick(&mut ui);
    drop(ui);
    drop(worker);
    usage::check_quick(dir.path(), id);
}

#[test]
fn the_card_has_changed_before_a_quick_form_is_loaded() {
    let (dir, work, id) = fixture();
    let item = work.plan(id).unwrap().backlog.items[0].id;
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    ui.button("排班");
    ui.sees("支援這張卡的工作流 0 筆");
    worker
        .schedule(move |w| revise(w, id, item))
        .recv()
        .unwrap();
    ui.button("從此卡建立工作流");
    ui.sees("原先選取的需求已變更");
    ui.sees("先前選取");
    ui.sees("版本 1");
    assert!(
        !ui.nodes()
            .iter()
            .any(|(_, n)| Screen::name(n) == "核對所選版本" && !n.is_disabled())
    );
    ui.input("工作名稱", "核對排班");
    ui.input("目的", "請院方確認新版");
    ui.click("清除舊選取");
    ui.sees("已選 0 / 30");
    assert!(
        !ui.nodes()
            .iter()
            .any(|(_, n)| Screen::name(n) == "核對所選版本" && !n.is_disabled())
    );
    ui.click("假日排班");
    ui.button("核對所選版本");
    ui.sees("版本 2");
    ui.button("確認建立工作流");
    ui.sees("已建立工作流並關聯 1 項需求");
    ui.button("返回需求 · 假日排班");
    ui.sees("支援這張卡的工作流 1 筆");
    drop(ui);
    drop(worker);
    let work = Workspace::open(dir.path()).unwrap();
    let snap = work.snapshot(id).unwrap();
    assert_eq!(snap.workflows.len(), 1);
    assert_eq!(snap.workflows[0]["pbis"][0]["source_version"], "2");
    assert_eq!(snap.workflows[0]["title"], "核對排班");
    assert_eq!(snap.workflows[0]["history"].as_array().unwrap().len(), 1);
    assert!(work.intents(id).unwrap().is_empty());
}

#[test]
fn retry_of_a_previously_interrupted_quick_create_finishes_the_same_dialog() {
    interrupt(false);
}

#[test]
fn another_windows_decision_must_not_complete_the_current_draft() {
    interrupt(true);
}

fn interrupt(another: bool) {
    let (dir, work, id) = fixture();
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    ui.button("排班");
    ui.button("從此卡建立工作流");
    ui.input("工作名稱", "復原輪班");
    ui.input("目的", "測試回條");
    ui.button("核對所選版本");

    if another {
        worker.schedule(move|work|{
            let request=Intent::Link{
                product:id,workflow:"prior".into(),operation:"other".into(),
                payload:json!({"type":"workflow.create","expectedRevision":0,"title":"復原輪班","goal":"另一個視窗","pbis":[]})
            };
            assert_eq!(work.submit(&request).unwrap()["accepted"],true);
        }).recv().unwrap();
    }
    let db = rusqlite::Connection::open(dir.path().join("desktop-rust.sqlite")).unwrap();
    db.execute_batch(
        "CREATE TRIGGER fail_link BEFORE INSERT ON collaboration_workflows
        BEGIN SELECT RAISE(ABORT,'interrupt once before commit'); END",
    )
    .unwrap();
    ui.button("確認建立工作流");
    if another {
        ui.sees("2 筆待確認 · 需求關聯");
        ui.sees("操作 other");
        ui.button("查詢原回條");
    }
    ui.sees("1 筆待確認 · 需求關聯");
    assert!(
        ui.nodes
            .iter()
            .all(|(_, n)| Screen::name(n) != "需求規劃" || n.is_disabled())
    );
    let original = worker
        .schedule(move |work| {
            assert_eq!(
                work.snapshot(id).unwrap().workflows.len(),
                usize::from(another)
            );
            let pending = work.intents(id).unwrap();
            assert_eq!(pending.len(), 1);
            assert!(work.lookup(&pending[0]).unwrap().is_none());
            pending[0].clone()
        })
        .recv()
        .unwrap();
    db.execute_batch("DROP TRIGGER fail_link").unwrap();
    drop(db);
    ui.button("查詢原回條");
    ui.sees("查無回條");
    ui.button("原樣重送");
    ui.sees("已建立工作流並關聯 1 項需求");
    ui.click("技術資訊");
    ui.sees(&original.target().unwrap().1);
    ui.button("開啟工作流 · 復原輪班");
    ui.sees("已固定 1 項");
    assert!(
        !ui.nodes
            .iter()
            .any(|(_, n)| Screen::name(n) == "確認建立工作流")
    );
    drop(ui);
    drop(worker);
    let work = Workspace::open(dir.path()).unwrap();
    let receipt = work.lookup(&original).unwrap().unwrap();
    assert_eq!(receipt["accepted"], true);
    assert_eq!(receipt["revision"], 1);
    assert!(work.intents(id).unwrap().is_empty());
    assert_eq!(
        work.snapshot(id).unwrap().workflows.len(),
        1 + usize::from(another)
    );
}

#[test]
fn project_groups_keep_the_historical_version_after_replacement_and_unlink() {
    let (dir, work, id) = fixture();
    let at = now();
    let observe = move |work: &Workspace, revision: i32, items: Vec<ObservedPbi>| {
        let command = Intent::Observe(Operation {
            product_id: id,
            operation_id: Uuid::new_v4(),
            expected_revision: revision,
            actor: "local-owner".into(),
            change: Observation {
                coverage: "complete".into(),
                observed_at: Some(now()),
                pbis: items,
            }
            .into(),
        });
        let receipt = work.submit(&command).unwrap();
        assert_eq!(receipt["accepted"], true);
        work.acknowledge(&command, &receipt).unwrap();
    };
    let card = ObservedPbi {
        repository_id: "site".into(),
        issue_id: "sun".into(),
        number: 7,
        title: "門診輪班".into(),
        issue_state: "open".into(),
        project_status: Some("準備中".into()),
        source_version: "v1".into(),
        observed_at: at,
    };
    let peer = ObservedPbi {
        repository_id: "mobile".into(),
        project_status: None,
        issue_state: "closed".into(),
        ..card.clone()
    };
    observe(&work, 0, vec![peer, card.clone()]);
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    ui.button("工作流與觀察");
    ui.click("外部觀察 · 完整 · 2 筆");
    ui.sees("Project · 準備中");
    ui.sees("Issue · closed");
    ui.sees("門診輪班 · v1");
    ui.button("查看外部需求 · site #7 · 門診輪班");
    ui.sees("site / sun #7");
    ui.sees("支援這個議題的工作流 0 筆");
    ui.button("從此議題建立工作流");
    ui.sees("已選 1 / 30");
    ui.input("工作名稱", "更新診所公告");
    ui.input("目的", "比對原班表");
    ui.button("核對所選版本");
    ui.sees("觀察 · site / sun #7");
    ui.button("確認建立工作流");
    ui.sees("已建立工作流並關聯 1 項需求");
    ui.button("開啟工作流 · 更新診所公告");
    ui.sees("已固定 1 項");
    worker
        .schedule(move |work| {
            observe(
                work,
                1,
                vec![ObservedPbi {
                    title: "週日輪班".into(),
                    source_version: "v2".into(),
                    ..card
                }],
            );
        })
        .recv()
        .unwrap();
    ui.button("返回外部需求 · site #7");
    ui.sees("週日輪班");
    ui.sees("固定版本 v1 · 目前版本 v2");
    ui.sees("支援這個議題的工作流 1 筆");
    ui.button("開啟工作流 · 更新診所公告");
    ui.button("解除關聯");
    ui.click("觀察 · site / sun #7");
    ui.button("核對所選版本");
    ui.button("確認解除關聯");
    ui.sees("已固定 0 項");
    ui.sees("這份工作已不再關聯原需求");
    worker
        .schedule(move |work| observe(work, 2, vec![]))
        .recv()
        .unwrap();
    ui.button("返回外部需求 · site #7");
    ui.sees("目前觀察沒有此議題");
    ui.sees("支援這個議題的工作流 0 筆");
    ui.sees("建立 · 更新診所公告 · 修訂 1");
    ui.sees("解除 · 更新診所公告 · 修訂 2");
    ui.sees("門診輪班  ·  觀察 · site / sun #7  ·  版本 v1");
    assert!(
        !ui.nodes
            .iter()
            .any(|(_, n)| Screen::name(n) == "從此議題建立工作流")
    );
    ui.button("返回工作流");
    ui.sees("完整 · 0 筆");
    ui.sees("僅在歷史出現");
    ui.sees("工作流保存 · 門診輪班 · v1");
    ui.button("查看外部需求 · site #7 · 門診輪班");
    ui.sees("目前觀察沒有此議題");
    drop(ui);
    drop(worker);
    let work = Workspace::open(dir.path()).unwrap();
    let snap = work.snapshot(id).unwrap();
    assert_eq!(snap.catalog.revision, 3);
    assert!(snap.catalog.observation.pbis.is_empty());
    assert_eq!(snap.workflows.len(), 1);
    let h = &snap.workflows[0]["history"];
    assert_eq!(h[0]["pbis"][0]["source_version"], "v1");
    assert_eq!(h[0]["pbis"][0]["repository_id"], "site");
    assert_eq!(h[1]["pbis"], h[0]["pbis"]);
    assert!(work.unfinished().unwrap().is_empty());
}

fn extra(work: &Workspace, name: &str) -> Uuid {
    let id = Uuid::new_v4();
    assert!(
        work.change(&Change {
            product_id: id,
            action: ProductAction::Create,
            request: Request {
                operation_id: Uuid::new_v4(),
                expected_revision: 0,
                name: name.into()
            }
        })
        .unwrap()
        .accepted
    );
    link(
        work,
        id,
        "draft",
        json!({"type":"workflow.create","expectedRevision":0,"title":"尚未開始","goal":"稍後處理","pbis":[]}),
    );
    id
}

#[test]
fn a_broken_overview_does_not_hide_another_products_active_work_or_understate_its_count() {
    let (dir, work, id) = fixture();
    let worker = Worker::start(work);
    let mut ui = active_screen(&worker, id);
    ui.button("新增決策");
    ui.input("待決問題", "是否擴大門診");
    ui.button("確認新增決策");
    ui.sees("是否擴大門診");
    ui.button("標示受阻");
    ui.input("原因", "尚未定案");
    ui.input("已完成", "初步調查");
    ui.input("待處理", "公告");
    ui.input("下一步", "等候院方回覆");
    ui.button("確認標示受阻");
    ui.sees("等候院方回覆");
    let peer=worker.schedule(move |w|{
        link(w,id,"draft",json!({"type":"workflow.create","expectedRevision":0,"title":"尚未開始","goal":"稍後處理","pbis":[]}));
        extra(w,"門診")
    }).recv().unwrap();
    let ready = worker
        .schedule(move |w| w.snapshot(id).unwrap())
        .recv()
        .unwrap();
    let db = rusqlite::Connection::open(dir.path().join("desktop-rust.sqlite")).unwrap();
    let saved: String = db
        .query_row(
            "SELECT state FROM collaboration_workflows WHERE product_id=?",
            [peer.to_string()],
            |row| row.get(0),
        )
        .unwrap();
    let replace = |body: &str| {
        assert_eq!(
            db.execute(
                "UPDATE collaboration_workflows SET state=? WHERE product_id=?",
                rusqlite::params![body, peer.to_string()]
            )
            .unwrap(),
            1
        )
    };
    replace("{");
    ui.keypress(egui::Key::F5, egui::Modifiers::NONE);
    ui.sees("2 個");
    ui.button("工作總覽");
    ui.sees("統計僅涵蓋讀取成功的 1 / 2 個產品");
    ui.sees("工作流 2 筆 · 進行中 1 筆");
    ui.sees("讀取失敗，請重新整理");
    ui.sees("關聯 0 · 受阻 1 · 待決 1");
    ui.sees("受阻 · 查詢時段");
    ui.sees("待決 · 是否擴大門診");
    assert!(
        !ui.nodes
            .iter()
            .any(|(_, n)| Screen::name(n).contains("尚未開始"))
    );
    replace(&saved);
    drop(db);
    ui.keypress(egui::Key::F5, egui::Modifiers::NONE);
    ui.sees("已讀取 2 / 2 個產品");
    ui.sees("工作流 3 筆 · 進行中 1 筆");
    ui.sees("工作流 1 筆 · 進行中 0 筆");
    ui.button("繼續工作 · 週日門診");
    ui.sees("等候院方回覆");
    ui.sees("是否擴大門診");
    assert_eq!(ui.window.selected, Some(id));
    ui.button("工作總覽");
    ui.sees("已讀取 2 / 2 個產品");
    let key = peer.to_string();
    let short = format!("{}…{}", &key[..8], &key[32..]);
    ui.button(&format!("需求 · 門診 · {short}"));
    ui.sees("待辦 0");
    assert_eq!(ui.window.selected, Some(peer));
    ui.button("工作總覽");
    ui.sees("已讀取 2 / 2 個產品");
    ui.button(&format!("工作流 · 門診 · {short}"));
    ui.sees("尚未開始");
    ui.sees("稍後處理");
    assert_eq!(ui.window.selected, Some(peer));
    drop(ui);
    drop(worker);
    let w = Workspace::open(dir.path()).unwrap();
    assert_eq!(w.snapshot(id).unwrap(), ready);
    assert!(w.unfinished().unwrap().is_empty());
}

#[test]
fn a_switch_discards_in_flight_overview_and_a_new_scan_reads_all_batches() {
    let (_dir, work, id) = fixture();
    let mut peer = id;
    for i in 0..14 {
        peer = extra(&work, &format!("分院{i}"));
    }
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    ui.window.selected = Some(id);
    ui.sees("清單 1 / 1 張");
    let (release, block) = std::sync::mpsc::channel();
    let delayed = worker.schedule(move |_| block.recv_timeout(Duration::from_secs(10)));
    ui.button("工作總覽");
    ui.sees("已讀取 0 / 15 個產品");
    ui.click("分院13\n");
    assert_eq!(ui.window.selected, Some(peer));
    release.send(()).unwrap();
    delayed.recv().unwrap().unwrap();
    ui.sees("待辦 0");
    ui.button("工作總覽");
    ui.sees("已讀取 15 / 15 個產品");
    ui.sees("工作流 14 筆 · 進行中 0 筆");
    ui.sees("目前沒有進行中的工作。");
    ui.size = egui::vec2(760., 510.);
    ui.button("返回目前產品");
    ui.sees("待辦 0");
    ui.button("產品清單");
    ui.button("工作總覽");
    ui.sees("已讀取 15 / 15 個產品");
    ui.keypress(egui::Key::Escape, egui::Modifiers::NONE);
    ui.sees("待辦 0");
    assert_eq!(ui.window.selected, Some(peer));
    assert!(ui.focus.is_some_and(|f| {
        ui.nodes
            .iter()
            .any(|(id, n)| f == *id && Screen::name(n) == "變更產品名稱")
    }));
}

#[test]
fn workflow_lifecycle_groups_hide_actions_for_results_outside_the_search() {
    let (dir, work, id) = fixture();
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    usage::phases(&mut ui);
    drop(ui);
    drop(worker);
    usage::check_phases(dir.path(), id);
}

#[test]
fn a_nonfirst_page_still_opens_the_right_detail_after_a_refresh_and_a_filter_change() {
    let (_dir, work, id) = fixture();
    for i in 0..17 {
        link(
            &work,
            id,
            &format!("rota-{i:02}"),
            json!({"type":"workflow.create","expectedRevision":0,"title":"門診公告","goal":format!("說明 {i:02}"),"pbis":[]}),
        );
    }
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    ui.size = egui::vec2(760., 510.);
    ui.click("工作流與觀察");
    ui.sees("AI 工作面板");
    ui.sees("草稿 · 17 筆");
    ui.button("狀態看板");
    ui.sees("依清單");
    ui.sees("第 1 / 3 頁");
    ui.sees("說明 00");
    ui.button("草稿下一頁");
    ui.sees("第 2 / 3 頁");
    ui.sees("請從本頁選擇工作流");
    ui.button("草稿下一頁");
    ui.sees("第 3 / 3 頁");
    ui.button("門診公告 · rota-16");
    ui.sees("說明 16");
    ui.button("依清單");
    ui.sees("說明 16");
    ui.keypress(egui::Key::F5, egui::Modifiers::NONE);
    ui.sees("說明 16");
    ui.sees("第 3 / 3 頁");
    ui.button("草稿上一頁");
    ui.sees("第 2 / 3 頁");
    ui.search("篩選工作名稱或識別碼", "ROTA-05");
    ui.sees("草稿 · 1 筆");
    ui.button("門診公告 · rota-05");
    ui.sees("說明 05");
    ui.button("清除工作篩選");
    ui.sees("第 1 / 3 頁");
    ui.sees("說明 05");
    assert!(
        !ui.nodes
            .iter()
            .any(|(_, n)| Screen::name(n).contains("rota-16"))
    );
}
