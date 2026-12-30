use board_composition::Board;
use board_composition::work_records::Record;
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
fn command(workflow: &str, revision: u64, kind: &str, payload: Value) -> Record {
    json!({"service_contract_version":"framework-board/1","workflow_id":workflow,"operation_id":Uuid::new_v4(),"type":kind,"expected_revision":revision,"payload":payload}).into()
}
fn create() -> Record {
    command(
        "audit",
        0,
        "create_workflow",
        json!({"title":"人工盤點","goal":"確認","authorized_scope":"院方","workflow_kind":"audit","owner_skill":"ops","next_step":"確認","next_owner":"ops"}),
    )
}

use board_composition::{OpenError, work_records::Access};
#[test]
fn identity_bound_context_and_exact_document_survive_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("db");
    let board = Board::web(&path).unwrap();
    let owner = Access::personal(product(&board));
    let another = Access {
        principal: "another".into(),
        ..owner.clone()
    };
    let peer = Access::personal(product(&board));
    let cmd = create();
    for person in [&owner, &another, &peer] {
        assert_eq!(board.record(person, &cmd).unwrap()["revision"], 1)
    }
    let original = command(
        "audit",
        1,
        "document",
        json!({"id":"D","action":"create","content":"初稿\n","required":true,"final":true}),
    );
    let receipt = board.record(&owner, &original).unwrap();
    let op = original["operation_id"].as_str().unwrap();
    let bad = command(
        "audit",
        2,
        "document",
        json!({"id":"D","action":"revise","content":"修訂"}),
    );
    assert!(
        matches!(board.record(&owner,&bad),Err(OpenError::Refused(e)) if e.error=="final_requires_successor")
    );
    assert_eq!(
        board
            .records(&owner)
            .receipt(bad["operation_id"].as_str().unwrap())
            .unwrap(),
        None
    );
    assert!(
        board
            .record(
                &owner,
                &command("audit", 2, "document", json!({"id":"D","action":"archive"}))
            )
            .is_err()
    );
    let mut valid = bad;
    valid["payload"]["relation"] = "addendum".into();
    assert_eq!(board.record(&owner, &valid).unwrap()["revision"], 3);
    drop(board);
    let board = Board::web(&path).unwrap();
    assert_eq!(board.record(&owner, &original).unwrap(), receipt);
    assert_eq!(
        board.records(&owner).receipt(op).unwrap().as_ref(),
        Some(&receipt)
    );
    let mut mismatch = original.clone();
    mismatch["payload"]["content"] = "其他".into();
    assert!(
        matches!(board.record(&owner,&mismatch),Err(OpenError::Refused(e)) if e.error=="idempotency_payload_mismatch")
    );
    let read = Access {
        roles: vec!["read".into()],
        ..owner.clone()
    };
    assert!(board.record(&read, &original).is_err());
    let ctx = board.records(&read).context("audit").unwrap();
    assert_eq!(ctx["workflow"]["revision"], 3);
    assert_eq!(ctx["events"].as_array().unwrap().len(), 3);
    assert!(!ctx.to_string().contains("初稿"));
    assert_eq!(
        board.records(&read).document("audit", "D", 1).unwrap()["content"],
        "初稿\n"
    );
    for person in [&peer, &another] {
        assert!(board.records(person).document("audit", "D", 1).is_err());
        assert_eq!(board.records(person).receipt(op).unwrap(), None);
        assert_eq!(
            board.records(person).context("audit").unwrap()["workflow"]["revision"],
            1
        );
    }
}

