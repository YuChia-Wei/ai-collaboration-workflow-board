//! DT-11. Both renderers drive the same controls and verify the saved decisions on reopen.
use board_composition::{
    product_backlog as backlog,
    product_registry::{Action as ProductAction, Change, Request},
};
use board_desktop::workspace::Workspace;
use eframe::egui::{
    self, Event,
    accesskit::{Action, ActionRequest, Node, NodeId, Role},
};
use std::{
    path::Path,
    time::{Duration, Instant},
};
use uuid::Uuid;

pub trait Controls {
    fn frame(&mut self, events: Vec<Event>);
    fn nodes(&self) -> &[(NodeId, Node)];
    fn focus(&self) -> Option<NodeId>;
    fn timeout(&self) -> Duration;
    fn name(n: &Node) -> &str {
        n.label().or(n.value()).unwrap_or_default()
    }
    fn locate(&mut self, label: &str, kind: impl Fn(&Node) -> bool) -> NodeId {
        let started = Instant::now();
        let mut previous = None;
        loop {
            self.frame(vec![]);
            if let Some((id, _)) = self
                .nodes()
                .iter()
                .filter(|(_, n)| Self::name(n).contains(label) && kind(n))
                .max_by_key(|(_, n)| Self::name(n) == label)
            {
                if previous == Some(*id) {
                    return *id;
                }
                previous = Some(*id);
            } else {
                previous = None
            }
            assert!(
                started.elapsed() < self.timeout(),
                "missing {label}, present {:?}",
                self.nodes()
                    .iter()
                    .filter(|(_, n)| !Self::name(n).is_empty())
                    .map(|(_, n)| (n.role(), Self::name(n), n.is_disabled()))
                    .collect::<Vec<_>>()
            );
            std::thread::yield_now()
        }
    }
    fn act(&mut self, target: NodeId, action: Action) {
        self.frame(vec![Event::AccessKitActionRequest(ActionRequest {
            target,
            action,
            data: None,
        })]);
        self.frame(vec![]);
    }
    fn click(&mut self, label: &str) {
        let target = self.locate(label, |n| {
            matches!(
                n.role(),
                Role::Button | Role::CheckBox | Role::RadioButton | Role::ComboBox
            ) && !n.is_disabled()
        });
        self.act(target, Action::Click)
    }
    fn button(&mut self, label: &str) {
        let target = self.locate(label, |n| {
            n.role() == Role::Button && Self::name(n) == label && !n.is_disabled()
        });
        self.act(target, Action::Click)
    }
    fn field(&mut self, label: &str) -> NodeId {
        self.locate(label, |n| {
            n.role() == Role::Label && Self::name(n).starts_with(label)
        });
        let target = self
            .nodes()
            .iter()
            .filter_map(|(id, n)| {
                n.labelled_by()
                    .iter()
                    .find_map(|caption| self.nodes().iter().find(|(key, _)| key == caption))
                    .map(|(_, caption)| (id, Self::name(caption)))
            })
            .filter(|(_, caption)| caption.starts_with(label))
            .min_by_key(|(_, caption)| caption.len())
            .unwrap_or_else(|| panic!("unlabelled {label}"))
            .0;
        *target
    }
    fn input(&mut self, label: &str, content: &str) {
        let target = self.field(label);
        self.act(target, Action::Focus);
        self.frame(vec![Event::Text(content.into())]);
        self.frame(vec![]);
    }
    fn keypress(&mut self, key: egui::Key, modifiers: egui::Modifiers) {
        for pressed in [true, false] {
            self.frame(vec![Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers,
            }]);
        }
        self.frame(vec![]);
    }
    fn replace(&mut self, label: &str, content: &str) {
        let field = self.field(label);
        self.act(field, Action::Focus);
        self.keypress(egui::Key::A, egui::Modifiers::COMMAND);
        self.frame(vec![Event::Text(content.into())]);
        self.frame(vec![]);
        let node = &self.nodes().iter().find(|(id, _)| *id == field).unwrap().1;
        assert_eq!(node.value(), Some(content));
    }
    fn search(&mut self, label: &str, content: &str) {
        let input = self.locate(label, |n| n.role() == Role::SearchInput);
        self.act(input, Action::Focus);
        self.frame(vec![Event::Text(content.into())]);
        self.frame(vec![]);
        assert_eq!(self.focus(), Some(input));
        let node = &self.nodes().iter().find(|(id, _)| *id == input).unwrap().1;
        assert_eq!(node.label(), Some(label));
        assert_eq!(node.value(), Some(content));
    }
    fn sees(&mut self, label: &str) {
        self.locate(label, |_| true);
    }
}

