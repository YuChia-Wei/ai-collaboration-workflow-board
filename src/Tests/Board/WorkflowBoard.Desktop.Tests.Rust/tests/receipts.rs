use board_composition::{product_backlog as backlog, product_registry as registry};
use board_desktop::workspace::Workspace;
use rusqlite::{Connection, params};
use uuid::Uuid;

#[test]
fn a_receipt_for_another_item_cannot_acknowledge_a_pending_edit() {
    let dir = tempfile::tempdir().unwrap();
    let work = Workspace::open(dir.path()).unwrap();
    let product_id = Uuid::new_v4();
    work.change(&registry::Change {
        product_id,
        action: registry::Action::Create,
        request: registry::Request {
            operation_id: Uuid::new_v4(),
            expected_revision: 0,
            name: "診所".into(),
        },
    })
    .unwrap();
    let op = backlog::Operation {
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
    };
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
        assert!(work.confirm_plan(&op).is_err());
        assert_eq!(
            work.planning_pending(product_id).unwrap(),
            std::slice::from_ref(&op)
        );
        assert_eq!(work.plan(product_id).unwrap().backlog.revision, 1);
    }
    substitute(&saved);
    assert_eq!(work.check_plan(&op).unwrap(), Some(saved));
    work.confirm_plan(&op).unwrap();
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
