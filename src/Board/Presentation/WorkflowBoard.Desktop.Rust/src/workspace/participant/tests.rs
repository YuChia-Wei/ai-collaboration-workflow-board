use super::*;
use board_composition::product_registry::{Action, Change, Request};
use std::{fs, path::PathBuf};

struct Fixture {
    root: tempfile::TempDir,
    product: Uuid,
    workspace: String,
}
impl Fixture {
    fn new() -> (Self, Workspace) {
        let root = tempfile::tempdir().unwrap();
        let work = Workspace::open(&root.path().join("desk")).unwrap();
        let product = Uuid::new_v4();
        work.change(&Change {
            action: Action::Create,
            product_id: product,
            request: Request {
                operation_id: Uuid::new_v4(),
                expected_revision: 0,
                name: "門診".into(),
            },
        })
        .unwrap();
        (
            Self {
                root,
                product,
                workspace: work.identity().to_owned(),
            },
            work,
        )
    }
    fn reopen(&self) -> Workspace {
        Workspace::open(&self.root.path().join("desk")).unwrap()
    }
    fn key(&self, who: &str) -> PathBuf {
        self.root.path().join(who)
    }
    fn policy(&self) -> PathBuf {
        self.root.path().join("policy.json")
    }
    fn binding(&self, who: &str, role: &str) -> Value {
        let key = work_records::hex(who);
        fs::write(self.key(who), format!("{key}\r\n")).unwrap();
        let grant = if role == "approve" {
            json!({"role":"approve","namespace":"clinic"})
        } else {
            json!({"role":"execute","kind":"agent"})
        };
        json!({"workspace":self.workspace,"product":self.product,"workflow":"notice","subject_id":who,
            "binding_id":format!("grant-{who}"),"grant":grant,"expires_at":"2099-01-01T00:00:00Z","token_sha256":work_records::hex(key)})
    }
    fn install(&self, bindings: &[Value]) {
        fs::write(
            self.policy(),
            json!({"version":1,"bindings":bindings}).to_string(),
        )
        .unwrap()
    }
    fn open(&self, w: &Workspace, who: &str) -> Result<Participant> {
        Participant::open(w, Source::Fixture(self.policy()), &self.key(who))
    }
    fn command(&self, kind: &str, revision: i64) -> Value {
        let examples: Vec<Value> = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../BC-Contracts/Collaboration/examples.json"
        )))
        .unwrap();
        let mut cmd = examples
            .into_iter()
            .find(|item| item["id"] == kind)
            .unwrap()["value"]
            .take();
        cmd["workflow_ref"] = collaboration::reference(self.product, "notice");
        cmd["operation_id"] = json!(Uuid::new_v4());
        cmd["expected_revision"] = revision.into();
        cmd
    }
    fn owner(&self, w: &Workspace, kind: &str, revision: i64) {
        let command = Intent::Collaborate(self.command(kind, revision));
        let receipt = w.submit(&command).unwrap();
        assert_eq!(receipt["revision"], revision + 1, "{receipt}");
        w.acknowledge(&command, &receipt).unwrap();
    }
    fn seed(&self, w: &Workspace) {
        for (index, id) in ["C01", "C07", "C02"].into_iter().enumerate() {
            self.owner(w, id, index as i64);
        }
    }
    fn record(&self, kind: &str, revision: i64, payload: Value) -> Intent {
        Intent::Record {
            product: self.product,
            set: RecordSet::Portable("clinic".into()),
            body: json!({
            "type":kind,"namespace":"clinic","workflow_id":"notice","expected_revision":revision,
            "operation_id":Uuid::new_v4(),"payload":payload})
            .into(),
        }
    }
}

