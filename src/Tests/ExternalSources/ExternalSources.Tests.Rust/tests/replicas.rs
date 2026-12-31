use base64::{Engine, engine::general_purpose::STANDARD};
use board_composition::{
    Board, OpenError,
    collaboration::Access,
    source_archive::{CHUNK, PAGE_BYTES, project},
};
use board_wire::{canonical, digest};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::{Arc, Barrier},
};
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

fn example(id: Uuid, name: &str) -> Value {
    let cases: Vec<Value> = serde_json::from_str(include_str!(
        "../../../../BC-Contracts/SourceReplica/examples.json"
    ))
    .unwrap();
    let mut v = cases.into_iter().find(|r| r["id"] == name).unwrap()["value"].take();
    v["project_ref"] = json!({"store_id":"local","namespace":"personal","project_id":id});
    v
}
fn run(board: &Board, body: &Value) -> Result<Value, OpenError> {
    board.replica(body, body.get("query").is_some(), &Access::local(true))
}
fn send(board: &Board, body: &Value) -> Value {
    run(board, body).unwrap()
}
fn failure(board: &Board, body: &Value, why: &str) {
    assert_eq!(run(board, body).unwrap_err().to_string(), why);
}
fn version(id: Uuid, version: &str, source: &str, expected: i64) -> [Value; 3] {
    ["replica.begin", "replica.chunk.put", "replica.activate"].map(|name| {
        let mut v = example(id, name);
        v["payload"]["source_revision"] = version.into();
        v["payload"]["source_id"] = source.into();
        v["operation_id"] = format!("{name}-{source}-{version}").into();
        v["expected_revision"] = expected.into();
        v
    })
}

#[test]
fn a_lost_ack_reopens_with_the_same_blob_and_does_not_publish_twice() {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("archive");
    let db = Board::web(&file).unwrap();
    let id = product(&db);
    let peer = product(&db);
    let req = |name: &str| example(id, name);
    let begin = req("replica.begin");
    let chunk = req("replica.chunk.put");
    let act = req("replica.activate");
    let ack = send(&db, &begin);
    assert_eq!(ack, send(&db, &begin));
    assert_eq!(ack["revision"], 0);
    failure(&db, &req("replica.read"), "version_not_found");
    failure(&db, &act, "missing_chunks");
    assert_eq!(
        send(&db, &req("replica.operation.get"))["outcome"],
        "unknown"
    );
    let mut batch = chunk.clone();
    let mut wrong = chunk["payload"]["chunks"][0].clone();
    wrong["path"] = "x".into();
    batch["payload"]["chunks"]
        .as_array_mut()
        .unwrap()
        .push(wrong);
    failure(&db, &batch, "unknown_file_path");
    failure(&db, &act, "missing_chunks");
    send(&db, &chunk);
    let published = send(&db, &act);
    assert_eq!(published["revision"], 1);
    drop(db);
    let db = Board::web(&file).unwrap();
    assert_eq!(send(&db, &act), published);
    assert_eq!(
        send(&db, &req("replica.operation.get"))["receipt"],
        published
    );
    assert_eq!(
        send(&db, &example(peer, "replica.list"))["items"],
        json!([])
    );
    assert_eq!(
        send(&db, &req("replica.manifest"))["files"],
        begin["payload"]["manifest"]["files"]
    );
    assert_eq!(
        send(&db, &req("replica.board"))["tasks"][0]["description"],
        "sample"
    );
    assert_eq!(
        send(&db, &req("replica.file.chunk"))["content_base64"],
        chunk["payload"]["chunks"][0]["content_base64"]
    );
    assert_eq!(
        send(&db, &req("replica.chunks.read"))["chunks"],
        chunk["payload"]["chunks"]
    );
    assert!(send(&db, &req("replica.capabilities"))["replica_read_only"] == true);
    let mut changed = act.clone();
    changed["expected_revision"] = 1.into();
    failure(&db, &changed, "operation_payload_conflict");
    changed["operation_id"] = "other".into();
    failure(&db, &changed, "immutable_version");
    let dbfile = rusqlite::Connection::open(&file).unwrap();
    dbfile
        .execute("UPDATE replica_chunks SET content=zeroblob(7)", [])
        .unwrap();
    for name in ["replica.board", "replica.chunks.read", "replica.file.chunk"] {
        failure(&db, &req(name), "corrupt_content");
    }
}

