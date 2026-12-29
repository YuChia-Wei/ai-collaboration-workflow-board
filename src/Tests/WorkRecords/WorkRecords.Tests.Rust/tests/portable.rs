use board_composition::work_records::Record;
use board_composition::{
    Board,
    work_records::{Access, hash, hex, portable::preflight},
};
use serde_json::{Value, json};
use uuid::Uuid;
fn product(board: &Board) -> Uuid {
    use board_composition::product_registry::{Action, Change, Request};
    let id = Uuid::new_v4();
    assert!(
        board
            .registry()
            .change(&Change {
                product_id: id,
                action: Action::Create,
                request: Request {
                    operation_id: Uuid::new_v4(),
                    expected_revision: 0,
                    name: "門診".into()
                }
            })
            .unwrap()
            .accepted
    );
    id
}
fn local(id: Uuid, actor: &str) -> Access {
    Access {
        product: id,
        human: false,
        namespace: "demo".into(),
        principal: actor.into(),
        roles: ["read", "write", "approve", "export"]
            .map(str::to_string)
            .to_vec(),
    }
}
fn command(revision: u64, kind: &str, payload: Value) -> Record {
    json!({"namespace":"demo","workflow_id":"audit","operation_id":format!("op-{revision}"),"type":kind,
        "expected_revision":revision,"client":"cli","session":"first","payload":payload}).into()
}
fn create() -> Record {
    command(
        0,
        "create_workflow",
        json!({"title":"盤點","goal":"確認","authorized_scope":"測試",
        "policy_version":"1","template_version":"2","next_step":"清點","next_owner":"ops","required_documents":["plan"],
        "source":{"repo":"org","branch":"main","commit":"f01"}}),
    )
}
fn given_history(b: &Board, a: &Access) -> Record {
    let operations = [
        create(),
        command(
            1,
            "add_step",
            json!({"id":"A","order":1,"title":"逐筆核對","owner_skill":"ops"}),
        ),
        command(2, "update_workflow", json!({"status":"active"})),
        command(3, "update_step", json!({"id":"A","status":"active"})),
        command(
            4,
            "evidence",
            json!({"id":"proof","command":"inventory","outcome":"passed","source_commit":"f01","result":"verified",
            "environment":{"serial":9007199254740993u64,"temp":26.5},"blob_base64":"AQI="}),
        ),
        command(
            5,
            "update_step",
            json!({"id":"A","status":"completed","result":"確認完成","evidence_ids":["proof"]}),
        ),
        command(
            6,
            "document",
            json!({"id":"plan","action":"create","final":true,"step_id":"A","content":"核對\r\n"}),
        ),
        command(
            7,
            "handoff",
            json!({"next_owner":"reviewer","next_step":"覆核","failures":[],"limitations":[],"blockers":[]}),
        ),
        command(8, "update_workflow", json!({"status":"completed"})),
    ];
    for c in operations {
        assert_eq!(
            b.record(a, &c).unwrap()["revision"],
            c["expected_revision"].as_u64().unwrap() + 1
        )
    }
    let approve = command(9, "approve", json!({"document_id":"plan"}));
    assert_eq!(
        b.record(a, &approve).unwrap_err().to_string(),
        "independent_approval_required"
    );
    assert!(b.records(a).receipt("op-9").unwrap().is_none());
    b.record(&local(a.product, "reviewer"), &approve).unwrap();
    b.export_records(a).unwrap()
}

#[test]
fn partial_evidence_and_missing_required_documents_prevent_completion() {
    let dir = tempfile::tempdir().unwrap();
    let b = Board::web(&dir.path().join("db")).unwrap();
    let a = local(product(&b), "author");
    let first = b.record(&a, &create()).unwrap();
    assert_eq!(first, b.record(&a, &create()).unwrap());
    let invalid = command(1, "update_workflow", json!({"status":"completed"}));
    assert_eq!(
        b.record(&a, &invalid).unwrap_err().to_string(),
        "illegal_transition"
    );
    b.record(
        &a,
        &command(1, "update_workflow", json!({"status":"active"})),
    )
    .unwrap();
    assert_eq!(
        b.record(
            &a,
            &command(2, "update_workflow", json!({"status":"completed"}))
        )
        .unwrap_err()
        .to_string(),
        "incomplete_steps"
    );
    b.record(
        &a,
        &command(
            2,
            "add_step",
            json!({"id":"A","order":1,"title":"check","owner_skill":"audit"}),
        ),
    )
    .unwrap();
    b.record(
        &a,
        &command(3, "update_step", json!({"id":"A","status":"active"})),
    )
    .unwrap();
    for (ids, why) in [
        (json!([]), "missing_required_evidence"),
        (json!(["missing"]), "invalid_step_relationship"),
    ] {
        let failed = command(
            4,
            "update_step",
            json!({"id":"A","status":"completed","result":"done","evidence_ids":ids}),
        );
        assert_eq!(b.record(&a, &failed).unwrap_err().to_string(), why);
    }
    b.record(
        &a,
        &command(
            4,
            "document",
            json!({"id":"plan","content":"好","action":"create","final":true}),
        ),
    )
    .unwrap();
    let archive = command(5, "document", json!({"id":"plan","action":"archive"}));
    assert_eq!(
        b.record(&a, &archive).unwrap_err().to_string(),
        "required_document_archive_forbidden"
    );
    let mut next = command(
        5,
        "document",
        json!({"id":"plan","action":"revise","content":"新版"}),
    );
    assert_eq!(
        b.record(&a, &next).unwrap_err().to_string(),
        "final_requires_successor"
    );
    next["payload"]["relation"] = "erratum".into();
    b.record(&a, &next).unwrap();
    assert_eq!(
        b.records(&a).document("audit", "plan", 1).unwrap()["content"],
        "好"
    );
    assert_eq!(
        b.records(&a).document("audit", "plan", 2).unwrap()["previous"],
        1
    );
}

