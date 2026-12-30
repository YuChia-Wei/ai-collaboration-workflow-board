use board_composition::{
    Board, Operation,
    collaboration::{Access, PROFILE, reference},
    product_backlog,
    product_registry::{Action, Change, Request},
};
use serde_json::{Value, json};
use uuid::Uuid;

const SCENARIO: &str = include_str!("../../../../BC-Contracts/Planning/selection-recovery.json");
fn setup() -> (tempfile::TempDir, Board, Value, Uuid, Uuid) {
    let data: Value = serde_json::from_str(SCENARIO).unwrap();
    let id = data["product"].as_str().unwrap().parse().unwrap();
    let peer = data["other_product"].as_str().unwrap().parse().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let board = Board::web(&dir.path().join("db")).unwrap();
    for product_id in [id, peer] {
        let created = board
            .registry()
            .change(&Change {
                product_id,
                action: Action::Create,
                request: Request {
                    operation_id: Uuid::new_v4(),
                    expected_revision: 0,
                    name: data["product_name"].as_str().unwrap().to_owned(),
                },
            })
            .unwrap();
        assert!(created.accepted);
    }
    let card = &data["native"];
    assert!(board.plan(&product_backlog::Operation{product_id:id,operation_id:Uuid::new_v4(),actor:"local-owner".into(),
        request:serde_json::from_value(json!({"type":"create","expectedRevision":0,"data":{"itemId":card["item_id"],"kind":"Epic","title":card["title"]}})).unwrap()}).unwrap().accepted);
    assert!(board.deliver(&Operation{product_id:id,operation_id:Uuid::new_v4(),expected_revision:0,actor:"local-owner".into(),
        change:serde_json::from_value(json!({"command":"delivery.environment","payload":{"environment_id":"qa","name":"院方驗收","purpose":"核對公告","retired":false}})).unwrap()}).unwrap().accepted);
    (dir, board, data, id, peer)
}
fn publish(board: &Board, id: Uuid, source: &Value, index: usize) {
    let mut p = source["versions"][index].clone();
    for key in ["repository_id", "issue_id", "number"] {
        p[key] = source[key].clone()
    }
    p["issue_state"] = "open".into();
    p["project_status"] = Value::Null;
    let change = serde_json::from_value(
        json!({"coverage":"complete","observed_at":p["observed_at"],"pbis":[p]}),
    )
    .unwrap();
    let r = board
        .replace_catalog(&Operation {
            product_id: id,
            operation_id: Uuid::new_v4(),
            expected_revision: index as i32,
            actor: "local-owner".into(),
            change,
        })
        .unwrap();
    assert!(r.accepted);
}
fn selection(plan: &Value) -> Value {
    let item = &plan["backlog"]["items"][0];
    let notice = &plan["catalog"]["pbis"][0];
    json!([{"source":"native","item_id":item["id"],"source_version":item["sourceVersion"]},
       {"repository_id":notice["repository_id"],"issue_id":notice["issue_id"],"source_version":notice["source_version"]}])
}
#[test]
fn stale_selection_then_replay_and_unlink_across_restart() {
    let (dir, board, d, id, peer) = setup();
    let access = Access::local(true);
    let workflow = d["workflow_id"].as_str().unwrap();
    let op = d["operation_id"].as_str().unwrap();
    let source = &d["observation"];
    let expected = &d["expected"];
    let create = |pbis: Value| json!({"type":"workflow.create","expectedRevision":0,"title":d["title"],"goal":d["goal"],"pbis":pbis});
    let other = board
        .link(peer, workflow, op, create(json!([])), &access)
        .unwrap();
    assert_eq!(other["accepted"], true);
    let peer_plan = board.planning(peer, &access).unwrap();
    publish(&board, id, source, 0);
    let stale = create(selection(&board.planning(id, &access).unwrap()));
    publish(&board, id, source, 1);
    let before = board.planning(id, &access).unwrap();
    let rejected = board
        .link(id, workflow, "outdated", stale.clone(), &access)
        .unwrap();
    assert_eq!(rejected["accepted"], false);
    assert_eq!(rejected["failure"]["error"], expected["stale"]["error"]);
    assert_eq!(board.planning(id, &access).unwrap(), before);
    assert_eq!(
        before["workflows"].as_array().unwrap().len(),
        expected["stale"]["workflows"]
    );
    let selected = selection(&before);
    let original = create(selected.clone());
    drop(
        board
            .link(id, workflow, op, original.clone(), &access)
            .unwrap(),
    );
    publish(&board, id, source, 2);
    drop(board);
    let board = Board::web(&dir.path().join("db")).unwrap();
    let lookup = |product| {
        board.query(&json!({"service_contract_version":PROFILE,"schema_version":"2.0","query":"operation.get","payload":{"workflow_ref":reference(product,workflow),"operation_id":op}}),&access).unwrap()["receipt"].clone()
    };
    let saved = lookup(id);
    assert_eq!(saved["accepted"], true, "{saved}");
    assert_eq!(saved["revision"], expected["recovered"]["revision"]);
    assert_eq!(
        board.link(id, workflow, op, original, &access).unwrap(),
        saved
    );
    assert_eq!(
        board
            .link(id, workflow, "outdated", stale, &access)
            .unwrap(),
        rejected
    );
    let plan = board.planning(id, &access).unwrap();
    assert_eq!(
        plan["catalog"]["pbis"][0]["source_version"],
        source["versions"][2]["source_version"]
    );
    assert_eq!(plan["workflows"].as_array().unwrap().len(), 1);
    let work = &plan["workflows"][0];
    assert_eq!(work["history"][0]["pbis"], work["pbis"]);
    let linked: Vec<_> = work["pbis"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| json!({"title":p["title"],"source_version":p["source_version"]}))
        .collect();
    assert_eq!(json!(linked), expected["recovered"]["linked"]);
    let removed = board
        .link(
            id,
            workflow,
            "unlink-both",
            json!({"type":"workflow.unlink","expectedRevision":work["revision"],"pbis":selected}),
            &access,
        )
        .unwrap();
    assert_eq!(removed["revision"], expected["unlinked"]["revision"]);
    let after = board.planning(id, &access).unwrap();
    let final_work = &after["workflows"][0];
    assert_eq!(final_work["pbis"], expected["unlinked"]["linked"]);
    let actions: Vec<_> = final_work["history"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| &r["action"])
        .collect();
    assert_eq!(json!(actions), expected["unlinked"]["actions"]);
    assert_eq!(final_work["history"][0], work["history"][0]);
    assert_eq!(lookup(id), saved);
    assert_eq!(lookup(peer), other);
    assert_eq!(board.planning(peer, &access).unwrap(), peer_plan);
    for key in ["product", "backlog", "delivery", "catalog"] {
        assert_eq!(plan[key], after[key])
    }
    for (name, key) in [
        ("registration", "product"),
        ("backlog", "backlog"),
        ("delivery", "delivery"),
        ("catalog", "catalog"),
    ] {
        assert_eq!(after[key]["revision"], expected["unchanged"][name])
    }
    assert_eq!(
        after["backlog"]["calendarRevision"],
        expected["unchanged"]["calendar"]
    );
}

