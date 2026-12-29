use board_composition::{
    Board, OpenError,
    collaboration::{Access, PROFILE, reference},
};
use serde_json::{Value, json};
use uuid::Uuid;

fn request(id: Uuid, op: &str) -> Value {
    json!({"service_contract_version":PROFILE,"schema_version":"2.0","command":"project.create","operation_id":op,"expected_revision":0,
        "project_ref":{"store_id":"local","namespace":"personal","project_id":id},"payload":{"name":"核對門診"}})
}
#[test]
fn lost_receipt_rolls_back_even_across_registry_and_workflow_tables() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("board");
    let board = Board::web(&path).unwrap();
    let sql = rusqlite::Connection::open(&path).unwrap();
    let id = Uuid::new_v4();
    let access = Access::local(true);
    let fail = || {
        sql.execute_batch("CREATE TRIGGER fail BEFORE INSERT ON collaboration_operations BEGIN SELECT RAISE(ABORT,'test'); END;").unwrap()
    };
    let recover = || sql.execute_batch("DROP TRIGGER fail").unwrap();
    let cmd = request(id, "registration");
    fail();
    assert!(board.collaborate(cmd.clone(), &access).is_err());
    assert!(board.registry().get(id).is_err());
    recover();
    let registered = board.collaborate(cmd.clone(), &access).unwrap();
    assert_eq!(registered["accepted"], true);
    assert_eq!(board.collaborate(cmd, &access).unwrap(), registered);
    assert_eq!(board.registry().get(id).unwrap().revision, 1);
    let plan = json!({"type":"workflow.create","expectedRevision":0,"title":"核對","goal":"完成","pbis":[]});
    fail();
    assert!(
        board
            .link(id, "one", "plan", plan.clone(), &access)
            .is_err()
    );
    assert!(board.workflows(id).unwrap().is_empty());
    let count = || {
        sql.query_row("SELECT COUNT(*) FROM collaboration_events", [], |r| {
            r.get::<_, i64>(0)
        })
        .unwrap()
    };
    assert_eq!(count(), 0);
    recover();
    let receipt = board
        .link(id, "one", "plan", plan.clone(), &access)
        .unwrap();
    assert_eq!(receipt["accepted"], true);
    assert_eq!(count(), 1);
    let mut changed = plan.clone();
    changed["title"] = "改動".into();
    assert!(
        matches!(board.link(id,"one","plan",changed,&access),Err(OpenError::Refused(e)) if e.error=="operation_payload_conflict")
    );
    assert!(
        board
            .link(id, "two", "plan", plan.clone(), &access)
            .is_err()
    );
    assert!(
        board
            .link(id, "one", "plan", plan, &Access::local(false))
            .is_err()
    );
    let lookup = |name| {
        board.query(&json!({"service_contract_version":PROFILE,"schema_version":"2.0","query":"operation.get",
        "payload":{"workflow_ref":reference(id,name),"operation_id":"plan"}}),&Access::local(false))
    };
    assert!(
        matches!(lookup("two"),Err(OpenError::Refused(e)) if e.error=="operation_target_mismatch")
    );
    assert_eq!(lookup("one").unwrap()["receipt"], receipt);
    assert_eq!(count(), 1);
}
#[test]
fn find_cursor_pins_query_and_expires_on_new_matches() {
    let dir = tempfile::tempdir().unwrap();
    let board = Board::web(&dir.path().join("board")).unwrap();
    let access = Access::local(true);
    let id = Uuid::new_v4();
    board.collaborate(request(id, "create"), &access).unwrap();
    let create = |name| {
        board.link(id,name,name,json!({"type":"workflow.create","expectedRevision":0,"title":name,"goal":"done","pbis":[]}),&access).unwrap()
    };
    for name in ["b", "c"] {
        assert_eq!(create(name)["accepted"], true)
    }
    let find = |cursor: Value, q: &str| {
        board.query(&json!({"service_contract_version":PROFILE,"schema_version":"2.0","query":"workflow.find",
        "payload":{"store_id":"local","namespace":"personal","project_id":id,"q":q,"limit":1,"cursor":cursor}}),&access)
    };
    let first = find(Value::Null, "").unwrap();
    let token = first["cursor"].clone();
    assert!(token.is_string());
    assert_eq!(find(token.clone(), "").unwrap()["items"][0]["title"], "c");
    assert!(
        matches!(find(token.clone(),"other"),Err(OpenError::Refused(e)) if e.error=="invalid_cursor")
    );
    assert_eq!(create("a")["accepted"], true);
    assert!(matches!(find(token,""),Err(OpenError::Refused(e)) if e.error=="snapshot_expired"));
}

