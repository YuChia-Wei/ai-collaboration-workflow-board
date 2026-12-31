#![cfg(feature = "gui")]
use board_composition::{
    Operation, now, product_backlog as backlog,
    product_registry::{Action as ProductAction, Change, Request},
    source_observation::{Observation, ObservedPbi},
};
use board_desktop::{
    views,
    windows::{Task, Window, Worker},
    workspace::{Intent, RecordSet, Workspace},
};
use eframe::egui::{
    self, Context, Event, RawInput,
    accesskit::{Action, Node, NodeId, Role},
};
use std::time::{Duration, Instant};
use uuid::Uuid;
#[path = "support/transfer.rs"]
mod transfer;
use transfer::given_record;
#[path = "support/usage.rs"]
mod usage;
use usage::{Controls, fixture};
#[path = "support/replicas.rs"]
mod replicas;
#[path = "support/sprints.rs"]
mod sprints;

/// Drive the actual egui rendering entry by accessibility names, including labelled text fields.
struct Screen<'w> {
    worker: &'w Worker,
    window: Window,
    ctx: Context,
    nodes: Vec<(NodeId, Node)>,
    focus: Option<NodeId>,
    size: egui::Vec2,
    viewport: egui::ViewportId,
}
impl<'w> Screen<'w> {
    fn new(worker: &'w Worker) -> Self {
        let ctx = Context::default();
        ctx.enable_accesskit();
        let mut window = Window::default();
        window.send(worker, Task::Refresh);
        Self {
            worker,
            ctx,
            window,
            nodes: vec![],
            focus: None,
            size: egui::vec2(1300., 1240.),
            viewport: egui::ViewportId::ROOT,
        }
    }

    /// This click submits the product and a sequence of separately confirmed
    /// SQLite commands. Wait for the worker to drain those writes before the
    /// normal short control lookup starts, without spinning the renderer.
    fn create_example(&mut self) {
        self.click("建立範例產品");
        self.worker
            .schedule(|_| ())
            .recv_timeout(Duration::from_secs(45))
            .expect("example creation did not finish");
    }
}
impl Controls for Screen<'_> {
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
        let mut raw = RawInput {
            viewport_id: self.viewport,
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, self.size)),
            events,
            ..Default::default()
        };
        raw.viewports.entry(self.viewport).or_default();
        let out = self.ctx.run(raw, |ctx| {
            views::show(ctx, &mut self.window, self.worker);
        });
        let tree = out.platform_output.accesskit_update.unwrap();
        self.focus = Some(tree.focus);
        self.nodes = tree.nodes;
    }
}

fn publish(work: &Workspace, id: Uuid, rev: i32, version: &str) {
    let cmd = Intent::Observe(Operation {
        product_id: id,
        operation_id: Uuid::new_v4(),
        actor: "local-owner".into(),
        expected_revision: rev,
        change: Observation {
            coverage: "partial".into(),
            observed_at: Some(now()),
            pbis: vec![ObservedPbi {
                title: format!("公告 {version}"),
                repository_id: "site".into(),
                issue_id: "sun".into(),
                number: 7,
                issue_state: "open".into(),
                source_version: version.into(),
                observed_at: now(),
                project_status: None,
            }],
        }
        .into(),
    });
    let r = work.submit(&cmd).unwrap();
    assert_eq!(r["accepted"], true);
    work.acknowledge(&cmd, &r).unwrap()
}

#[test]
fn two_source_form_preserves_title_and_requires_reselection_after_a_competing_update() {
    let (dir, work, id) = fixture();
    publish(&work, id, 0, "v1");
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    ui.click("工作流與觀察");
    ui.click("建立工作流");
    ui.input("工作名稱", "確認週日預約");
    ui.input("目的", "核對時段");
    ui.click("排班");
    ui.click("公告 v1");
    ui.click("核對所選版本");
    ui.sees("核對選取的 2 項");
    worker
        .schedule(move |work| publish(work, id, 1, "v2"))
        .recv()
        .unwrap();
    ui.click("確認建立工作流");
    ui.sees("需求或觀察版本已更新");
    ui.click("清除舊選取");
    ui.sees("確認週日預約");
    ui.sees("已選 0 / 30");
    ui.click("排班");
    ui.search("搜尋來源與標題", "公告");
    ui.click("公告 v2");
    ui.click("核對所選版本");
    ui.click("確認建立工作流");
    ui.sees("已固定 2 項");
    ui.search("篩選工作名稱或識別碼", "週日");
    ui.click("解除關聯");
    ui.click("公告 v2");
    ui.click("核對所選版本");
    ui.click("確認解除關聯");
    ui.sees("已固定 1 項");
    drop(ui);
    drop(worker);
    let work = Workspace::open(dir.path()).unwrap();
    let snap = work.snapshot(id).unwrap();
    let saved = &snap.workflows[0];
    assert_eq!(saved["title"], "確認週日預約");
    assert_eq!(saved["revision"], 2);
    assert_eq!(saved["history"][0]["pbis"][1]["source_version"], "v2");
    assert!(work.intents(id).unwrap().is_empty());
}

#[test]
fn partial_observation_is_explicit_and_kept_across_restart() {
    let (dir, work, id) = fixture();
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    ui.click("工作流與觀察");
    ui.click("更新外部觀察");
    ui.input("倉庫識別碼", "hospital");
    ui.input("議題識別碼", "saturday");
    ui.input("議題標題", "六日休診");
    ui.input("來源版本", "v8");
    ui.click("核對清單");
    ui.sees("hospital / saturday");
    ui.click("確認替換清單");
    ui.sees("部分 · 1 筆可見，總數未確認");
    drop(ui);
    drop(worker);
    let work = Workspace::open(dir.path()).unwrap();
    let s = work.snapshot(id).unwrap();
    assert_eq!(s.catalog.revision, 1);
    assert_eq!(s.catalog.observation.pbis[0].title, "六日休診");
    assert_eq!(s.catalog.observation.coverage, "partial");
    assert!(work.unfinished().unwrap().is_empty());
}

#[test]
fn uncommitted_work_shows_a_query_before_the_retry_button() {
    let (dir, work, id) = fixture();
    let intent = Intent::Link {
        product: id,
        workflow: "sunday".into(),
        operation: "create-sunday".into(),
        payload: serde_json::json!({"type":"workflow.create","expectedRevision":0,"title":"週日門診","goal":"比對","pbis":[]}),
    };
    work.stage(&intent).unwrap();
    drop(work);
    let worker = Worker::start(Workspace::open(dir.path()).unwrap());
    let mut ui = Screen::new(&worker);
    ui.sees("create-sunday");
    assert!(
        !ui.nodes
            .iter()
            .any(|(_, n)| Screen::name(n).contains("原樣重送"))
    );
    ui.click("查詢原回條");
    ui.sees("查無回條");
    assert!(
        worker
            .schedule(move |w| w.snapshot(id).unwrap().workflows.is_empty())
            .recv()
            .unwrap()
    );
    ui.click("原樣重送");
    ui.sees("週日門診");
    drop(ui);
    drop(worker);
    let work = Workspace::open(dir.path()).unwrap();
    assert_eq!(work.lookup(&intent).unwrap().unwrap()["revision"], 1);
    assert!(work.unfinished().unwrap().is_empty());
}

fn active_screen(worker: &Worker, id: Uuid) -> Screen<'_> {
    worker.schedule(move|work|{
        let cmd=Intent::Link{product:id,workflow:"hours".into(),operation:"start".into(),
            payload:serde_json::json!({"type":"workflow.create","expectedRevision":0,"title":"週日門診","goal":"比對","pbis":[]})};
        let receipt=work.submit(&cmd).unwrap();
        work.acknowledge(&cmd,&receipt).unwrap();
    }).recv().unwrap();
    let mut ui = Screen::new(worker);
    ui.click("工作流與觀察");
    ui.click("建立計畫");
    ui.input("計畫原文", "核對門診表");
    ui.input("任務名稱", "查詢時段");
    ui.input("完成條件", "門診表已核");
    ui.click("確認編輯執行計畫");
    ui.click("開始工作流");
    ui.click("確認開始工作流");
    ui.click("認領任務");
    ui.click("確認認領任務");
    ui.sees("第 1 次承接");
    ui
}

#[test]
fn plan_claim_block_resume_decide_and_publish_result_from_native_controls() {
    let (dir, work, id) = fixture();
    let worker = Worker::start(work);
    let mut ui = active_screen(&worker, id);
    ui.click("回報進度");
    ui.input("最新進度", "已讀取公告");
    ui.input("證據摘要", "門診表可讀");
    ui.click("通過");
    ui.click("確認回報進度");
    ui.sees("最新進度 · 已讀取公告");
    ui.click("標示受阻");
    ui.input("原因", "缺少輸入");
    ui.input("已完成", "初稿");
    ui.input("待處理", "核對");
    ui.input("下一步", "取得最新版");
    ui.click("確認標示受阻");
    ui.sees("取得最新版");
    ui.click("解除阻礙");
    ui.input("解決方式", "收到更新");
    ui.click("確認解除阻礙");
    ui.click("認領任務");
    ui.click("確認認領任務");
    ui.sees("第 2 次承接");
    ui.click("新增決策");
    ui.input("待決問題", "是否公告");
    ui.click("決定前不能結案");
    ui.click("確認新增決策");
    ui.click("作成決策");
    ui.input("結論", "是");
    ui.input("決定理由", "資料已核對");
    ui.click("確認作成決策");
    ui.sees("資料已核對");
    ui.click("寫入文件");
    ui.input("文件識別碼", "notice");
    ui.click("成果文件");
    ui.input("文件原文", "週日開診");
    ui.click("確認寫入文件");
    ui.click("notice · 第 1 版");
    ui.sees("週日開診");
    ui.click("關閉文件");
    ui.click("完成任務");
    ui.input("成果摘要", "開診時間相符");
    ui.input("門診表已核", "院方確認");
    ui.click("notice · 第 1 版");
    ui.click("確認完成任務");
    ui.sees("成果 · 開診時間相符");
    ui.click("完成工作流");
    ui.input("結案摘要", "門診已公告");
    ui.click("確認完成工作流");
    ui.sees("工作成果 · 門診已公告");
    drop(ui);
    drop(worker);
    let work = Workspace::open(dir.path()).unwrap();
    let rev = work.snapshot(id).unwrap().workflows[0]["revision"]
        .as_i64()
        .unwrap();
    let detail = work.review(id, "hours", rev).unwrap();
    assert_eq!(detail["status"], "completed");
    assert_eq!(detail["assignments"][2]["ref"]["generation"], 2);
    assert_eq!(detail["tasks"][0]["progress"]["actor"]["kind"], "human");
    assert_eq!(
        detail["tasks"][0]["result"]["actor"]["subject_id"],
        "local-owner"
    );
    assert_eq!(
        detail["tasks"][0]["result"]["artifacts"][0]["ref"]["document_id"],
        "notice"
    );
    assert!(work.review(id, "hours", rev - 1).is_err());
    assert!(work.unfinished().unwrap().is_empty());
}