#[test]
fn historical_grants_never_replace_new_bindings_and_restore_is_all_or_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("db");
    let b = Board::web(&file).unwrap();
    let a = local(product(&b), "author");
    let archive = given_history(&b, &a);
    assert_eq!(preflight(&archive).unwrap()["valid"], true);
    let target = local(product(&b), "replacement");
    let sql = rusqlite::Connection::open(&file).unwrap();
    sql.execute_batch("CREATE TRIGGER broken BEFORE INSERT ON record_operations BEGIN SELECT RAISE(ABORT,'full'); END").unwrap();
    assert!(b.restore_records(&target, &archive).is_err());
    assert!(b.records(&target).list().unwrap().is_empty());
    sql.execute_batch("DROP TRIGGER broken").unwrap();
    b.restore_records(&target, &archive).unwrap();
    let b = Board::web(&file).unwrap();
    assert_eq!(
        b.export_records(&target).unwrap()["payload"],
        archive["payload"]
    );
    assert_eq!(
        b.records(&target).blob(&hex([1, 2])).unwrap().unwrap(),
        [1, 2]
    );
    assert_eq!(
        b.restore_records(&target, &archive)
            .unwrap_err()
            .to_string(),
        "restore_requires_new_store"
    );
    assert_eq!(
        b.record(&target, &create()).unwrap_err().to_string(),
        "idempotency_payload_mismatch"
    );
    let mut reader = target.clone();
    reader.roles = vec!["read".into()];
    let resume = command(10, "log", json!({"text":"接手"}));
    assert!(b.record(&reader, &resume).is_err());
    assert_eq!(b.record(&target, &resume).unwrap()["revision"], 11);
    assert_eq!(b.records(&a).events(0).unwrap().len(), 10);
    assert_eq!(
        b.records(&target).events(10).unwrap()[0]["principal"],
        "replacement"
    );
}

#[test]
fn replay_rejects_rehashed_forgery_before_publishing() {
    let dir = tempfile::tempdir().unwrap();
    let b = Board::web(&dir.path().join("db")).unwrap();
    let archive = given_history(&b, &local(product(&b), "author"));
    let target = local(product(&b), "other");
    for (pointer, change) in [
        ("/manifest/external_effects_enabled", json!(true)),
        ("/manifest/secrets_included", json!(true)),
        ("/manifest/cutoff_seq", json!(99)),
        ("/payload/workflows/0/title", json!("偽造")),
        ("/payload/workflows/0/steps/A/status", json!("invalid")),
        ("/payload/workflows/0/revision", json!(true)),
        ("/payload/operations/0/result", json!("{}")),
        ("/payload/operations/0/payload_hash", json!("other")),
        ("/payload/role_mapping/0/roles", json!(["read"])),
        ("/payload/events/1/principal", json!("missing")),
        ("/payload/events/1/seq", json!(1)),
        ("/payload/events/2/command/namespace", json!("other")),
        ("/payload/events/3/after_revision", json!(100)),
        ("/payload/events/4/session", json!("other")),
        ("/payload/events/5/operation_id", json!("other")),
        ("/payload/blobs", json!({(hex([1,2])):"AwQ="})),
    ] {
        let mut forged = serde_json::to_value(&archive).unwrap();
        *forged.pointer_mut(pointer).unwrap() = change;
        let mut bad = Record::from(forged);
        bad["manifest"]["payload_sha256"] = hash(&bad["payload"]).into();
        assert!(preflight(&bad).is_err(), "{pointer}");
        assert!(b.restore_records(&target, &bad).is_err(), "{pointer}");
        assert!(b.records(&target).list().unwrap().is_empty());
    }
    let mut bad = archive;
    let p = &mut bad["payload"];
    p["events"][9]["principal"] = "author".into();
    p["operations"][9]["principal"] = "author".into();
    let mut receipt: Value =
        serde_json::from_str(p["operations"][9]["result"].as_str().unwrap()).unwrap();
    receipt["principal"] = "author".into();
    p["operations"][9]["result"] = receipt.to_string().into();
    p["workflows"][0]["approvals"][0]["principal"] = "author".into();
    bad["manifest"]["payload_sha256"] = hash(p).into();
    assert_eq!(
        preflight(&bad).unwrap_err().error,
        "independent_approval_required"
    );
}