#[test]
fn task_dependencies_evidence_and_receipt_rollback() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("db");
    let b = Board::web(&path).unwrap();
    let a = Access::personal(product(&b));
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch("CREATE TRIGGER fail BEFORE INSERT ON record_operations BEGIN SELECT RAISE(ABORT,'test'); END;").unwrap();
    assert!(b.record(&a, &create()).is_err());
    assert!(b.records(&a).list().unwrap().is_empty());
    assert!(b.records(&a).events(0).unwrap().is_empty());
    db.execute_batch("DROP TRIGGER fail").unwrap();
    b.record(&a, &create()).unwrap();
    let update = |rev, kind, p| b.record(&a, &command("audit", rev, kind, p));
    update(
        1,
        "add_task",
        json!({"id":"A","title":"核對","owner_skill":"ops"}),
    )
    .unwrap();
    update(
        2,
        "add_task",
        json!({"id":"B","title":"回報","owner_skill":"ops","dependencies":["A"]}),
    )
    .unwrap();
    assert!(
        update(
            3,
            "transition",
            json!({"task_id":"B","status":"in_progress"})
        )
        .is_err()
    );
    update(
        3,
        "transition",
        json!({"task_id":"A","status":"in_progress"}),
    )
    .unwrap();
    let finish = json!({"task_id":"A","status":"completed","finding_status":"addressed","evidence_ids":["E"],"result_summary":"已核對","next_task_id":"B"});
    assert!(update(4, "transition", finish.clone()).is_err());
    update(
        4,
        "evidence",
        json!({"id":"E","command":"比對","result":"相符","outcome":"passed","environment":{}}),
    )
    .unwrap();
    update(5, "transition", finish).unwrap();
    let w = b.records(&a).get("audit").unwrap().unwrap();
    assert_eq!(w["steps"]["B"]["status"], "in_progress");
    assert_eq!(b.records(&a).events(2).unwrap().len(), 4);
}

#[test]
fn directory_search_pages_after_filtering_without_disclosing_documents_or_other_owners() {
    use board_composition::work_records::Search;
    let dir = tempfile::tempdir().unwrap();
    let board = Board::web(&dir.path().join("db")).unwrap();
    let a = Access::personal(product(&board));
    let b = Access {
        principal: "second".into(),
        ..a.clone()
    };
    let link = "https://clinic.test/X";
    for i in 1..=35 {
        let mut entry = create();
        entry["workflow_id"] = format!("room-{i:02}").into();
        entry["payload"]["title"] = "門診核對".into();
        if i % 2 == 0 {
            entry["payload"]["work_items"] = json!([{"url":link}]).into();
        }
        board.record(&a, &entry).unwrap();
    }
    board.record(&b, &create()).unwrap();
    let records = board.records(&a);
    let first = records.search(&Search::default()).unwrap();
    assert_eq!((first.items.len(), first.total, first.offset), (30, 35, 0));
    assert_eq!(first.items[0]["id"], "room-01");
    assert_eq!(first.items[29]["id"], "room-30");
    assert!(
        first
            .items
            .iter()
            .all(|r| r.get("documents").is_none() && r.get("goal").is_none())
    );
    assert_eq!(
        board.records(&b).search(&Search::default()).unwrap().total,
        1
    );

    let mut search = Search {
        query: "ROOM".into(),
        status: "pending".into(),
        external_link: link.into(),
        offset: 5,
        limit: Some(4),
    };
    let indexed = records.directory(&search, None).unwrap();
    assert_eq!(
        (indexed.total, indexed.offset, indexed.items.len()),
        (17, 5, 4)
    );
    let selected = records.search(&search).unwrap();
    assert_eq!(selected.total, indexed.total);
    assert_eq!(selected.items.len(), 4);
    for (i, listing) in indexed.items.iter().enumerate() {
        assert_eq!(listing.id, format!("room-{}", 12 + 2 * i));
        assert_eq!(selected.items[i]["id"], listing.id);
        assert_eq!(selected.items[i]["revision"], listing.revision);
    }
    let anchored = records.directory(&search, Some("room-34")).unwrap();
    assert_eq!((anchored.offset, anchored.items.len()), (16, 1));
    search.offset = 99;
    let beyond = records.search(&search).unwrap();
    assert_eq!(
        (beyond.total, beyond.offset, beyond.items.len()),
        (17, 99, 0)
    );
    search.external_link.make_ascii_lowercase();
    assert_eq!(records.search(&search).unwrap().total, 0);
    for (offset, limit) in [(-1, None), (0, Some(0)), (0, Some(101))] {
        search.offset = offset;
        search.limit = limit;
        assert!(
            matches!(records.search(&search),Err(OpenError::Refused(e)) if e.error=="invalid_page")
        );
    }
}