#[test]
fn reviewing_while_links_change_never_mixes_overview_and_task_revisions() {
    let (_dir, board, data, id, other) = setup();
    let reader = Access::local(false);
    let planner = Access::local(true);
    publish(&board, id, &data["observation"], 0);
    let selected = selection(&board.planning(id, &reader).unwrap());
    let name = data["workflow_id"].as_str().unwrap();
    let create = json!({"type":"workflow.create","expectedRevision":0,"title":data["title"],"goal":data["goal"],"pbis":selected});
    assert_eq!(
        board.link(id, name, "setup", create, &planner).unwrap()["accepted"],
        true
    );
    assert!(board.review_snapshot(other, Some(name), &reader).is_err());
    assert!(
        board
            .review_snapshot(id, Some("not-selected"), &reader)
            .is_err()
    );
    assert!(
        board
            .review_snapshot(other, None, &reader)
            .unwrap()
            .1
            .is_none()
    );
    let read = || {
        let (overview, detail) = board.review_snapshot(id, Some(name), &reader).unwrap();
        let detail = detail.unwrap();
        let row = &overview.workflows[0];
        assert_eq!(detail["workflow_ref"], reference(id, name));
        assert_eq!(detail["revision"], row["revision"]);
        let revision = row["revision"].as_u64().unwrap();
        assert_eq!(row["history"].as_array().unwrap().len() as u64, revision);
        assert_eq!(
            row["pbis"].as_array().unwrap().len(),
            if revision % 2 == 0 { 0 } else { 2 }
        );
        revision
    };
    assert_eq!(read(), 1);
    let start = std::sync::Barrier::new(2);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            start.wait();
            for expected in 1..=16 {
                let action = if expected % 2 == 0 {
                    "workflow.link"
                } else {
                    "workflow.unlink"
                };
                let payload = json!({"type":action,"expectedRevision":expected,"pbis":selected});
                let receipt = board
                    .link(id, name, &format!("link-{expected}"), payload, &planner)
                    .unwrap();
                assert_eq!(receipt["accepted"], true, "{receipt}");
            }
        });
        start.wait();
        for _ in 0..32 {
            read();
        }
    });
    assert_eq!(read(), 17);
}

