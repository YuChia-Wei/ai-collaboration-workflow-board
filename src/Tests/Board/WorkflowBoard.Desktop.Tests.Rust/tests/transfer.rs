#[path = "support/confirmation.rs"]
mod confirmation;
use board_composition::{
    product_registry::{Action, Change, Request},
    work_records::{Record, hash, hex},
};
use board_desktop::workspace::{Intent, RecordSet, Workspace, files};
use serde_json::{Value, json};
use std::{fs, sync::Barrier, thread};
use uuid::Uuid;

fn create() -> (tempfile::TempDir, Workspace, Uuid) {
    let tmp = tempfile::tempdir().unwrap();
    let work = Workspace::open(tmp.path()).unwrap();
    let id = Uuid::new_v4();
    assert!(
        work.change(&Change {
            action: Action::Create,
            product_id: id,
            request: Request {
                operation_id: Uuid::new_v4(),
                expected_revision: 0,
                name: "預約".into()
            }
        })
        .unwrap()
        .accepted
    );
    (tmp, work, id)
}
fn command(id: Uuid, typ: &str, expected: i64, payload: Value) -> Intent {
    Intent::Record {
        product: id,
        set: RecordSet::Portable("clinic".into()),
        body: json!({"type":typ,"namespace":"clinic","workflow_id":"triage",
        "operation_id":Uuid::new_v4(),"expected_revision":expected,"payload":payload})
        .into(),
    }
}
fn source() -> Vec<u8> {
    let (dir, source, id) = create();
    let requests = [
        command(
            id,
            "create_workflow",
            0,
            json!({"title":"核對","goal":"查核歷史","source":{"repo":"clinic","commit":"v1","branch":"main"},
            "authorized_scope":"門診","policy_version":"1","template_version":"1","next_step":"查詢","next_owner":"ops"}),
        ),
        command(
            id,
            "document",
            1,
            json!({"action":"create","id":"plan","content":"甲\r\n乙\n","final":true}),
        ),
        command(
            id,
            "evidence",
            2,
            json!({"id":"probe","command":"read","result":"ok","source_commit":"v1","environment":{"serial":9007199254740993i64},
            "outcome":"passed","blob_base64":"AAP/DQo="}),
        ),
    ];
    for entry in requests {
        let r = source.submit(&entry).unwrap();
        source.acknowledge(&entry, &r).unwrap();
    }
    let path = dir.path().join("export.json");
    let manifest = source.export_file(id, "clinic", &path).unwrap();
    assert_eq!(manifest["cutoff_seq"], 3);
    let raw = files::read(&path, files::ARCHIVE_LIMIT).unwrap();
    assert!(source.export_file(id, "clinic", &path).is_err());
    assert_eq!(fs::read(&path).unwrap(), raw);
    assert!(source.preflight(id, "clinic", &raw).is_err());
    raw
}