pub fn empty_product() -> (tempfile::TempDir, Workspace, Uuid) {
    let dir = tempfile::tempdir().unwrap();
    let work = Workspace::open(dir.path()).unwrap();
    let id = Uuid::new_v4();
    assert!(
        work.change(&Change {
            product_id: id,
            action: ProductAction::Create,
            request: Request {
                operation_id: Uuid::new_v4(),
                expected_revision: 0,
                name: "門診".into()
            }
        })
        .unwrap()
        .accepted
    );
    (dir, work, id)
}

pub fn fixture() -> (tempfile::TempDir, Workspace, Uuid) {
    let (dir, work, id) = empty_product();
    let card = backlog::Operation {
        product_id: id,
        operation_id: Uuid::new_v4(),
        actor: "local-owner".into(),
        request: backlog::Request {
            expected_revision: 0,
            change: backlog::Change::Create(backlog::Create {
                item_id: Uuid::new_v4(),
                title: "排班".into(),
                kind: "Epic".into(),
                ..Default::default()
            }),
        },
    };
    let receipt = work.submit_plan(&card).unwrap();
    assert!(receipt.accepted);
    work.confirm_plan(&card, &receipt).unwrap();
    (dir, work, id)
}

pub fn reschedule(ui: &mut impl Controls) {
    ui.click("排入 Sprint 01");
    ui.sees("待辦 11");
    ui.click("Sprint 排程");
    ui.sees("4 張卡");
    ui.click("跨月時顯示前一日");
    ui.click("移出 Sprint");
    ui.sees("待辦 12");
}

pub fn check_sprint(path: &Path, id: Uuid, before: &backlog::Plan) {
    let original = before
        .backlog
        .items
        .iter()
        .find(|i| i.title == "查看本週可預約的時段")
        .unwrap();
    let plan = Workspace::open(path).unwrap().plan(id).unwrap();
    let bug = plan.backlog.items.iter().find(|i| i.kind == "Bug").unwrap();
    let story = plan
        .backlog
        .items
        .iter()
        .find(|i| Some(i.id) == bug.related_story_id)
        .unwrap();
    assert!(bug.sprint_id.is_none());
    assert_eq!(story.sprint_id, Some(plan.calendar.sprints[0].id));
    assert_eq!(story, original);
    assert_eq!(plan.calendar.calendar_revision, 1);
    assert_eq!(before.backlog.revision, 10);
    assert_eq!(plan.backlog.revision, 12);
    assert_eq!(plan.calendar, before.calendar);
    let unchanged = |p: &backlog::Plan| {
        p.backlog
            .items
            .iter()
            .filter(|i| i.id != bug.id)
            .cloned()
            .collect::<Vec<_>>()
    };
    assert_eq!(unchanged(before), unchanged(&plan));
    assert_eq!(plan.backlog.items.len(), 7);
}

