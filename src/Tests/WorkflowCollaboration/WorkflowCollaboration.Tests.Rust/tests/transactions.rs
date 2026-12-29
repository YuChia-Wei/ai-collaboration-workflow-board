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