#[test]
fn completion_can_cite_prior_evidence_without_changing_its_content_or_observation_time() {
    let (dir, work, id) = fixture();
    let worker = Worker::start(work);
    let mut ui = active_screen(&worker, id);
    ui.click("回報進度");
    ui.input("最新進度", "讀回院方公告");
    ui.input("證據摘要", "門診表可讀");
    ui.click("通過");
    ui.input("證據識別碼", "audit-42");
    ui.input("觀察時間", "2026-01-02T10:30:00");
    ui.sees("請使用 UTC 格式");
    assert!(
        ui.nodes
            .iter()
            .any(|(_, n)| Screen::name(n) == "確認回報進度" && n.is_disabled())
    );
    ui.frame(vec![Event::Text(".000Z".into())]);
    ui.input("證據限制（選填）", "只有平日");
    ui.click("確認回報進度");
    ui.sees("證據 · 通過 · 門診表可讀");
    ui.sees("audit-42 · 2026-01-02T10:30:00.000Z");
    ui.sees("限制 · 只有平日");
    ui.click("完成任務");
    ui.input("成果摘要", "平日已確認");
    ui.input("門診表已核", "可核對開診時段");
    ui.click("引用已存證據");
    ui.click("audit-42 · 通過 · 門診表可讀");
    ui.input("證據摘要", "另有營業時間");
    ui.click("填入現在時間");
    ui.click("引用新證據");
    ui.click("確認完成任務");
    ui.sees("成果 · 平日已確認");
    drop(ui);
    drop(worker);
    let work = Workspace::open(dir.path()).unwrap();
    let view = work.review(id, "hours", 6).unwrap();
    let proof = &view["evidence"];
    assert_eq!(proof.as_array().unwrap().len(), 2);
    assert_eq!(
        proof[0],
        serde_json::json!({
            "id":"audit-42", "summary":"門診表可讀", "outcome":"passed",
            "observed_at":"2026-01-02T10:30:00.000Z","artifact_refs":[],"limitations":["只有平日"]
        })
    );
    assert!(Uuid::parse_str(proof[1]["id"].as_str().unwrap()).is_ok());
    assert!(board_composition::timestamp(
        proof[1]["observed_at"].as_str().unwrap()
    ));
    let task = &view["tasks"][0];
    assert_eq!(
        task["progress"]["evidence_ids"],
        serde_json::json!(["audit-42"])
    );
    let result = &task["result"];
    assert_eq!(
        result["criterion_results"][0]["evidence_ids"],
        serde_json::json!(["audit-42"])
    );
    assert_eq!(result["evidence"], serde_json::json!([proof[1]]));
    assert!(work.unfinished().unwrap().is_empty());
}

#[test]
fn a_conflicting_evidence_id_preserves_the_draft_and_both_actions_at_compact_width() {
    let (dir, work, id) = fixture();
    let worker = Worker::start(work);
    let mut ui = active_screen(&worker, id);
    for summary in ["首次觀察", "另一筆觀察"] {
        ui.click("回報進度");
        ui.input("最新進度", summary);
        ui.input("證據摘要", summary);
        ui.input("證據識別碼", "note-1");
        ui.size = egui::vec2(634., 425.);
        let confirm = ui.point("確認回報進度");
        let cancel = ui.point("取消編輯");
        assert!(
            (confirm.y - cancel.y).abs() < 1.
                && confirm.x < cancel.x
                && cancel.x < ui.size.x
                && cancel.y < ui.size.y
        );
        ui.click("確認回報進度");
        ui.size = egui::vec2(1120., 750.);
        if summary == "首次觀察" {
            ui.sees("最新進度 · 首次觀察");
        }
    }
    ui.sees("這個證據識別碼已有不同內容");
    ui.sees("另一筆觀察");
    ui.click("取消編輯");
    ui.sees("最新進度 · 首次觀察");
    drop(ui);
    drop(worker);
    let work = Workspace::open(dir.path()).unwrap();
    let view = work.review(id, "hours", 5).unwrap();
    assert_eq!(view["evidence"].as_array().unwrap().len(), 1);
    assert_eq!(view["evidence"][0]["summary"], "首次觀察");
    assert!(view["evidence"][0]["observed_at"].is_null());
    assert!(work.unfinished().unwrap().is_empty());
}

#[test]
fn released_task_keeps_its_plan_basis_while_another_task_is_added() {
    let (dir, work, id) = fixture();
    let worker = Worker::start(work);
    let mut ui = active_screen(&worker, id);
    ui.click("交回任務");
    ui.input("已完成", "查詢");
    ui.input("待處理", "發送");
    ui.input("下一步", "重讀");
    ui.click("確認交回任務");
    ui.sees("下一步 · 重讀");
    ui.click("暫停工作流");
    ui.input("原因", "院方修改");
    ui.click("確認暫停工作流");
    ui.click("修改計畫");
    ui.click("再加一項任務");
    ui.input("任務名稱", "通知病患");
    ui.input("完成條件", "通知已送出");
    ui.click("T1 · 查詢時段");
    ui.click("確認編輯執行計畫");
    ui.sees("T2 · 通知病患");
    ui.click("繼續工作流");
    ui.click("確認繼續工作流");
    ui.click("記錄檢查點");
    ui.input("目前觀察", "需要確認");
    ui.input("下一步", "打電話");
    ui.click("確認記錄檢查點");
    ui.sees("檢查點 · 需要確認");
    ui.click("工作交接");
    ui.input("已完成", "重新核對");
    ui.input("待處理", "撥打");
    ui.input("下一步", "按名冊聯絡");
    ui.click("確認工作交接");
    ui.sees("按名冊聯絡");
    drop(ui);
    drop(worker);
    let work = Workspace::open(dir.path()).unwrap();
    let rev = work.snapshot(id).unwrap().workflows[0]["revision"]
        .as_i64()
        .unwrap();
    let view = work.review(id, "hours", rev).unwrap();
    let tasks = &view["tasks"];
    assert_eq!(tasks[0]["claimable"], true);
    assert_eq!(tasks[0]["plan_basis"]["revision"], 1);
    assert_eq!(tasks[1]["claimable"], false);
    assert_eq!(tasks[1]["plan_basis"]["revision"], 2);
    assert_eq!(view["handoffs"].as_array().unwrap().len(), 2);
}

#[test]
fn delivery_requires_a_readback_in_the_selected_environment_and_links_back_to_the_card() {
    let (dir, work, id) = fixture();
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    usage::delivery(&mut ui);
    drop(ui);
    drop(worker);
    usage::check_delivery(dir.path(), id);

    // No explicit choice after a restart. The default environment is visible
    // and selected by ID even when the names or purposes are the same.
    let worker = Worker::start(Workspace::open(dir.path()).unwrap());
    let mut ui = Screen::new(&worker);
    ui.click("交付追蹤");
    for (name, artifact) in [
        ("正式站（prod）", "clinic:2.3.3"),
        ("驗收站（qa）", "clinic:2.3.4"),
    ] {
        if name.starts_with("驗收站") {
            ui.button(name);
        }
        ui.sees(&format!("最後讀回 · {artifact}"));
        let selected = ui
            .nodes()
            .iter()
            .find(|(_, n)| n.role() == Role::Button && Screen::name(n) == name)
            .unwrap();
        assert_eq!(selected.1.is_selected(), Some(true), "{name}");
    }
}

#[test]
fn delivery_reminders_target_the_feature_and_keep_the_deferral_on_both_snapshots() {
    let (dir, work, id) = fixture();
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    for label in ["查詢時段", "匯出清單"] {
        ui.button("排班");
        ui.click("新增 Feature");
        ui.input("標題", label);
        ui.click("儲存卡片");
        ui.sees(label);
        ui.sees("編輯");
    }
    ui.click("交付追蹤");
    for key in ["prod", "qa"] {
        ui.click("新增環境");
        ui.input("環境識別碼", key);
        ui.input("環境名稱", "門診");
        ui.click("確認環境設定");
        ui.sees(&format!("門診（{key}）"));
    }
    ui.click("建立交付草案");
    ui.input("產物與固定版本", "clinic:3");
    ui.input("收件人", "第一分院");
    ui.click("Feature · 查詢時段");
    ui.input("成果說明 · 查詢時段", "可查詢");
    ui.click("完整範圍 · 查詢時段");
    ui.click("Feature · 匯出清單");
    ui.input("成果說明 · 匯出清單", "匯出清單");
    ui.click("排除 · 匯出清單");
    ui.input("延期原因 · 匯出清單", "匯出格式待驗收");
    ui.click("納入 · 匯出清單");
    let outcome = ui.field("成果說明 · 匯出清單");
    assert_eq!(
        ui.nodes()
            .iter()
            .find(|(id, _)| *id == outcome)
            .unwrap()
            .1
            .value(),
        Some("匯出清單")
    );
    ui.click("排除 · 匯出清單");
    ui.click("核對交付範圍");
    ui.sees("完整 · 可查詢");
    ui.sees("排除 · 匯出格式待驗收");
    ui.click("確認交付草案");
    ui.click("登錄交付");
    ui.input("證據或原始紀錄位置", "院方已收件");
    ui.click("確認交付紀錄");
    ui.sees("已交付 · clinic:3");
    ui.click("依此範圍登錄部署");
    ui.click("嘗試成功");
    ui.input("證據或原始紀錄位置", "安裝日誌");
    ui.click("核對交付範圍");
    ui.sees("排除 · 匯出格式待驗收");
    ui.click("確認部署紀錄");
    ui.sees("尚待環境讀回");
    ui.click("記錄環境讀回");
    ui.input("實際讀回", "clinic:3");
    ui.input("證據或原始紀錄位置", "驗收站版本");
    ui.click("確認環境讀回");
    ui.sees("Feature · New");
    ui.sees("門診 · clinic:3（qa）");
    assert!(!ui.nodes().iter().any(
        |(_, node)| Screen::name(node).starts_with("查看需求 · 匯出")
            || Screen::name(node).starts_with("查看需求 · 排班")
    ));
    ui.click("門診（prod）");
    ui.sees("核對部署 0 項");
    ui.sees("交付未關單提醒");
    ui.search("按收件人篩選", "第二分院");
    ui.sees("沒有符合此收件人的交付紀錄");
    assert!(
        !ui.nodes()
            .iter()
            .any(|(_, n)| Screen::name(n).contains("未關單提醒"))
    );
    ui.click("清除收件人");
    ui.click("查看需求 · 查詢時段");
    ui.sees("編輯");
    ui.sees("新增 User Story");
    let saved = worker
        .schedule(move |w| w.snapshot(id).unwrap())
        .recv()
        .unwrap();
    let target = saved
        .plan
        .backlog
        .items
        .iter()
        .find(|i| i.title == "查詢時段")
        .unwrap();
    ui.sees(&target.id.to_string());
    ui.click("狀態看板");
    ui.locate("Feature", |n| n.role() == Role::ComboBox);
    ui.click("交付與部署狀態");
    ui.sees("已交付 · 1");
    ui.sees("已部署 · 0");
    ui.click("門診（qa）");
    ui.sees("已部署 · 1");
    ui.sees("尚未關閉 · 查詢時段");
    ui.search("篩選交付對象", "第二分院");
    ui.sees("已交付 · 0");
    ui.sees("已部署 · 1");
    assert!(
        !ui.nodes()
            .iter()
            .any(|(_, n)| Screen::name(n).contains("尚未關閉"))
    );
    ui.click("全部對象");
    ui.sees("尚未關閉 · 查詢時段");
    ui.click("已部署 · 尚未關閉 · 查詢時段");
    ui.sees("最後讀回 · clinic:3");
    ui.sees("已核對部署");
    ui.click("返回需求卡");
    ui.sees(&target.id.to_string());
    drop(ui);
    drop(worker);
    let after = Workspace::open(dir.path()).unwrap().snapshot(id).unwrap();
    assert_eq!(after, saved);
    assert_eq!(after.plan.backlog.revision, 3);
    assert_eq!(after.delivery.revision, 6);
    assert_eq!(
        after.delivery.handoffs[0].scope,
        after.delivery.attempts[0].scope
    );
    let delayed = &after.delivery.handoffs[0].scope[1];
    assert!(!delayed.included);
    assert_eq!(delayed.title, "匯出清單");
    assert_eq!(delayed.outcome, "匯出格式待驗收");
    assert_eq!(
        after
            .closure_reminders(None, None)
            .into_keys()
            .collect::<Vec<_>>(),
        [target.id]
    );
}

