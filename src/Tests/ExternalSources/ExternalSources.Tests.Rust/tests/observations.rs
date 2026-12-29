use board_composition::{
    Board, OpenError, Operation,
    source_observation::{Observation, ObservationInput},
};
use serde_json::json;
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

#[test]
fn replay_binds_actor_and_product_and_keeps_rejected_observations() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("board");
    let board = Board::web(&path).unwrap();
    let id = product(&board);
    let peer = product(&board);
    let now = "2026-12-02T00:00:00.000Z";
    let sample = json!({"repository_id":"repo","issue_id":"one","number":3,"title":"排程","source_version":"v1","observed_at":now,"issue_state":"open","project_status":null});
    let observation = |pbis| {
        serde_json::from_value::<ObservationInput>(
            json!({"coverage":"partial","observed_at":now,"pbis":pbis}),
        )
        .unwrap()
    };
    let bad = Operation {
        product_id: id,
        operation_id: Uuid::new_v4(),
        expected_revision: 0,
        actor: "p".into(),
        change: observation(vec![&sample, &sample]),
    };
    let rejected = board.replace_catalog(&bad).unwrap();
    assert_eq!(
        (
            rejected.status,
            rejected.revision,
            rejected.error.as_deref()
        ),
        (400, 0, Some("invalid_catalog"))
    );
    let good = Operation {
        operation_id: Uuid::new_v4(),
        change: observation(vec![&sample]),
        ..bad.clone()
    };
    let accepted = board.replace_catalog(&good).unwrap();
    assert!(accepted.accepted);
    let race = Operation {
        operation_id: Uuid::new_v4(),
        ..good.clone()
    };
    assert_eq!(board.replace_catalog(&race).unwrap().status, 409);
    drop(board);
    let reopened = Board::web(&path).unwrap();
    assert_eq!(
        ObservationInput::from(reopened.catalog(id).unwrap().observation),
        good.change
    );
    assert_eq!(reopened.catalog(peer).unwrap().revision, 0);
    for (op, receipt) in [(&good, &accepted), (&bad, &rejected)] {
        assert_eq!(&reopened.replace_catalog(op).unwrap(), receipt);
        assert_eq!(
            reopened
                .catalog_receipt(id, op.operation_id)
                .unwrap()
                .as_ref(),
            Some(receipt)
        );
        assert!(
            reopened
                .catalog_receipt(peer, op.operation_id)
                .unwrap()
                .is_none()
        );
    }
    let changed = Operation {
        actor: "q".into(),
        ..good.clone()
    };
    assert!(matches!(
        reopened.replace_catalog(&changed),
        Err(OpenError::Conflict("operation_payload_conflict"))
    ));
    let separate = Operation {
        product_id: peer,
        ..good
    };
    assert!(reopened.replace_catalog(&separate).unwrap().accepted);
}

#[test]
fn nullable_observation_fields_must_be_present() {
    assert!(
        serde_json::from_value::<Observation>(json!({"coverage":"unknown","pbis":[]})).is_err()
    );
    assert!(
        serde_json::from_value::<Observation>(
            json!({"coverage":"unknown","observed_at":null,"pbis":[]})
        )
        .is_ok()
    );
}

