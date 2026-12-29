use board_composition::Board;
use product_planning::product_registry::{Action, Change, Receipt};
use serde_json::{Value, json};
use std::{sync::Barrier, thread};
use uuid::Uuid;

fn given_history() -> Value {
    let fixture = include_str!("../../../Conformance/ProductRegistry/rename-recovery.json");
    let history: Value = serde_json::from_str(fixture).unwrap();
    assert_eq!(history["scenario"], "product-registry/rename-recovery/v1");
    history
}

fn command(id: Uuid, action: Action, input: &Value) -> Change {
    Change {
        product_id: id,
        action,
        request: serde_json::from_value(input.clone()).unwrap(),
    }
}

fn then_accepted(receipt: &Receipt, change: &Change, state: &Value) {
    assert_eq!(
        json!(receipt),
        json!({
            "productId":change.product_id, "operationId":change.request.operation_id,
            "accepted":true,"revision":state["revision"],"error":null,
            "product":{"id":change.product_id,"name":state["name"],"revision":state["revision"]}
        })
    );
}

fn then_catalog(board: &Board, h: &Value, state: &Value) {
    let mut ids = h["peers"].as_array().unwrap().clone();
    ids.push(h["target"].clone());
    ids.sort_by_key(|v| v.to_string());
    let mut expected = vec![];
    for id in ids {
        let mut product = if id == h["target"] {
            state.clone()
        } else {
            h["expected"]["created"].clone()
        };
        product["id"] = id.clone();
        assert_eq!(
            json!(
                board
                    .registry()
                    .get(serde_json::from_value(id).unwrap())
                    .unwrap()
            ),
            product
        );
        expected.push(product);
    }
    assert_eq!(
        json!(board.registry().list(50, None).unwrap()),
        json!({"items":expected,"nextCursor":null})
    );
}

fn when_creating_namesakes(board: &Board, h: &Value, target: Uuid) -> Vec<(Change, Receipt)> {
    let registry = board.registry();
    assert!(registry.list(50, None).unwrap().items.is_empty());
    let create = command(target, Action::Create, &h["create"]);
    let first = registry.change(&create).unwrap();
    then_accepted(&first, &create, &h["expected"]["created"]);
    assert_eq!(registry.change(&create).unwrap(), first);
    let mut other = create.clone();
    other.request.name = h["changedName"].as_str().unwrap().into();
    assert_eq!(
        registry.change(&other).unwrap_err().to_string(),
        h["expected"]["payloadConflict"]
    );
    let mut saved = vec![(create, first)];
    for peer in h["peers"].as_array().unwrap() {
        let id = serde_json::from_value(peer.clone()).unwrap();
        let create = command(id, Action::Create, &h["create"]);
        assert_eq!(
            registry.receipt(id, create.request.operation_id).unwrap(),
            None
        );
        let receipt = registry.change(&create).unwrap();
        then_accepted(&receipt, &create, &h["expected"]["created"]);
        saved.push((create, receipt));
    }
    saved
}

fn when_racing(board: &Board, h: &Value, target: Uuid) -> Vec<(Change, Receipt)> {
    let barrier = Barrier::new(2);
    assert_eq!(h["race"].as_array().unwrap().len(), 2);
    thread::scope(|scope| {
        let handles: Vec<_> = h["race"]
            .as_array()
            .unwrap()
            .iter()
            .map(|input| {
                scope.spawn(|| {
                    let change = command(target, Action::Rename, input);
                    barrier.wait();
                    let receipt = board.registry().change(&change).unwrap();
                    (change, receipt)
                })
            })
            .collect();
        handles.into_iter().map(|t| t.join().unwrap()).collect()
    })
}