#[test]
fn delivery_board_rechecks_reminders_after_closing_and_reopening_the_card() {
    let (dir, work, id) = fixture();
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    usage::delivery(&mut ui);
    let before = worker
        .schedule(move |work| work.snapshot(id).unwrap())
        .recv()
        .unwrap();
    ui.click("狀態看板");
    ui.click("交付與部署狀態");
    ui.click("驗收站（qa）");
    ui.sees("尚未關閉 · 排班");
    for (target, revision) in [("Active", 2), ("Done", 3), ("Active", 4)] {
        ui.button(target);
        ui.input("轉換原因", "依實際驗收結果更新");
        ui.click("確認轉換");
        ui.sees(&format!("待辦 {revision}"));
        ui.sees("已部署 · 1");
        ui.sees("已交付 · 1");
        let button = ui.locate("已部署 · ", |n| {
            n.role() == Role::Button && Screen::name(n).ends_with("排班")
        });
        let label = Screen::name(&ui.nodes().iter().find(|(id, _)| *id == button).unwrap().1);
        assert_eq!(label.contains("尚未關閉"), target != "Done");
    }
    drop(ui);
    drop(worker);
    let work = Workspace::open(dir.path()).unwrap();
    let after = work.snapshot(id).unwrap();
    assert_eq!(after.delivery, before.delivery);
    assert_eq!(after.plan.backlog.revision, 4);
    assert_eq!(after.plan.backlog.items[0].status, "open");
    assert!(work.planning_pending(id).unwrap().is_empty());
    assert_eq!(after.closure_reminders(None, Some("qa")).len(), 1);
}

#[test]
fn delivery_board_refuses_to_join_a_new_snapshot_to_an_older_card_list() {
    let (_dir, work, id) = fixture();
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    ui.click("狀態看板");
    ui.sees("待辦 1");
    worker
        .schedule(move |w| {
            let op = backlog::Operation {
                product_id: id,
                operation_id: Uuid::new_v4(),
                actor: "local-owner".into(),
                request: backlog::Request {
                    expected_revision: 1,
                    change: backlog::Change::Create(backlog::Create {
                        item_id: Uuid::new_v4(),
                        title: "另一個視窗".into(),
                        kind: "Epic".into(),
                        ..Default::default()
                    }),
                },
            };
            let saved = w.submit_plan(&op).unwrap();
            assert!(saved.accepted);
            w.confirm_plan(&op, &saved).unwrap();
        })
        .recv()
        .unwrap();
    ui.click("交付與部署狀態");
    ui.sees("另一個視窗已更新待辦");
    assert!(
        !ui.nodes()
            .iter()
            .any(|(_, n)| Screen::name(n).starts_with("已部署 · "))
    );
    ui.keypress(egui::Key::F5, egui::Modifiers::NONE);
    ui.sees("待辦 2");
    ui.sees("已部署 · 0");
    ui.sees("已交付 · 0");
    assert!(
        !ui.nodes()
            .iter()
            .any(|(_, n)| Screen::name(n).starts_with("另一個視窗已更新待辦"))
    );
}

#[test]
fn delivery_drops_open_reviewable_forms_but_never_publish_or_move_the_card() {
    let (dir, work, id) = fixture();
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    ui.click("狀態看板");
    ui.click("交付與部署狀態");
    let draft = ui.center("已交付 · 0", Role::Label);
    let card = ui.center("排班", Role::Label);
    ui.drag(card, draft);
    ui.sees("交付草案");
    ui.sees("成果說明 · 排班");
    ui.input("成果說明 · 排班", "可檢視班表");
    ui.click("完整範圍 · 排班");
    ui.click("核對交付範圍");
    ui.sees("完整 · 可檢視班表");
    ui.click("取消編輯");
    ui.sees("尚無交付草案");
    ui.click("需求規劃");
    ui.sees("已交付 · 0");
    let deploy = ui.center("已部署 · 0", Role::Label);
    let card = ui.center("排班", Role::Label);
    ui.drag(card, deploy);
    ui.sees("尚未建立可用的環境");
    ui.input("環境識別碼", "qa");
    ui.input("環境名稱", "門診");
    ui.click("確認環境設定");
    ui.sees("部署紀錄");
    ui.sees("成果說明 · 排班");
    ui.sees("qa · 部署");
    ui.click("取消編輯");
    ui.sees("核對部署 0 項");
    ui.click("返回需求卡");
    ui.click("草擬交付");
    ui.sees("成果說明 · 排班");
    ui.click("取消編輯");
    ui.click("返回需求卡");
    ui.click("記錄此卡部署");
    ui.sees("qa · 部署");
    ui.click("取消編輯");
    ui.click("設為不適用部署");
    ui.click("確認部署適用性");
    ui.sees("允許部署");
    ui.click("返回需求卡");
    ui.click("記錄此卡部署");
    ui.sees("這張需求已設定為不需要部署");
    assert!(
        !ui.nodes()
            .iter()
            .any(|(_, n)| Screen::name(n) == "嘗試成功")
    );
    drop(ui);
    drop(worker);
    let work = Workspace::open(dir.path()).unwrap();
    let data = work.snapshot(id).unwrap();
    assert_eq!(data.plan.backlog.revision, 1);
    assert_eq!(data.plan.backlog.items[0].state_id, "new");
    assert_eq!(data.delivery.revision, 2);
    assert_eq!(data.delivery.environments.len(), 1);
    assert!(data.delivery.handoffs.is_empty());
    assert!(data.delivery.attempts.is_empty());
    assert!(!data.delivery.deployable(data.plan.backlog.items[0].id));
    assert!(work.intents(id).unwrap().is_empty());
}

#[test]
fn delivery_adding_an_environment_resumes_the_exact_draft_before_its_confirmation() {
    let (dir, work, id) = fixture();
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    ui.click("新增卡片");
    ui.input("標題", "候診提醒");
    ui.click("儲存卡片");
    ui.sees("待辦 2");
    ui.click("交付追蹤");
    ui.click("建立交付草案");
    ui.input("產物與固定版本", "clinic:4");
    ui.input("收件人", "林口");
    ui.click("Epic · 排班");
    ui.input("成果說明 · 排班", "可檢視班表");
    ui.click("完整範圍 · 排班");
    ui.click("Epic · 候診提醒");
    ui.click("排除 · 候診提醒");
    ui.input("延期原因 · 候診提醒", "院方尚未驗收");
    ui.click("核對交付範圍");
    ui.sees("完整 · 可檢視班表");
    ui.sees("排除 · 院方尚未驗收");
    ui.click("確認交付草案");
    ui.click("依此範圍登錄部署");
    ui.sees("尚未建立可用的環境");
    ui.input("環境識別碼", "qa");
    ui.input("環境名稱", "驗收");
    ui.click("確認環境設定");
    ui.sees("沿用交付版本 · clinic:4");
    ui.sees("延期 · 候診提醒 · 院方尚未驗收");
    assert!(
        !ui.nodes()
            .iter()
            .any(|(_, n)| Screen::name(n).starts_with("納入 · 候診提醒") && !n.is_disabled())
    );
    ui.click("嘗試成功");
    ui.input("證據或原始紀錄位置", "測試紀錄");
    ui.click("核對交付範圍");
    ui.sees("排除 · 院方尚未驗收");
    ui.click("確認部署紀錄");
    ui.click("記錄環境讀回");
    ui.input("實際讀回", "clinic:4");
    ui.input("證據或原始紀錄位置", "機台標籤");
    ui.click("確認環境讀回");
    ui.sees("完整交付 0 項　核對部署 1 項");
    assert!(
        !ui.nodes()
            .iter()
            .any(|(_, n)| Screen::name(n).contains("未關單提醒"))
    );
    ui.click("登錄交付");
    ui.sees("此草案已有部署紀錄，版本已鎖定");
    ui.input("證據或原始紀錄位置", "窗口確認");
    ui.click("確認交付紀錄");
    ui.sees("查看需求 · 排班");
    drop(ui);
    drop(worker);
    let work = Workspace::open(dir.path()).unwrap();
    let data = work.snapshot(id).unwrap();
    assert_eq!(data.plan.backlog.revision, 2);
    assert_eq!(data.delivery.revision, 5);
    assert_eq!(data.delivery.handoffs.len(), 1);
    let h = &data.delivery.handoffs[0];
    let a = &data.delivery.attempts[0];
    assert_eq!(a.handoff_id.as_ref(), Some(&h.handoff_id));
    assert_eq!(a.scope, h.scope);
    assert_eq!(a.artifact, h.artifact);
    assert_eq!(h.scope[1].outcome, "院方尚未驗收");
    assert!(!h.scope[1].included);
    assert_eq!(data.closure_reminders(None, None).len(), 1);
}

fn enter_path(ui: &mut Screen<'_>, label: &str, path: &std::path::Path) {
    ui.input(label, path.to_str().unwrap());
}

#[test]
fn human_history_and_portable_work_with_the_same_name_never_share_documents_or_revisions() {
    let (dir, work, id) = fixture();
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    ui.click("工作紀錄");
    given_record(&mut ui, false);
    ui.click("新增紀錄任務");
    ui.input("任務標題", "查閱");
    ui.click("確認新增紀錄任務");
    ui.click("變更任務狀態");
    ui.click("進行中");
    ui.click("確認變更任務狀態");
    ui.click("建立文件");
    ui.input("文件識別碼", "M1");
    ui.input("文件名稱", "門診公告");
    ui.input("文件原文", "公告初稿 🏥");
    ui.click("列為必要文件");
    ui.click("定稿");
    ui.click("確認建立文件");
    ui.click("修訂文件");
    ui.click("勘誤");
    ui.input("文件原文", "修正門診時間");
    ui.click("確認修訂文件");
    ui.click("核對第 1 版");
    ui.sees("公告初稿 🏥");
    ui.click("關閉原文");
    ui.click("變更任務狀態");
    ui.click("完成");
    ui.input("完成摘要", "公告已更新");
    ui.click("無發現事項");
    ui.click("確認變更任務狀態");
    ui.click("變更整體狀態");
    ui.click("完成");
    ui.input("完成摘要", "門診確認");
    ui.click("已處理發現事項");
    ui.click("確認變更整體狀態");
    ui.sees("門診確認");
    given_record(&mut ui, true);
    ui.sees("可攜盤點 · audit");
    drop(ui);
    drop(worker);
    let work = Workspace::open(dir.path()).unwrap();
    let personal = work.record_context(id, &RecordSet::Human, "audit").unwrap();
    let portable = work
        .record_context(id, &RecordSet::Portable("clinic".into()), "audit")
        .unwrap();
    assert_eq!(personal["workflow"]["status"], "completed");
    assert_eq!(personal["workflow"]["revision"], 7);
    assert_eq!(
        personal["workflow"]["documents"]["M1"]["revisions"][1]["relation"],
        "erratum"
    );
    assert_eq!(portable["workflow"]["revision"], 1);
    assert_eq!(portable["workflow"]["documents"], serde_json::json!({}));
    assert_eq!(work.namespaces(id).unwrap(), ["clinic"]);
}