pub fn delivery<C: Controls>(ui: &mut C) {
    ui.click("交付追蹤");
    ui.search("按收件人篩選", "院");
    ui.search("篩選需求", "排班");
    for (key, name) in [("prod", "正式站"), ("qa", "驗收站")] {
        ui.click("新增環境");
        ui.input("環境識別碼", key);
        ui.input("環境名稱", name);
        ui.click("確認環境設定");
        ui.sees(name);
    }
    ui.click("交付政策");
    ui.input("指定收件人", "院方");
    ui.click("確認交付政策");
    ui.click("建立交付草案");
    ui.input("產物與固定版本", "clinic:2.3.4");
    ui.search("尋找需求", "排班");
    ui.click("Epic · 排班");
    ui.input("成果說明", "排班清單");
    ui.click("完整範圍");
    ui.click("核對交付範圍");
    ui.click("確認交付草案");
    ui.sees("沒有符合此收件人的交付紀錄。");
    assert!(!ui.nodes().iter().any(|(_, n)| C::name(n) == "登錄交付"));
    ui.click("清除收件人");
    ui.sees("草案 · clinic:2.3.4 · 院方");
    ui.search("按收件人篩選", "院方");
    ui.click("登錄交付");
    ui.input("證據或原始紀錄位置", "已簽收");
    ui.click("確認交付紀錄");
    ui.sees("已交付 · clinic:2.3.4");
    ui.click("依此範圍登錄部署");
    ui.sees("沿用交付版本 · clinic:2.3.4");
    ui.click("嘗試失敗");
    ui.input("證據或原始紀錄位置", "連線失敗");
    ui.click("核對交付範圍");
    ui.click("確認部署紀錄");
    ui.sees("部署失敗");
    ui.click("登錄重試");
    ui.sees("重試沿用前次版本與範圍 · clinic:2.3.4");
    ui.click("嘗試成功");
    ui.input("證據或原始紀錄位置", "完成");
    ui.click("核對交付範圍");
    ui.click("確認部署紀錄");
    ui.sees("重試成功");
    ui.sees("尚待環境讀回");
    ui.click("記錄環境讀回");
    ui.input("實際讀回", "clinic:2.3.4");
    ui.input("證據或原始紀錄位置", "現場版本");
    ui.click("確認環境讀回");
    ui.sees("核對部署 1 項");
    ui.sees("本環境未關單提醒");
    ui.sees("交付未關單提醒");
    ui.sees("驗收站 · clinic:2.3.4");
    ui.sees("Epic · New");
    ui.click("正式站");
    ui.sees("核對部署 0 項");
    ui.sees("此環境尚無讀回證據");
    ui.click("依此範圍登錄部署");
    ui.click("嘗試成功");
    ui.input("證據或原始紀錄位置", "正式機安裝");
    ui.click("核對交付範圍");
    ui.click("確認部署紀錄");
    ui.sees("部署成功 · clinic:2.3.4");
    ui.sees("尚待環境讀回");
    ui.sees("核對部署 0 項");
    ui.button("排班");
    ui.sees("已完整交付");
    ui.sees("未確認部署");
    ui.click("記錄環境讀回");
    ui.input("實際讀回", "clinic:2.3.3");
    ui.input("證據或原始紀錄位置", "正式站仍是前版");
    ui.click("確認環境讀回");
    ui.sees("最後讀回 · clinic:2.3.3");
    ui.sees("尚未核對到產物");
    ui.sees("核對部署 0 項");
    ui.sees("交付未關單提醒");
    ui.sees("驗收站 · clinic:2.3.4");
    assert!(
        !ui.nodes()
            .iter()
            .any(|(_, n)| C::name(n).contains("本環境未關單提醒"))
    );
    ui.click("返回需求卡");
    ui.sees("編輯");
    ui.click("交付追蹤");
    ui.click("查看需求 · 排班");
    ui.sees("編輯");
    ui.click("交付追蹤");
    ui.click("驗收站");
    ui.sees("本環境未關單提醒");
    ui.sees("已核對部署");
    let prompt = ui.locate("查看需求 · 排班", |n| {
        n.role() == Role::Button
            && n.description()
                .is_some_and(|d| d.starts_with("本環境未關單提醒"))
    });
    ui.act(prompt, Action::Click);
    ui.sees("編輯");
}

pub fn check_delivery(path: &Path, id: Uuid) {
    let work = Workspace::open(path).unwrap();
    let board = work.snapshot(id).unwrap();
    let item = board.plan.backlog.items[0].id;
    assert!(
        work.item_delivery(id, item, None, Some("qa"))
            .unwrap()
            .deployed
    );
    assert!(
        !work
            .item_delivery(id, item, None, Some("prod"))
            .unwrap()
            .deployed
    );
    assert_eq!(board.delivery.attempts[0].result, "failed");
    assert_eq!(
        board.delivery.attempts[1].previous_id.as_ref(),
        Some(&board.delivery.attempts[0].attempt_id)
    );
    assert_eq!(board.plan.backlog.revision, 1);
    assert_eq!(board.delivery.revision, 10);
    let prod = board.item_delivery(item, None, Some("prod")).unwrap();
    assert!(!prod.awaiting_observation);
    assert_eq!(
        prod.last_observation.unwrap().event.artifact,
        "clinic:2.3.3"
    );
    let reminders = board.closure_reminders(Some("院方"), None);
    assert_eq!(reminders.len(), 1);
    assert_eq!(reminders[&item].len(), 1);
    assert_eq!(reminders[&item]["qa"].event.artifact, "clinic:2.3.4");
    assert!(work.intents(id).unwrap().is_empty());
}