#[test]
fn activation_race_has_one_published_head_and_a_durable_rejection() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("archive");
    let db = Board::web(&file).unwrap();
    let id = product(&db);
    let list = example(id, "replica.list");
    let initial = version(id, "r0", "s", 0);
    for request in initial {
        send(&db, &request);
    }
    let barrier = Arc::new(Barrier::new(3));
    let workers = ["r1", "r2"].map(|r| {
        let [begin, chunk, activate] = version(id, r, "s", 1);
        send(&db, &begin);
        send(&db, &chunk);
        let db = db.clone();
        let barrier = barrier.clone();
        std::thread::spawn(move || {
            barrier.wait();
            let ack = send(&db, &activate);
            (ack, activate)
        })
    });
    assert_eq!(send(&db, &list)["items"][0]["source_revision"], "r0");
    barrier.wait();
    let replies = workers.map(|w| w.join().unwrap());
    let (winner, _) = replies.iter().find(|r| r.0["accepted"] == true).unwrap();
    let (lost, replay) = replies.iter().find(|r| r.0["accepted"] == false).unwrap();
    assert_eq!(lost["error"], "revision_conflict");
    assert_eq!(lost["revision"], 2);
    assert_eq!(
        send(&db, &list)["items"][0]["source_revision"],
        winner["source_revision"]
    );
    for request in version(id, "r3", "s", 2) {
        send(&db, &request);
    }
    let db = Board::web(&file).unwrap();
    assert_eq!(&send(&db, replay), lost);
    let mut historic = example(id, "replica.read");
    historic["payload"]["source_id"] = "s".into();
    historic["payload"]["source_revision"] = "r0".into();
    assert_eq!(send(&db, &historic)["revision"], 1);
    historic["payload"]["source_revision"] = lost["source_revision"].clone();
    failure(&db, &historic, "version_not_found");
}

#[test]
fn cursors_are_bound_to_the_product_and_page_size_across_restart() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("db");
    let db = Board::web(&path).unwrap();
    let id = product(&db);
    for source in ["z", "a", "m"] {
        for request in version(id, "v", source, 0) {
            send(&db, &request);
        }
    }
    let mut page = example(id, "replica.list");
    page["payload"]["limit"] = 2.into();
    let result = send(&db, &page);
    assert_eq!(result["items"][1]["source_id"], "m");
    assert_eq!(result["has_more"], true);
    page["payload"]["cursor"] = result["cursor"].clone();
    let reopened = Board::web(&path).unwrap();
    let last = send(&reopened, &page);
    assert_eq!(last["items"][0]["source_id"], "z");
    assert!(last["cursor"].is_null());
    for mut bad in [page.clone(), page.clone(), page.clone()]
        .into_iter()
        .enumerate()
    {
        match bad.0 {
            0 => bad.1["payload"]["limit"] = 1.into(),
            1 => bad.1["project_ref"]["project_id"] = product(&db).to_string().into(),
            _ => bad.1["payload"]["cursor"] = "invalid".into(),
        }
        failure(&db, &bad.1, "invalid_cursor");
    }
}