#[test]
fn invalid_or_ambiguous_installations_do_not_grant_access() {
    let (f, w) = Fixture::new();
    let valid = f.binding("reader", "approve");
    let mut duplicate_key = f.binding("other", "approve");
    duplicate_key["token_sha256"] = valid["token_sha256"].clone();
    let mut duplicate_id = f.binding("third", "approve");
    duplicate_id["binding_id"] = valid["binding_id"].clone();
    for extra in [duplicate_id, duplicate_key] {
        f.install(&[valid.clone(), extra]);
        assert!(matches!(f.open(&w, "reader"), Err(Error::Access)));
    }
    for (key, bad) in [
        ("workspace", json!(format!("desktop-{}", Uuid::new_v4()))),
        ("workflow", json!("a/b")),
        ("product", json!(Uuid::nil())),
        ("expires_at", json!("2020-01-01T00:00:00Z")),
        ("extra", json!("ignored")),
        ("subject_id", json!("local-owner")),
        ("subject_id", json!(f.workspace)),
        ("binding_id", json!("desktop-owner")),
        (
            "grant",
            json!({"role":"approve","namespace":"clinic","write":true}),
        ),
        ("grant", json!({"role":"execute","kind":"owner"})),
        ("grant", json!({"role":"manage","kind":"human"})),
        ("token_sha256", json!("abc")),
    ] {
        let mut binding = valid.clone();
        binding[key] = bad;
        f.install(&[binding]);
        assert!(matches!(f.open(&w, "reader"), Err(Error::Access)), "{key}");
    }
    f.install(&[valid]);
    assert!(f.open(&w, "reader").is_ok());
    for invalid in [
        "".into(),
        "a".repeat(64),
        format!("{}\n\n", work_records::hex("reader")),
        "f".repeat(128),
    ] {
        fs::write(f.key("reader"), invalid).unwrap();
        assert!(matches!(f.open(&w, "reader"), Err(Error::Access)));
    }
}

#[test]
fn revoked_or_rebound_credentials_cannot_resume_a_staged_assignment() {
    let (f, w) = Fixture::new();
    f.seed(&w);
    let mut binding = f.binding("A", "execute");
    f.install(&[binding.clone()]);
    let a = f.open(&w, "A").unwrap();
    let claim = Intent::Collaborate(f.command("C09", 3));
    a.stage(&w, &claim).unwrap();
    let mut changed = f.command("C09", 3);
    changed["operation_id"] = claim.target().unwrap().1.into();
    changed["payload"]["expected_definition_revision"] = 2.into();
    assert!(a.stage(&w, &Intent::Collaborate(changed)).is_err());
    let mut another = f.command("C09", 3);
    another["workflow_ref"]["workflow_id"] = "unrelated".into();
    assert!(a.stage(&w, &Intent::Collaborate(another.clone())).is_err());
    another["workflow_ref"] = collaboration::reference(Uuid::new_v4(), "notice");
    assert!(a.stage(&w, &Intent::Collaborate(another)).is_err());
    assert!(
        a.submit(&w, &Intent::Collaborate(f.command("C08", 3)))
            .is_err()
    );
    assert!(
        a.submit(&w, &f.record("approve", 1, json!({"document_id":"plan"})))
            .is_err()
    );
    assert!(w.intents(f.product).unwrap().is_empty());
    assert!(w.unfinished().unwrap().is_empty());
    f.install(&[]);
    assert!(matches!(a.view(&w), Err(Error::Access)));
    assert!(matches!(a.pending(&w), Err(Error::Access)));
    assert!(matches!(a.submit(&w, &claim), Err(Error::Access)));
    assert!(matches!(a.lookup(&w, &claim), Err(Error::Access)));
    assert_eq!(w.review(f.product, "notice", 3).unwrap()["revision"], 3);
    for (field, value) in [
        ("subject_id", "B"),
        ("binding_id", "grant-B"),
        ("workflow", "other"),
    ] {
        let mut replacement = binding.clone();
        replacement[field] = value.into();
        f.install(&[replacement]);
        assert!(a.check(&w).is_err());
        assert!(f.open(&w, "A").unwrap().pending(&w).unwrap().is_empty());
    }
    let rotated = work_records::hex("rotation");
    binding["token_sha256"] = work_records::hex(&rotated).into();
    f.install(&[binding]);
    assert!(a.check(&w).is_err());
    assert!(f.open(&w, "A").is_err());
    fs::write(f.key("A"), rotated).unwrap();
    let fresh = f.open(&w, "A").unwrap();
    assert_eq!(fresh.pending(&w).unwrap(), std::slice::from_ref(&claim));
    assert!(fresh.lookup(&w, &claim).unwrap().is_none());
    let result = fresh.submit(&w, &claim).unwrap();
    assert_eq!(result["revision"], 4);
    f.install(&[]);
    assert!(fresh.acknowledge(&w, &claim, &result).is_err());
    assert!(w.intents(f.product).unwrap().is_empty());
}