#[test]
fn a_verified_export_can_be_previewed_cancelled_then_restored_before_saving_the_attachment() {
    let output = tempfile::tempdir().unwrap();
    let attachment = output.path().join("test.bin");
    let destination = output.path().join("export.json");
    let saved = output.path().join("saved.bin");
    std::fs::write(&attachment, [0, 13, 10, 255, 16]).unwrap();
    {
        let (_dir, work, _id) = fixture();
        let worker = Worker::start(work);
        let mut ui = Screen::new(&worker);
        transfer::export(&mut ui, &attachment, &destination, enter_path);
    }
    let (_dir, work, id) = fixture();
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    transfer::restore(&mut ui, &destination, &saved, enter_path, |_| {
        assert!(
            worker
                .schedule(move |w| w.namespaces(id).unwrap())
                .recv()
                .unwrap()
                .is_empty()
        );
    });
    assert_eq!(
        std::fs::read(attachment).unwrap(),
        std::fs::read(saved).unwrap()
    );
}

#[test]
fn partial_observations_keep_both_pinned_issues_and_the_open_local_card() {
    let (dir, work, id) = fixture();
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    usage::same_number_in_two_repositories(&mut ui);
    drop(ui);
    drop(worker);
    usage::check_observations(dir.path(), id);
}

#[test]
fn local_versions_pin_projected_tasks_and_keep_the_original_even_if_another_version_exists() {
    let (dir, work, id) = fixture();
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    usage::sources(&mut ui);
    drop(ui);
    drop(worker);
    usage::check_sources(dir.path(), id);
}

#[test]
fn replica_results_keep_their_document_and_filter_selection_in_sync() {
    use board_composition::source_archive::{Identity, Publication};
    let (_dir, work, id) = fixture();
    let card = serde_json::json!({"id":"r","title":"輪班檢查","description":"查核排班衝突",
        "status":"completed","owner_skill":"planner","dependencies":["fall"],
        "result":{"summary":"排班沒有重疊"}})
    .to_string();
    let files = [
        ("tasks/r.json".into(), card.into_bytes()),
        (
            "documents/report.md".into(),
            format!("{}檔案尾端", "輪班報告\n".repeat(633)).into_bytes(),
        ),
        ("documents/empty.txt".into(), Vec::new()),
    ]
    .into_iter()
    .chain((0..53).map(|i| (format!("attachments/reference-{i}.bin"), vec![42])))
    .collect();
    let intent = Intent::Publish(Box::new(
        Publication {
            product: id,
            operation: Uuid::new_v4(),
            identity: Identity {
                source: "roster".into(),
                workflow: "clinic".into(),
                version: "v1".into(),
            },
            title: "門診排班".into(),
            status: "completed".into(),
            expected: 0,
        }
        .prepare(files)
        .unwrap(),
    ));
    let receipt = work.submit(&intent).unwrap();
    assert_eq!(receipt["accepted"], true);
    work.acknowledge(&intent, &receipt).unwrap();
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    ui.click("來源檔案");
    ui.sees("查核排班衝突");
    ui.sees("排班沒有重疊");
    ui.sees("planner");
    ui.sees("fall");
    ui.click("檔案清單");
    ui.sees("共 56 筆");
    ui.search("搜尋檔名或路徑", "report");
    ui.sees("共 1 筆");
    ui.click("documents/report.md");
    ui.sees("已驗證原檔");
    ui.click("下一段");
    ui.sees("檔案尾端");
    ui.click("上一段");
    ui.sees("輪班報告");
    ui.keypress(egui::Key::Escape, egui::Modifiers::NONE);
    ui.click("清除檔名");
    ui.click("文件目錄");
    ui.sees("共 2 筆");
    ui.click("documents/empty.txt");
    ui.sees("這份檔案沒有內容");
    ui.click("關閉原檔");
    ui.click("來源看板");
    ui.sees("排班沒有重疊");
    ui.search("搜尋版本、來源或名稱", "no-such-work");
    ui.sees("沒有符合的工作");
    assert!(
        !ui.nodes
            .iter()
            .any(|(_, n)| Screen::name(n).contains("排班沒有重疊"))
    );
    ui.click("清除搜尋");
    ui.sees("排班沒有重疊");
}

#[test]
fn fixed_documents_are_read_only_and_reverified_before_saving() {
    use std::fs;
    let (_tmp, work, id) = fixture();
    let files = tempfile::tempdir().unwrap();
    let dataset = "a".repeat(40);
    let dir = files.path().join("datasets").join(&dataset);
    fs::create_dir_all(dir.join("blobs")).unwrap();
    let raw = "原文\r\n";
    let hash = board_wire::digest(raw);
    let blob = dir.join("blobs").join(&hash[7..]);
    fs::write(&blob, raw).unwrap();
    let body = serde_json::json!({"source_commit":dataset,"workflows":{
        "w":{"title":"固定版班表","source":{"repo":"s","commit":dataset},
        "documents":{"p":{"name":"原計畫","revisions":[{"revision":1,"hash":hash}]}}}
    }})
    .to_string();
    fs::write(dir.join("catalog.json"), &body).unwrap();
    fs::write(
        files.path().join("active.json"),
        serde_json::json!({
            "dataset":dataset,"manifest_hash":board_wire::digest(&body)
        })
        .to_string(),
    )
    .unwrap();
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    ui.click("來源檔案");
    ui.click("固定目錄");
    ui.input("目錄路徑", files.path().to_str().unwrap());
    ui.click("開啟唯讀目錄");
    ui.click("固定版班表");
    ui.click("原計畫 · 修訂 1");
    ui.sees("原文");
    fs::write(blob, "modified").unwrap();
    let path = files.path().join("ignored");
    ui.input("原檔另存位置", path.to_str().unwrap());
    ui.click("核對並另存");
    ui.sees("摘要不符");
    assert!(!path.exists());
    assert!(
        worker
            .schedule(move |w| w.versions(id).unwrap())
            .recv()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn close_shortcut_can_discard_a_draft_without_turning_it_into_a_command() {
    let (dir, work, id) = fixture();
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    ui.click("工作流與觀察");
    ui.click("建立工作流");
    ui.input("工作名稱", "未提交");
    let close = Event::Key {
        key: egui::Key::W,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    };
    ui.frame(vec![close.clone()]);
    ui.click("返回工作區繼續編輯");
    ui.sees("未提交");
    ui.frame(vec![close]);
    ui.click("捨棄草稿並關閉");
    drop(ui);
    drop(worker);
    let work = Workspace::open(dir.path()).unwrap();
    assert!(work.intents(id).unwrap().is_empty());
    assert_eq!(work.snapshot(id).unwrap().workflows.len(), 0);
}

#[test]
fn recovery_summary_opens_the_correct_product_for_planning_and_external_work() {
    let (dir, work, id) = fixture();
    let other = Uuid::new_v4();
    work.change(&Change {
        action: ProductAction::Create,
        product_id: other,
        request: Request {
            operation_id: Uuid::new_v4(),
            expected_revision: 0,
            name: "門診".into(),
        },
    })
    .unwrap();
    let card = backlog::Operation {
        product_id: other,
        operation_id: Uuid::new_v4(),
        actor: "local-owner".into(),
        request: backlog::Request {
            expected_revision: 0,
            change: backlog::Change::Create(backlog::Create {
                item_id: Uuid::new_v4(),
                title: "未收到回條的 Epic".into(),
                kind: "Epic".into(),
                ..Default::default()
            }),
        },
    };
    work.submit_plan(&card).unwrap();
    let intent = Intent::Observe(Operation {
        product_id: id,
        operation_id: Uuid::new_v4(),
        actor: "local-owner".into(),
        expected_revision: 0,
        change: Observation {
            coverage: "partial".into(),
            observed_at: Some(now()),
            pbis: vec![],
        },
    });
    let r = work.submit(&intent).unwrap();
    assert!(r["accepted"].is_boolean());
    drop(work);
    let worker = Worker::start(Workspace::open(dir.path()).unwrap());
    let mut ui = Screen::new(&worker);
    ui.sees("核對操作  2");
    ui.click("核對操作");
    ui.click("前往核對待辦");
    ui.sees(&card.operation_id.to_string());
    ui.click("查詢待辦回條");
    ui.sees("未收到回條的 Epic");
    assert_eq!(ui.window.selected, Some(other));
    ui.click("核對操作  1");
    ui.click("前往核對工作");
    ui.click("查詢原回條");
    ui.sees("核對操作  0");
    assert_eq!(ui.window.selected, Some(id));
    ui.click("核對操作");
    ui.sees("目前沒有待確認的操作");
    ui.click("返回工作區");
    drop(ui);
    drop(worker);
    let work = Workspace::open(dir.path()).unwrap();
    assert!(work.unfinished().unwrap().is_empty());
    assert!(work.planning_pending(other).unwrap().is_empty());
    assert_eq!(work.plan(other).unwrap().backlog.revision, 1);
}

#[test]
fn example_is_opt_in_and_the_seven_cards_remain_editable_after_restart() {
    let dir = tempfile::tempdir().unwrap();
    let worker = Worker::start(Workspace::open(dir.path()).unwrap());
    let mut ui = Screen::new(&worker);
    ui.sees("建立第一個產品");
    assert!(
        worker
            .schedule(|w| w.products().unwrap())
            .recv()
            .unwrap()
            .is_empty()
    );
    ui.create_example();
    ui.sees("查看本週可預約的時段");
    ui.sees("跨月時顯示前一日");
    let id = ui.window.selected.unwrap();
    drop(ui);
    drop(worker);
    let work = Workspace::open(dir.path()).unwrap();
    assert_eq!(work.products().unwrap().len(), 1);
    let plan = work.plan(id).unwrap();
    assert_eq!(plan.calendar.calendar_revision, 1);
    assert_eq!(plan.backlog.revision, 10);
    assert_eq!(plan.backlog.items.len(), 7);
    assert_eq!(
        plan.backlog
            .items
            .iter()
            .filter(|i| i.sprint_id.is_some())
            .count(),
        3
    );
    let done = plan
        .backlog
        .items
        .iter()
        .find(|i| i.state_id == "done")
        .unwrap();
    assert_eq!(done.history.len(), 3);
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    ui.click("跨月時顯示前一日");
    ui.click("編輯");
    ui.input("說明", "月份不同");
    ui.click("儲存卡片");
    ui.sees("月份不同");
    drop(ui);
    drop(worker);
    let work = Workspace::open(dir.path()).unwrap();
    assert_eq!(work.plan(id).unwrap().backlog.revision, 11);
    assert!(work.pending().unwrap().is_empty());
    assert!(work.unfinished().unwrap().is_empty());
}

#[test]
fn create_a_story_with_parents_collapse_and_reveal_a_match() {
    let (dir, work, id) = fixture();
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    ui.click("連同上層新增 Story");
    ui.input("新 Epic 名稱", "回診");
    ui.input("新 Feature 名稱", "提醒功能");
    ui.input("Story 標題", "發送通知");
    ui.click("一次建立階層");
    ui.sees("發送通知");
    ui.sees("清單 4 / 4 張");
    ui.click("收合 回診");
    ui.sees("清單 2 / 4 張");
    assert!(
        !ui.nodes
            .iter()
            .any(|(_, n)| Screen::name(n).contains("提醒功能"))
    );
    ui.input("篩選待辦", "發送");
    ui.sees("清單 3 / 4 張");
    ui.sees("提醒功能");
    ui.sees("發送通知");
    ui.click("清除");
    ui.sees("清單 2 / 4 張");
    drop(ui);
    drop(worker);
    let plan = Workspace::open(dir.path()).unwrap().plan(id).unwrap();
    assert_eq!(plan.backlog.revision, 2);
    let items = &plan.backlog.items;
    assert_eq!(items.len(), 4);
    assert_eq!(items[3].parent_id, Some(items[2].id));
    assert_eq!(items[2].parent_id, Some(items[1].id));
}

#[test]
fn sprint_assignment_moves_only_the_related_bug_and_the_agenda_opens_it() {
    let dir = tempfile::tempdir().unwrap();
    let worker = Worker::start(Workspace::open(dir.path()).unwrap());
    let mut ui = Screen::new(&worker);
    ui.create_example();
    ui.click("跨月時顯示前一日");
    let p = ui.window.selected.unwrap();
    let before = worker.schedule(move |w| w.plan(p).unwrap()).recv().unwrap();
    usage::reschedule(&mut ui);
    let id = ui.window.selected.unwrap();
    drop(ui);
    drop(worker);
    assert_eq!(id, p);
    usage::check_sprint(dir.path(), id, &before);
}

#[test]
fn changing_stage_labels_preserves_the_original_history() {
    let (dir, work, id) = fixture();
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    ui.click("狀態看板");
    ui.click("設定階段");
    ui.input("階段名稱 active", "審查");
    ui.click("儲存流程");
    ui.sees("審查");
    ui.click("查看及移動");
    ui.click("審查");
    ui.click("確認轉換");
    ui.sees("待辦 3");
    drop(ui);
    drop(worker);
    let plan = Workspace::open(dir.path()).unwrap().plan(id).unwrap();
    let history = &plan.backlog.items[0].history;
    assert_eq!(history[0].to.label, "New");
    assert!(history[1].to.label.contains("審查"));
    assert_eq!(history[1].to.id, "active");
}

impl Screen<'_> {
    fn arrow(&mut self, key: egui::Key) {
        self.frame(vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }]);
        self.frame(vec![Event::Key {
            key,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }]);
    }
    fn point(&mut self, label: &str) -> egui::Pos2 {
        self.center(label, Role::Button)
    }
    fn center(&mut self, label: &str, role: Role) -> egui::Pos2 {
        let target = self.locate(label, |n| n.role() == role && Self::name(n) == label);
        let bounds = self
            .nodes
            .iter()
            .find(|n| n.0 == target)
            .unwrap()
            .1
            .bounds()
            .unwrap();
        egui::pos2(
            ((bounds.x0 + bounds.x1) * 0.5) as f32,
            ((bounds.y0 + bounds.y1) * 0.5) as f32,
        )
    }
    fn drag_row(&mut self, from: &str, to: &str) {
        let card = self.point(from);
        let target = self.point(to);
        let handle = self
            .nodes
            .iter()
            .find_map(|(_, n)| {
                let b = n.bounds()?;
                (Self::name(n) == format!("拖曳排序 {from}")
                    && (b.y0..=b.y1).contains(&(card.y as f64)))
                .then(|| egui::pos2(((b.x0 + b.x1) / 2.) as f32, card.y))
            })
            .expect("drag handle on the same row");
        self.drag(handle, target);
    }
    fn drag(&mut self, handle: egui::Pos2, target: egui::Pos2) {
        let mouse = |pos, pressed| Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        self.frame(vec![Event::PointerMoved(handle)]);
        self.frame(vec![mouse(handle, true)]);
        for step in 1..=6 {
            self.frame(vec![Event::PointerMoved(
                handle.lerp(target, step as f32 / 6.),
            )]);
        }
        self.frame(vec![mouse(target, false)]);
        self.frame(vec![]);
    }
}
#[test]
fn arrows_traverse_the_hierarchy_from_a_focused_card() {
    let dir = tempfile::tempdir().unwrap();
    let worker = Worker::start(Workspace::open(dir.path()).unwrap());
    let mut ui = Screen::new(&worker);
    ui.create_example();
    let epic = ui.locate("門診預約", |n| {
        n.role() == Role::Button && Screen::name(n) == "門診預約"
    });
    ui.act(epic, Action::Focus);
    ui.arrow(egui::Key::ArrowRight);
    ui.sees("Feature · 版本");
    ui.arrow(egui::Key::ArrowDown);
    ui.sees("User Story · 版本");
    ui.arrow(egui::Key::ArrowUp);
    ui.sees("Feature · 版本");
    ui.arrow(egui::Key::ArrowLeft);
    ui.sees("展開 線上掛號");
    ui.arrow(egui::Key::ArrowLeft);
    ui.sees("Epic · 版本");
}
#[test]
fn dragging_siblings_and_the_move_button_use_the_same_persisted_order() {
    let dir = tempfile::tempdir().unwrap();
    let worker = Worker::start(Workspace::open(dir.path()).unwrap());
    let mut ui = Screen::new(&worker);
    ui.create_example();
    let earlier = "整理門診時段與剩餘名額";
    let later = "設計無空位的提示";
    ui.drag_row(later, earlier);
    ui.sees("待辦 11");
    assert!(ui.point(later).y < ui.point(earlier).y);
    ui.click(later);
    ui.click("下移");
    ui.sees("待辦 12");
    let id = ui.window.selected.unwrap();
    drop(ui);
    drop(worker);
    let plan = Workspace::open(dir.path()).unwrap().plan(id).unwrap();
    let tasks: Vec<_> = plan
        .backlog
        .items
        .iter()
        .filter(|i| i.kind == "Task")
        .map(|i| i.title.as_str())
        .collect();
    assert_eq!(tasks, [earlier, later]);
}