#[test]
fn batch_reads_preserve_binary_and_limit_the_response_including_remaining_references() {
    let temp = tempfile::tempdir().unwrap();
    let db = Board::web(&temp.path().join("db")).unwrap();
    let id = product(&db);
    let mut begin = example(id, "replica.begin");
    let mut chunk = example(id, "replica.chunk.put");
    let mut activate = example(id, "replica.activate");
    let mut read = example(id, "replica.chunks.read");
    let body = vec![0xff; CHUNK * 2 + 23];
    let file = &mut begin["payload"]["manifest"]["files"][0];
    file["size"] = body.len().into();
    file["sha256"] = digest(&body).into();
    let path = file["path"].clone();
    let hash = digest(canonical(&begin["payload"]["manifest"]));
    begin["payload"]["manifest_hash"] = hash.clone().into();
    activate["payload"]["manifest_hash"] = hash.into();
    chunk["payload"]["chunks"] = body
        .chunks(CHUNK)
        .enumerate()
        .map(|(index, s)| {
            json!({
                "path":path,"index":index,"content_base64":STANDARD.encode(s),"chunk_hash":digest(s)
            })
        })
        .collect();
    for command in [begin, chunk, activate] {
        assert_eq!(send(&db, &command)["accepted"], true)
    }
    read["payload"]["max_response_bytes"] = 70_000.into();
    read["payload"]["refs"] = (0..3).map(|i| json!({"path":path,"index":i})).collect();
    let mut received = vec![];
    for more in [true, false] {
        let result = send(&db, &read);
        assert!(canonical(&result).len() <= 70_000);
        assert_eq!(result["has_more"], more);
        for part in result["chunks"].as_array().unwrap() {
            received.extend(
                STANDARD
                    .decode(part["content_base64"].as_str().unwrap())
                    .unwrap(),
            );
        }
        read["payload"]["refs"] = result["remaining"].clone();
    }
    assert_eq!(received, body);
}

#[test]
fn historical_compatibility_does_not_change_command_or_native_json() {
    let repeated = r#"{"payload":[{"task":"A","task":"A"}]}"#;
    assert!(board_wire::parse_archive_document(repeated).is_ok());
    assert!(board_wire::parse(repeated.as_bytes(), 1024).is_err());
    assert!(serde_json::from_str::<board_wire::Strict<false>>(repeated).is_err());
    assert!(board_wire::parse_archive_document(&format!("{repeated} false")).is_err());
    let nested = format!("{}0{}", "[".repeat(65), "]".repeat(65));
    assert!(board_wire::parse_archive_document(&nested).is_err());
}

#[test]
fn imported_tasks_keep_nested_results_and_only_ambiguous_files_are_skipped() {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../../BC-Contracts/SourceReplica/task-projection.json"
    ))
    .unwrap();
    let files = fixture["files"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(path, raw)| (path.as_str(), raw.as_str().unwrap().as_bytes().to_vec()))
        .collect();

    let page = project(json!({}), &json!({}), &files, 0, 50).unwrap();

    let mut results = json!({});
    for card in page["tasks"].as_array().unwrap() {
        results[card["id"].as_str().unwrap()] = card["result_summary"].clone();
    }
    assert_eq!(results, fixture["summaries"]);
    assert_eq!(page["projection_complete"], false);
    assert_eq!(page["issue_count"], 1);
    assert_eq!(page["issues"][0]["code"], "malformed_json");
    assert_eq!(page["issues"][0]["path"], fixture["rejected_path"]);
}