pub fn same_number_in_two_repositories<C: Controls>(ui: &mut C) {
    ui.click("工作流與觀察");
    ui.click("更新外部觀察");
    for repo in ["hospital", "network"] {
        if repo == "network" {
            ui.click("新增項目");
        }
        ui.input("倉庫識別碼", repo);
        ui.input("議題識別碼", "saturday");
        let field = ui.field("議題編號");
        ui.frame(vec![Event::AccessKitActionRequest(ActionRequest {
            target: field,
            action: Action::SetValue,
            data: Some(egui::accesskit::ActionData::NumericValue(12.0)),
        })]);
        ui.frame(vec![]);
        let spinner = ui.nodes().iter().find(|(id, _)| *id == field).unwrap();
        assert_eq!(spinner.1.numeric_value(), Some(12.0));
        ui.input("議題標題", "假日輪班");
        ui.input("來源版本", "v1");
        if repo == "network" {
            ui.button("關閉");
        }
        ui.click("與本次清單同時觀察");
    }
    ui.click("核對清單");
    ui.sees("hospital / saturday #12 · 假日輪班 · v1 · open");
    ui.sees("network / saturday #12 · 假日輪班 · v1 · closed");
    ui.click("確認替換清單");
    ui.sees("部分 · 2 筆可見，總數未確認");
    ui.click("外部觀察 · 部分 · 2 筆");
    ui.sees("Issue · open");
    ui.sees("Issue · closed");
    ui.button("查看外部需求 · hospital #12 · 假日輪班");
    ui.sees("hospital / saturday #12");
    ui.sees("支援這個議題的工作流 0 筆");
    ui.button("返回工作流");
    ui.click("建立工作流");
    ui.input("工作名稱", "核對假日輪班");
    ui.input("目的", "比對兩份公告");
    ui.search("搜尋來源與標題", "#12");
    for label in [
        "觀察 · hospital / saturday #12",
        "觀察 · network / saturday #12",
    ] {
        let option = ui.locate(label, |n| n.role() == Role::CheckBox);
        ui.act(option, Action::Click);
    }
    ui.sees("已選 2 / 30");
    ui.click("核對所選版本");
    ui.sees("核對選取的 2 項");
    ui.click("確認建立工作流");
    ui.sees("已固定 2 項");
    for (message, visible) in [
        ("部分 · 1 項 · 取代修訂 1", "部分 · 1 筆可見，總數未確認"),
        ("部分 · 0 項 · 取代修訂 2", "部分 · 0 筆可見，總數未確認"),
    ] {
        ui.click("更新外部觀察");
        ui.click("從本次清單移除");
        ui.click("核對清單");
        ui.sees(message);
        ui.click("確認替換清單");
        ui.sees(visible);
        ui.sees("已固定 2 項");
        ui.sees("觀察 · hospital / saturday #12");
        ui.sees("觀察 · network / saturday #12");
    }
    ui.button("開啟外部需求 · network #12");
    ui.sees("目前觀察沒有此議題");
    ui.sees("支援這個議題的工作流 1 筆");
    ui.sees("觀察 · network / saturday #12  ·  版本 v1");
    ui.button("開啟工作流 · 核對假日輪班");
    ui.sees("已固定 2 項");
}

pub fn sources(ui: &mut impl Controls) {
    let input = tempfile::tempdir().unwrap();
    let output = tempfile::tempdir().unwrap();
    let folder = input.path().join("tasks");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("bad.yaml"), "x: [").unwrap();
    ui.click("來源檔案");
    for (version, card) in [("v1", "本週班表"), ("v2", "下週班表")] {
        std::fs::write(
            folder.join("rota.yaml"),
            format!("id: r\r\ntitle: {card}\r\n"),
        )
        .unwrap();
        ui.click("建立本機副本");
        ui.input("來源資料夾", input.path().to_str().unwrap());
        ui.input("來源識別", "clinic");
        ui.input("工作識別", "rota");
        ui.input("版本識別", version);
        ui.input("來源工作名稱", "核對班表");
        ui.click("預檢資料夾");
        ui.sees("2 個檔案");
        ui.click("確認保存副本");
        ui.sees("已確認來源副本");
        ui.sees("部分解讀");
        ui.sees(card);
    }
    drop(input);
    ui.click("rota · v1");
    ui.sees("本週班表");
    ui.click("檔案清單");
    ui.click("tasks/rota.yaml");
    ui.sees("已驗證原檔");
    let path = output.path().join("original");
    ui.input("原檔另存位置", path.to_str().unwrap());
    ui.click("核對並另存");
    ui.sees("已另存原檔");
    assert_eq!(
        std::fs::read(&path).unwrap(),
        "id: r\r\ntitle: 本週班表\r\n".as_bytes()
    );
    ui.click("關閉原檔");
    ui.sees("檔案清單");
}