fn execute(w: &Workspace, who: &Participant, body: Value, accepted: bool) -> Value {
    let intent = Intent::Collaborate(body);
    let r = who.submit(w, &intent).unwrap();
    assert_eq!(r["accepted"], accepted, "{r}");
    assert_eq!(r["actor"]["subject_id"], who.subject());
    assert_eq!(who.lookup(w, &intent).unwrap().as_ref(), Some(&r));
    assert_eq!(who.submit(w, &intent).unwrap(), r);
    who.acknowledge(w, &intent, &r).unwrap();
    r
}

#[test]
fn ft_q05_uses_two_bound_credentials_and_recovers_only_the_reporters_intent() {
    let data: Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../Tests/Conformance/WorkflowCollaboration/handoff.json"
    )))
    .unwrap();
    let (f, w) = Fixture::new();
    f.seed(&w);
    let reporter = data["reporter"].as_str().unwrap();
    let next = data["successor"].as_str().unwrap();
    f.install(&[f.binding(reporter, "execute"), f.binding(next, "execute")]);
    let a = f.open(&w, reporter).unwrap();
    let b = f.open(&w, next).unwrap();
    execute(&w, &a, f.command("C09", 3), true);
    let view = a.view(&w).unwrap();
    assert_eq!(view["tasks"][0]["can_release"], true);
    assert_eq!(b.view(&w).unwrap()["tasks"][0]["can_release"], false);
    assert_eq!(
        w.review(f.product, "notice", 4).unwrap()["tasks"][0]["can_release"],
        true
    );
    let doc = a.task_document(&w, &view["plan"]).unwrap();
    assert_eq!(doc["content"], "# 工作計畫\n");
    let first = &view["tasks"][0]["assignment"]["ref"];
    let mut progress = f.command("C10", 4);
    progress["payload"]["assignment"] = first.clone();
    progress["payload"]["summary"] = data["first"].clone();
    let wrong = execute(&w, &b, progress.clone(), false);
    assert_eq!(wrong["failure"]["error"], "assignment_actor_mismatch");
    progress["operation_id"] = json!(Uuid::new_v4());
    execute(&w, &a, progress, true);
    let mut found = f.command("C10", 5);
    found["payload"]["assignment"] = first.clone();
    found["payload"]["summary"] = data["next"]["summary"].clone();
    found["payload"]["evidence"] = data["next"]["evidence"].clone();
    let found = Intent::Collaborate(found);
    let report = a.submit(&w, &found).unwrap();
    assert_eq!(report["revision"], 6);
    drop(w);

    let w = f.reopen();
    let b = f.open(&w, next).unwrap();
    assert!(b.pending(&w).unwrap().is_empty());
    assert!(b.lookup(&w, &found).is_err());
    let a = f.open(&w, reporter).unwrap();
    assert_eq!(a.pending(&w).unwrap(), std::slice::from_ref(&found));
    a.acknowledge(&w, &found, &report).unwrap();
    let mut release = f.command("C11", 6);
    release["payload"]["assignment"] = first.clone();
    execute(&w, &a, release, true);
    execute(&w, &b, f.command("C09", 7), true);
    let second = &b.view(&w).unwrap()["tasks"][0]["assignment"]["ref"];
    assert_eq!(second["generation"], data["expected"]["generation"]);
    let mut stale = f.command("C10", 8);
    stale["payload"]["assignment"] = first.clone();
    let stale = execute(&w, &b, stale, false);
    assert_eq!(stale["failure"]["error"], "assignment_expired");
    f.owner(&w, "C08", 8);
    let mut finish = f.command("C14", 9);
    finish["payload"]["assignment"] = second.clone();
    let last = execute(&w, &b, finish, true);
    drop(w);
    let restored = f.reopen();
    let task = &f
        .open(&restored, reporter)
        .unwrap()
        .view(&restored)
        .unwrap()["tasks"][0];
    let mut expected = data["expected"]["progress"].clone();
    expected["at"] = report["accepted_at"].clone();
    assert_eq!(task["progress"], expected);
    assert_eq!(
        task["result"]["actor"]["subject_id"],
        data["expected"]["completedBy"]
    );
    assert_eq!(task["result"]["completed_at"], last["accepted_at"]);
    for k in ["summary", "criterion_results"] {
        assert_eq!(task["result"][k], data["expected"]["result"][k]);
    }
}

