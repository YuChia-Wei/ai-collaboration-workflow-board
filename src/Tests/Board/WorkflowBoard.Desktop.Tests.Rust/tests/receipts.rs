use board_composition::{product_backlog as backlog, product_registry as registry};
use board_desktop::workspace::{Intent, Workspace};
use rusqlite::{Connection, params};
use serde_json::Value;
use uuid::Uuid;

#[test]
fn a_receipt_for_another_item_cannot_acknowledge_a_pending_edit() {
    let dir = tempfile::tempdir().unwrap();
    let work = Workspace::open(dir.path()).unwrap();
    let (create, _) = register(&work);
    let product_id = create.product_id;
    let op = add_card(product_id);
    let saved = work.submit_plan(&op).unwrap();
    let db = Connection::open(dir.path().join("desktop-rust.sqlite")).unwrap();
    let substitute = |receipt: &backlog::Receipt| {
        assert_eq!(
            db.execute(
                "UPDATE planning_operations SET receipt=? WHERE product_id=? AND operation_id=?",
                params![
                    serde_json::to_string(receipt).unwrap(),
                    product_id.to_string(),
                    op.operation_id.to_string()
                ]
            )
            .unwrap(),
            1
        );
    };
    for wrong in [
        backlog::Receipt {
            product_id: Uuid::new_v4(),
            ..saved.clone()
        },
        backlog::Receipt {
            operation_id: Uuid::new_v4(),
            ..saved.clone()
        },
    ] {
        substitute(&wrong);
        assert!(
            work.check_plan(&op).is_err(),
            "a different receipt was exposed"
        );
        assert!(
            work.submit_plan(&op).is_err(),
            "replay returned somebody else's result"
        );
        assert!(work.confirm_plan(&op, &saved).is_err());
        assert_eq!(
            work.planning_pending(product_id).unwrap(),
            std::slice::from_ref(&op)
        );
        assert_eq!(work.plan(product_id).unwrap().backlog.revision, 1);
    }
    substitute(&saved);
    assert_eq!(work.check_plan(&op).unwrap().as_ref(), Some(&saved));
    work.confirm_plan(&op, &saved).unwrap();
    assert!(work.planning_pending(product_id).unwrap().is_empty());
}

