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
