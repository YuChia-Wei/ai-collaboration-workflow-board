//! DT-11. Both renderers drive the same controls and verify the saved decisions on reopen.
use board_composition::{
    product_backlog as backlog,
    product_registry::{Action as ProductAction, Change, Request},
};
use board_desktop::workspace::Workspace;
use eframe::egui::{
    Event,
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
                .rev()
                .find(|(_, n)| Self::name(n).contains(label) && kind(n))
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
    fn input(&mut self, label: &str, content: &str) {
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
        self.act(*target, Action::Focus);
        self.frame(vec![Event::Text(content.into())]);
        self.frame(vec![]);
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

pub fn fixture() -> (tempfile::TempDir, Workspace, Uuid) {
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
    ui.click("嘗試失敗");
    ui.input("證據或原始紀錄位置", "連線失敗");
    ui.click("核對交付範圍");
    ui.click("確認部署紀錄");
    ui.sees("部署失敗");
    ui.click("登錄重試");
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
    ui.click("排班");
    ui.sees("已完整交付");
    ui.sees("未確認部署");
    ui.click("返回需求卡");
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