#[test]
fn restore_and_receipt_commit_together_and_a_new_binding_continues_after_restart() {
    let raw = source();
    let (dir, work, id) = create();
    assert!(work.preflight(id, "another", &raw).is_err());
    let prepared = work.preflight(id, "clinic", &raw).unwrap();
    let owner = prepared.principal.clone();
    assert!(prepared.empty);
    assert!(!prepared.source_principals.contains(&owner));
    let restore = prepared.confirm().unwrap();
    let db = rusqlite::Connection::open(dir.path().join("desktop-rust.sqlite")).unwrap();
    db.execute_batch(
        "CREATE TRIGGER cut BEFORE INSERT ON desktop_restores BEGIN SELECT RAISE(ABORT,'cut'); END",
    )
    .unwrap();
    assert!(work.submit(&restore).is_err());
    assert!(work.lookup(&restore).unwrap().is_none());
    assert!(work.preflight(id, "clinic", &raw).unwrap().empty);
    assert_eq!(work.intents(id).unwrap(), std::slice::from_ref(&restore));
    db.execute_batch("DROP TRIGGER cut").unwrap();
    drop(db);
    let receipt = work.submit(&restore).unwrap();
    drop(work);
    let work = Workspace::open(dir.path()).unwrap();
    let pending = work.intents(id).unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(work.lookup(&pending[0]).unwrap().unwrap(), receipt);
    assert_eq!(work.submit(&restore).unwrap(), receipt);
    work.acknowledge(&restore, &receipt).unwrap();
    let original = Record::parse(&raw).unwrap();
    assert_eq!(
        work.export(id, "clinic").unwrap()["payload"],
        original["payload"]
    );
    let bytes = [0, 3, 255, 13, 10];
    assert_eq!(work.attachment(id, "clinic", &hex(bytes)).unwrap(), bytes);
    let set = RecordSet::Portable("clinic".into());
    assert_eq!(
        work.record_document(id, &set, "triage", "plan", 1).unwrap()["content"],
        "甲\r\n乙\n"
    );
    assert!(
        work.submit(&command(id, "approve", 3, json!({"document_id":"plan"})))
            .is_err()
    );
    let next = command(id, "log", 3, json!({"text":"接手"}));
    let sent = work.submit(&next).unwrap();
    assert_eq!(sent["principal"], owner);
    assert_eq!(work.submit(&next).unwrap(), sent);
    work.acknowledge(&next, &sent).unwrap();
    let continued = work.export(id, "clinic").unwrap();
    assert_eq!(
        continued["payload"]["events"][2]["command"]["payload"]["environment"]["serial"],
        9007199254740993i64
    );
    assert_eq!(continued["manifest"]["cutoff_seq"], 4);
    assert!(work.unfinished().unwrap().is_empty());
}

#[test]
fn rehashed_tampering_is_refused_and_only_one_restore_wins_the_empty_store() {
    let raw = source();
    let (_dir, work, id) = create();
    let mut forged = Record::parse(&raw).unwrap();
    forged["payload"]["workflows"][0]["title"] = "竄改".into();
    forged["manifest"]["payload_sha256"] = hash(&forged["payload"]).into();
    assert!(
        work.preflight(id, "clinic", &serde_json::to_vec(&forged).unwrap())
            .is_err()
    );
    let first = work
        .preflight(id, "clinic", &raw)
        .unwrap()
        .confirm()
        .unwrap();
    let second = work
        .preflight(id, "clinic", &raw)
        .unwrap()
        .confirm()
        .unwrap();
    let gate = Barrier::new(2);
    let run = |request: &Intent| {
        gate.wait();
        work.submit(request)
    };
    let (a, b) = thread::scope(|s| {
        let a = s.spawn(|| run(&first));
        let b = s.spawn(|| run(&second));
        (a.join().unwrap(), b.join().unwrap())
    });
    assert_ne!(a.is_ok(), b.is_ok());
    assert!(!work.preflight(id, "clinic", &raw).unwrap().empty);
    let winner = if a.is_ok() { first } else { second };
    assert_eq!(work.intents(id).unwrap(), std::slice::from_ref(&winner));
    work.acknowledge(&winner, &a.or(b).unwrap()).unwrap();
    assert!(work.unfinished().unwrap().is_empty());
}

fn given_reading(product: Uuid, lot: &str) -> Intent {
    let input = r#"{"namespace":"clinic","workflow_id":"triage","operation_id":"measurement","expected_revision":1,"type":"evidence","payload":{"id":"E1","command":"read","result":"ok","outcome":"passed","source_commit":"1","environment":{"$serde_json::private::RawValue":"7","lot":LOT,"calibration":1.00,"temperature":4.50E+02}}}"#;
    Intent::Record {
        product,
        set: RecordSet::Portable("clinic".into()),
        body: Record::parse(input.replace("LOT", lot).as_bytes()).unwrap(),
    }
}