pub fn check_sources(path: &Path, id: Uuid) {
    let work = Workspace::open(path).unwrap();
    assert_eq!(work.versions(id).unwrap().len(), 2);
    assert!(work.intents(id).unwrap().is_empty());
}

pub fn check_observations(path: &Path, id: Uuid) {
    let work = Workspace::open(path).unwrap();
    let snapshot = work.snapshot(id).unwrap();
    assert_eq!(snapshot.catalog.revision, 3);
    assert_eq!(snapshot.catalog.observation.coverage, "partial");
    assert!(snapshot.catalog.observation.pbis.is_empty());
    assert_eq!(snapshot.plan.backlog.revision, 1);
    assert_eq!(snapshot.plan.backlog.items[0].status, "open");
    assert_eq!(snapshot.workflows.len(), 1);
    let flow = &snapshot.workflows[0];
    assert_eq!(flow["revision"], 1);
    assert_eq!(flow["pbis"], flow["history"][0]["pbis"]);
    let pinned = flow["pbis"].as_array().unwrap();
    assert_eq!(pinned.len(), 2);
    for (repo, state) in [("hospital", "open"), ("network", "closed")] {
        let p = pinned.iter().find(|p| p["repository_id"] == repo).unwrap();
        assert_eq!(p["issue_id"], "saturday");
        assert_eq!(p["number"], 12);
        assert_eq!(p["source_version"], "v1");
        assert_eq!(p["issue_state"], state);
        assert_eq!(p["title"], "假日輪班");
    }
    assert!(work.intents(id).unwrap().is_empty());
}

pub fn linked_bug<C: Controls>(ui: &mut C) {
    ui.click("連同上層新增 Story");
    ui.input("新 Epic 名稱", "線上預約");
    ui.input("新 Feature 名稱", "挑選時段");
    ui.input("Story 標題", "看到可約時段");
    ui.click("一次建立階層");
    ui.sees("清單 3 / 3 張");
    let kind = ui.locate("Epic", |n| n.role() == Role::ComboBox);
    ui.act(kind, Action::Click);
    ui.click("Bug");
    ui.click("新增卡片");
    ui.sees("新增 Bug");
    ui.input("標題", "週日可預約");
    ui.input("預期行為", "週日停診");
    ui.input("實際行為", "可選取週日");
    let link = ui.field("關聯 Story");
    ui.act(link, Action::Click);
    ui.click("看到可約時段 · ");
    ui.click("儲存卡片");
    ui.sees("關聯 Story　看到可約時段");
    ui.click("Sprint 排程");
    ui.click("新增 Sprint");
    ui.input("名稱", "年度 08");
    ui.replace("建立期數", "2");
    ui.replace("開始日期", "2027-01-10");
    ui.click("週三");
    ui.click("1 週");
    ui.sees("年度 08 · 2027-01-13 – 2027-01-19");
    ui.sees("年度 09 · 2027-01-20 – 2027-01-26");
    ui.sees("產品預設維持 2 週，週一開始");
    ui.sees("建議開始日 2027-02-01");
    ui.click("儲存排期");
    ui.sees("行事曆 1");
    ui.click("尚未排期 · 4 張卡");
    ui.click("週日可預約");
    ui.click("排入 年度 09");
    ui.sees("待辦 3");
    ui.sees("已排入 年度 09");
    ui.click("Sprint 排程");
    ui.click("新增 Sprint");
    ui.input("名稱", "不應新增");
    ui.replace("開始日期", "2027-01-20");
    ui.sees("與「年度 09」重疊");
    assert!(
        !ui.nodes()
            .iter()
            .any(|(_, n)| C::name(n) == "儲存排期" && !n.is_disabled())
    );
    ui.click("取消");
    ui.sees("尚未排期 · 3 張卡");
    let period = ui.locate("年度 09", |n| {
        n.role() == Role::Button && C::name(n) == "年度 09"
    });
    ui.act(period, Action::Click);
    ui.sees("週日可預約");
    ui.sees("1 張卡");
}