#[test]
fn canonical_task_cards_win_and_projection_diagnostics_remain_bounded() {
    let manifest = json!({"workflow":{"tasks":[{"id":"x","title":"fallback"},{"id":"z"}]}});
    let mut data = HashMap::from([
        ("workflow.yml", b"tasks:\n  x: other\n  y: extra".to_vec()),
        (
            "tasks/a.md",
            b"---\nid: x\ntitle: &label Choose\ndescription: *label\nstatus: off\n---\n# heading"
                .to_vec(),
        ),
        ("tasks/b.json", br#"{"metadata":{"id":"x"}}"#.to_vec()),
        ("tasks/fault.yml", b"invalid: [".to_vec()),
        ("tasks/big.json", vec![0; 1_048_577]),
        ("log.json", br#"[{"id":"ignore"}]"#.to_vec()),
    ]);
    let page = project(json!({}), &manifest, &data, 0, 50).unwrap();
    assert_eq!(page["total"], 3);
    assert_eq!(page["issue_count"], 3);
    assert_eq!(page["tasks"][0]["description"], "Choose");
    assert_eq!(page["tasks"][0]["status"], "off");
    assert_eq!(page["tasks"][1]["id"], "y");
    assert_eq!(page["tasks"][2]["source_path"], Value::Null);
    let huge = "\u{0001}".repeat(4500);
    let array: Vec<Value> = (0..3)
        .map(|index| {
            json!({"id":index,"description":huge,"title":huge,"status":huge,"result":huge,
        "dependencies":vec![&huge[..202];55],"owner_skill":huge,"deferred_reason":huge})
        })
        .collect();
    let body = json!(array).to_string().into_bytes();
    assert!((PAGE_BYTES..=1_048_576).contains(&body.len()));
    data.insert("tasks/0.json", body);
    let page = project(json!({}), &manifest, &data, 1, 50).unwrap();
    assert!(canonical(&page).len() <= PAGE_BYTES);
    assert_eq!(page["has_more"], true);
    assert_eq!(page["tasks"][0]["id"], "1");
    assert_eq!(
        page["tasks"][0]["dependencies"].as_array().unwrap().len(),
        50
    );
    assert_eq!(page["issue_count"], 3);
    assert_eq!(page["tasks"][0]["details_truncated"], true);
    assert_eq!(
        page["tasks"][0]["dependencies"][0].as_str().unwrap().len(),
        200
    );
}

fn lookup(id: Uuid, command: &Value) -> Value {
    let mut query = example(id, "replica.operation.get");
    query["payload"]["operation_id"] = command["operation_id"].clone();
    query
}

#[test]
fn readback_checks_the_original_project_and_published_revision_after_reopen() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("archive");
    let board = Board::web(&file).unwrap();
    let id = product(&board);
    let peer = product(&board);
    let sequence = version(id, "first", "origin", 0);
    let accepted: Vec<_> = sequence.iter().map(|req| send(&board, req)).collect();
    let refused = version(id, "not-staged", "origin", 0)[2].clone();
    let rejected = send(&board, &refused);
    assert_eq!(rejected["accepted"], false);
    for command in version(id, "later", "origin", 1) {
        send(&board, &command);
    }
    for command in version(peer, "first", "origin", 0) {
        send(&board, &command);
    }
    drop(board);
    let board = Board::web(&file).unwrap();
    let db = rusqlite::Connection::open(file).unwrap();
    let change = |op: &Value, stored: &Value| {
        assert_eq!(
            db.execute(
                "UPDATE replica_operations SET result=? WHERE project=? AND operation=?",
                [
                    &stored.to_string(),
                    &id.to_string(),
                    op["operation_id"].as_str().unwrap()
                ]
            )
            .unwrap(),
            1
        );
    };
    let decision = &accepted[2];
    let activate = &sequence[2];
    let get = lookup(id, activate);
    let peer_lookup = lookup(peer, activate);
    for (cmd, original) in sequence
        .iter()
        .zip(&accepted)
        .chain([(&refused, &rejected)])
    {
        assert_eq!(&send(&board, cmd), original);
        assert_eq!(&send(&board, &lookup(id, cmd))["receipt"], original);
    }
    for (field, wrong) in [
        ("operation_id", json!("other")),
        ("request_digest", json!("other")),
        ("source_id", json!("elsewhere")),
        ("workflow_id", json!("changed")),
        ("source_revision", json!("later")),
        ("command", json!("replica.chunk.put")),
        ("revision", json!(2)),
        ("expected_revision", json!(1)),
        ("accepted", json!(false)),
        ("error", json!("revision_conflict")),
        ("additional", Value::Null),
        ("project_ref", peer_lookup["project_ref"].clone()),
    ] {
        let mut altered = decision.clone();
        altered[field] = wrong;
        change(activate, &altered);
        assert!(
            matches!(run(&board, &get), Err(OpenError::Incomplete)),
            "{field}"
        );
        assert!(
            matches!(run(&board, activate), Err(OpenError::Incomplete)),
            "{field}"
        );
        assert_eq!(
            send(&board, &peer_lookup)["receipt"]["project_ref"],
            peer_lookup["project_ref"]
        );
        change(activate, decision);
    }
    for (field, wrong) in [("revision", json!(0)), ("error", json!("changed"))] {
        let mut altered = rejected.clone();
        altered[field] = wrong;
        change(&refused, &altered);
        assert!(matches!(
            run(&board, &lookup(id, &refused)),
            Err(OpenError::Incomplete)
        ));
        assert!(matches!(run(&board, &refused), Err(OpenError::Incomplete)));
        change(&refused, &rejected);
    }
    for index in 0..=1 {
        let mut altered = accepted[index].clone();
        altered["revision"] = json!(1);
        change(&sequence[index], &altered);
        assert!(matches!(
            run(&board, &sequence[index]),
            Err(OpenError::Incomplete)
        ));
        change(&sequence[index], &accepted[index]);
    }
    assert_eq!(send(&board, activate), *decision);
    assert_eq!(send(&board, &refused), rejected);
    assert_eq!(
        send(&board, &example(id, "replica.list"))["items"][0]["revision"],
        2
    );
}

#[test]
fn ignored_writes_cannot_pass_as_complete_or_leave_a_published_version_without_a_receipt() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("copied");
    let board = Board::web(&file).unwrap();
    let db = rusqlite::Connection::open(&file).unwrap();
    let id = product(&board);
    let commands = version(id, "v", "source", 0);
    for (i, table) in ["replica_versions", "replica_chunks", "replica_operations"]
        .iter()
        .enumerate()
    {
        let cmd = &commands[i];
        db.execute_batch(&format!(
            "CREATE TRIGGER ignore_write BEFORE INSERT ON {table} BEGIN SELECT RAISE(IGNORE); END;"
        ))
        .unwrap();
        assert!(
            matches!(run(&board, cmd), Err(OpenError::Incomplete)),
            "{table}"
        );
        db.execute_batch("DROP TRIGGER ignore_write;").unwrap();
        assert_eq!(send(&board, &lookup(id, cmd))["outcome"], "unknown");
        assert!(
            send(&board, &example(id, "replica.list"))["items"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        assert_eq!(send(&board, cmd)["accepted"], true);
    }
    drop(board);
    let board = Board::web(&file).unwrap();
    for req in commands {
        assert_eq!(
            send(&board, &lookup(id, &req))["receipt"],
            send(&board, &req)
        );
    }
}

#[test]
fn a_lost_activation_receipt_rolls_back_even_after_an_insert() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("archive");
    let board = Board::web(&file).unwrap();
    let db = rusqlite::Connection::open(&file).unwrap();
    let id = product(&board);
    let [begin, put, activate] = version(id, "v1", "source", 0);
    send(&board, &begin);
    send(&board, &put);
    db.execute_batch("CREATE TRIGGER lose_receipt AFTER INSERT ON replica_operations
        BEGIN DELETE FROM replica_operations WHERE operation=NEW.operation AND owner=NEW.owner AND project=NEW.project; END;").unwrap();
    assert!(matches!(run(&board, &activate), Err(OpenError::Incomplete)));
    db.execute_batch("DROP TRIGGER lose_receipt;").unwrap();
    assert_eq!(send(&board, &lookup(id, &activate))["outcome"], "unknown");
    assert!(
        send(&board, &example(id, "replica.list"))["items"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(send(&board, &activate)["revision"], 1);
}
