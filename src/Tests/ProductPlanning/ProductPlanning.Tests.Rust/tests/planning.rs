use board_composition::{
    Board,
    product_backlog::{Operation, Plan, Receipt},
    product_registry::{Action, Change, Request},
};
use serde_json::{Value, json};
use uuid::Uuid;

fn given_product(board: &Board) -> Uuid {
    let id = Uuid::new_v4();
    let request = Request {
        operation_id: Uuid::new_v4(),
        expected_revision: 0,
        name: "同名產品".into(),
    };
    assert!(
        board
            .registry()
            .change(&Change {
                product_id: id,
                action: Action::Create,
                request
            })
            .unwrap()
            .accepted
    );
    id
}
fn operation(id: Uuid, expected: i32, kind: &str, payload: Value) -> Operation {
    Operation {
        product_id: id,
        operation_id: Uuid::new_v4(),
        actor: "local-owner".into(),
        request: serde_json::from_value(
            json!({"expectedRevision":expected,"type":kind,"data":payload}),
        )
        .unwrap(),
    }
}
fn then_replay(board: &Board, op: &Operation, expected: &Receipt, snapshot: &Plan) {
    assert_eq!(
        board
            .backlog()
            .receipt(op.product_id, op.operation_id)
            .unwrap()
            .as_ref(),
        Some(expected)
    );
    assert_eq!(&board.plan(op).unwrap(), expected);
    assert_eq!(&board.backlog().get(op.product_id).unwrap(), snapshot);
}

#[test]
fn missing_sprint_rolls_back_new_parents_and_survives_scheduling() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("db");
    let b = Board::web(&file).unwrap();
    let id = given_product(&b);
    let peer = given_product(&b);
    let sprint = Uuid::new_v4();
    let schedule = operation(
        peer,
        0,
        "createSprint",
        json!({"sprintId":sprint,"name":"第一期","startDate":"2027-01-04"}),
    );
    assert!(b.plan(&schedule).unwrap().accepted);
    let story = operation(
        id,
        0,
        "createStoryWithParents",
        json!({"itemId":Uuid::new_v4(),"title":"週末","featureId":Uuid::new_v4(),
        "featureTitle":"時段","epicId":Uuid::new_v4(),"epicTitle":"門診","sprintId":sprint}),
    );
    let denied = b.plan(&story).unwrap();
    assert_eq!(
        (denied.accepted, denied.status, denied.revision),
        (false, 404, 0)
    );
    assert_eq!(b.backlog().get(id).unwrap(), Plan::default());
    assert!(
        b.plan(&Operation {
            product_id: id,
            ..schedule
        })
        .unwrap()
        .accepted
    );
    let new = Operation {
        operation_id: Uuid::new_v4(),
        ..story.clone()
    };
    let accepted = b.plan(&new).unwrap();
    assert!(accepted.accepted);
    let plan = b.backlog().get(id).unwrap();
    assert_eq!(
        (plan.backlog.revision, plan.calendar.calendar_revision),
        (1, 1)
    );
    assert_eq!(
        plan.backlog
            .items
            .iter()
            .map(|i| i.sprint_id)
            .collect::<Vec<_>>(),
        vec![None, None, Some(sprint)]
    );
    assert!(b.backlog().get(peer).unwrap().backlog.items.is_empty());
    drop(b);
    let b = Board::web(&file).unwrap();
    then_replay(&b, &story, &denied, &plan);
    then_replay(&b, &new, &accepted, &plan);
}

#[test]
fn invalid_following_sprint_leaves_defaults_and_all_periods_intact() {
    let dir = tempfile::tempdir().unwrap();
    let b = Board::web(&dir.path().join("db")).unwrap();
    let product = given_product(&b);
    let id = Uuid::new_v4();
    let batch = operation(
        product,
        0,
        "createSprint",
        json!({"sprintId":id,"name":"第一期","startDate":"2027-01-04",
        "durationWeeks":1,"startWeekday":1,"saveAsDefault":true,"following":[{"sprintId":id,"name":"重複"}]}),
    );
    let result = b.plan(&batch).unwrap();
    assert_eq!(result.status, 409);
    then_replay(&b, &batch, &result, &Plan::default());
}

#[test]
fn rejected_batch_preserves_the_missing_row_across_reopen_and_other_writes() {
    use board_composition::product_registry::Error;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("db");
    let board = Board::web(&path).unwrap();
    let product = given_product(&board);
    let mut request = json!({
        "sprintId":Uuid::new_v4(), "name":"一", "startDate":"2027-01-04",
        "following":[{"sprintId":Uuid::new_v4(),"name":"二"}, null]
    });
    let batch = operation(product, 0, "createSprint", request.clone());
    let denied = board.plan(&batch).unwrap();
    assert_eq!(denied.status, 400);
    assert_eq!(
        denied.error.as_deref(),
        Some("後續 Sprint 需要識別碼與名稱。")
    );
    assert_eq!(board.backlog().get(product).unwrap(), Plan::default());
    request["following"].as_array_mut().unwrap().pop();
    let shorter = operation(product, 0, "createSprint", request);
    assert!(board.plan(&shorter).unwrap().accepted);
    let plan = board.backlog().get(product).unwrap();
    assert_eq!(plan.calendar.sprints.len(), 2);
    drop(board);

    let reopened = Board::web(&path).unwrap();
    assert!(matches!(
        reopened.plan(&Operation {
            operation_id: batch.operation_id,
            ..shorter
        }),
        Err(Error::PayloadConflict)
    ));
    then_replay(&reopened, &batch, &denied, &plan);
}

