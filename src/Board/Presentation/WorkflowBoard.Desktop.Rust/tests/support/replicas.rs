//! Drive the sealed desktop directly, including the narrow viewport layout.
use super::*;
use board_composition::source_archive::{Identity, Publication};
use board_desktop::platform::ReplicaDesktop;
use std::fs;

struct ReplicaScreen {
    app: ReplicaDesktop,
    ctx: Context,
    size: egui::Vec2,
    nodes: Vec<(NodeId, Node)>,
    focus: Option<NodeId>,
}

impl Controls for ReplicaScreen {
    fn frame(&mut self, events: Vec<Event>) {
        let output = self.ctx.run(
            RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, self.size)),
                events,
                ..Default::default()
            },
            |ctx| self.app.show(ctx),
        );
        let tree = output.platform_output.accesskit_update.unwrap();
        self.focus = Some(tree.focus);
        self.nodes = tree.nodes;
    }
    fn focus(&self) -> Option<NodeId> {
        self.focus
    }
    fn nodes(&self) -> &[(NodeId, Node)] {
        &self.nodes
    }
    fn timeout(&self) -> Duration {
        Duration::from_secs(5)
    }
}

#[test]
fn replica_window_switches_sources_keeps_selection_and_never_offers_writes() {
    let (dir, work, id) = usage::empty_product();
    for (source, title, result) in [
        ("aicf-native", "排班調整", "已覆核"),
        ("aicf-archive", "先前排班", "去年版本"),
        ("aicf-index", "目錄", "原始索引"),
    ] {
        let file =
            serde_json::json!({"id":"t1","title":"調整","result_summary":result}).to_string();
        let request = Publication {
            product: id,
            operation: Uuid::new_v4(),
            identity: Identity {
                source: source.into(),
                workflow: "clinic".into(),
                version: "rev".into(),
            },
            title: title.into(),
            status: "completed".into(),
            expected: 0,
        };
        let intent = Intent::Publish(Box::new(
            request
                .prepare(
                    [
                        ("tasks/one.json".into(), file.into_bytes()),
                        ("doc.md".into(), format!("{title}文件").into_bytes()),
                        ("bin".into(), vec![255, 20, 0]),
                    ]
                    .into_iter()
                    .collect(),
                )
                .unwrap(),
        ));
        let receipt = work.submit(&intent).unwrap();
        assert_eq!(receipt["accepted"], true);
        work.acknowledge(&intent, &receipt).unwrap();
    }
    drop(work);
    let path = dir.path().join("source-replica.sqlite");
    fs::rename(dir.path().join("desktop-rust.sqlite"), &path).unwrap();
    let before = fs::read(&path).unwrap();
    let ctx = Context::default();
    ctx.enable_accesskit();
    let mut ui = ReplicaScreen {
        app: ReplicaDesktop::new(Workspace::open(dir.path()).unwrap()),
        ctx,
        size: egui::vec2(1120., 750.),
        nodes: vec![],
        focus: None,
    };
    ui.sees("唯讀副本");
    ui.sees("已覆核");
    for unavailable in [
        "建立本機副本",
        "建立產品",
        "變更產品名稱",
        "建立工作流",
        "Sprint 看板",
    ] {
        assert!(
            !ui.nodes
                .iter()
                .any(|(_, n)| ReplicaScreen::name(n).contains(unavailable))
        );
    }
    ui.click("歷史 1");
    ui.sees("去年版本");
    ui.click("檔案清單");
    ui.click("doc.md");
    ui.sees("先前排班文件");
    ui.keypress(egui::Key::BrowserBack, egui::Modifiers::NONE);
    ui.click("bin　");
    ui.sees("二進位");
    ui.click("關閉原檔");
    ui.click("來源看板");
    ui.click("重新讀取");
    ui.sees("去年版本");
    ui.size = egui::vec2(640., 510.);
    ui.click("全部 3");
    ui.search("搜尋版本、來源或名稱", "目錄");
    ui.sees("原始索引");
    ui.click("清除搜尋");
    ui.click("原生 1");
    ui.sees("已覆核");
    drop(ui);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    assert_eq!(before, fs::read(&path).unwrap());
}