#[test]
fn failed_acknowledgement_and_a_peer_with_no_receiver_still_prompt_for_recovery() {
    use board_desktop::windows::{Editor, Task, Window, Worker};
    use std::time::{Duration, Instant};
    fn settle(window: &mut Window, worker: &Worker) {
        let start = Instant::now();
        while window.busy() {
            assert!(start.elapsed() < Duration::from_secs(10));
            window.poll(worker);
            std::thread::yield_now();
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let worker = Worker::start(Workspace::open(dir.path()).unwrap());
    let db = Connection::open(dir.path().join("desktop-rust.sqlite")).unwrap();
    let mut first = Window::default();
    let mut other = Window::default();
    for window in [&mut first, &mut other] {
        window.send(&worker, Task::Refresh);
        settle(window, &worker);
        assert!(window.loaded && !window.recovery);
    }
    db.execute_batch("CREATE TRIGGER deny_ack BEFORE DELETE ON desktop_intents BEGIN SELECT RAISE(ABORT,'test: denied'); END;").unwrap();
    let a = Editor {
        name: "門診 A".into(),
        ..Default::default()
    }
    .command();
    first.send(&worker, Task::Submit(a.clone()));
    settle(&mut first, &worker);
    assert!(first.recovery);
    assert!(first.error.as_ref().unwrap().contains("尚未清除"));
    assert_eq!(first.data.pending, std::slice::from_ref(&a));
    db.execute_batch("DROP TRIGGER deny_ack").unwrap();
    drop(first);
    let b = Editor {
        name: "門診 B".into(),
        ..Default::default()
    }
    .command();
    other.send(&worker, Task::Submit(b.clone()));
    settle(&mut other, &worker);
    assert_eq!(other.selected, Some(b.product_id));
    assert!(other.recovery);
    assert_eq!(other.data.pending, std::slice::from_ref(&a));
    other.send(&worker, Task::Check(a));
    settle(&mut other, &worker);
    assert!(!other.recovery);
    drop(worker);
    let recovered = Workspace::open(dir.path()).unwrap();
    assert!(recovered.pending().unwrap().is_empty());
    assert!(
        recovered
            .products()
            .unwrap()
            .iter()
            .all(|p| p.revision == 1)
    );
    assert_eq!(recovered.products().unwrap().len(), 2);
}

fn register(work: &Workspace) -> (registry::Change, registry::Receipt) {
    let change = registry::Change {
        product_id: Uuid::new_v4(),
        action: registry::Action::Create,
        request: registry::Request {
            operation_id: Uuid::new_v4(),
            expected_revision: 0,
            name: "診所".into(),
        },
    };
    let receipt = work.change(&change).unwrap();
    assert!(receipt.accepted);
    (change, receipt)
}

fn add_card(product_id: Uuid) -> backlog::Operation {
    backlog::Operation {
        product_id,
        operation_id: Uuid::new_v4(),
        actor: "local-owner".into(),
        request: backlog::Request {
            expected_revision: 0,
            change: backlog::Change::Create(backlog::Create {
                item_id: Uuid::new_v4(),
                kind: "Epic".into(),
                title: "晚診".into(),
                ..Default::default()
            }),
        },
    }
}

#[test]
fn a_changed_revision_must_not_confirm_the_original_window_result() {
    let dir = tempfile::tempdir().unwrap();
    let work = Workspace::open(dir.path()).unwrap();
    let (change, _) = register(&work);
    let op = add_card(change.product_id);
    let receipt = work.submit_plan(&op).unwrap();
    let db = Connection::open(dir.path().join("desktop-rust.sqlite")).unwrap();
    assert_eq!(
        db.execute(
            "UPDATE planning_operations SET receipt=json_set(receipt,'$.revision',20)",
            []
        )
        .unwrap(),
        1
    );
    assert!(
        work.confirm_plan(&op, &receipt).is_err(),
        "the returned revision was {}",
        receipt.revision
    );
    assert_eq!(work.planning_pending(op.product_id).unwrap(), [op]);
}

#[test]
fn a_failed_acknowledgement_cannot_remove_an_intent_or_change_its_receipt() {
    let dir = tempfile::tempdir().unwrap();
    let work = Workspace::open(dir.path()).unwrap();
    let (change, original) = register(&work);
    let op = add_card(change.product_id);
    let saved = work.submit_plan(&op).unwrap();
    {
        let db = Connection::open(dir.path().join("desktop-rust.sqlite")).unwrap();
        db.execute_batch(
            "CREATE TRIGGER break_receipt AFTER DELETE ON desktop_intents
            BEGIN
              UPDATE planning_operations SET receipt=json_set(receipt,'$.revision',99);
            END;",
        )
        .unwrap();
        assert!(
            work.confirm_plan(&op, &saved).is_err(),
            "receipt changed while confirming the edit"
        );
        db.execute_batch("DROP TRIGGER break_receipt;").unwrap();
    }
    drop(work);
    let work = Workspace::open(dir.path()).unwrap();
    assert_eq!(work.check_plan(&op).unwrap().as_ref(), Some(&saved));
    assert_eq!(
        work.planning_pending(op.product_id).unwrap(),
        std::slice::from_ref(&op)
    );
    work.confirm_plan(&op, &saved).unwrap();
    work.confirm_plan(&op, &saved).unwrap();
    assert!(work.planning_pending(op.product_id).unwrap().is_empty());
    assert_eq!(work.check(&change).unwrap(), Some(original));
}

#[test]
fn lost_registry_acknowledgement_survives_a_change_in_the_same_transaction() {
    let dir = tempfile::tempdir().unwrap();
    let work = Workspace::open(dir.path()).unwrap();
    let (mut change, _) = register(&work);
    change.action = registry::Action::Rename;
    change.request.operation_id = Uuid::new_v4();
    change.request.expected_revision = 1;
    change.request.name = "晚診".into();
    {
        let db = Connection::open(dir.path().join("desktop-rust.sqlite")).unwrap();
        db.execute_batch(
            "CREATE TRIGGER break_receipt AFTER DELETE ON desktop_intents
            BEGIN
              DELETE FROM registry_operations WHERE operation_id=OLD.operation;
            END;",
        )
        .unwrap();
        assert!(
            work.change(&change).is_err(),
            "removed receipt with the pending rename"
        );
        db.execute_batch("DROP TRIGGER break_receipt;").unwrap();
    }
    drop(work);
    let work = Workspace::open(dir.path()).unwrap();
    assert_eq!(work.pending().unwrap(), std::slice::from_ref(&change));
    let receipt = work.check(&change).unwrap().unwrap();
    assert_eq!(receipt.revision, 2);
    assert_eq!(receipt.product.unwrap().name, "晚診");
    assert!(work.pending().unwrap().is_empty());
}

#[test]
fn an_ignored_delete_does_not_mark_an_unconfirmed_edit_as_clean() {
    let dir = tempfile::tempdir().unwrap();
    let work = Workspace::open(dir.path()).unwrap();
    let (change, _) = register(&work);
    let op = add_card(change.product_id);
    let saved = work.submit_plan(&op).unwrap();
    let db = Connection::open(dir.path().join("desktop-rust.sqlite")).unwrap();
    db.execute_batch(
        "CREATE TRIGGER suppress BEFORE DELETE ON desktop_intents
        BEGIN SELECT RAISE(IGNORE); END;",
    )
    .unwrap();
    assert!(work.confirm_plan(&op, &saved).is_err());
    assert_eq!(
        work.planning_pending(op.product_id).unwrap(),
        std::slice::from_ref(&op)
    );
    db.execute_batch("DROP TRIGGER suppress;").unwrap();
    let mut wrong = saved.clone();
    wrong.accepted = !saved.accepted;
    assert!(work.confirm_plan(&op, &wrong).is_err());
    assert_eq!(
        work.planning_pending(op.product_id).unwrap(),
        std::slice::from_ref(&op)
    );
    work.confirm_plan(&op, &saved).unwrap();
    assert!(work.planning_pending(op.product_id).unwrap().is_empty());
}

#[path = "support/confirmation.rs"]
mod confirmation;

fn require_matching_revision(
    work: &Workspace,
    db: &Connection,
    intent: &Intent,
    original: &Value,
    table: &str,
) {
    let product = intent.target().unwrap().0;
    let operation = original["operation_id"].as_str().unwrap();
    let before = work.intents(product).unwrap();
    let mutate = |value: &Value| {
        assert_eq!(
            db.execute(
                &format!("UPDATE {table} SET receipt=? WHERE operation_id=?"),
                [value.to_string(), operation.to_string()]
            )
            .unwrap(),
            1
        )
    };
    let mut wrong = original.clone();
    for (key, value) in [
        ("revision", Value::from(20)),
        ("accepted", Value::Bool(false)),
        ("status", Value::from(409)),
        ("error", Value::from("invalid")),
    ] {
        wrong[key] = value;
        mutate(&wrong);
        assert!(
            work.lookup(intent).is_err(),
            "{table} exposed an inconsistent {key}"
        );
        assert!(work.acknowledge(intent, &wrong).is_err());
        assert!(work.submit(intent).is_err());
        assert_eq!(work.intents(product).unwrap(), before);
        wrong[key] = original[key].clone();
    }
    mutate(original);
    assert_eq!(work.lookup(intent).unwrap().as_ref(), Some(original));
}

fn verify_acknowledgement(
    table: &str,
    request: impl FnOnce(Uuid) -> board_desktop::workspace::Intent,
) {
    let dir = tempfile::tempdir().unwrap();
    let work = Workspace::open(dir.path()).unwrap();
    let (change, _) = register(&work);
    let intent = request(change.product_id);
    let receipt = work.submit(&intent).unwrap();
    assert_eq!(receipt["accepted"], true, "{receipt}");
    {
        let db = Connection::open(dir.path().join("desktop-rust.sqlite")).unwrap();
        confirmation::require_rollback(&work, &db, &intent, &receipt, table, "operation_id");
        if matches!(intent, Intent::Observe(_) | Intent::Deliver(_)) {
            require_matching_revision(&work, &db, &intent, &receipt, table);
        }
    }
    drop(work);
    let work = Workspace::open(dir.path()).unwrap();
    assert_eq!(
        work.intents(change.product_id).unwrap(),
        std::slice::from_ref(&intent)
    );
    assert_eq!(work.lookup(&intent).unwrap().as_ref(), Some(&receipt));
    work.acknowledge(&intent, &receipt).unwrap();
    work.acknowledge(&intent, &receipt).unwrap();
    assert!(work.unfinished().unwrap().is_empty());
}

#[test]
fn an_observation_acknowledgement_depends_on_its_original_decision() {
    verify_acknowledgement("observation_operations", |product_id| {
        board_desktop::workspace::Intent::Observe(board_composition::Operation {
            product_id,
            actor: "local-owner".into(),
            operation_id: Uuid::new_v4(),
            expected_revision: 0,
            change: board_composition::source_observation::Observation {
                coverage: "complete".into(),
                observed_at: Some(board_composition::now()),
                pbis: vec![],
            },
        })
    });
}

#[test]
fn a_delivery_acknowledgement_depends_on_its_original_decision() {
    use board_composition::delivery::{Change, Environment};
    verify_acknowledgement("delivery_operations", |product_id| {
        board_desktop::workspace::Intent::Deliver(board_composition::Operation {
            product_id,
            actor: "local-owner".into(),
            operation_id: Uuid::new_v4(),
            expected_revision: 0,
            change: Change::Environment(Environment {
                environment_id: "qa".into(),
                name: "院方驗收".into(),
                purpose: "核對公告".into(),
                retired: false,
            }),
        })
    });
}

#[test]
fn a_workflow_acknowledgement_depends_on_its_original_decision() {
    verify_acknowledgement("collaboration_operations", |product| {
        board_desktop::workspace::Intent::Link {
            product,
            workflow: "notice".into(),
            operation: Uuid::new_v4().to_string(),
            payload: serde_json::json!({"type":"workflow.create","expectedRevision":0,"title":"門診公告","goal":"核對","pbis":[]}),
        }
    });
}

#[test]
fn a_damaged_registry_decision_is_not_a_recoverable_confirmation_or_a_payload_conflict() {
    use board_desktop::windows::Task;
    let dir = tempfile::tempdir().unwrap();
    let work = Workspace::open(dir.path()).unwrap();
    let (mut change, _) = register(&work);
    change.action = registry::Action::Rename;
    change.request.operation_id = Uuid::new_v4();
    change.request.expected_revision = 1;
    change.request.name = "  早診  ".into();
    let product = change.product_id;
    let operation = change.request.operation_id;
    let receipt = work
        .perform(Task::Submit(change.clone()))
        .decision
        .unwrap()
        .unwrap();
    drop(work);

    let file = dir.path().join("desktop-rust.sqlite");
    let store = |request: &registry::Change, answer: &registry::Receipt| {
        let db = Connection::open(&file).unwrap();
        assert_eq!(
            db.execute(
                "UPDATE registry_operations SET request=?,receipt=? WHERE operation_id=?",
                params![
                    serde_json::to_string(request).unwrap(),
                    serde_json::to_string(answer).unwrap(),
                    operation.to_string()
                ]
            )
            .unwrap(),
            1
        )
    };
    let mut other = change.clone();
    other.request.name = "另一份內容".into();
    let mut misfiled = change.clone();
    misfiled.product_id = Uuid::new_v4();
    let mut wrong_name = receipt.clone();
    wrong_name.product.as_mut().unwrap().name = "晚診".into();
    let mut wrong_revision = receipt.clone();
    wrong_revision.revision += 1;
    wrong_revision.product.as_mut().unwrap().revision += 1;
    let mut wrong_action = change.clone();
    wrong_action.action = registry::Action::Create;
    let mut invalid_rejection = receipt.clone();
    invalid_rejection.accepted = false;
    invalid_rejection.product = None;
    invalid_rejection.error = Some(registry::Rejection::ProductNotFound);
    for (request, damaged) in [
        (&change, &wrong_name),
        (&change, &wrong_revision),
        (&change, &invalid_rejection),
        (&wrong_action, &receipt),
        (&misfiled, &receipt),
        (&other, &receipt),
    ] {
        store(request, damaged);
        let work = Workspace::open(dir.path()).unwrap();
        assert!(
            work.receipt(product, operation).is_err(),
            "damaged receipt exposed {damaged:?}"
        );
        assert!(work.check(&change).is_err());
        assert!(matches!(
            work.change(&change),
            Err(board_desktop::workspace::Error::Registry(
                registry::Error::Storage
            ))
        ));
        assert_eq!(work.pending().unwrap(), std::slice::from_ref(&change));
        assert_eq!(
            work.product(product).unwrap(),
            receipt.product.clone().unwrap()
        );
    }
    store(&change, &receipt);
    let work = Workspace::open(dir.path()).unwrap();
    assert_eq!(work.check(&change).unwrap(), Some(receipt));
    assert!(work.pending().unwrap().is_empty());
    assert!(matches!(
        work.change(&other),
        Err(board_desktop::workspace::Error::Registry(
            registry::Error::PayloadConflict
        ))
    ));
    assert!(work.pending().unwrap().is_empty());
}

#[test]
fn a_damaged_planning_decision_cannot_be_accepted_after_reopening() {
    let root = tempfile::tempdir().unwrap();
    let work = Workspace::open(root.path()).unwrap();
    let (product, _) = register(&work);
    let id = product.product_id;
    let request = add_card(id);
    let original = work.submit_plan(&request).unwrap();
    let refused = add_card(id);
    let conflict = work.submit_plan(&refused).unwrap();
    assert!(original.accepted && !conflict.accepted);
    let before = work.plan(id).unwrap();
    drop(work);

    let replace = |request: &backlog::Operation, receipt: &backlog::Receipt| {
        let db = Connection::open(root.path().join("desktop-rust.sqlite")).unwrap();
        assert_eq!(
            db.execute(
                "UPDATE planning_operations SET receipt=? WHERE operation_id=?",
                params![
                    serde_json::to_string(receipt).unwrap(),
                    request.operation_id.to_string()
                ]
            )
            .unwrap(),
            1
        );
    };
    for (op, saved, damaged) in [
        (
            &request,
            &original,
            backlog::Receipt {
                revision: 20,
                ..original.clone()
            },
        ),
        (
            &request,
            &original,
            backlog::Receipt {
                status: 409,
                ..original.clone()
            },
        ),
        (
            &request,
            &original,
            backlog::Receipt {
                error: Some("failed".into()),
                ..original.clone()
            },
        ),
        (
            &refused,
            &conflict,
            backlog::Receipt {
                status: 200,
                ..conflict.clone()
            },
        ),
        (
            &refused,
            &conflict,
            backlog::Receipt {
                revision: 0,
                ..conflict.clone()
            },
        ),
        (
            &refused,
            &conflict,
            backlog::Receipt {
                error: None,
                ..conflict.clone()
            },
        ),
        (
            &refused,
            &conflict,
            backlog::Receipt {
                error: Some("其他錯誤".into()),
                ..conflict.clone()
            },
        ),
    ] {
        replace(op, &damaged);
        let work = Workspace::open(root.path()).unwrap();
        assert!(
            work.check_plan(op).is_err(),
            "damaged receipt exposed {damaged:?}"
        );
        assert!(work.submit_plan(op).is_err());
        assert!(work.confirm_plan(op, &damaged).is_err());
        assert_eq!(
            work.planning_pending(id).unwrap(),
            [request.clone(), refused.clone()]
        );
        assert_eq!(work.plan(id).unwrap(), before);
        drop(work);
        replace(op, saved);
    }
    let work = Workspace::open(root.path()).unwrap();
    for (op, decision) in [(&request, &original), (&refused, &conflict)] {
        assert_eq!(work.check_plan(op).unwrap().as_ref(), Some(decision));
        work.confirm_plan(op, decision).unwrap();
    }
    assert!(work.planning_pending(id).unwrap().is_empty());
}