#[test]
fn a_slow_read_does_not_steal_the_next_product_click_or_apply_to_the_new_product() {
    let (_dir, work, id) = fixture();
    let other = Uuid::new_v4();
    let peer = Change {
        product_id: other,
        action: ProductAction::Create,
        request: Request {
            operation_id: Uuid::new_v4(),
            expected_revision: 0,
            name: "門診".into(),
        },
    };
    assert!(work.change(&peer).unwrap().accepted);
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    ui.window.selected = Some(id);
    // Delay the queued backlog read, after the directory has already become interactive.
    let (allow, wait) = std::sync::mpsc::channel();
    let paused = worker.schedule(move |_| wait.recv_timeout(Duration::from_secs(8)));
    ui.sees("2 個");
    ui.frame(vec![]);
    let button = ui
        .nodes
        .iter()
        .find(|(_, n)| {
            n.role() == Role::Button
                && Screen::name(n).ends_with(&other.to_string()[32..])
                && Screen::name(n).contains(&other.to_string()[..8])
        })
        .unwrap();
    assert!(!button.1.is_disabled(), "a read must not disable switching");
    ui.act(button.0, Action::Click);
    assert_eq!(ui.window.selected, Some(other));
    allow.send(()).unwrap();
    paused.recv().unwrap().unwrap();
    ui.sees("新增 Epic 開始分解需求");
    assert!(!ui.nodes.iter().any(|(_, n)| Screen::name(n) == "排班"));
    ui.click(&id.to_string()[..8]);
    ui.sees("排班");
    assert_eq!(ui.window.selected, Some(id));
}

#[path = "support/handoff.rs"]
mod handoff;

#[test]
fn a_review_links_each_report_to_its_author_and_never_offers_to_impersonate_the_assignee() {
    for complete in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let (_, _, expected) = handoff::given(dir.path(), complete);
        let worker = Worker::start(Workspace::open(dir.path()).unwrap());
        let mut ui = Screen::new(&worker);
        ui.click("工作流與觀察");
        ui.sees("最新進度 · 已找到公告");
        ui.sees(&format!(
            "回報者 · agent-A · {}",
            expected["progress"]["at"].as_str().unwrap()
        ));
        ui.sees("進度證據 · E1");
        if complete {
            ui.sees("成果 · 分析完成");
            ui.sees(&format!(
                "提交者 · agent-B · {}",
                expected["completedAt"].as_str().unwrap()
            ));
        } else {
            ui.sees("agent-B · 第 2 次承接");
            ui.sees("由其他人承接");
        }
        for label in ["回報進度", "完成任務"] {
            assert!(
                !ui.nodes
                    .iter()
                    .any(|(_, n)| Screen::name(n) == label && !n.is_disabled()),
                "{label}"
            );
        }
    }
}

#[test]
fn selecting_a_workflow_after_concurrent_unlink_renders_one_current_revision() {
    use serde_json::json;
    let (_dir, work, id) = fixture();
    let item = work.plan(id).unwrap().backlog.items.remove(0);
    let card = json!({"source":"native","item_id":item.id,"source_version":item.source_version});
    let link = move |work: &Workspace, workflow: &str, payload| {
        let command = Intent::Link {
            product: id,
            workflow: workflow.into(),
            operation: Uuid::new_v4().to_string(),
            payload,
        };
        let receipt = work.submit(&command).unwrap();
        assert_eq!(receipt["accepted"], true, "{receipt}");
        work.acknowledge(&command, &receipt).unwrap();
    };
    for (workflow, title) in [("first", "門診"), ("review", "排班表")] {
        link(
            &work,
            workflow,
            json!({"type":"workflow.create","expectedRevision":0,"title":title,"goal":"同時檢閱","pbis":[card]}),
        );
    }
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    ui.click("工作流與觀察");
    ui.sees("first · 修訂 1");
    ui.sees("已固定 1 項");
    worker
        .schedule(move |w| {
            link(
                w,
                "review",
                json!({"type":"workflow.unlink","expectedRevision":1,"pbis":[card]}),
            )
        })
        .recv()
        .unwrap();
    ui.click("排班表 · review");
    ui.sees("review · 修訂 2");
    ui.sees("已固定 0 項");
    ui.sees("建立計畫");
    assert!(
        !ui.nodes
            .iter()
            .any(|(_, n)| Screen::name(n).contains("已固定 1 項"))
    );
    ui.click("門診 · first");
    ui.sees("first · 修訂 1");
    ui.sees("已固定 1 項");
}