#[test]
fn a_number_changed_beyond_machine_precision_cannot_replay_or_replace_an_unconfirmed_observation() {
    let (dir, work, id) = create();
    let start = command(
        id,
        "create_workflow",
        0,
        json!({"title":"清點","goal":"核對讀值","authorized_scope":"儀器","policy_version":"1","template_version":"1",
        "next_step":"讀取","next_owner":"ops","source":{"repo":"clinic","branch":"main","commit":"1"}}),
    );
    let receipt = work.submit(&start).unwrap();
    work.acknowledge(&start, &receipt).unwrap();
    let original = given_reading(id, "18446744073709551616");
    work.stage(&original).unwrap();
    drop(work);
    let work = Workspace::open(dir.path()).unwrap();
    assert_eq!(work.intents(id).unwrap(), std::slice::from_ref(&original));
    assert!(work.lookup(&original).unwrap().is_none());
    let receipt = work.submit(&original).unwrap();
    drop(work);

    let work = Workspace::open(dir.path()).unwrap();
    let changed = given_reading(id, "18446744073709551617");
    assert!(work.lookup(&changed).is_err());
    assert!(work.submit(&changed).is_err());
    assert_eq!(work.lookup(&original).unwrap().as_ref(), Some(&receipt));
    assert_eq!(work.submit(&original).unwrap(), receipt);
    work.acknowledge(&original, &receipt).unwrap();
    assert!(work.submit(&changed).is_err());
    let archive = work.export(id, "clinic").unwrap();
    let events = archive["payload"]["events"].as_array().unwrap();
    assert_eq!(events.len(), 2);
    let source = &events[1]["command"]["payload"]["environment"];
    assert_eq!(source["$serde_json::private::RawValue"], "7");
    assert_eq!(source["lot"].to_string(), "18446744073709551616");
    assert_eq!(source["calibration"].to_string(), "1.00");
    assert_eq!(source["temperature"].to_string(), "4.50E+02");
}

fn given_personal_record(product: Uuid, source: &str) -> Intent {
    Intent::Record {
        product,
        set: RecordSet::Human,
        body: json!({"service_contract_version":"framework-board/1","type":"create_workflow",
            "workflow_id":"audit","operation_id":"first","expected_revision":0,
            "payload":{"title":"門診","goal":"核對","authorized_scope":"院方","workflow_kind":"audit",
                "owner_skill":"ops","next_step":"排班","next_owner":"ops","source":{"repo":source}}}).into(),
    }
}

#[test]
fn a_definitive_input_error_does_not_leave_a_personal_record_waiting_for_a_receipt() {
    let (dir, work, id) = create();
    let invalid = given_personal_record(id, "https:visit");
    work.stage(&invalid).unwrap();
    assert_eq!(
        work.submit(&invalid).unwrap_err().to_string(),
        "invalid_source"
    );
    assert!(work.lookup(&invalid).unwrap().is_none());
    assert!(work.records(id, &RecordSet::Human).unwrap().is_empty());
    assert!(work.intents(id).unwrap().is_empty());
    drop(work);

    let work = Workspace::open(dir.path()).unwrap();
    assert!(work.unfinished().unwrap().is_empty());
    let corrected = given_personal_record(id, "https://example.org/clinic");
    let receipt = work.submit(&corrected).unwrap();
    assert_eq!(receipt["revision"], 1);
    work.acknowledge(&corrected, &receipt).unwrap();
}

#[test]
fn interrupted_personal_receipt_rolls_back_the_event_and_leaves_an_exact_retry() {
    let (dir, work, id) = create();
    let request = given_personal_record(id, "https://example.org/clinic");
    let db = rusqlite::Connection::open(dir.path().join("desktop-rust.sqlite")).unwrap();
    db.execute_batch("CREATE TRIGGER cut BEFORE INSERT ON record_operations BEGIN SELECT RAISE(ABORT,'cut'); END").unwrap();
    assert!(work.submit(&request).is_err());
    drop(work);
    db.execute_batch("DROP TRIGGER cut").unwrap();
    drop(db);

    let work = Workspace::open(dir.path()).unwrap();
    assert!(work.lookup(&request).unwrap().is_none());
    assert!(work.records(id, &RecordSet::Human).unwrap().is_empty());
    let pending = work.intents(id).unwrap();
    assert_eq!(pending, std::slice::from_ref(&request));
    let receipt = work.submit(&pending[0]).unwrap();
    assert_eq!(receipt["revision"], 1);
    work.acknowledge(&request, &receipt).unwrap();
    assert_eq!(work.records(id, &RecordSet::Human).unwrap().len(), 1);
    assert!(work.unfinished().unwrap().is_empty());
}