#[test]
fn pr_01_02_03_same_names_race_and_lost_confirmation() {
    let h = given_history();
    let target = serde_json::from_value(h["target"].clone()).unwrap();
    let expected = &h["expected"];
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("registry.sqlite");
    let board = Board::web(&file).unwrap();
    let mut saved = when_creating_namesakes(&board, &h, target);
    then_catalog(&board, &h, &expected["created"]);
    let race = when_racing(&board, &h, target);
    assert_eq!(race.iter().filter(|(_, r)| r.accepted).count(), 1);
    for (change, receipt) in &race {
        if receipt.accepted {
            let state = json!({"name":change.request.name,"revision":expected["race"]["revision"]});
            then_accepted(receipt, change, &state);
            then_catalog(&board, &h, &state);
        } else {
            assert_eq!(
                json!(receipt),
                json!({"productId":target,"operationId":change.request.operation_id,
                "product":null,"accepted":false,"error":expected["race"]["conflict"],"revision":expected["race"]["revision"]})
            );
        }
    }
    saved.extend(race);
    let lost = command(target, Action::Rename, &h["unconfirmed"]);
    board.registry().change(&lost).unwrap();
    drop(board);
    let board = Board::web(&file).unwrap();
    let registry = board.registry();
    let recovered = registry
        .receipt(target, lost.request.operation_id)
        .unwrap()
        .unwrap();
    then_accepted(&recovered, &lost, &expected["recovered"]);
    saved.insert(0, (lost, recovered));
    for (change, original) in &saved {
        assert_eq!(
            registry
                .receipt(change.product_id, change.request.operation_id)
                .unwrap()
                .as_ref(),
            Some(original)
        );
    }
    for (change, original) in saved {
        assert_eq!(registry.change(&change).unwrap(), original);
        then_catalog(&board, &h, &expected["recovered"]);
    }
}

#[test]
fn receipt_write_failure_and_busy_lock_leave_no_partial_product() {
    use product_planning::product_registry::Error;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("failure.sqlite");
    let board = Board::web(&file).unwrap();
    let registry = board.registry();
    let id = Uuid::new_v4();
    let create = command(id, Action::Create, &given_history()["create"]);
    let sql = rusqlite::Connection::open(file).unwrap();
    sql.execute_batch("BEGIN IMMEDIATE").unwrap();
    assert!(matches!(registry.change(&create), Err(Error::Busy)));
    sql.execute_batch("ROLLBACK; CREATE TRIGGER fail BEFORE INSERT ON registry_operations BEGIN SELECT RAISE(ABORT,'failure'); END;").unwrap();
    assert!(matches!(registry.change(&create), Err(Error::Storage)));
    assert!(matches!(registry.get(id), Err(Error::NotFound)));
    assert!(
        registry
            .receipt(id, create.request.operation_id)
            .unwrap()
            .is_none()
    );
    sql.execute_batch("DROP TRIGGER fail").unwrap();
    assert!(registry.change(&create).unwrap().accepted);
}

#[test]
fn same_operation_binds_raw_name_action_and_revision() {
    use product_planning::product_registry::{Error, Rejection};
    let dir = tempfile::tempdir().unwrap();
    let board = Board::web(&dir.path().join("db")).unwrap();
    let registry = board.registry();
    let id = Uuid::new_v4();
    let create = command(id, Action::Create, &given_history()["create"]);
    let original = registry.change(&create).unwrap();
    let mut trimmed = create.clone();
    trimmed.request.name = trimmed.request.name.trim().into();
    let mut later = create.clone();
    later.request.expected_revision = 1;
    let rename = Change {
        action: Action::Rename,
        ..create.clone()
    };
    for change in [trimmed, later, rename] {
        assert!(matches!(
            registry.change(&change),
            Err(Error::PayloadConflict)
        ));
    }
    assert_eq!(registry.change(&create).unwrap(), original);
    let mut again = create.clone();
    again.request.operation_id = Uuid::new_v4();
    let rejected = registry.change(&again).unwrap();
    assert_eq!(rejected.error, Some(Rejection::ProductAlreadyExists));
    assert_eq!(
        registry.receipt(id, again.request.operation_id).unwrap(),
        Some(rejected)
    );
    assert_eq!(Some(registry.get(id).unwrap()), original.product);
}