#[test]
fn planning_snapshot_keeps_absent_invalid_and_unrelated_rows_distinct() {
    use board_composition::{OpenError, collaboration::Access};
    use product_planning::Error;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("db");
    let b = Board::web(&path).unwrap();
    let access = Access::local(false);
    let missing = Uuid::new_v4();
    assert!(matches!(b.backlog().get(missing), Err(Error::NotFound)));
    assert!(matches!(
        b.snapshot(missing, &access),
        Err(OpenError::Missing("找不到產品。"))
    ));
    let empty = given_product(&b);
    let todo = given_product(&b);
    let calendar = given_product(&b);
    let epic = operation(
        todo,
        0,
        "create",
        json!({"itemId":Uuid::new_v4(),"kind":"Epic","title":"診所排班"}),
    );
    let sprint = operation(
        calendar,
        0,
        "createSprint",
        json!({"sprintId":Uuid::new_v4(),"name":"一","startDate":"2027-01-04"}),
    );
    assert!(b.plan(&epic).unwrap().accepted);
    assert!(b.plan(&sprint).unwrap().accepted);
    let check = |id, expected| {
        let snapshot = b.snapshot(id, &access).unwrap();
        assert_eq!((snapshot.product.id, snapshot.product.revision), (id, 1));
        assert_eq!(snapshot.product.name, "同名產品");
        assert_eq!(snapshot.plan, b.backlog().get(id).unwrap());
        assert_eq!(
            (
                snapshot.plan.backlog.revision,
                snapshot.plan.calendar.calendar_revision
            ),
            expected
        );
    };
    check(empty, (0, 0));
    check(todo, (1, 0));
    check(calendar, (0, 1));

    let db = rusqlite::Connection::open(&path).unwrap();
    for (id, sql) in [
        (
            todo,
            "UPDATE product_backlogs SET body='null' WHERE product_id=?",
        ),
        (
            calendar,
            "UPDATE sprint_calendars SET body='{' WHERE product_id=?",
        ),
    ] {
        assert_eq!(db.execute(sql, [id.to_string()]).unwrap(), 1);
        assert!(matches!(b.backlog().get(id), Err(Error::Storage)));
        assert!(matches!(
            b.snapshot(id, &access),
            Err(OpenError::Incomplete)
        ));
        let (catalog, workflows) = b.linked_work(id, &access).unwrap();
        assert_eq!(catalog.revision, 0);
        assert!(workflows.is_empty());
        check(empty, (0, 0));
        if id == todo {
            check(calendar, (0, 1));
        }
    }
}

