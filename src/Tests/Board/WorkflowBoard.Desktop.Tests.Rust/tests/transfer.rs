use board_composition::{
    product_registry::{Action, Change, Request},
    work_records::{hash, hex},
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
        "operation_id":Uuid::new_v4(),"expected_revision":expected,"payload":payload}),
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
    let original: Value = serde_json::from_slice(&raw).unwrap();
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
    let mut forged: Value = serde_json::from_slice(&raw).unwrap();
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
