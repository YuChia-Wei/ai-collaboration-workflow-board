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
