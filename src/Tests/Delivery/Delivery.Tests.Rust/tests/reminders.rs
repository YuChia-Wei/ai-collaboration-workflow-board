use board_composition::{
    Board, Operation, PlanningSnapshot, collaboration::Access, product_backlog, product_registry,
};
use serde_json::{Value, json};
use uuid::Uuid;

fn verify(snapshot: &PlanningSnapshot, step: &Value) {
    let reminders =
        snapshot.closure_reminders(step["recipient"].as_str(), step["environment"].as_str());
    let mut actual = vec![];
    for (item, checks) in reminders {
        assert!(!checks.is_empty());
        for (environment, observation) in checks {
            let event = &observation.event;
            assert_eq!(environment, event.environment_id);
            actual.push(json!({
                "itemId":item, "environment":environment, "artifact":event.artifact,
                "observationId":event.observation_id
            }));
        }
    }
    assert_eq!(Value::Array(actual), step["expected"], "{}", step["check"]);
}

#[test]
fn same_reminders_as_web_after_each_decision_replay_and_reopen() {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../Conformance/Delivery/closure-reminders.json"
    ))
    .unwrap();
    assert_eq!(fixture["scenario"], "delivery/closure-reminders/v1");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("db");
    let board = Board::web(&path).unwrap();
    let product_id: Uuid = serde_json::from_value(fixture["productId"].clone()).unwrap();
    let access = Access::local(false);
    let created = board
        .registry()
        .change(&product_registry::Change {
            product_id,
            action: product_registry::Action::Create,
            request: serde_json::from_value(fixture["create"].clone()).unwrap(),
        })
        .unwrap();
    assert!(created.accepted);
    let steps = fixture["steps"].as_array().unwrap();
    let (mut backlog, mut delivery, mut checks) = (0, 0, 0);
    for step in steps {
        if step["check"].is_string() {
            let snapshot = board.snapshot(product_id, &access).unwrap();
            assert_eq!(snapshot.plan.backlog.revision, backlog);
            assert_eq!(snapshot.delivery.revision, delivery);
            assert_eq!(snapshot.product.revision, 1);
            verify(&snapshot, step);
            let lanes = board.delivery_board(product_id, &access).unwrap();
            assert_eq!(lanes.backlog_revision, backlog);
            assert_eq!(lanes.delivery, snapshot.delivery);
            let who = step["recipient"].as_str();
            let env = step["environment"].as_str();
            assert_eq!(
                lanes.closure_reminders(who, env),
                snapshot.closure_reminders(who, env)
            );
            checks += 1;
            continue;
        }
        let operation_id = serde_json::from_value(step["operationId"].clone()).unwrap();
        if let Some(request) = step.get("backlog") {
            let op = product_backlog::Operation {
                product_id,
                operation_id,
                actor: "owner".into(),
                request: serde_json::from_value(request.clone()).unwrap(),
            };
            let receipt = board.plan(&op).unwrap();
            assert!(receipt.accepted, "{receipt:?}");
            backlog += 1;
            assert_eq!(receipt.revision, backlog);
            assert_eq!(board.plan(&op).unwrap(), receipt);
        } else {
            let data = &step["delivery"];
            let op = Operation {
                product_id,
                operation_id,
                actor: "owner".into(),
                expected_revision: serde_json::from_value(data["expected_revision"].clone())
                    .unwrap(),
                change: serde_json::from_value(
                    json!({"command":data["command"],"payload":data["payload"]}),
                )
                .unwrap(),
            };
            let receipt = board.deliver(&op).unwrap();
            assert!(receipt.accepted, "{receipt:?}");
            delivery += 1;
            assert_eq!(receipt.revision, delivery);
            assert_eq!(board.deliver(&op).unwrap(), receipt);
        }
    }
    assert_eq!(checks, 25);
    let before = board.snapshot(product_id, &access).unwrap();
    drop(board);
    let after = Board::web(&path)
        .unwrap()
        .snapshot(product_id, &access)
        .unwrap();
    verify(&after, steps.last().unwrap());
    assert_eq!(after, before);
}
