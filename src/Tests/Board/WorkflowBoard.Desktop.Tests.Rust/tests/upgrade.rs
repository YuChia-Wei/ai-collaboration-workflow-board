//! DT-10. Old stores, failed transactions and process-level interruption.
mod cut;
#[path = "support/version_two.rs"]
mod old;
use board_composition::{Board, OpenError, desktop::Session};
use old::{MARKER, SCENARIO, STORE, old_workspace, recover};
use rusqlite::Connection;
use serde_json::Value;
use std::{fs, path::Path};

#[test]
fn old_decisions_and_unsent_intent_survive_upgrade_and_an_offline_backup() {
    let original = tempfile::tempdir().unwrap();
    let backup = tempfile::tempdir().unwrap();
    let case: Value = serde_json::from_str(SCENARIO).unwrap();
    old_workspace(original.path(), &case);
    for file in [STORE, MARKER] {
        fs::copy(original.path().join(file), backup.path().join(file)).unwrap();
    }
    let db = original.path().join(STORE);
    let before = fs::read(&db).unwrap();
    assert!(matches!(Board::web(&db), Err(OpenError::Unsupported)));
    assert_eq!(fs::read(&db).unwrap(), before);
    recover(original.path(), &case);
    assert_eq!(fs::read(backup.path().join(STORE)).unwrap(), before);
    recover(backup.path(), &case);
}

#[test]
fn migration_failure_rolls_back_all_steps_then_the_original_can_upgrade() {
    let root = tempfile::tempdir().unwrap();
    let case: Value = serde_json::from_str(SCENARIO).unwrap();
    old_workspace(root.path(), &case);
    let db = root.path().join(STORE);
    let query = |sql: &str| Connection::open(&db).unwrap().execute_batch(sql).unwrap();
    // Reject the restore table creation after the account and earlier domains.
    query("CREATE TABLE desktop_restores(collision INTEGER)");
    let before = fs::read(&db).unwrap();
    assert!(matches!(
        Session::open(root.path()),
        Err(OpenError::Database(_))
    ));
    assert_eq!(fs::read(&db).unwrap(), before);
    query("DROP TABLE desktop_restores");
    recover(root.path(), &case);
}

#[test]
fn instance_migration_is_atomic_and_a_missing_marker_is_not_regenerated() {
    let root = tempfile::tempdir().unwrap();
    let case: Value = serde_json::from_str(SCENARIO).unwrap();
    old_workspace(root.path(), &case);
    let db = root.path().join(STORE);
    let query = |sql: &str| Connection::open(&db).unwrap().execute_batch(sql).unwrap();
    query("CREATE TABLE board_instance(collision INTEGER)");
    let before = fs::read(&db).unwrap();
    assert!(matches!(
        Session::open(root.path()),
        Err(OpenError::Database(_))
    ));
    assert_eq!(fs::read(&db).unwrap(), before);

    query("DROP TABLE board_instance");
    recover(root.path(), &case);
    let id = || {
        Connection::open(&db)
            .unwrap()
            .query_row("SELECT identifier FROM board_instance", [], |row| {
                row.get::<_, [u8; 16]>(0)
            })
            .unwrap()
    };
    let issued = id();
    drop(Session::open(root.path()).unwrap());
    assert_eq!(id(), issued);
    query("DELETE FROM board_instance");
    let before = fs::read(&db).unwrap();
    assert!(Session::open(root.path()).is_err());
    assert_eq!(fs::read(&db).unwrap(), before);
}

#[test]
fn restoring_another_workspace_in_place_cannot_inherit_the_active_session() {
    let here = tempfile::tempdir().unwrap();
    let backup = tempfile::tempdir().unwrap();
    let original = Session::open(here.path()).unwrap();
    let other = Session::open(backup.path()).unwrap();
    assert_ne!(original.principal(), other.principal());
    other.remember("transfer", "id", "private").unwrap();
    let principal = other.principal().to_owned();
    drop(other);
    let snapshot = fs::read(backup.path().join(STORE)).unwrap();
    let path = here.path().join(STORE);
    fs::write(&path, &snapshot).unwrap();

    assert!(matches!(
        original.pending_in(""),
        Err(OpenError::Unsupported)
    ));
    assert!(matches!(
        original.remember("transfer", "op", "stale"),
        Err(OpenError::Unsupported)
    ));
    assert_eq!(fs::read(&path).unwrap(), snapshot);
    drop(original);
    let reopened = Session::open(here.path()).unwrap();
    assert_eq!(reopened.principal(), principal);
    assert_eq!(
        reopened.pending_counts().unwrap(),
        vec![("transfer".to_owned(), 1)]
    );
}

#[test]
fn dt_10_interrupt_a_writer_during_the_upgrade_then_resume_from_version_two() {
    use std::{
        env,
        process::{Command, Stdio},
        time::Duration,
    };
    const CHILD: &str = "BOARD_DT10_SCRATCH";
    if let Some(root) = env::var_os(CHILD) {
        // The parent holds a reader. A completed migration here is a test failure.
        let _session = Session::open(Path::new(&root)).unwrap();
        panic!("the reader did not block the upgrade");
    }

    let root = tempfile::tempdir().unwrap();
    let case: Value = serde_json::from_str(SCENARIO).unwrap();
    old_workspace(root.path(), &case);
    let db = root.path().join(STORE);
    let before = fs::read(&db).unwrap();
    let journal = root.path().join(format!("{STORE}-journal"));
    assert!(!journal.exists());
    let reader = Connection::open(&db).unwrap();
    reader
        .execute_batch("BEGIN; SELECT * FROM products;")
        .unwrap();
    let probe = Connection::open(&db).unwrap();
    probe.busy_timeout(Duration::ZERO).unwrap();
    let mut child = cut::Process(
        Command::new(env::current_exe().unwrap())
            .args([
                "--exact",
                "dt_10_interrupt_a_writer_during_the_upgrade_then_resume_from_version_two",
                "--nocapture",
            ])
            .env(CHILD, root.path())
            .stdout(Stdio::null())
            .spawn()
            .unwrap(),
    );
    // The live journal and an exclusive writer reservation distinguish a real
    // upgrade from a kill during process startup or file validation.
    child.wait_for(&journal, Some(&probe));
    assert!(journal.metadata().unwrap().len() > 512);
    assert_eq!(
        reader
            .query_row("PRAGMA user_version", [], |r| r.get::<_, i32>(0))
            .unwrap(),
        2
    );
    child.terminate();
    assert!(journal.is_file());
    drop(probe);
    drop(reader);

    assert_eq!(fs::read(&db).unwrap(), before);
    assert_eq!(fs::read(root.path().join(MARKER)).unwrap(), [0]);
    recover(root.path(), &case);
    assert!(!journal.exists());
    let db = Connection::open(&db).unwrap();
    assert_eq!(
        db.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "ok"
    );
}
