#[path = "support/confirmation.rs"]
mod confirmation;
use board_composition::{
    prepare_publication,
    product_registry::{Action, Change, Request},
    source_archive::{CHUNK, Identity, Publication},
};
use board_desktop::workspace::{Intent, Workspace};
use rusqlite::Connection;
use std::{fs, path::Path};
use uuid::Uuid;

fn product(work: &Workspace) -> Uuid {
    let product_id = Uuid::new_v4();
    let change = Change {
        action: Action::Create,
        product_id,
        request: Request {
            operation_id: Uuid::new_v4(),
            expected_revision: 0,
            name: "門診".into(),
        },
    };
    assert!(work.change(&change).unwrap().accepted);
    product_id
}
fn settings(product: Uuid, version: &str, expected: i64) -> Publication {
    Publication {
        product,
        operation: Uuid::new_v4(),
        identity: Identity {
            source: "clinic".into(),
            workflow: "rota".into(),
            version: version.into(),
        },
        title: "排班".into(),
        status: "active".into(),
        expected,
    }
}
fn prepare(folder: &Path, req: Publication) -> Intent {
    Intent::Publish(Box::new(prepare_publication(folder, req).unwrap()))
}

#[test]
fn published_versions_survive_source_changes_stale_writers_and_reopening() {
    let dir = tempfile::tempdir().unwrap();
    let input = tempfile::tempdir().unwrap();
    let folder = input.path();
    let work = Workspace::open(dir.path()).unwrap();
    let id = product(&work);
    let other = product(&work);
    fs::create_dir(folder.join("docs")).unwrap();
    fs::write(folder.join(".env"), b"ignored").unwrap();
    let original: Vec<u8> = (0..CHUNK * 2 + 5).map(|i| i as u8).collect();
    fs::write(folder.join("docs/x"), &original).unwrap();
    fs::write(folder.join("docs/empty"), []).unwrap();
    let req = settings(id, "v1", 0);
    let first = prepare(folder, req.clone());
    work.stage(&first).unwrap();
    fs::write(folder.join("docs/x"), b"new\r\n").unwrap();
    assert!(work.versions(id).unwrap().is_empty());
    drop(work);
    let work = Workspace::open(dir.path()).unwrap();
    let pending = work.intents(id).unwrap().pop().unwrap();
    assert_eq!(pending, first);
    assert!(work.lookup(&pending).unwrap().is_none());
    let receipt = work.submit(&pending).unwrap();
    assert_eq!(receipt["revision"], 1);
    assert_eq!(receipt["accepted"], true);
    assert!(work.submit(&prepare(folder, req.clone())).is_err());
    let stale = prepare(folder, settings(id, "late", 0));
    let declined = work.submit(&stale).unwrap();
    assert_eq!(declined["error"], "revision_conflict");
    let second = prepare(folder, settings(id, "v2", 1));
    let answer = work.submit(&second).unwrap();
    assert_eq!(answer["revision"], 2);
    {
        let db = Connection::open(dir.path().join("desktop-rust.sqlite")).unwrap();
        for (pending, decision) in [(&first, &receipt), (&stale, &declined), (&second, &answer)] {
            confirmation::require_rollback(
                &work,
                &db,
                pending,
                decision,
                "replica_operations",
                "operation",
            );
        }
    }
    work.acknowledge(&second, &answer).unwrap();
    assert!(
        work.submit(&prepare(folder, settings(id, "v1", 2)))
            .is_err()
    );
    drop(input);
    drop(work);
    let work = Workspace::open(dir.path()).unwrap();
    assert_eq!(work.lookup(&first).unwrap(), Some(receipt.clone()));
    assert_eq!(work.submit(&first).unwrap(), receipt);
    assert_eq!(work.submit(&stale).unwrap(), declined);
    work.acknowledge(&first, &receipt).unwrap();
    work.acknowledge(&stale, &declined).unwrap();
    assert!(work.intents(id).unwrap().is_empty());
    let versions = work.versions(id).unwrap();
    assert_eq!(versions.len(), 2);
    assert!(versions[0].current && !versions[1].current);
    assert_eq!(versions[1].identity, req.identity);
    assert_eq!(
        work.version_file(id, &versions[0].identity, "docs/x")
            .unwrap(),
        b"new\r\n"
    );
    assert_eq!(
        work.version_file(id, &req.identity, "docs/x").unwrap(),
        original
    );
    assert!(
        work.version_file(id, &req.identity, "docs/empty")
            .unwrap()
            .is_empty()
    );
    assert!(work.version_file(id, &req.identity, ".env").is_err());
    assert!(work.versions(other).unwrap().is_empty());
    assert!(work.version_file(other, &req.identity, "docs/x").is_err());
    assert_eq!(work.snapshot(id).unwrap().catalog.revision, 0);
}

#[test]
fn journal_retains_unknown_result_but_no_parts_or_pointer_survive_failed_commit() {
    let tmp = tempfile::tempdir().unwrap();
    let work = Workspace::open(tmp.path()).unwrap();
    let id = product(&work);
    let input = tempfile::tempdir().unwrap();
    fs::write(input.path().join("card"), b"abc").unwrap();
    let req = settings(id, "v1", 0);
    let intent = prepare(input.path(), req.clone());
    let db = Connection::open(tmp.path().join("desktop-rust.sqlite")).unwrap();
    db.execute_batch(
        "CREATE TRIGGER break_receipt BEFORE INSERT ON replica_operations
        BEGIN SELECT RAISE(ABORT,'interrupted'); END;",
    )
    .unwrap();
    assert!(work.submit(&intent).is_err());
    assert_eq!(work.intents(id).unwrap(), vec![intent.clone()]);
    assert!(work.lookup(&intent).unwrap().is_none());
    for table in ["replica_versions", "replica_chunks", "replica_operations"] {
        assert_eq!(
            db.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r
                .get::<_, u32>(0))
                .unwrap(),
            0
        );
    }
    db.execute_batch("DROP TRIGGER break_receipt;").unwrap();
    let receipt = work.submit(&intent).unwrap();
    assert_eq!(receipt["accepted"], true);
    work.acknowledge(&intent, &receipt).unwrap();
    db.execute_batch("UPDATE replica_chunks SET content=X'414243';")
        .unwrap();
    assert!(work.version_file(id, &req.identity, "card").is_err());
    let mut altered = serde_json::to_value(&intent).unwrap();
    altered["Publish"]["contents"][0] = "QUJD".into();
    let forged = serde_json::from_value(altered).unwrap();
    assert!(work.lookup(&forged).is_err());
    assert!(work.submit(&forged).is_err());
    assert!(work.intents(id).unwrap().is_empty());
}

#[cfg(unix)]
#[test]
fn folder_does_not_follow_links() {
    use std::os::unix::fs::symlink;
    let tmp = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    fs::write(other.path().join("private"), "secret").unwrap();
    symlink(other.path(), tmp.path().join("link")).unwrap();
    assert!(prepare_publication(tmp.path(), settings(Uuid::new_v4(), "v", 0)).is_err());
}