#[test]
fn a_tall_board_keeps_other_lanes_and_the_selected_card_reachable() {
    let (dir, work, id) = fixture();
    for index in 1..40 {
        let card = backlog::Operation {
            product_id: id,
            operation_id: Uuid::new_v4(),
            actor: "local-owner".into(),
            request: backlog::Request {
                expected_revision: index,
                change: backlog::Change::Create(backlog::Create {
                    item_id: Uuid::new_v4(),
                    title: format!("未開始的工作 {index:02}"),
                    kind: "Epic".into(),
                    ..Default::default()
                }),
            },
        };
        let receipt = work.submit_plan(&card).unwrap();
        assert!(receipt.accepted);
        work.confirm_plan(&card, &receipt).unwrap();
    }
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    ui.click("狀態看板");
    ui.sees("40 張卡");
    let rendered = ui
        .nodes
        .iter()
        .filter(|(_, n)| n.role() == Role::Button && Screen::name(n) == "查看及移動")
        .count();
    assert!((2..20).contains(&rendered), "rendered {rendered} actions");
    let card = ui.center("排班", Role::Label);
    let wheel = |dy: f32| Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0., dy),
        modifiers: egui::Modifiers::NONE,
    };
    ui.frame(vec![Event::PointerMoved(card), wheel(-4400.)]);
    let last = ui.center("未開始的工作 39", Role::Label);
    assert!(last.y < 1240.);
    assert!(!ui.nodes.iter().any(|(_, n)| Screen::name(n) == "排班"));
    ui.frame(vec![Event::PointerMoved(last), wheel(4400.)]);
    let card = ui.center("排班", Role::Label);
    let target = ui.center("Active", Role::Label);
    ui.drag(card, target);
    ui.sees("排班 → Active");
    ui.click("確認轉換");
    ui.sees("待辦 41");
    ui.sees("39 張卡");
    let moved = ui.center("排班", Role::Label);
    assert!(moved.x > card.x);
    let view = ui
        .nodes
        .iter()
        .find(|(_, n)| {
            n.role() == Role::Button
                && Screen::name(n) == "查看及移動"
                && n.bounds().unwrap().x0 > f64::from(card.x + 120.)
        })
        .expect("action in the active column")
        .0;
    ui.act(view, Action::Click);
    ui.sees("Epic · 版本");
    assert!(ui.point("編輯").y < 1240.);
    ui.click("Done");
    ui.sees("排班 → Done");
    ui.click("確認轉換");
    ui.sees("待辦 42");
    drop(ui);
    drop(worker);
    let plan = Workspace::open(dir.path()).unwrap().plan(id).unwrap();
    let item = &plan.backlog.items[0];
    assert_eq!(item.state_id, "done");
    assert_eq!(item.history.len(), 3);
    assert!(plan.backlog.items[1..].iter().all(|i| i.history.len() == 1));
}

#[test]
fn combine_completion_and_sprint_filters_without_hiding_parentage_or_changing_assignments() {
    let dir = tempfile::tempdir().unwrap();
    let worker = Worker::start(Workspace::open(dir.path()).unwrap());
    let mut ui = Screen::new(&worker);
    ui.create_example();
    ui.sees("清單 7 / 7 張");
    let product = ui.window.selected.unwrap();
    let before = worker
        .schedule(move |work| work.plan(product).unwrap())
        .recv()
        .unwrap();
    ui.click("已完成");
    ui.sees("符合 1 張");
    ui.sees("整理門診時段與剩餘名額");
    ui.sees("門診預約");
    ui.sees("清單 4 / 7 張");
    ui.click("所有 Sprint");
    ui.click("尚未排期");
    ui.sees("找不到符合的卡片");
    assert!(
        !ui.nodes
            .iter()
            .any(|(_, n)| n.role() == Role::Button && Screen::name(n) == "Sprint 01"),
        "sprint menu stayed open"
    );
    ui.click("尚未排期");
    ui.click("Sprint 01");
    ui.sees("整理門診時段與剩餘名額");
    ui.click("未完成");
    ui.sees("符合 2 張");
    ui.input("篩選待辦", "提示");
    ui.sees("符合 1 張");
    ui.sees("設計無空位的提示");
    assert!(
        !ui.nodes
            .iter()
            .any(|(_, n)| Screen::name(n) == "整理門診時段與剩餘名額")
    );
    ui.click("清除");
    ui.sees("清單 7 / 7 張");
    ui.sees("跨月時顯示前一日");
    drop(ui);
    drop(worker);
    let after = Workspace::open(dir.path()).unwrap().plan(product).unwrap();
    assert_eq!(before, after);
}

#[test]
fn keyboard_can_switch_same_name_products_and_dismiss_a_rename_at_compact_width() {
    let (dir, work, id) = fixture();
    let other = Uuid::new_v4();
    assert!(
        work.change(&Change {
            product_id: other,
            action: ProductAction::Create,
            request: Request {
                operation_id: Uuid::new_v4(),
                expected_revision: 0,
                name: "門診".into()
            },
        })
        .unwrap()
        .accepted
    );
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    ui.size = egui::vec2(633., 425.);
    ui.window.selected = Some(id);
    ui.sees("排班");
    assert!(ui.point("排班").y < ui.size.y);
    ui.sees("產品清單");
    ui.keypress(egui::Key::F, egui::Modifiers::COMMAND);
    ui.sees("搜尋產品名稱或識別碼");
    ui.frame(vec![Event::Text(other.to_string())]);
    assert_eq!(ui.window.search, other.to_string());
    ui.keypress(egui::Key::ArrowDown, egui::Modifiers::NONE);
    ui.keypress(egui::Key::Enter, egui::Modifiers::NONE);
    ui.sees("新增 Epic 開始分解需求");
    assert_eq!(ui.window.selected, Some(other));
    ui.keypress(egui::Key::F2, egui::Modifiers::NONE);
    ui.frame(vec![Event::Text("草稿".into())]);
    assert!(ui.window.editor.as_ref().unwrap().name.contains("草稿"));
    ui.keypress(egui::Key::Escape, egui::Modifiers::NONE);
    assert!(ui.window.editor.is_none());
    assert_eq!(ui.window.selected, Some(other));
    ui.click("產品清單");
    ui.keypress(egui::Key::Escape, egui::Modifiers::NONE);
    ui.sees("新增 Epic 開始分解需求");
    ui.size = egui::vec2(1120., 750.);
    ui.sees("搜尋產品名稱或識別碼");
    ui.sees(&other.to_string());
    drop(ui);
    drop(worker);
    let work = Workspace::open(dir.path()).unwrap();
    assert_eq!(work.product(other).unwrap().name, "門診");
    assert_eq!(work.product(other).unwrap().revision, 1);
    assert!(work.pending().unwrap().is_empty());
}

#[test]
fn switching_contrast_preserves_the_focused_draft_and_does_not_issue_a_change() {
    use egui::{Color32, Key, Modifiers};
    let (dir, work, id) = fixture();
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    ui.size = egui::vec2(633., 425.);
    ui.window.selected = Some(id);
    ui.sees("排班");
    ui.click("高對比");
    ui.sees("標準對比");
    let high = ui.ctx.style().visuals.clone();
    assert_eq!(high.override_text_color, Some(Color32::BLACK));
    assert_eq!(high.panel_fill, Color32::WHITE);
    assert_eq!(high.widgets.inactive.bg_stroke.color, Color32::BLACK);
    assert!(high.widgets.active.bg_stroke.width >= 3.);
    assert_ne!(
        high.widgets.active.bg_stroke.color,
        high.widgets.inactive.bg_stroke.color
    );
    assert_ne!(high.selection.bg_fill, high.widgets.inactive.weak_bg_fill);
    ui.keypress(Key::F2, Modifiers::NONE);
    ui.sees("產品名稱");
    ui.frame(vec![Event::Text("草稿".into())]);
    let focus = ui.ctx.memory(|m| m.focused()).unwrap();
    ui.keypress(Key::H, Modifiers::COMMAND | Modifiers::SHIFT);
    assert_eq!(ui.ctx.memory(|m| m.focused()), Some(focus));
    assert_ne!(
        ui.ctx.style().visuals.override_text_color,
        high.override_text_color
    );
    assert_ne!(
        ui.ctx.style().visuals.selection.bg_fill,
        high.selection.bg_fill
    );
    ui.frame(vec![Event::Text("繼續".into())]);
    assert!(ui.window.editor.as_ref().unwrap().name.contains("草稿繼續"));
    ui.keypress(Key::Escape, Modifiers::NONE);
    ui.sees("高對比");
    assert_eq!(ui.window.selected, Some(id));
    drop(ui);
    drop(worker);
    let saved = Workspace::open(dir.path()).unwrap().product(id).unwrap();
    assert_eq!(saved.name, "門診");
    assert_eq!(saved.revision, 1);
}

#[test]
fn sprint_filter_wraps_instead_of_being_clipped_while_zooming() {
    let dir = tempfile::tempdir().unwrap();
    let worker = Worker::start(Workspace::open(dir.path()).unwrap());
    let mut ui = Screen::new(&worker);
    board_desktop::platform::style(&ui.ctx);
    ui.create_example();
    ui.sees("清單 7 / 7 張");
    ui.click("高對比");
    for width in [506., 545., 580., 633., 760.] {
        ui.size = egui::vec2(width, 440.);
        let id = ui.locate("依 Sprint 篩選", |_| true);
        let bounds = ui
            .nodes
            .iter()
            .find(|n| n.0 == id)
            .unwrap()
            .1
            .bounds()
            .unwrap();
        assert!(
            bounds.x1 <= f64::from(width) && bounds.width() >= 120.,
            "width {width}, filter {bounds:?}"
        );
    }
    ui.click("所有 Sprint");
    ui.click("Sprint 01");
    ui.sees("符合 3 張");
}

#[test]
fn picking_cancelling_and_saving_return_focus_without_showing_a_recovery_dialog() {
    use egui::{Key, Modifiers};
    let (dir, work, id) = fixture();
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    ui.size = egui::vec2(633., 425.);
    ui.sees("排班");
    ui.keypress(Key::F, Modifiers::COMMAND);
    ui.keypress(Key::ArrowDown, Modifiers::NONE);
    // The backend can report that a search box no longer owns an IME
    // context while the next key is already targeting the list button.
    let enter = |pressed| Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    ui.frame(vec![Event::Ime(egui::ImeEvent::Disabled), enter(true)]);
    ui.frame(vec![enter(false)]);
    let rename = ui.locate("變更產品名稱", |n| n.role() == Role::Button);
    assert_eq!(
        ui.focus,
        Some(rename),
        "picker did not return keyboard focus"
    );
    ui.keypress(Key::Enter, Modifiers::NONE);
    ui.frame(vec![Event::Text("未送".into())]);
    assert!(ui.window.editor.as_ref().unwrap().name.contains("未送"));
    ui.keypress(Key::Escape, Modifiers::NONE);
    assert_eq!(ui.focus, Some(rename), "cancel lost keyboard focus");
    ui.keypress(Key::F2, Modifiers::NONE);
    ui.keypress(Key::A, Modifiers::COMMAND);
    ui.frame(vec![Event::Text("牙科".into())]);
    ui.keypress(Key::Enter, Modifiers::COMMAND);
    let start = Instant::now();
    while ui.window.busy() {
        assert!(start.elapsed() < Duration::from_secs(4));
        assert!(
            !ui.window.recovery,
            "acknowledging a live edit should not ask the user to recover it"
        );
        ui.frame(vec![]);
    }
    ui.sees("已確認操作 · 登錄修訂 2");
    // The acknowledgement inserts a status node before the title bar.
    let current = ui.locate("變更產品名稱", |node| node.role() == Role::Button);
    assert_eq!(ui.focus, Some(current), "commit lost keyboard focus");
    drop(ui);
    drop(worker);
    let data = Workspace::open(dir.path()).unwrap();
    assert!(data.pending().unwrap().is_empty());
    assert_eq!(data.product(id).unwrap().name, "牙科");
}