fn plan() -> Value {
    json!({"type":"workflow.create","expectedRevision":0,"title":"週日門診","goal":"核對","pbis":[]})
}
fn operation(board: &Board, id: Uuid, op: &str) -> Result<Value, OpenError> {
    board.query(
        &json!({"service_contract_version":PROFILE,"schema_version":"2.0","query":"operation.get",
        "payload":{"workflow_ref":reference(id,"clinic"),"operation_id":op}}),
        &Access::local(false),
    )
}

#[test]
fn an_orphan_event_prevents_reusing_the_operation_for_a_different_workflow() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("db");
    let board = Board::web(&path).unwrap();
    let owner = Access::local(true);
    let id = Uuid::new_v4();
    board.collaborate(request(id, "register"), &owner).unwrap();
    let first = board.link(id, "clinic", "create", plan(), &owner).unwrap();
    assert_eq!(first["accepted"], true);
    drop(board);
    let db = rusqlite::Connection::open(&path).unwrap();
    assert_eq!(
        db.execute(
            "DELETE FROM collaboration_operations WHERE operation_id='create'",
            []
        )
        .unwrap(),
        1
    );
    drop(db);
    let board = Board::web(&path).unwrap();
    let result = board.link(id, "another", "create", plan(), &owner);
    assert!(
        matches!(result, Err(OpenError::Incomplete)),
        "duplicate application {result:?}"
    );
    assert!(matches!(
        operation(&board, id, "create"),
        Err(OpenError::Incomplete)
    ));
    assert_eq!(board.workflows(id).unwrap().len(), 1);
    assert_eq!(
        operation(&board, id, "unseen").unwrap()["outcome"],
        "unknown"
    );
}

#[test]
fn impossible_decisions_cannot_be_returned_or_replayed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("db");
    let board = Board::web(&path).unwrap();
    let owner = Access::local(true);
    let id = Uuid::new_v4();
    board.collaborate(request(id, "register"), &owner).unwrap();
    let saved = board.link(id, "clinic", "create", plan(), &owner).unwrap();
    let rejected = board.link(id, "clinic", "repeat", plan(), &owner).unwrap();
    assert_eq!(saved["accepted"], true);
    assert_eq!(rejected["accepted"], false);
    assert_eq!(
        operation(&board, id, "repeat").unwrap()["receipt"],
        rejected
    );
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch(
        "CREATE TEMP TABLE original_events AS SELECT * FROM collaboration_events;
        CREATE TEMP TABLE original_operations AS SELECT * FROM collaboration_operations;",
    )
    .unwrap();
    for (op, damage) in [
        ("create", "DELETE FROM collaboration_events"),
        (
            "create",
            "UPDATE collaboration_events SET workflow_id='other'",
        ),
        ("create", "UPDATE collaboration_events SET revision=2"),
        (
            "create",
            "UPDATE collaboration_events SET event=json_set(event,'$.actor.subject_id','other')",
        ),
        (
            "create",
            "UPDATE collaboration_events SET event=json_set(event,'$.effects',json('[]'))",
        ),
        (
            "create",
            "UPDATE collaboration_operations SET receipt=json_set(receipt,'$.revision',2) WHERE operation_id='create'",
        ),
        (
            "create",
            "UPDATE collaboration_operations SET receipt=json_set(receipt,'$.before_revision',1) WHERE operation_id='create'",
        ),
        (
            "create",
            "UPDATE collaboration_operations SET receipt=json_set(receipt,'$.accepted_at','2025-02-02T02:00:00.000Z') WHERE operation_id='create'",
        ),
        (
            "repeat",
            "UPDATE collaboration_operations SET receipt=json_remove(receipt,'$.failure') WHERE operation_id='repeat'",
        ),
        (
            "repeat",
            "UPDATE collaboration_operations SET receipt=json_set(receipt,'$.operation_id','wrong') WHERE operation_id='repeat'",
        ),
        (
            "repeat",
            "UPDATE collaboration_events SET event=json_set(event,'$.operation_id','repeat')",
        ),
    ] {
        assert_eq!(db.execute(damage, []).unwrap(), 1);
        let result = operation(&board, id, op);
        assert!(
            matches!(result, Err(OpenError::Incomplete)),
            "read {damage} => {result:?}"
        );
        assert!(
            matches!(
                board.link(id, "clinic", op, plan(), &owner),
                Err(OpenError::Incomplete)
            ),
            "replay {damage}"
        );
        db.execute_batch(
            "BEGIN;
            DELETE FROM collaboration_events;
            DELETE FROM collaboration_operations;
            INSERT INTO collaboration_events SELECT * FROM original_events;
            INSERT INTO collaboration_operations SELECT * FROM original_operations;
            COMMIT;",
        )
        .unwrap();
        assert_eq!(operation(&board, id, "create").unwrap()["receipt"], saved);
        assert_eq!(
            operation(&board, id, "repeat").unwrap()["receipt"],
            rejected
        );
    }
}