#[test]
fn pending_portable_operations_are_private_to_the_binding_that_staged_them() {
    let raw = source();
    let (dir, work, id) = create();
    let transfer = work.preflight(id, "clinic", &raw).unwrap();
    let first = transfer.principal.clone();
    let restore = transfer.confirm().unwrap();
    let receipt = work.submit(&restore).unwrap();
    let note = command(id, "log", 3, json!({"text":"尚未送出的原作者附註"}));
    work.stage(&note).unwrap();
    let human = given_personal_record(id, "https://example.org/clinic");
    work.stage(&human).unwrap();
    assert_eq!(work.unfinished().unwrap()[&id].work, 3);
    drop(work);

    // Simulate an administrator replacing the binding between launches. The
    // desktop has no command that accepts a new principal from a user.
    let bind = |principal: &str| {
        let db = rusqlite::Connection::open(dir.path().join("desktop-rust.sqlite")).unwrap();
        assert_eq!(
            db.execute(
                "UPDATE desktop_account SET principal=? WHERE singleton=1",
                [principal]
            )
            .unwrap(),
            1
        );
        drop(db);
        Workspace::open(dir.path()).unwrap()
    };
    let second = format!("desktop-{}", Uuid::new_v4());
    let work = bind(&second);
    assert_eq!(work.unfinished().unwrap()[&id].work, 1);
    assert_eq!(work.intents(id).unwrap(), std::slice::from_ref(&human));
    assert!(work.acknowledge(&restore, &receipt).is_err());
    let mine = command(id, "log", 3, json!({"text":"另一個人的附註"}));
    work.stage(&mine).unwrap();
    assert_eq!(work.unfinished().unwrap()[&id].work, 2);
    drop(work);

    let work = bind(&first);
    assert_eq!(
        work.intents(id).unwrap(),
        [restore.clone(), note.clone(), human.clone()]
    );
    assert_eq!(work.lookup(&restore).unwrap().as_ref(), Some(&receipt));
    work.acknowledge(&restore, &receipt).unwrap();
    assert!(work.lookup(&note).unwrap().is_none());
    let accepted = work.submit(&note).unwrap();
    assert_eq!(accepted["principal"], first);
    work.acknowledge(&note, &accepted).unwrap();
    drop(work);
    let work = bind(&second);
    assert_eq!(work.intents(id).unwrap(), [human, mine]);
}

#[test]
fn another_bindings_unreadable_payload_does_not_disable_local_recovery() {
    let (dir, work, id) = create();
    let human = given_personal_record(id, "https://example.org/clinic");
    work.stage(&human).unwrap();
    let db = rusqlite::Connection::open(dir.path().join("desktop-rust.sqlite")).unwrap();
    let other = format!(
        "local-owner/work/v1/{id}/restore/desktop-{}/clinic",
        Uuid::new_v4()
    );
    db.execute(
        "INSERT INTO desktop_intents VALUES(?,'unknown',X'8081')",
        [other],
    )
    .unwrap();
    drop(db);
    assert_eq!(work.intents(id).unwrap(), [human]);
    assert_eq!(work.unfinished().unwrap()[&id].work, 1);
}

mod cut;

fn nothing_published(probe: &rusqlite::Connection) {
    let query = "SELECT (SELECT count(*) FROM record_stores) +
        (SELECT count(*) FROM record_workflows) + (SELECT count(*) FROM record_events) +
        (SELECT count(*) FROM record_operations) + (SELECT count(*) FROM record_blobs) +
        (SELECT count(*) FROM record_roles) + (SELECT count(*) FROM desktop_restores)";
    assert_eq!(
        probe.query_row(query, [], |r| r.get::<_, i32>(0)).unwrap(),
        0
    );
    assert_eq!(
        probe
            .query_row("SELECT count(*) FROM desktop_intents", [], |r| r
                .get::<_, i32>(0))
            .unwrap(),
        1
    );
}