#[test]
fn a_receipt_and_its_recorded_command_are_an_indivisible_decision() {
    use rusqlite::Connection;
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("records.sqlite");
    let board = Board::web(&db).unwrap();
    let owner = Access::personal(product(&board));
    let command = create();
    let op = command["operation_id"].as_str().unwrap();
    let saved = board.record(&owner, &command).unwrap();
    let sql = Connection::open(&db).unwrap();
    let original: String = sql
        .query_row("SELECT body FROM record_events", [], |row| row.get(0))
        .unwrap();
    let refuse = || {
        assert!(matches!(
            board.records(&owner).receipt(op),
            Err(OpenError::Incomplete)
        ));
        assert!(matches!(
            board.record(&owner, &command),
            Err(OpenError::Incomplete)
        ));
        assert_eq!(
            board.records(&owner).get("audit").unwrap().unwrap()["revision"],
            1
        );
    };
    for damaged in [
        "UPDATE record_events SET body=json_set(body,'$.command.payload.title','另筆')",
        "UPDATE record_events SET body=json_set(body,'$.principal','other')",
        "UPDATE record_events SET body=json_set(body,'$.after_revision',7)",
        "UPDATE record_events SET body=json_set(body,'$.command.expected_revision',true)",
        "UPDATE record_events SET body=json_set(body,'$.operation_id','other')",
    ] {
        sql.execute(damaged, []).unwrap();
        refuse();
        sql.execute("UPDATE record_events SET body=?", [&original])
            .unwrap();
    }
    sql.execute("DELETE FROM record_operations", []).unwrap();
    refuse();
    sql.execute(
        "INSERT INTO record_operations VALUES (?,?,?)",
        rusqlite::params![owner.scope(), op, saved.to_string()],
    )
    .unwrap();
    assert_eq!(board.record(&owner, &command).unwrap(), saved);
    sql.execute("DELETE FROM record_events", []).unwrap();
    refuse();
}

#[test]
fn event_operation_index_upgrades_in_place_and_aborts_on_ambiguous_history() {
    use rusqlite::Connection;
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("records.sqlite");
    let board = Board::web(&db).unwrap();
    let owner = Access::personal(product(&board));
    let mut first = create();
    first["operation_id"] = "開始\0甲".into();
    let first_receipt = board.record(&owner, &first).unwrap();
    let mut second = create();
    second["operation_id"] = "開始\0乙".into();
    second["workflow_id"] = "review".into();
    let second_receipt = board.record(&owner, &second).unwrap();
    drop(board);
    // Model Web schema 8, which could not enforce event uniqueness at the SQL layer.
    let sql = Connection::open(&db).unwrap();
    sql.execute_batch(
        "DROP INDEX collaboration_event_by_operation;
        DROP INDEX record_event_by_operation; PRAGMA user_version=8;
        INSERT INTO record_events SELECT scope,3,workflow,body FROM record_events WHERE seq=1;",
    )
    .unwrap();
    drop(sql);
    let damaged = std::fs::read(&db).unwrap();
    assert!(matches!(Board::web(&db), Err(OpenError::Database(_))));
    assert_eq!(damaged, std::fs::read(&db).unwrap());

    let sql = Connection::open(&db).unwrap();
    assert_eq!(
        sql.execute("DELETE FROM record_events WHERE seq=3", [])
            .unwrap(),
        1
    );
    drop(sql);
    let board = Board::web(&db).unwrap();
    for (cmd, saved) in [(&first, &first_receipt), (&second, &second_receipt)] {
        let op = cmd["operation_id"].as_str().unwrap();
        assert_eq!(
            board.records(&owner).receipt(op).unwrap().as_ref(),
            Some(saved)
        );
        assert_eq!(&board.record(&owner, cmd).unwrap(), saved);
    }
    let sql = Connection::open(&db).unwrap();
    let index: String = sql
        .query_row(
            "EXPLAIN QUERY PLAN SELECT seq FROM record_events
        WHERE scope='s' AND json_extract(body,'$.operation_id')='op'",
            [],
            |row| row.get(3),
        )
        .unwrap();
    assert!(index.contains("record_event_by_operation"), "{index}");
    assert_eq!(
        sql.pragma_query_value(None, "user_version", |row| row.get::<_, i32>(0))
            .unwrap(),
        10
    );
    assert_eq!(board.records(&owner).events(0).unwrap().len(), 2);
}