#[test]
fn an_invalid_personal_task_can_be_corrected_in_the_same_form_without_a_retry_prompt() {
    let (dir, work, id) = fixture();
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    ui.click("工作紀錄");
    given_record(&mut ui, false);
    ui.click("新增紀錄任務");
    ui.click("確認新增紀錄任務");
    ui.sees("請填寫任務標題與負責技能");
    ui.locate("所有狀態", |n| {
        n.role() == Role::Button && n.is_disabled()
    });
    ui.locate("確認新增紀錄任務", |n| {
        n.role() == Role::Button && !n.is_disabled()
    });
    ui.input("任務標題", "通知診間");
    ui.click("確認新增紀錄任務");
    ui.sees("通知診間");
    ui.sees("已確認人工紀錄 · 修訂 2");
    drop(ui);
    drop(worker);
    let work = Workspace::open(dir.path()).unwrap();
    assert!(work.unfinished().unwrap().is_empty());
    let saved = work.record_context(id, &RecordSet::Human, "audit").unwrap();
    assert_eq!(saved["workflow"]["steps"]["T1"]["title"], "通知診間");
    assert_eq!(saved["workflow"]["revision"], 2);
}

fn given_personal_directory(work: &Workspace, product: Uuid, count: usize) {
    for i in 1..=count {
        let create = Intent::Record {
            product,
            set: RecordSet::Human,
            body: serde_json::json!({
                "service_contract_version":"framework-board/1", "type":"create_workflow",
                "workflow_id":format!("A{i:03}"), "operation_id":format!("register-{i}"),
                "expected_revision":0, "payload":{"title":"每日盤點","goal":format!("查核區域 {i}"),
                    "authorized_scope":"門診","workflow_kind":"manual","owner_skill":"ops",
                    "next_step":"確認","next_owner":"ops"}
            })
            .into(),
        };
        let receipt = work.submit(&create).unwrap();
        work.acknowledge(&create, &receipt).unwrap();
    }
}

#[test]
fn personal_directory_pages_filter_before_selection_and_follow_a_new_record_outside_the_first_page()
{
    let (dir, work, id) = fixture();
    given_personal_directory(&work, id, 23);
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    ui.click("工作紀錄");
    ui.sees("第 1 至 10 筆，共 23 筆");
    ui.click("下一頁紀錄");
    ui.sees("第 11 至 20 筆，共 23 筆");
    ui.click("每日盤點 · A018");
    ui.sees("查核區域 18");
    ui.input("搜尋紀錄", "a022");
    ui.sees("查核區域 22");
    ui.click("完成");
    ui.sees("沒有符合篩選的紀錄");
    ui.click("清除紀錄篩選");
    ui.sees("第 1 至 10 筆，共 23 筆");
    given_record(&mut ui, false);
    ui.sees("第 21 至 24 筆，共 24 筆");
    ui.sees("audit · 待處理 · 修訂 1");
    ui.click("上一頁紀錄");
    ui.sees("第 11 至 20 筆，共 24 筆");
    ui.click("每日盤點 · A017");
    ui.sees("查核區域 17");
    drop(ui);
    drop(worker);
    let work = Workspace::open(dir.path()).unwrap();
    assert_eq!(work.records(id, &RecordSet::Human).unwrap().len(), 24);
    assert!(work.unfinished().unwrap().is_empty());
}

#[test]
fn a_concurrent_title_change_does_not_attach_the_draft_to_a_different_matching_record() {
    let (dir, work, id) = fixture();
    given_personal_directory(&work, id, 2);
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    ui.click("工作紀錄");
    ui.input("搜尋紀錄", "每日盤點");
    ui.sees("A001 · 待處理 · 修訂 1");
    ui.click("新增紀錄任務");
    ui.input("任務標題", "待核對的文字");

    worker
        .schedule(move |w| {
            let rename = Intent::Record {
                product: id,
                set: RecordSet::Human,
                body: serde_json::json!({
                    "service_contract_version":"framework-board/1","type":"update_workflow",
                    "workflow_id":"A001","operation_id":"rewrite","expected_revision":1,
                    "payload":{"title":"每週清點"}
                })
                .into(),
            };
            let receipt = w.submit(&rename).unwrap();
            w.acknowledge(&rename, &receipt).unwrap();
        })
        .recv_timeout(Duration::from_secs(4))
        .unwrap();
    ui.click("確認新增紀錄任務");
    ui.sees("此工作已更新");
    ui.sees("待核對的文字");
    ui.locate("確認新增紀錄任務", |node| {
        node.role() == Role::Button && node.is_disabled()
    });
    ui.click("取消編輯");
    ui.sees("每週清點 · A001");
    ui.sees("A001 · 待處理 · 修訂 2");
    drop(ui);
    drop(worker);
    let work = Workspace::open(dir.path()).unwrap();
    assert!(work.unfinished().unwrap().is_empty());
    for key in ["A001", "A002"] {
        let record = work.record_context(id, &RecordSet::Human, key).unwrap();
        assert_eq!(record["workflow"]["steps"], serde_json::json!({}));
    }
}

#[test]
fn calendar_previews_the_next_period_and_blocks_overlap_before_creating_a_receipt() {
    let (dir, work, id) = usage::empty_product();
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    ui.click("Sprint 排程");
    ui.click("新增 Sprint");
    ui.sees("下方僅為建議名稱");
    ui.locate("儲存排期", |node| {
        node.role() == Role::Button && node.is_disabled()
    });
    ui.input("名稱", "年末整理");
    ui.replace("開始日期", "2026-12-28");
    ui.sees("年末整理 · 2026-12-28 – 2027-01-10");
    ui.sees("建議開始日 2027-01-11");
    let read = || {
        worker
            .schedule(move |work| work.plan(id).unwrap())
            .recv()
            .unwrap()
    };
    assert_eq!(read(), backlog::Plan::default());
    ui.click("儲存排期");
    ui.sees("行事曆 1");
    ui.click("新增 Sprint");
    ui.input("名稱", "重疊排期");
    ui.replace("開始日期", "2027-01-06");
    ui.click("1 週");
    ui.click("設為產品預設週期");
    ui.sees("與「年末整理」重疊");
    assert!(
        !ui.nodes
            .iter()
            .any(|(_, n)| Screen::name(n) == "儲存排期" && !n.is_disabled())
    );
    ui.click("取消");
    drop(ui);
    drop(worker);
    let work = Workspace::open(dir.path()).unwrap();
    let plan = work.plan(id).unwrap();
    assert_eq!(plan.calendar.calendar_revision, 1);
    assert_eq!(plan.calendar.sprints.len(), 1);
    assert_eq!(plan.calendar.sprint_settings, backlog::Settings::default());
    assert_eq!(plan.backlog, backlog::Backlog::default());
    assert!(work.unfinished().unwrap().is_empty());
}

#[test]
fn create_a_related_bug_and_two_sprints_then_assign_only_the_bug_to_the_second() {
    let (dir, work, id) = usage::empty_product();
    let worker = Worker::start(work);
    usage::linked_bug(&mut Screen::new(&worker));
    drop(worker);
    usage::check_bug(dir.path(), id);
}

#[test]
fn a_new_calendar_requires_another_confirmation_before_moving_all_following_periods() {
    let (dir, work, id) = usage::empty_product();
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    ui.click("Sprint 排程");
    ui.click("新增 Sprint");
    ui.input("名稱", "年度 08");
    ui.replace("建立期數", "3");
    ui.replace("開始日期", "2027-01-04");
    ui.sees("年度 10 · 2027-02-01 – 2027-02-14");
    ui.click("儲存排期");
    ui.sees("行事曆 1");
    let earlier = worker
        .schedule(move |w| w.plan(id).unwrap())
        .recv()
        .unwrap();
    ui.click("調整日期 · 年度 08");
    ui.replace("開始日期", "2027-01-06");
    ui.sees("年度 09 · 結束日期必須早於下一期");
    ui.click("一併調整後續各期並更新預設");
    ui.sees("原排期 2027-02-01 – 2027-02-14");
    ui.sees("年度 10 · 2027-02-03 – 2027-02-16");
    ui.sees("產品預設由 2 週，週一開始改為 2 週，週三開始");
    let peer = worker
        .schedule(move |w| {
            let op = backlog::Operation {
                product_id: id,
                operation_id: Uuid::new_v4(),
                actor: "local-owner".into(),
                request: backlog::Request {
                    expected_revision: 1,
                    change: backlog::Change::ConfigureSprints(backlog::Settings {
                        duration_weeks: 1,
                        start_weekday: 1,
                    }),
                },
            };
            let receipt = w.submit_plan(&op).unwrap();
            assert!(receipt.accepted);
            w.confirm_plan(&op, &receipt).unwrap();
            w.plan(id).unwrap()
        })
        .recv()
        .unwrap();
    ui.click("儲存排期");
    ui.sees("Sprint 行事曆已更新");
    ui.click("已核對最新修訂，保留輸入");
    ui.sees("年度 09 · 結束日期必須早於下一期");
    assert_eq!(
        worker
            .schedule(move |w| w.plan(id).unwrap())
            .recv()
            .unwrap(),
        peer
    );
    ui.click("一併調整後續各期並更新預設");
    ui.sees("產品預設由 1 週，週一開始改為 2 週，週三開始");
    ui.click("儲存排期");
    ui.sees("行事曆 3");
    ui.click("新增 Sprint");
    ui.click("接續上一期");
    ui.sees("年度 11 · 2027-02-17 – 2027-03-02");
    ui.click("取消");
    drop(ui);
    drop(worker);
    let work = Workspace::open(dir.path()).unwrap();
    let plan = work.plan(id).unwrap();
    assert_eq!(plan.backlog, earlier.backlog);
    assert_eq!(plan.calendar.calendar_revision, 3);
    assert_eq!(
        plan.calendar.sprint_settings,
        backlog::Settings {
            duration_weeks: 2,
            start_weekday: 3
        }
    );
    assert_eq!(plan.calendar.sprints.len(), 3);
    for (first, last) in earlier.calendar.sprints.iter().zip(&plan.calendar.sprints) {
        assert_eq!(first.name, last.name);
        assert_eq!(first.id, last.id);
        assert_eq!((last.start_date - first.start_date).num_days(), 2);
        assert_eq!((last.end_date - first.end_date).num_days(), 2);
    }
    assert!(work.unfinished().unwrap().is_empty());
}

#[test]
fn date_preview_and_footer_fit_by_default_and_actions_remain_visible_after_zooming() {
    let (_dir, work, _id) = usage::empty_product();
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    board_desktop::platform::style(&ui.ctx);
    ui.size = egui::vec2(1120., 750.);
    ui.click("Sprint 排程");
    ui.click("新增 Sprint");
    ui.input("名稱", "年度 08");
    ui.replace("建立期數", "3");
    ui.replace("開始日期", "2027-01-13");
    ui.click("1 週");
    ui.click("設為產品預設週期");
    ui.sees("年度 10 · 2027-01-27 – 2027-02-02");
    for (width, height) in [(1120., 750.), (760., 510.), (506., 340.), (380., 255.)] {
        ui.size = egui::vec2(width, height);
        for _ in 0..4 {
            ui.frame(vec![]);
        }
        let inside = |name: &str| {
            let (id, control) = ui
                .nodes
                .iter()
                .find(|(_, n)| Screen::name(n) == name && n.role() == Role::Button)
                .unwrap();
            let rect = control.bounds().unwrap();
            assert!(
                rect.x0 >= 0.
                    && rect.y0 >= 0.
                    && rect.x1 <= width as f64
                    && rect.y1 <= height as f64,
                "{name} beyond {width} x {height}: {rect:?}"
            );
            let mut current = id;
            while let Some((parent, node)) = ui
                .nodes
                .iter()
                .find(|(_, n)| n.children().contains(current))
            {
                if let Some(bounds) = node.bounds()
                    && node.role() == Role::ScrollView
                {
                    assert!(
                        rect.x0 >= bounds.x0
                            && rect.y0 >= bounds.y0
                            && rect.x1 <= bounds.x1
                            && rect.y1 <= bounds.y1,
                        "{name} clipped at {width} x {height}. {rect:?} outside {bounds:?}"
                    );
                }
                current = parent;
            }
            rect
        };
        let save = inside("儲存排期");
        let cancel = inside("取消");
        assert!(save.x1 <= cancel.x0);
        assert_eq!(save.y0, cancel.y0);
    }
    ui.click("取消");
    ui.sees("行事曆 0");
}