#[test]
fn ft_x07_desktop_cut_before_restore_receipt_keeps_only_the_original_intent() {
    use std::{
        env,
        path::Path,
        process::{Command, Stdio},
        time::Duration,
    };
    const CHILD: &str = "BOARD_DT09_RESTORE_CHILD";
    if let Some(root) = env::var_os(CHILD) {
        let path = Path::new(&root);
        let work = Workspace::open(path).unwrap();
        let id = env::var("BOARD_DT09_PRODUCT").unwrap().parse().unwrap();
        let pending = work.intents(id).unwrap();
        assert!(matches!(pending.as_slice(), [Intent::Restore { .. }]));
        fs::write(path.join("child-ready"), b"ready").unwrap();
        work.submit(&pending[0])
            .expect("restore reached the transaction");
        panic!("restore unexpectedly committed before interruption");
    }
    let bytes = source();
    let original = Record::parse(&bytes).unwrap();
    let (root, work, id) = create();
    let request = work
        .preflight(id, "clinic", &bytes)
        .unwrap()
        .confirm()
        .unwrap();
    work.stage(&request).unwrap();
    let principal = work.identity().to_owned();
    drop(work);
    let db = root.path().join("desktop-rust.sqlite");
    let probe = rusqlite::Connection::open(&db).unwrap();
    probe.busy_timeout(Duration::ZERO).unwrap();
    // Delay the very last insert only after all of the original archive's
    // business data, attachment and receipts are visible to the writer.
    probe
        .execute_batch(
            "CREATE TRIGGER hold_restore BEFORE INSERT ON desktop_restores
        WHEN (SELECT count(*) FROM record_operations)=3 AND
             (SELECT count(*) FROM record_events)=3 AND
             (SELECT count(*) FROM record_workflows)=1 AND
             (SELECT count(*) FROM record_blobs)=1
        BEGIN
            SELECT max(x) FROM (WITH RECURSIVE hold(x) AS
                (VALUES(0) UNION ALL SELECT x+1 FROM hold WHERE x<100000000) SELECT x FROM hold);
        END;",
        )
        .unwrap();
    let mut child = cut::Process(
        Command::new(env::current_exe().unwrap())
            .args([
                "--exact",
                "ft_x07_desktop_cut_before_restore_receipt_keeps_only_the_original_intent",
                "--nocapture",
            ])
            .env(CHILD, root.path())
            .env("BOARD_DT09_PRODUCT", id.to_string())
            .stdout(Stdio::null())
            .spawn()
            .unwrap(),
    );
    child.wait_for(&root.path().join("child-ready"), Some(&probe));
    assert!(Workspace::open(root.path()).is_err());
    nothing_published(&probe);
    child.terminate();
    nothing_published(&probe);
    probe.execute_batch("DROP TRIGGER hold_restore").unwrap();
    drop(probe);

    let work = Workspace::open(root.path()).unwrap();
    let pending = work.intents(id).unwrap();
    assert_eq!(pending, [request]);
    let request = &pending[0];
    assert!(work.lookup(request).unwrap().is_none());
    assert!(work.preflight(id, "clinic", &bytes).unwrap().empty);
    let receipt = work.submit(request).unwrap();
    assert_eq!(receipt["principal"], principal);
    assert_eq!(receipt["cutoff_seq"], 3);
    drop(work);
    let work = Workspace::open(root.path()).unwrap();
    assert_eq!(work.lookup(request).unwrap().unwrap(), receipt);
    assert_eq!(work.submit(request).unwrap(), receipt);
    work.acknowledge(request, &receipt).unwrap();
    assert!(work.unfinished().unwrap().is_empty());
    assert_eq!(
        work.export(id, "clinic").unwrap()["payload"],
        original["payload"]
    );
    let follow = command(id, "log", 3, json!({"text":"程序中斷後接手"}));
    let next = work.submit(&follow).unwrap();
    assert_eq!(next["principal"], principal);
    assert_eq!(next["revision"], 4);
    work.acknowledge(&follow, &next).unwrap();
    assert_eq!(
        work.export(id, "clinic").unwrap()["manifest"]["cutoff_seq"],
        4
    );
}