#[test]
fn refusals_for_a_missing_or_existing_product_keep_the_original_revision_and_reason() {
    use product_planning::product_registry::{Error, Rejection};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("decisions");
    let case = given_history();
    let id = serde_json::from_value(case["target"].clone()).unwrap();
    let missing = command(id, Action::Rename, &case["race"][0]);
    let mut wrong_start = command(id, Action::Create, &case["race"][1]);
    let create = command(id, Action::Create, &case["create"]);
    let board = Board::web(&path).unwrap();
    let registry = board.registry();
    let absent = registry.change(&missing).unwrap();
    let stale = registry.change(&wrong_start).unwrap();
    assert_eq!(absent.error, Some(Rejection::ProductNotFound));
    assert_eq!(stale.error, Some(Rejection::RevisionConflict));
    assert_eq!((absent.revision, stale.revision), (0, 0));
    let accepted = registry.change(&create).unwrap();
    assert!(accepted.accepted);
    wrong_start.request.operation_id = Uuid::new_v4();
    let duplicate = registry.change(&wrong_start).unwrap();
    assert_eq!(duplicate.error, Some(Rejection::ProductAlreadyExists));
    assert_eq!(duplicate.revision, accepted.revision);
    let copy = Board::web(&path).unwrap();
    let checked = copy.registry();
    let db = rusqlite::Connection::open(&path).unwrap();
    for (op, original, wrong) in [
        (&missing, &absent, Rejection::RevisionConflict),
        (&wrong_start, &duplicate, Rejection::ProductNotFound),
    ] {
        let store = |r: &Receipt| {
            assert_eq!(
                db.execute(
                    "UPDATE registry_operations SET receipt=? WHERE operation_id=?",
                    [
                        serde_json::to_string(r).unwrap(),
                        op.request.operation_id.to_string()
                    ]
                )
                .unwrap(),
                1
            )
        };
        store(&Receipt {
            error: Some(wrong),
            ..original.clone()
        });
        assert!(matches!(
            checked.receipt(id, op.request.operation_id),
            Err(Error::Storage)
        ));
        assert!(matches!(checked.change(op), Err(Error::Storage)));
        store(original);
        assert_eq!(&checked.change(op).unwrap(), original);
    }
    let op = serde_json::from_value(case["race"][1]["operationId"].clone()).unwrap();
    assert_eq!(checked.receipt(id, op).unwrap(), Some(stale));
    assert_eq!(checked.get(id).unwrap(), accepted.product.unwrap());
}

#[test]
fn concurrent_readers_share_a_cursor_and_can_reuse_it_without_another_write_lock() {
    use product_planning::product_registry::Error;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pages");
    let board = Board::web(&path).unwrap();
    let h = given_history();
    when_creating_namesakes(
        &board,
        &h,
        serde_json::from_value(h["target"].clone()).unwrap(),
    );
    let all = board.registry().directory().unwrap();
    assert!(all.len() >= 3);
    let gate = Barrier::new(4);
    let cursors = thread::scope(|scope| {
        let jobs = (0..4)
            .map(|_| {
                scope.spawn(|| {
                    gate.wait();
                    let page = board.registry().list(1, None).unwrap();
                    assert_eq!(page.items, &all[..1]);
                    page.next_cursor.unwrap()
                })
            })
            .collect::<Vec<_>>();
        jobs.into_iter()
            .map(|job| job.join().unwrap())
            .collect::<Vec<_>>()
    });
    assert!(cursors.iter().all(|c| *c == cursors[0]));
    let first = Some(cursors[0]);
    let second = board.registry().list(1, first).unwrap().next_cursor;
    assert!(second.is_some());
    assert_ne!(first, second);
    drop(board);
    let board = Board::web(&path).unwrap();
    let registry = board.registry();
    let mut db = rusqlite::Connection::open(&path).unwrap();
    let tx = db
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .unwrap();
    for (input, expected, offset) in [(None, first, 0), (first, second, 1)] {
        let page = registry.list(1, input).unwrap();
        assert_eq!(page.next_cursor, expected);
        assert_eq!(page.items, [all[offset].clone()]);
    }
    assert!(matches!(registry.list(2, first), Err(Error::Invalid(_))));
    assert!(matches!(
        registry.list(1, Some(Uuid::new_v4())),
        Err(Error::Invalid(_))
    ));
    assert_eq!(
        tx.query_row("SELECT count(*) FROM registry_pages", [], |r| r
            .get::<_, u32>(0))
            .unwrap(),
        2
    );
    tx.rollback().unwrap();
}