#[test]
fn the_event_index_is_per_product_and_rejects_ambiguous_legacy_events_atomically() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("board");
    let ids = [Uuid::new_v4(), Uuid::new_v4()];
    let board = Board::web(&path).unwrap();
    let owner = Access::local(true);
    let original = ids.map(|id| {
        board.collaborate(request(id, "register"), &owner).unwrap();
        board.link(id, "clinic", "create", plan(), &owner).unwrap()
    });
    drop(board);
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch(
        "DROP INDEX collaboration_event_by_operation;
        PRAGMA user_version=9;",
    )
    .unwrap();
    assert_eq!(db.execute("INSERT INTO collaboration_events
        SELECT product_id, 'duplicate', revision, event FROM collaboration_events WHERE product_id=?",
        [ids[0].to_string()]).unwrap(),1);
    drop(db);
    let damaged = std::fs::read(&path).unwrap();
    assert!(matches!(Board::web(&path), Err(OpenError::Database(_))));
    assert_eq!(damaged, std::fs::read(&path).unwrap());

    let db = rusqlite::Connection::open(&path).unwrap();
    assert_eq!(
        db.execute(
            "DELETE FROM collaboration_events WHERE workflow_id='duplicate'",
            []
        )
        .unwrap(),
        1
    );
    drop(db);
    let board = Board::web(&path).unwrap();
    let db = rusqlite::Connection::open(&path).unwrap();
    let index: String = db
        .query_row(
            "EXPLAIN QUERY PLAN SELECT event FROM collaboration_events
         WHERE product_id='p' AND json_extract(event,'$.operation_id')='o'",
            [],
            |r| r.get(3),
        )
        .unwrap();
    assert!(
        index.contains("collaboration_event_by_operation"),
        "{index}"
    );
    assert_eq!(
        db.pragma_query_value(None, "user_version", |r| r.get::<_, u32>(0))
            .unwrap(),
        10
    );
    for (id, saved) in ids.into_iter().zip(original) {
        assert_eq!(operation(&board, id, "create").unwrap()["receipt"], saved);
        assert_eq!(
            board.link(id, "clinic", "create", plan(), &owner).unwrap(),
            saved
        );
        assert_eq!(board.workflows(id).unwrap().len(), 1);
    }
}

#[test]
fn project_directory_uses_registry_order_and_cursor_while_preserving_each_identity() {
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("board");
    let board = Board::web(&file).unwrap();
    let writer = Access::local(true);
    let reader = Access::local(false);
    let examples: Vec<Value> = serde_json::from_str(include_str!(
        "../../../../BC-Contracts/Collaboration/examples.json"
    ))
    .unwrap();
    let mut list = examples
        .into_iter()
        .find(|item| item["id"] == "P03")
        .unwrap()["value"]
        .take();
    assert_eq!(
        board.query(&list, &reader).unwrap(),
        json!({"items":[],"has_more":false,"cursor":null})
    );
    let keys = [1, 2, 3].map(Uuid::from_u128);
    for id in keys.into_iter().rev() {
        let receipt = board.collaborate(request(id, "same"), &writer).unwrap();
        assert_eq!(receipt["accepted"], true);
    }
    let mut rename = request(keys[1], "rename");
    rename["command"] = "project.rename".into();
    rename["expected_revision"] = 1.into();
    rename["payload"]["name"] = "🧪 例外".into();
    assert_eq!(
        board.collaborate(rename, &writer).unwrap()["accepted"],
        true
    );
    list["payload"]["limit"] = 2.into();
    let first = board.query(&list, &reader).unwrap();
    let cursor = board.registry().list(2, None).unwrap().next_cursor.unwrap();
    let item = |i: usize| {
        json!({"project_ref":{"store_id":"local","namespace":"personal","project_id":keys[i]},
        "name":if i==1 {"🧪 例外"}else{"核對門診"},"revision":if i==1{2}else{1},"workflow_contract":PROFILE})
    };
    assert_eq!(
        first,
        json!({"items":[item(0),item(1)],"has_more":true,"cursor":cursor})
    );
    drop(board);
    let board = Board::web(&file).unwrap();
    list["payload"]["cursor"] = first["cursor"].clone();
    assert_eq!(
        board.query(&list, &reader).unwrap(),
        json!({"items":[item(2)],"has_more":false,"cursor":null})
    );
    list["payload"]["limit"] = 1.into();
    assert_eq!(
        board.query(&list, &reader).unwrap_err().to_string(),
        "invalid_cursor"
    );
}