pub fn check_bug(path: &Path, id: Uuid) {
    let work = Workspace::open(path).unwrap();
    let plan = work.plan(id).unwrap();
    assert!(work.unfinished().unwrap().is_empty());
    assert_eq!(plan.calendar.calendar_revision, 1);
    assert_eq!(plan.calendar.sprint_settings, backlog::Settings::default());
    assert_eq!(plan.calendar.sprints.len(), 2);
    assert_eq!(plan.calendar.sprints[1].name, "年度 09");
    assert_eq!(
        plan.calendar.sprints[1].start_date.to_string(),
        "2027-01-20"
    );
    assert_eq!(plan.calendar.sprints[1].end_date.to_string(), "2027-01-26");
    assert_eq!(plan.backlog.revision, 3);
    let [epic, feature, story, bug] = plan.backlog.items.as_slice() else {
        panic!("expected four cards")
    };
    assert_eq!(epic.title, "線上預約");
    assert_eq!(feature.parent_id, Some(epic.id));
    assert_eq!(story.parent_id, Some(feature.id));
    assert_eq!(bug.related_story_id, Some(story.id));
    assert_eq!(bug.expected_behavior, "週日停診");
    assert_eq!(bug.actual_behavior, "可選取週日");
    assert!(bug.parent_id.is_none());
    assert_eq!(bug.sprint_id, Some(plan.calendar.sprints[1].id));
    for item in [epic, feature, story] {
        assert!(item.sprint_id.is_none());
        assert_eq!(item.history.len(), 1);
    }
}

/// Move from a related Bug to its Story and both levels of parents. Only
/// immediate child tasks contribute to that Story's progress.
pub fn traverse(ui: &mut impl Controls) {
    ui.button("跨月時顯示前一日");
    ui.sees("Bug · 版本");
    ui.button("關聯 Story　查看本週可預約的時段");
    ui.sees("直屬子項 2 · 已關閉 1");
    ui.sees("相關 Bug · 跨月時顯示前一日");
    ui.sees("Task · 設計無空位的提示 · New · Sprint 01");
    ui.button("Task · 整理門診時段與剩餘名額 · Done · Sprint 01");
    ui.sees("Task · 版本");
    ui.button("上層 · User Story · 查看本週可預約的時段");
    ui.button("上層 · Feature · 線上掛號");
    ui.sees("直屬子項 2 · 已關閉 0");
    ui.sees("User Story · 訂閱候補通知 · New · 尚未排期");
    ui.button("上層 · Epic · 門診預約");
    ui.sees("直屬子項 1 · 已關閉 0");
    ui.button("Feature · 線上掛號 · Active · 尚未排期");
    ui.button("User Story · 查看本週可預約的時段 · Active · Sprint 01");
    ui.button("相關 Bug · 跨月時顯示前一日");
    ui.sees("Bug · 版本");
}

pub fn quick<C: Controls>(ui: &mut C) {
    ui.button("排班");
    ui.sees("支援這張卡的工作流 0 筆");
    ui.button("從此卡建立工作流");
    ui.sees("已選 1 / 30");
    ui.input("工作名稱", "確認週日排班");
    ui.input("目的", "核實負責人和時段");
    ui.button("核對所選版本");
    ui.sees("核對選取的 1 項");
    ui.sees("排班  ·  本機");
    ui.button("確認建立工作流");
    ui.sees("已建立工作流並關聯 1 項需求");
    assert!(!ui.nodes().iter().any(|(_, n)| C::name(n).contains("work-")));
    ui.click("技術資訊");
    ui.sees("工作流 work-");
    ui.sees("操作識別");
    ui.button("開啟工作流 · 確認週日排班");
    ui.sees("已固定 1 項");
    ui.sees("核實負責人和時段");
    ui.button("返回需求 · 排班");
    ui.sees("支援這張卡的工作流 1 筆");
    ui.button("開啟工作流 · 確認週日排班");
    ui.sees("核實負責人和時段");
}