#[test]
fn calendar_preview_matches_the_saved_periods_and_a_racing_writer_invalidates_the_draft() {
    use board_composition::product_backlog::{Calendar, Fault, Settings};

    let dir = tempfile::tempdir().unwrap();
    let board = Board::web(&dir.path().join("db")).unwrap();
    let product = given_product(&board);
    let before = board.backlog().get(product).unwrap();
    let first = Uuid::new_v4();
    let second = Uuid::new_v4();
    let proposed = operation(
        product,
        0,
        "createSprint",
        json!({
            "sprintId":first, "name":"年末整理","startDate":"2026-12-28",
            "following":[{"sprintId":second,"name":"新年驗收"}]
        }),
    );
    let preview = before.calendar.preview(&proposed.request.change).unwrap();
    assert_eq!(preview.calendar_revision, 1);
    assert_eq!(preview.sprints[0].end_date.to_string(), "2027-01-10");
    assert_eq!(preview.sprints[1].end_date.to_string(), "2027-01-24");
    assert_eq!(
        preview
            .suggested_start(preview.sprints[0].end_date)
            .unwrap()
            .to_string(),
        "2027-01-25"
    );
    assert_eq!(before.calendar, Calendar::default());
    assert!(
        board
            .backlog()
            .receipt(product, proposed.operation_id)
            .unwrap()
            .is_none()
    );
    assert_eq!(board.backlog().get(product).unwrap(), before);
    assert!(board.plan(&proposed).unwrap().accepted);
    let stored = board.backlog().get(product).unwrap();
    assert_eq!(preview, stored.calendar);
    let weeks = Settings {
        duration_weeks: 1,
        start_weekday: 3,
    };
    let start = weeks.aligned_start(preview.sprints[0].end_date).unwrap();
    assert_eq!(start.to_string(), "2027-01-13");
    let moved = operation(
        product,
        1,
        "rescheduleSprint",
        json!({
            "sprintId":first,"startDate":start,"startWeekday":3,"durationWeeks":1,"includeFollowing":true
        }),
    );
    let changed = preview.preview(&moved.request.change).unwrap();
    assert_eq!(changed.sprint_settings, weeks);
    assert_eq!(changed.sprints[0].settings(), weeks);
    assert_eq!(changed.sprints[0].end_date.to_string(), "2027-01-19");
    assert_eq!(changed.sprints[1].id, second);
    assert_eq!(changed.sprints[1].end_date.to_string(), "2027-01-26");

    let overlap = operation(
        product,
        1,
        "createSprint",
        json!({
            "sprintId":Uuid::new_v4(), "name":"衝突","startDate":"2027-01-06",
            "startWeekday":3,"durationWeeks":1,"saveAsDefault":true
        }),
    );
    assert_eq!(
        preview.preview(&overlap.request.change),
        Err(Fault::SprintConflict(first, "Sprint 日期重疊。"))
    );
    let refused = board.plan(&overlap).unwrap();
    assert_eq!(refused.status, 409);
    assert_eq!(refused.error.as_deref(), Some("Sprint 日期重疊。"));
    then_replay(&board, &overlap, &refused, &stored);
    let competing = operation(
        product,
        1,
        "createSprint",
        json!({
            "sprintId":Uuid::new_v4(),"name":"追加","startDate":"2027-01-25"
        }),
    );
    assert!(board.plan(&competing).unwrap().accepted);
    let stale = board.plan(&moved).unwrap();
    assert_eq!(stale.status, 409);
    assert_eq!(
        stale.error.as_deref(),
        Some("Sprint 行事曆已更新，請重新讀取。")
    );
    let final_plan = board.backlog().get(product).unwrap();
    assert_eq!(final_plan.calendar.sprint_settings, Settings::default());
    assert_eq!(&final_plan.calendar.sprints[..2], &preview.sprints);
    assert_eq!(final_plan.backlog, before.backlog);
    then_replay(&board, &moved, &stale, &final_plan);
}

#[test]
fn drag_preview_skips_no_change_but_direct_requests_always_decide_and_replay() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("db");
    let board = Board::web(&path).unwrap();
    let id = given_product(&board);
    let card = Uuid::from_u128;
    for i in 1..=3 {
        let story = operation(
            id,
            i - 1,
            "createStoryWithParents",
            json!({
                "epicId":card(i as u128),"epicTitle":"門診",
                "featureId":card(10+i as u128),"featureTitle":"預約",
                "itemId":card(20+i as u128),"title":"看時段"
            }),
        );
        assert!(board.plan(&story).unwrap().accepted);
    }
    let plan = board.backlog().get(id).unwrap();
    let preview = |source, target| plan.backlog.would_move_before(card(source), card(target));
    assert_eq!(preview(1, 1), Ok(false));
    assert_eq!(preview(1, 2), Ok(false));
    assert_eq!(preview(1, 3), Ok(true));
    assert_eq!(preview(3, 1), Ok(true));
    assert!(preview(12, 11).is_err(), "same level, different parent");
    assert!(preview(2, 11).is_err());
    assert!(preview(1, 44).is_err());
    let move_card = |rev, source, target: Option<u128>| {
        operation(
            id,
            rev,
            "move",
            json!({"itemId":card(source),"beforeId":target.map(card)}),
        )
    };
    let mut results = Vec::new();
    let mut revision = 3;
    for (source, target, status, roots) in [
        (12, Some(11), 409, [1, 2, 3]),
        (2, Some(11), 409, [1, 2, 3]),
        (1, Some(44), 404, [1, 2, 3]),
        (1, Some(1), 200, [1, 2, 3]),
        (1, Some(2), 200, [1, 2, 3]),
        (1, Some(3), 200, [2, 1, 3]),
        (3, Some(2), 200, [3, 2, 1]),
        (2, None, 200, [3, 1, 2]),
    ] {
        let request = move_card(revision, source, target);
        let answer = board.plan(&request).unwrap();
        revision += i32::from(status == 200);
        assert_eq!((answer.status, answer.revision), (status, revision));
        let next = board.backlog().get(id).unwrap();
        let order = |root| {
            next.backlog
                .items
                .iter()
                .filter(|item| item.parent_id.is_none() == root)
                .map(|item| item.id.as_u128())
                .collect::<Vec<_>>()
        };
        assert_eq!(order(true), roots);
        assert_eq!(order(false), [11, 21, 12, 22, 13, 23]);
        results.push((request, answer));
    }
    let final_plan = board.backlog().get(id).unwrap();
    assert_eq!(final_plan.backlog.revision, 8);
    drop(board);
    let reopened = Board::web(&path).unwrap();
    for (request, answer) in results {
        then_replay(&reopened, &request, &answer, &final_plan);
    }
}