#[test]
fn an_absent_row_cannot_clear_or_replace_an_existing_observation() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("db");
    let board = Board::web(&path).unwrap();
    let id = product(&board);
    let observation = |rows| {
        serde_json::from_value::<ObservationInput>(
            json!({"coverage":"complete","observed_at":"2026-12-01T10:00:00.000Z","pbis":rows}),
        )
        .unwrap()
    };
    let op = Operation {
        product_id: id,
        operation_id: Uuid::new_v4(),
        expected_revision: 0,
        actor: "owner".into(),
        change: observation(json!([])),
    };
    assert!(board.replace_catalog(&op).unwrap().accepted);
    let original = board.catalog(id).unwrap();
    let broken = Operation {
        operation_id: Uuid::new_v4(),
        expected_revision: 1,
        change: observation(json!([null])),
        ..op.clone()
    };
    let receipt = board.replace_catalog(&broken).unwrap();
    assert_eq!(receipt.error.as_deref(), Some("invalid_catalog"));
    assert_eq!(receipt.revision, 1);
    let stale = Operation {
        operation_id: Uuid::new_v4(),
        expected_revision: 0,
        ..broken.clone()
    };
    assert_eq!(
        board.replace_catalog(&stale).unwrap().error.as_deref(),
        Some("revision_conflict")
    );
    drop(board);

    let board = Board::web(&path).unwrap();
    let changed = Operation {
        change: op.change,
        ..broken.clone()
    };
    assert!(matches!(
        board.replace_catalog(&changed),
        Err(OpenError::Conflict("operation_payload_conflict"))
    ));
    assert_eq!(board.replace_catalog(&broken).unwrap(), receipt);
    assert_eq!(board.catalog(id).unwrap(), original);
}

#[test]
fn stored_catalog_preserves_nullable_fields_and_rejects_partial_rows_on_both_read_paths() {
    use board_composition::collaboration::Access;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sources.sqlite");
    let board = Board::web(&path).unwrap();
    let id = product(&board);
    let access = Access::local(false);
    let now = "2026-12-02T00:00:00.000Z";
    let row = json!({"repository_id":"repo","issue_id":"one","number":42,"title":"內科\n\"早診\" 🗓",
        "source_version":"v2","observed_at":now,"issue_state":"open","project_status":null});
    let op = Operation {
        product_id: id,
        operation_id: Uuid::new_v4(),
        expected_revision: 0,
        actor: "owner".into(),
        change: serde_json::from_value(
            json!({"coverage":"partial","observed_at":now,"pbis":[row]}),
        )
        .unwrap(),
    };
    assert!(board.replace_catalog(&op).unwrap().accepted);
    let valid = json!({"revision":1,"coverage":"partial","observed_at":now,"pbis":[row]});
    let sql = rusqlite::Connection::open(&path).unwrap();
    let save = |text: &str| {
        assert_eq!(
            sql.execute(
                "UPDATE observations SET body=? WHERE product_id=?",
                [text, &id.to_string()]
            )
            .unwrap(),
            1
        )
    };
    let mut missing = valid.clone();
    missing["pbis"][0]
        .as_object_mut()
        .unwrap()
        .shift_remove("project_status");
    let mut missing_time = valid.clone();
    missing_time
        .as_object_mut()
        .unwrap()
        .shift_remove("observed_at");
    let mut duplicate = valid.to_string();
    duplicate.insert_str(1, "\"revision\":2,");
    let invalid_row = |key: &str, value: serde_json::Value| {
        let mut damaged = valid.clone();
        damaged["pbis"][0][key] = value;
        damaged.to_string()
    };
    for damaged in [
        invalid_row("title", json!(null)),
        invalid_row("source_version", json!(true)),
        invalid_row("repository_id", json!({})),
        invalid_row("number", json!("1")),
        invalid_row("project_status", json!(42)),
        invalid_row("unknown", json!("extra")),
        missing.to_string(),
        missing_time.to_string(),
        duplicate,
        "{".into(),
        "null".into(),
    ] {
        save(&damaged);
        assert!(board.catalog(id).is_err());
        assert!(board.overview(id, &access).is_err());
        assert!(board.snapshot(id, &access).is_err());
    }
    let mut with_status = valid.clone();
    with_status["pbis"][0]["project_status"] = json!("排班中\\第二組");
    save(&with_status.to_string());
    assert!(board.overview(id, &access).is_ok());
    assert_eq!(json!(board.catalog(id).unwrap()), with_status);
    save(&valid.to_string());
    assert_eq!(
        serde_json::to_value(board.catalog(id).unwrap()).unwrap(),
        valid
    );
    assert_eq!(
        serde_json::to_value(board.overview(id, &access).unwrap()).unwrap()["catalog"],
        json!({"revision":1,"coverage":"partial","observed_at":now})
    );
    assert_eq!(board.planning(id, &access).unwrap()["catalog"], valid);
}