#[test]
fn mismatched_decisions_must_not_clear_a_pending_record_or_restore() {
    let raw = source();
    let (dir, work, id) = create();
    let restore = work
        .preflight(id, "clinic", &raw)
        .unwrap()
        .confirm()
        .unwrap();
    let db = rusqlite::Connection::open(dir.path().join("desktop-rust.sqlite")).unwrap();
    let cases = [
        (
            restore,
            "desktop_restores",
            "operation",
            vec![
                ("product_id", json!(Uuid::new_v4())),
                ("namespace", json!("other")),
                ("cutoff_seq", json!(2)),
            ],
        ),
        (
            given_personal_record(id, "https://example.org/clinic"),
            "record_operations",
            "id",
            vec![
                ("workflow_id", json!("unrelated")),
                ("service_contract_version", json!("wrong")),
                ("revision", json!(2)),
            ],
        ),
        (
            command(id, "log", 3, json!({"text":"交接"})),
            "record_operations",
            "id",
            vec![
                ("workflow_id", json!("unrelated")),
                ("event_seq", json!(3)),
                ("revision", json!(1)),
            ],
        ),
    ];
    for (request, table, key, changes) in cases {
        let original = work.submit(&request).unwrap();
        let replace = |row: &Value| {
            let sql = format!("UPDATE {table} SET receipt=? WHERE {key}=?");
            assert_eq!(
                db.execute(
                    &sql,
                    rusqlite::params![row.to_string(), original["operation_id"].as_str()]
                )
                .unwrap(),
                1
            );
        };
        for (field, value) in changes
            .into_iter()
            .chain([("accepted", json!(false)), ("extra_field", json!("added"))])
        {
            let mut damaged = original.clone();
            damaged[field] = value;
            replace(&damaged);
            assert!(
                work.lookup(&request).is_err(),
                "exposed damaged {table}.{field}"
            );
            assert!(work.acknowledge(&request, &damaged).is_err());
            assert!(
                work.submit(&request).is_err(),
                "replayed damaged {table}.{field}"
            );
            assert_eq!(work.intents(id).unwrap(), std::slice::from_ref(&request));
        }
        replace(&original);
        assert_eq!(work.lookup(&request).unwrap().unwrap(), original);
        confirmation::require_rollback(&work, &db, &request, &original, table, key);
        work.acknowledge(&request, &original).unwrap();
    }
    assert!(work.unfinished().unwrap().is_empty());
}

#[test]
fn record_acknowledgement_requires_the_persisted_event_and_its_receipt() {
    let (dir, work, id) = create();
    let input = given_personal_record(id, "https://example.org/clinic");
    let decision = work.submit(&input).unwrap();
    let db = rusqlite::Connection::open(dir.path().join("desktop-rust.sqlite")).unwrap();
    confirmation::require_rollback(&work, &db, &input, &decision, "record_operations", "id");
    db.execute_batch("CREATE TRIGGER lost_event AFTER DELETE ON desktop_intents
        BEGIN DELETE FROM record_events WHERE json_extract(body,'$.operation_id')=OLD.operation; END;").unwrap();
    assert!(work.acknowledge(&input, &decision).is_err());
    db.execute_batch("DROP TRIGGER lost_event;").unwrap();
    drop(db);
    drop(work);
    let work = Workspace::open(dir.path()).unwrap();
    assert_eq!(work.intents(id).unwrap(), std::slice::from_ref(&input));
    assert_eq!(work.lookup(&input).unwrap().as_ref(), Some(&decision));
    work.acknowledge(&input, &decision).unwrap();
    assert!(work.unfinished().unwrap().is_empty());
}