#[test]
fn portable_directory_uses_literal_links_and_full_records_but_never_another_namespace() {
    use board_composition::work_records::Search;
    let dir = tempfile::tempdir().unwrap();
    let board = Board::web(&dir.path().join("db")).unwrap();
    let owner = local(product(&board), "owner");
    let peer = Access {
        namespace: "other".into(),
        ..owner.clone()
    };
    let records = board.records(&owner);
    for i in 0..32 {
        let mut request = create();
        request["workflow_id"] = format!("report-{i:03}").into();
        request["operation_id"] = format!("operation-{i}").into();
        request["payload"]["external_links"] = if i == 0 {
            json!(["URI:Review"])
        } else {
            json!([{"url":"URI:List"}])
        }
        .into();
        board.record(&owner, &request).unwrap();
    }
    let all = records.search(&Search::default()).unwrap();
    assert_eq!((all.total, all.items.len()), (32, 32));
    assert_eq!(all.items, records.list().unwrap());
    let select = |s: &str| {
        records
            .search(&Search {
                external_link: s.into(),
                status: "planned".into(),
                ..Default::default()
            })
            .unwrap()
    };
    assert_eq!(select("URI:Review").items[0]["id"], "report-000");
    assert_eq!(select("URI:review").total, 0);
    assert_eq!(select("URI:List").total, 31);
    assert_eq!(
        board
            .records(&peer)
            .search(&Search::default())
            .unwrap()
            .total,
        0
    );
    let revoked = Access {
        roles: vec![],
        ..owner.clone()
    };
    assert!(
        board
            .records(&revoked)
            .directory(&Search::default(), None)
            .is_err()
    );
}

#[test]
fn approval_preview_and_transaction_apply_the_same_workflow_wide_authorship_rule() {
    let dir = tempfile::tempdir().unwrap();
    let board = Board::web(&dir.path().join("review.sqlite")).unwrap();
    let id = product(&board);
    let planner = local(id, "planner");
    let writer = local(id, "writer");
    let reviewer = local(id, "reviewer");
    board.record(&planner, &create()).unwrap();
    board
        .record(
            &planner,
            &command(
                1,
                "document",
                json!({"action":"create","id":"plan","content":"保留草稿","final":false}),
            ),
        )
        .unwrap();
    board
        .record(
            &writer,
            &command(
                2,
                "document",
                json!({"action":"create","id":"result","content":"定稿","final":true}),
            ),
        )
        .unwrap();
    let approve = command(3, "approve", json!({"document_id":"result"}));
    for access in [&planner, &writer] {
        let review = board.records(access).document_review("audit").unwrap();
        assert_eq!(review["documents"]["result"]["can_approve"], false);
        assert_eq!(
            board.record(access, &approve).unwrap_err().to_string(),
            "independent_approval_required"
        );
    }
    for role in ["read", "approve"] {
        let mut incomplete = reviewer.clone();
        incomplete.roles.retain(|r| r != role);
        assert!(board.records(&incomplete).document_review("audit").is_err());
    }
    let records = board.records(&reviewer);
    let preview = records.document_review("audit").unwrap();
    assert_eq!(
        preview["document_authors"],
        Record::from(json!(["planner", "writer"]))
    );
    assert_eq!(preview["documents"]["plan"]["can_approve"], false);
    assert_eq!(preview["documents"]["result"]["can_approve"], true);
    let context = records.context("audit").unwrap();
    let events = context["events"].as_array().unwrap();
    assert!(
        board_composition::work_records::document_review(
            &reviewer,
            context["workflow"].clone(),
            &events[1..]
        )
        .is_err()
    );
    let mut damaged = context["workflow"].clone();
    damaged["documents"]["result"]["revisions"][0]["content"] = "未經核對".into();
    assert!(board_composition::work_records::document_review(&reviewer, damaged, events).is_err());
    board.record(&reviewer, &approve).unwrap();
    board.record(&writer,&command(4,"document",json!({"action":"revise","id":"result","relation":"successor","content":"增補","final":false}))).unwrap();
    let reviewed = records.document_review("audit").unwrap();
    assert_eq!(reviewed["approvals"][0]["revision"], 1);
    assert_eq!(reviewed["documents"]["result"]["can_approve"], false);
    assert!(
        records.context("audit").unwrap()["workflow"]
            .get("document_authors")
            .is_none()
    );
}