#[test]
fn approval_is_bound_to_one_final_document_and_preserves_authorship_across_reopen() {
    let (f, w) = Fixture::new();
    let owner = work_records::Access {
        product: f.product,
        human: false,
        namespace: "clinic".into(),
        principal: "author".into(),
        roles: vec!["read".into(), "write".into()],
    };
    let start=f.record("create_workflow",0,json!({"title":"核對","goal":"交接","source":{"repo":"clinic","commit":"v1","branch":"main"},
        "authorized_scope":"門診","policy_version":"1","template_version":"1","next_step":"查詢","next_owner":"ops"}));
    let doc = f.record(
        "document",
        1,
        json!({"action":"create","id":"plan","content":"甲\r\n乙\n","final":true}),
    );
    for cmd in [&start, &doc] {
        let Intent::Record { body, .. } = cmd else {
            panic!()
        };
        w.session.board().record(&owner, body).unwrap();
    }
    f.install(&[
        f.binding("author", "approve"),
        f.binding("reviewer", "approve"),
    ]);
    let author = f.open(&w, "author").unwrap();
    let reviewer = f.open(&w, "reviewer").unwrap();
    let approve = f.record("approve", 2, json!({"document_id":"plan"}));
    assert!(w.submit(&approve).is_err());
    assert_eq!(
        author.submit(&w, &approve).unwrap_err().to_string(),
        "independent_approval_required"
    );
    assert!(author.pending(&w).unwrap().is_empty());
    let view = reviewer.view(&w).unwrap();
    assert_eq!(view["document_authors"], json!(["author"]));
    assert_eq!(view["documents"]["plan"]["can_approve"], true);
    assert_eq!(
        author.view(&w).unwrap()["documents"]["plan"]["can_approve"],
        false
    );
    assert_eq!(
        view["documents"]["plan"]["revisions"][0]["content"],
        "甲\r\n乙\n"
    );
    assert!(reviewer.submit(&w, &doc).is_err());
    assert!(
        reviewer
            .submit(&w, &Intent::Collaborate(f.command("C09", 3)))
            .is_err()
    );
    for field in ["namespace", "workflow_id"] {
        let mut crossed = approve.clone();
        if let Intent::Record { body, .. } = &mut crossed {
            body[field] = "different".into();
        }
        assert!(reviewer.submit(&w, &crossed).is_err());
    }
    assert!(reviewer.pending(&w).unwrap().is_empty());
    let receipt = reviewer.submit(&w, &approve).unwrap();
    assert_eq!(receipt["principal"], "reviewer");
    assert_eq!(receipt["revision"], 3);
    assert!(w.intents(f.product).unwrap().is_empty());
    assert!(w.unfinished().unwrap().is_empty());
    assert!(author.pending(&w).unwrap().is_empty());
    drop(w);
    let w = f.reopen();
    let r = f.open(&w, "reviewer").unwrap();
    assert_eq!(r.pending(&w).unwrap(), std::slice::from_ref(&approve));
    assert_eq!(r.submit(&w, &approve).unwrap(), receipt);
    r.acknowledge(&w, &approve, &receipt).unwrap();
    assert!(r.pending(&w).unwrap().is_empty());
    let archive = w.export(f.product, "clinic").unwrap();
    let history = &archive["payload"]["events"];
    assert_eq!(history[2]["principal"], "reviewer");
    assert_eq!(
        history[2]["identity_source"],
        "local desktop reviewer binding"
    );
    let view = r.view(&w).unwrap();
    assert_eq!(view["approvals"][0]["revision"], 1);
    assert_eq!(view["approvals"][0]["principal"], "reviewer");
    let stale = f.record("approve", 2, json!({"document_id":"plan"}));
    assert_eq!(
        r.submit(&w, &stale).unwrap_err().to_string(),
        "revision_conflict"
    );
    assert!(r.pending(&w).unwrap().is_empty());
}

#[cfg(feature = "gui")]
mod ui {
    use super::*;
    use crate::platform::ParticipantDesktop;
    use crate::product::participant::Moment;
    use eframe::egui::{
        self, Event, RawInput,
        accesskit::{Action as UiAction, ActionRequest, Node, NodeId},
    };
    use std::time::{Duration, Instant};