#[test]
fn current_work_is_scoped_to_the_card_and_product_even_after_relinking() {
    let (dir, board, data, product, peer) = setup();
    let owner = Access::local(true);
    let reader = Access::local(false);
    let item: Uuid = serde_json::from_value(data["native"]["item_id"].clone()).unwrap();
    let name = "門診調整";
    let linked =
        |version: &str| json!([{"source":"native","item_id":item,"source_version":version}]);
    let create = |pbis: Value| json!({"type":"workflow.create","expectedRevision":0,"title":name,"goal":data["goal"],"pbis":pbis});
    publish(&board, product, &data["observation"], 0);
    let choices = selection(&board.planning(product, &reader).unwrap());
    for (p, key, pbis) in [
        (product, "first", choices.clone()),
        (product, "second", linked("1")),
        (product, "solo", json!([])),
        (peer, "first", json!([])),
    ] {
        let command = create(pbis);
        let receipt = board.link(p, key, key, command.clone(), &owner).unwrap();
        assert_eq!(receipt["accepted"], true, "{receipt}");
        assert_eq!(board.link(p, key, key, command, &owner).unwrap(), receipt);
    }
    let listing = |board: &Board, id| board.supporting_work(id, &reader).unwrap();
    let support = listing(&board, product);
    assert_eq!(support.len(), 1);
    assert_eq!(
        support[&item]
            .iter()
            .map(|w| (&*w.workflow_id, &*w.title, &*w.source_version, w.revision))
            .collect::<Vec<_>>(),
        [("first", name, "1", 1), ("second", name, "1", 1)]
    );
    assert!(listing(&board, peer).is_empty());
    assert!(board.supporting_work(Uuid::new_v4(), &reader).is_err());
    let mut no_read = reader.clone();
    no_read.rights.clear();
    assert!(board.supporting_work(product, &no_read).is_err());
    let rename=product_backlog::Operation{product_id:product,operation_id:Uuid::new_v4(),actor:"local-owner".into(),
        request:serde_json::from_value(json!({"type":"edit","expectedRevision":1,"data":{"itemId":item,"title":"掛號","description":"","relatedStoryId":null,"expectedBehavior":"","actualBehavior":""}})).unwrap()};
    assert!(board.plan(&rename).unwrap().accepted);
    assert_eq!(listing(&board, product), support);
    let unlink = json!({"type":"workflow.unlink","expectedRevision":1,"pbis":linked("1")});
    assert_eq!(
        board
            .link(product, "first", "remove", unlink, &owner)
            .unwrap()["accepted"],
        true
    );
    assert_eq!(listing(&board, product)[&item], support[&item][1..]);
    let link = json!({"type":"workflow.link","expectedRevision":2,"pbis":linked("2")});
    assert_eq!(
        board.link(product, "first", "again", link, &owner).unwrap()["accepted"],
        true
    );
    drop(board);
    let board = Board::web(&dir.path().join("db")).unwrap();
    let next = listing(&board, product);
    assert_eq!(next[&item].len(), 2);
    assert_eq!(next[&item][1], support[&item][1]);
    assert_eq!(next[&item][0].revision, 3);
    assert_eq!(next[&item][0].source_version, "2");
    assert_eq!(next[&item][0].workflow_id, "first");
    assert!(listing(&board, peer).is_empty());
}