#[test]
fn an_accepted_sprint_survives_failed_or_older_readback_and_refresh_sends_no_new_command() {
    use rusqlite::Connection;
    let (dir, work, id) = usage::empty_product();
    let db = Connection::open(dir.path().join("desktop-rust.sqlite")).unwrap();
    // Simulate a failed reload independently of the saved decision, then
    // a readable calendar still older than the accepted revision.
    db.execute_batch(
        "CREATE TABLE saved(body TEXT NOT NULL);
        CREATE TRIGGER after_write AFTER INSERT ON planning_operations BEGIN
            INSERT INTO saved SELECT body FROM sprint_calendars WHERE product_id=NEW.product_id;
            UPDATE sprint_calendars SET body='{' WHERE product_id=NEW.product_id;
        END;",
    )
    .unwrap();
    let worker = Worker::start(work);
    let mut ui = Screen::new(&worker);
    ui.click("Sprint 排程");
    ui.click("新增 Sprint");
    ui.input("名稱", "核對晚診");
    ui.replace("開始日期", "2027-01-13");
    ui.click("儲存排期");
    let committed = || {
        db.query_row(
            "SELECT operation_id,receipt FROM planning_operations",
            [],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
        )
        .unwrap()
    };
    let pending = || {
        worker
            .schedule(move |work| work.planning_pending(id).unwrap())
            .recv()
            .unwrap()
    };
    ui.sees("排程已儲存 · 行事曆修訂 1");
    ui.sees("尚未讀到這次更新");
    let original = committed();
    assert_eq!(pending().len(), 1);
    assert_eq!(pending()[0].operation_id.to_string(), original.0);
    db.execute_batch("DROP TRIGGER after_write;DELETE FROM sprint_calendars;")
        .unwrap();
    ui.click("重新讀取排程");
    ui.sees("排程已儲存 · 行事曆修訂 1");
    ui.sees("尚未讀到這次更新");
    assert_eq!(pending().len(), 1);
    assert!(
        !ui.nodes
            .iter()
            .any(|(_, n)| Screen::name(n).contains("重送") && n.role() == Role::Button)
    );
    db.execute(
        "INSERT INTO sprint_calendars SELECT ?,body FROM saved",
        [id.to_string()],
    )
    .unwrap();
    ui.click("重新讀取排程");
    ui.sees("行事曆 1");
    ui.sees("核對晚診");
    assert!(pending().is_empty());
    assert_eq!(
        db.query_row("SELECT count(*) FROM planning_operations", [], |r| r
            .get::<_, i32>(0))
            .unwrap(),
        1
    );
    assert_eq!(committed(), original);
    drop(ui);
    drop(worker);
    let work = Workspace::open(dir.path()).unwrap();
    assert_eq!(work.plan(id).unwrap().calendar.calendar_revision, 1);
    assert!(work.unfinished().unwrap().is_empty());
}

#[test]
fn direct_children_keep_distinct_progress_and_related_bugs_never_count_as_tasks() {
    let dir = tempfile::tempdir().unwrap();
    let worker = Worker::start(Workspace::open(dir.path()).unwrap());
    let mut ui = Screen::new(&worker);
    ui.create_example();
    ui.sees("清單 7 / 7 張");
    let id = ui.window.selected.unwrap();
    let before = worker
        .schedule(move |work| work.plan(id).unwrap())
        .recv()
        .unwrap();
    usage::traverse(&mut ui);
    let bug = ui.locate("跨月時顯示前一日", |node| {
        node.is_selected() == Some(true)
    });
    assert_eq!(ui.focus(), Some(bug));
    ui.keypress(egui::Key::F5, egui::Modifiers::NONE);
    ui.sees("Bug · 版本");
    ui.sees("關聯 Story　查看本週可預約的時段");
    drop(ui);
    drop(worker);
    let work = Workspace::open(dir.path()).unwrap();
    assert_eq!(work.plan(id).unwrap(), before);
    assert!(work.unfinished().unwrap().is_empty());
}

#[path = "support/tree.rs"]
mod hierarchy;

#[path = "support/work.rs"]
mod work;

#[path = "support/directory.rs"]
mod directory;

#[path = "support/choices.rs"]
mod choices;

#[test]
fn name_hint_stays_stable_and_the_invalid_field_references_one_live_alert() {
    use egui::accesskit::{Invalid, Live};
    let dir = tempfile::tempdir().unwrap();
    let worker = Worker::start(Workspace::open(dir.path()).unwrap());
    let mut ui = Screen::new(&worker);
    ui.button("建立產品");
    let input = ui.field("產品名稱");
    let field = |ui: &Screen<'_>| {
        ui.nodes()
            .iter()
            .find(|(id, _)| *id == input)
            .unwrap()
            .1
            .clone()
    };
    let clean = field(&ui);
    assert_eq!(ui.focus(), Some(input));
    assert!(clean.is_required());
    let hint = clean.description().unwrap();
    assert!(hint.contains("160") && hint.contains("Enter"));
    assert_eq!(clean.invalid(), None);
    assert_eq!(clean.error_message(), None);

    ui.keypress(egui::Key::Enter, egui::Modifiers::COMMAND);
    let message = "產品名稱須為 1 至 160 個字元。";
    let alert = ui.locate(message, |n| {
        n.role() == Role::Alert && n.live() == Some(Live::Assertive)
    });
    // egui emits the alert and a text run within it. Only one of them
    // may carry a live setting or be exposed as a separate message.
    let notice = &ui.nodes().iter().find(|(id, _)| *id == alert).unwrap().1;
    let matching = ui
        .nodes()
        .iter()
        .filter(|(_, n)| Screen::name(n) == message)
        .collect::<Vec<_>>();
    assert_eq!(matching.len(), 2);
    let (run, text) = matching.into_iter().find(|(id, _)| *id != alert).unwrap();
    assert_eq!(text.role(), Role::TextRun);
    assert_eq!(text.live(), None);
    assert_eq!(notice.children(), &[*run]);
    let invalid = field(&ui);
    assert_eq!(ui.focus(), Some(input));
    assert_eq!(invalid.description(), Some(hint));
    assert_eq!(invalid.invalid(), Some(Invalid::True));
    assert_eq!(invalid.error_message(), Some(alert));

    ui.frame(vec![Event::Text("候診".into())]);
    ui.frame(vec![]);
    let corrected = field(&ui);
    assert_eq!(corrected.invalid(), None);
    assert_eq!(corrected.error_message(), None);
    assert_eq!(corrected.description(), Some(hint));
    assert!(!ui.nodes().iter().any(|(_, n)| Screen::name(n) == message));
    ui.keypress(egui::Key::Escape, egui::Modifiers::NONE);
    drop(worker);
    assert!(
        Workspace::open(dir.path())
            .unwrap()
            .products()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_cancelled_epic_edit_cannot_be_undone_into_a_new_feature() {
    let (dir, work, id) = fixture();
    let worker = Worker::start(work);
    let mut screen = Screen::new(&worker);
    screen.button("排班");
    screen.button("編輯");
    screen.replace("標題", "尚未送出的標題");
    screen.button("取消");
    screen.button("排班");
    screen.click("新增 Feature");
    let field = screen.field("標題");
    screen.act(field, Action::Focus);
    screen.keypress(egui::Key::Z, egui::Modifiers::COMMAND);
    assert_eq!(screen.focus, Some(field));
    let text = screen.nodes.iter().find(|(id, _)| *id == field).unwrap();
    assert_eq!(text.1.value().unwrap_or_default(), "");
    screen.replace("標題", "本次內容");
    screen.keypress(egui::Key::Z, egui::Modifiers::COMMAND);
    let text = screen.nodes.iter().find(|(id, _)| *id == field).unwrap();
    assert_eq!(text.1.value().unwrap_or_default(), "");
    screen.button("取消");
    drop(screen);
    drop(worker);
    let work = Workspace::open(dir.path()).unwrap();
    let backlog = work.plan(id).unwrap().backlog;
    assert_eq!(backlog.revision, 1);
    assert_eq!(backlog.items.len(), 1);
    assert_eq!(backlog.items[0].title, "排班");
    assert!(work.unfinished().unwrap().is_empty());
}

#[test]
fn a_drag_released_in_another_products_window_cannot_reorder_the_same_card_ids() {
    let dir = tempfile::tempdir().unwrap();
    let work = Workspace::open(dir.path()).unwrap();
    let products = [Uuid::new_v4(), Uuid::new_v4()];
    let cards = [Uuid::new_v4(), Uuid::new_v4()];
    for product_id in products {
        assert!(
            work.change(&Change {
                product_id,
                action: ProductAction::Create,
                request: Request {
                    operation_id: Uuid::new_v4(),
                    name: "門診".into(),
                    expected_revision: 0
                }
            })
            .unwrap()
            .accepted
        );
        for (index, item_id) in cards.into_iter().enumerate() {
            let op = backlog::Operation {
                product_id,
                operation_id: Uuid::new_v4(),
                actor: "local-owner".into(),
                request: backlog::Request {
                    expected_revision: index as i32,
                    change: backlog::Change::Create(backlog::Create {
                        item_id,
                        title: ["掛號", "排班"][index].into(),
                        kind: "Epic".into(),
                        ..Default::default()
                    }),
                },
            };
            let receipt = work.submit_plan(&op).unwrap();
            assert!(receipt.accepted);
            work.confirm_plan(&op, &receipt).unwrap();
        }
    }
    let worker = Worker::start(work);
    let mut left = Screen::new(&worker);
    let mut right = Screen::new(&worker);
    right.ctx = left.ctx.clone();
    right.viewport = egui::ViewportId::from_hash_of("peer");
    left.window.selected = Some(products[0]);
    right.window.selected = Some(products[1]);
    let target = right.point("掛號");
    let handle = left.center("拖曳排序 排班", Role::Label);
    assert_eq!(left.window.selected, Some(products[0]));
    assert_eq!(right.window.selected, Some(products[1]));
    let mouse = |pos, pressed| Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    left.frame(vec![Event::PointerMoved(handle)]);
    left.frame(vec![mouse(handle, true)]);
    left.frame(vec![Event::PointerMoved(handle + egui::vec2(18., -8.))]);
    assert!(egui::DragAndDrop::has_any_payload(&left.ctx));
    right.frame(vec![Event::PointerMoved(target)]);
    assert!(egui::DragAndDrop::has_any_payload(&right.ctx));
    right.frame(vec![mouse(target, false)]);
    assert!(!egui::DragAndDrop::has_any_payload(&right.ctx));
    right.frame(vec![]);
    drop(right);
    drop(left);
    drop(worker);
    let reopened = Workspace::open(dir.path()).unwrap();
    for product in products {
        let backlog = reopened.plan(product).unwrap().backlog;
        assert_eq!(backlog.revision, 2);
        assert_eq!(
            backlog.items.iter().map(|c| c.id).collect::<Vec<_>>(),
            cards
        );
    }
    assert!(reopened.unfinished().unwrap().is_empty());
}