    struct Screen {
        app: ParticipantDesktop,
        ctx: egui::Context,
        offset: u64,
        sleep_seconds: i64,
        nodes: Vec<(NodeId, Node)>,
    }
    impl Screen {
        fn open(f: &Fixture, work: Workspace, who: &str) -> Self {
            let member = f.open(&work, who).unwrap();
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            let mut app = ParticipantDesktop::new(work);
            app.begin(member, Moment::now());
            Self {
                app,
                ctx,
                nodes: vec![],
                offset: 0,
                sleep_seconds: 0,
            }
        }
        fn step(&mut self, events: Vec<Event>) {
            let now = Moment {
                ticks: Instant::now() + Duration::from_secs(self.offset),
                utc: chrono::Utc::now() + chrono::Duration::seconds(self.sleep_seconds),
            };
            let out = self.ctx.run(
                RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(980., 1060.),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| self.app.frame(ctx, now),
            );
            self.nodes = out.platform_output.accesskit_update.unwrap().nodes;
        }
        fn labels(&self) -> Vec<&str> {
            self.nodes
                .iter()
                .filter_map(|(_, n)| n.label().or(n.value()))
                .collect()
        }
        fn wait(&mut self, name: &str) -> NodeId {
            let start = Instant::now();
            let mut last = None;
            loop {
                self.step(vec![]);
                let hit = self
                    .nodes
                    .iter()
                    .rev()
                    .find(|(_, n)| n.label().or(n.value()) == Some(name) && !n.is_disabled())
                    .map(|(id, _)| *id);
                if hit == last
                    && let Some(id) = hit
                {
                    return id;
                }
                last = hit;
                assert!(
                    start.elapsed() < Duration::from_secs(6),
                    "expected {name}: {:?}",
                    self.labels()
                );
                std::thread::yield_now();
            }
        }
        fn click(&mut self, name: &str) {
            let target = self.wait(name);
            self.step(vec![Event::AccessKitActionRequest(ActionRequest {
                action: UiAction::Click,
                target,
                data: None,
            })]);
            self.step(vec![]);
        }
        fn absent(&self, label: &str) {
            assert!(
                !self.labels().iter().any(|s| s.contains(label)),
                "unexpected {label}"
            );
        }
    }

    #[test]
    fn cancelled_progress_and_revoked_drafts_release_their_text_history() {
        let (f, w) = Fixture::new();
        f.seed(&w);
        f.install(&[f.binding("A", "execute")]);
        let mut desk = Screen::open(&f, w, "A");
        desk.click("認領任務");
        desk.click("確認認領任務");
        desk.click("確認回條並繼續");
        for revoke in [false, true] {
            desk.click("回報進度");
            desk.wait("最新進度");
            let caption = desk
                .nodes
                .iter()
                .find(|(_, n)| {
                    n.role() == egui::accesskit::Role::Label
                        && n.label().or(n.value()) == Some("最新進度")
                })
                .expect("summary label")
                .0;
            let field = desk
                .nodes
                .iter()
                .find(|(_, n)| n.labelled_by().contains(&caption))
                .unwrap()
                .0;
            desk.step(vec![Event::AccessKitActionRequest(ActionRequest {
                action: UiAction::Focus,
                target: field,
                data: None,
            })]);
            desk.step(vec![Event::Text("尚未提交".into())]);
            desk.wait("尚未提交");
            let histories =
                |s: &Screen| s.ctx.data(|d| d.count::<egui::text_edit::TextEditState>());
            assert!(histories(&desk) > 0);
            if revoke {
                f.install(&[]);
                desk.offset = 4;
                desk.wait("本次授權已結束");
            } else {
                desk.click("取消編輯");
                desk.wait("回報進度");
            }
            desk.absent("尚未提交");
            assert_eq!(histories(&desk), 0);
        }
        drop(desk);
        let reopened = f.reopen();
        assert!(reopened.unfinished().unwrap().is_empty());
        assert_eq!(
            reopened.review(f.product, "notice", 4).unwrap()["revision"],
            4
        );
    }

