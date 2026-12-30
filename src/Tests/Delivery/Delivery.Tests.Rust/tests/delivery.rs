use board_composition::{Board, Operation, Receipt, delivery::Change, product_backlog};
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

fn operation(id: Uuid, revision: i32, command: &str, payload: Value) -> Operation<Change> {
    Operation {
        product_id: id,
        operation_id: Uuid::new_v4(),
        actor: "owner".into(),
        expected_revision: revision,
        change: serde_json::from_value(
            json!({"command":format!("delivery.{command}"),"payload":payload}),
        )
        .unwrap(),
    }
}
fn accepted(r: Receipt) -> i32 {
    assert!(r.accepted, "{r:?}");
    r.revision
}
fn create(board: &Board, id: Uuid, item: Uuid) {
    let create=product_backlog::Operation{product_id:id,operation_id:Uuid::new_v4(),actor:"owner".into(),
        request:serde_json::from_value(json!({"type":"create","expectedRevision":0,"data":{"itemId":item,"title":"門診預約","kind":"Epic"}})).unwrap()};
    assert!(board.plan(&create).unwrap().accepted);
}
#[test]
fn snapshots_remain_product_scoped_and_follow_observations() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("board");
    let board = Board::web(&path).unwrap();
    let id = product(&board);
    let other = product(&board);
    let item = Uuid::new_v4();
    create(&board, id, item);
    let scope = json!([{"item_id":item,"outcome":"完成","included":true,"coverage":"full"}]);
    let mut draft = operation(
        other,
        0,
        "draft",
        json!({"handoff_id":"H","recipient":"醫院","artifact":"app:1","scope":scope}),
    );
    let refused = board.deliver(&draft).unwrap();
    assert_eq!(refused.status, 404);
    create(&board, other, item);
    assert_eq!(board.deliver(&draft).unwrap(), refused);
    draft.product_id = id;
    let receipt = board.deliver(&draft).unwrap();
    assert!(receipt.accepted);
    let at = "2026-11-02T10:00:00.123Z";
    let send = |revision, command, payload| {
        accepted(
            board
                .deliver(&operation(id, revision, command, payload))
                .unwrap(),
        )
    };
    send(
        1,
        "record",
        json!({"handoff_id":"H","artifact":"app:1","recipient":"醫院","evidence_kind":"交付紀錄","evidence":"簽收","occurred_at":at}),
    );
    send(
        2,
        "environment",
        json!({"environment_id":"prod","name":"正式","purpose":"","retired":false}),
    );
    send(
        3,
        "policy",
        json!({"primary_environment_id":"prod","recipient":"","evidence_kind":"交付紀錄"}),
    );
    let mut attempt = json!({"attempt_id":"a1","artifact":"app:1","environment_id":"prod","mode":"deploy","previous_id":null,
       "handoff_id":"H","result":"failed","evidence":"記錄","occurred_at":at,"scope":scope});
    send(4, "attempt", attempt.clone());
    attempt["mode"] = json!("retry");
    attempt["attempt_id"] = json!("a2");
    attempt["handoff_id"] = Value::Null;
    attempt["previous_id"] = json!("a1");
    attempt["result"] = json!("succeeded");
    send(5, "attempt", attempt.clone());
    let m = board.delivery(id).unwrap().milestones(None, None);
    assert!(m.awaiting_observation);
    assert!(m.deployed.is_empty());
    assert_eq!(m.delivered, vec![item]);
    send(
        6,
        "observe",
        json!({"observation_id":"o","environment_id":"prod","artifact":"app:1","evidence":"雜湊","occurred_at":at}),
    );
    let m = board.item_delivery(id, item, None, None).unwrap();
    assert!(m.delivered && m.deployed && !m.partial_deployment && !m.awaiting_observation);
    assert_eq!(m.attempts[1].handoff_id.as_deref(), Some("H"));
    assert!(
        board
            .delivery(id)
            .unwrap()
            .milestones(Some("外院"), None)
            .delivered
            .is_empty()
    );
    attempt["mode"] = json!("rollback");
    attempt["attempt_id"] = json!("a3");
    attempt["artifact"] = json!("app:0");
    attempt["previous_id"] = json!("a2");
    attempt["occurred_at"] = json!("2026-11-02T10:01:00.123Z");
    send(7, "attempt", attempt);
    drop(board);
    let reopened = Board::web(&path).unwrap();
    assert_eq!(reopened.deliver(&draft).unwrap(), receipt);
    let delivery = reopened.delivery(id).unwrap();
    assert_eq!(delivery.revision, 8);
    assert_eq!(delivery.attempts[2].effect, "restore");
    assert!(delivery.attempts[2].handoff_id.is_none());
    assert!(delivery.milestones(None, None).awaiting_observation);
    assert_eq!(reopened.delivery(other).unwrap().revision, 0);
}

#[test]
fn receipt_failure_cannot_commit_a_delivery() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("db");
    let board = Board::web(&path).unwrap();
    let id = product(&board);
    let op = operation(
        id,
        0,
        "environment",
        json!({"environment_id":"dev","name":"測試","retired":false,"purpose":""}),
    );
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch("CREATE TRIGGER reject BEFORE INSERT ON delivery_operations BEGIN SELECT RAISE(ABORT,'test'); END;").unwrap();
    assert!(board.deliver(&op).is_err());
    assert_eq!(board.delivery(id).unwrap().revision, 0);
    assert_eq!(board.delivery_receipt(id, op.operation_id).unwrap(), None);
    db.execute_batch("DROP TRIGGER reject").unwrap();
    assert_eq!(accepted(board.deliver(&op).unwrap()), 1);
}

#[test]
fn a_missing_outcome_is_never_dropped_from_the_receipt_payload() {
    use board_composition::OpenError;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("board");
    let board = Board::web(&path).unwrap();
    let id = product(&board);
    let item = Uuid::new_v4();
    create(&board, id, item);
    let outcome = json!({"item_id":item,"outcome":"完成","included":true});
    let draft = |scope| {
        operation(
            id,
            0,
            "draft",
            json!({"handoff_id":"handoff","artifact":"app:1","recipient":"醫院","scope":scope}),
        )
    };
    let original = draft(json!([outcome, null]));
    let rejected = board.deliver(&original).unwrap();
    assert_eq!(rejected.error.as_deref(), Some("invalid_delivery_scope"));
    assert!(board.delivery(id).unwrap().handoffs.is_empty());
    let mut valid = draft(json!([outcome]));
    assert_eq!(accepted(board.deliver(&valid).unwrap()), 1);
    drop(board);

    let reopened = Board::web(&path).unwrap();
    valid.operation_id = original.operation_id;
    assert!(matches!(
        reopened.deliver(&valid),
        Err(OpenError::Conflict("operation_payload_conflict"))
    ));
    assert_eq!(reopened.deliver(&original).unwrap(), rejected);
    assert_eq!(reopened.delivery(id).unwrap().revision, 1);
}