pub fn check_quick(dir: &Path, id: Uuid) {
    let work = Workspace::open(dir).unwrap();
    let snap = work.snapshot(id).unwrap();
    assert_eq!(snap.plan.backlog.revision, 1);
    assert_eq!(snap.workflows.len(), 1);
    let flow = &snap.workflows[0];
    assert_eq!(flow["title"], "確認週日排班");
    assert_eq!(flow["goal"], "核實負責人和時段");
    assert_eq!(flow["revision"], 1);
    assert_eq!(
        flow["pbis"][0]["item_id"],
        snap.plan.backlog.items[0].id.to_string()
    );
    assert_eq!(flow["pbis"][0]["source_version"], "1");
    assert_eq!(flow["pbis"], flow["history"][0]["pbis"]);
    assert!(work.intents(id).unwrap().is_empty());
}

pub fn phases<C: Controls>(ui: &mut C) {
    ui.click("工作流與觀察");
    for (name, goal) in [("april", "核對四月公告"), ("may", "核對五月公告")] {
        ui.click("建立工作流");
        ui.input("工作名稱", "門診查詢");
        ui.input("目的", goal);
        ui.replace("識別碼（英數開頭", name);
        ui.button("核對所選版本");
        ui.sees("核對選取的 0 項");
        ui.button("確認建立工作流");
        ui.sees(goal);
    }
    ui.button("建立計畫");
    ui.input("計畫原文", "比對門診時間");
    ui.input("任務名稱", "詢問時段");
    ui.input("完成條件", "核對完畢");
    ui.button("確認編輯執行計畫");
    ui.button("開始工作流");
    ui.button("確認開始工作流");
    ui.sees("執行中 · 1 筆");
    ui.sees("草稿 · 1 筆");
    ui.sees("關聯 0 · 受阻 0 · 待決 0");
    ui.button("工作總覽");
    ui.sees("工作流 2 筆 · 進行中 1 筆");
    ui.button("繼續工作 · 門診查詢");
    ui.sees("核對五月公告");
    ui.button("暫停工作流");
    ui.input("原因", "院方討論中");
    ui.button("確認暫停工作流");
    ui.sees("暫停 · 1 筆");
    ui.search("篩選工作名稱或識別碼", "APRIL");
    ui.sees("草稿 · 1 筆");
    ui.sees("請從篩選結果選擇工作流");
    assert!(!ui.nodes().iter().any(|(_, n)| matches!(
        C::name(n),
        "核對五月公告" | "繼續工作流" | "取消工作流" | "暫停 · 1 筆"
    )));
    ui.button("門診查詢 · april");
    ui.sees("核對四月公告");
    ui.button("取消工作流");
    ui.input("原因", "網站已公告");
    ui.input("尚未完成的工作", "無");
    ui.button("確認取消工作流");
    ui.sees("已取消 · 1 筆");
    ui.button("清除工作篩選");
    ui.sees("暫停 · 1 筆");
    ui.search("篩選工作名稱或識別碼", "不存在的工作");
    ui.sees("沒有相符的工作流");
    assert!(
        !ui.nodes()
            .iter()
            .any(|(_, n)| matches!(C::name(n), "核對四月公告" | "補連需求" | "寫入文件"))
    );
    ui.button("清除工作篩選");
    ui.button("門診查詢 · may");
    ui.sees("院方討論中");
    ui.button("繼續工作流");
    ui.button("確認繼續工作流");
    ui.sees("執行中 · 1 筆");
    ui.sees("已取消 · 1 筆");
}

pub fn check_phases(dir: &Path, id: Uuid) {
    let work = Workspace::open(dir).unwrap();
    let snap = work.snapshot(id).unwrap();
    assert_eq!(snap.workflows.len(), 2);
    for (name, expected, revision) in [("april", "cancelled", 2), ("may", "active", 5)] {
        let row = snap
            .workflows
            .iter()
            .find(|x| x["workflow_id"] == name)
            .unwrap();
        assert_eq!(row["status"], expected);
        assert_eq!(row["revision"], revision);
        assert!(row["pbis"].as_array().unwrap().is_empty());
    }
    assert!(work.unfinished().unwrap().is_empty());
}