    #[test]
    fn waking_up_requires_revalidation_before_display_and_expired_input_cannot_submit() {
        let (f, w) = Fixture::new();
        f.seed(&w);
        f.install(&[f.binding("A", "execute")]);
        let mut desk = Screen::open(&f, w, "A");
        desk.click("認領任務");
        desk.wait("確認認領任務");
        desk.sleep_seconds = 20;
        desk.step(vec![]);
        desk.absent("確認認領任務");
        let target = desk.wait("確認認領任務");
        desk.step(vec![Event::WindowFocused(true)]);
        desk.absent("確認認領任務");
        desk.wait("確認認領任務");
        desk.sleep_seconds = 301;
        desk.step(vec![Event::AccessKitActionRequest(ActionRequest {
            action: UiAction::Click,
            target,
            data: None,
        })]);
        desk.wait("本次授權已結束");
        desk.absent("確認認領任務");
        drop(desk);
        let w = f.reopen();
        assert!(f.open(&w, "A").unwrap().pending(&w).unwrap().is_empty());
        assert_eq!(w.review(f.product, "notice", 3).unwrap()["revision"], 3);
    }

    #[test]
    fn execution_only_controls_claim_recover_and_hide_on_revocation() {
        let (f, w) = Fixture::new();
        f.seed(&w);
        f.install(&[f.binding("A", "execute"), f.binding("B", "execute")]);
        let mut a = Screen::open(&f, w, "A");
        a.wait("認領任務");
        for label in ["建立產品", "作成決策", "寫入文件", "取消任務", "解除關聯"]
        {
            a.absent(label);
        }
        a.click("認領任務");
        a.click("確認認領任務");
        a.wait("確認回條並繼續");
        drop(a);
        let mut b = Screen::open(&f, f.reopen(), "B");
        b.wait("由其他人承接。僅承接者可回報進度與提交成果。");
        for label in ["查回決定", "確認回條", "交回任務", "標示受阻"] {
            b.absent(label);
        }
        drop(b);
        let mut a = Screen::open(&f, f.reopen(), "A");
        a.click("查回決定");
        a.click("確認回條並繼續");
        a.wait("回報進度");
        a.click("plan · 第 1 版");
        a.wait("關閉文件");
        f.install(&[]);
        a.offset = 4;
        // On the first frame after a pause, stale text must already be gone,
        // even if policy validation is still queued on the worker.
        a.step(vec![]);
        a.absent("關閉文件");
        a.absent("工作計畫");
        a.wait("本次授權已結束");
        a.absent("回報進度");
        a.absent("工作計畫");
        drop(a);
        assert_eq!(
            f.reopen().review(f.product, "notice", 4).unwrap()["tasks"][0]["assignment"]["actor"]["subject_id"],
            "A"
        );
    }
    #[test]
    fn reviewer_can_back_out_then_confirm_and_the_next_session_recovers_the_receipt() {
        let (f, w) = Fixture::new();
        for intent in [
            f.record("create_workflow",0,json!({"title":"核對","goal":"交接","source":{"repo":"clinic","commit":"v1","branch":"main"},
                "authorized_scope":"門診","policy_version":"1","template_version":"1","next_step":"查詢","next_owner":"ops"})),
            f.record("document",1,json!({"action":"create","id":"plan","content":"審閱原文","final":true})),
        ] {
            let r=w.submit(&intent).unwrap();
            w.acknowledge(&intent,&r).unwrap();
        }
        f.install(&[f.binding("independent", "approve")]);
        let mut review = Screen::open(&f, w, "independent");
        review.click("plan · plan");
        review.wait("審閱原文");
        review.absent("寫入文件");
        review.absent("匯出套件");
        review.click("核准定稿");
        review.click("返回核對");
        review.wait("工作修訂 2");
        review.click("核准定稿");
        let old = review.wait("確認核准");
        review.step(vec![Event::Key {
            key: egui::Key::W,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        }]);
        review.wait("回到工作");
        review.absent("確認核准");
        review.absent("審閱原文");
        review.step(vec![Event::AccessKitActionRequest(ActionRequest {
            action: UiAction::Click,
            target: old,
            data: None,
        })]);
        review.click("回到工作");
        review.wait("確認核准");
        review.wait("工作修訂 2");
        review.click("確認核准");
        review.wait("確認回條並繼續");
        drop(review);
        let mut review = Screen::open(&f, f.reopen(), "independent");
        review.click("查回決定");
        review.click("確認回條並繼續");
        review.click("plan · plan");
        review.wait("您已核准此版本");
        review.absent("核准定稿");
        review.offset = 300;
        review.wait("本次授權已結束");
        review.absent("審閱原文");
        drop(review);
        let w = f.reopen();
        let view = f.open(&w, "independent").unwrap().view(&w).unwrap();
        assert_eq!(view["revision"], 3);
        assert_eq!(view["approvals"].as_array().unwrap().len(), 1);
    }
}