#[test]
fn a_contradictory_reference_cannot_leak_into_a_card_listing() {
    let (dir, board, data, product, peer) = setup();
    let owner = Access::local(true);
    let card = &data["native"]["item_id"];
    let create = json!({"type":"workflow.create","expectedRevision":0,"title":"排班","goal":"安排輪班",
        "pbis":[{"source":"native","item_id":card,"source_version":"1"}]});
    assert_eq!(
        board
            .link(product, "first", "begin", create, &owner)
            .unwrap()["accepted"],
        true
    );
    let db = rusqlite::Connection::open(dir.path().join("db")).unwrap();
    let saved: String = db
        .query_row("SELECT state FROM collaboration_workflows", [], |row| {
            row.get(0)
        })
        .unwrap();
    for path in ["project", "name", "namespace", "store", "kind", "duplicate"] {
        let mut state: Value = serde_json::from_str(&saved).unwrap();
        match path {
            "project" => state["workflow_ref"]["project_id"] = json!(peer),
            "name" => state["workflow_ref"]["workflow_id"] = "second".into(),
            "namespace" => state["workflow_ref"]["namespace"] = "clinic".into(),
            "store" => state["workflow_ref"]["store_id"] = "peer".into(),
            "kind" => state["workflow_ref"]["record_kind"] = "human".into(),
            _ => {
                let first = state["pbis"][0].clone();
                state["pbis"].as_array_mut().unwrap().push(first);
            }
        }
        assert_eq!(
            db.execute(
                "UPDATE collaboration_workflows SET state=?",
                [state.to_string()]
            )
            .unwrap(),
            1
        );
        assert!(matches!(
            board.supporting_work(product, &owner),
            Err(board_composition::OpenError::Incomplete)
        ));
        assert!(board.supporting_work(peer, &owner).unwrap().is_empty());
        if path != "duplicate" {
            let query = json!({"service_contract_version":PROFILE,"schema_version":"2.0","query":"workflow.find",
                "payload":{"store_id":"local","namespace":"personal","project_id":product,"q":"","limit":30,"cursor":null}});
            let write = json!({"type":"workflow.unlink","expectedRevision":1,"pbis":[{"source":"native","item_id":card,"source_version":"1"}]});
            let failed = |e: Option<board_composition::OpenError>| {
                matches!(e, Some(board_composition::OpenError::Incomplete))
            };
            let stopped = [
                failed(board.overview(product, &owner).err()),
                failed(board.snapshot(product, &owner).err()),
                failed(board.current_review(product, "first", &owner).err()),
                failed(board.query(&query, &owner).err()),
                failed(board.link(product, "first", "remove", write, &owner).err()),
            ];
            assert_eq!(stopped, [true; 5], "{path}");
            assert_eq!(
                db.query_row("SELECT count(*) FROM collaboration_operations", [], |row| {
                    row.get::<_, i32>(0)
                })
                .unwrap(),
                1
            );
            assert!(board.overview(peer, &owner).is_ok());
        }
    }
    db.execute("UPDATE collaboration_workflows SET state=?", [saved])
        .unwrap();
    assert_eq!(board.supporting_work(product, &owner).unwrap().len(), 1);
}
