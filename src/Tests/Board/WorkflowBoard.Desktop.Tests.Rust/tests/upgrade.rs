//! DT-10. Construct the format of 32ad703 directly. Running today's migrations to
//! create the test input would hide incompatible changes to the journal or receipts.
use board_composition::{Board, OpenError, desktop::Session};
use board_desktop::workspace::Workspace;
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::{fs, path::Path};
use uuid::Uuid;

const STORE: &str = "desktop-rust.sqlite";
const MARKER: &str = "workflow-rust.lock";
const SCENARIO: &str = include_str!("../../../Conformance/ProductRegistry/rename-recovery.json");

fn old_workspace(path: &Path, case: &Value) {
    fs::write(path.join(MARKER), [0]).unwrap();
    let db = Connection::open(path.join(STORE)).unwrap();
    db.execute_batch("
        PRAGMA application_id=0x57425244;
        PRAGMA user_version=2;
        CREATE TABLE products(id TEXT PRIMARY KEY NOT NULL,name TEXT NOT NULL,revision INTEGER NOT NULL CHECK(revision>0));
        CREATE TABLE registry_operations(product_id TEXT NOT NULL,operation_id TEXT NOT NULL,
            request TEXT NOT NULL,receipt TEXT NOT NULL,PRIMARY KEY(product_id,operation_id));
        CREATE TABLE registry_pages(cursor TEXT PRIMARY KEY NOT NULL,page_size INTEGER NOT NULL,
            after_id TEXT NOT NULL,UNIQUE(page_size,after_id));
        CREATE TABLE desktop_intents(scope TEXT NOT NULL, operation TEXT NOT NULL, payload TEXT NOT NULL,
            PRIMARY KEY(scope,operation));").unwrap();
    let id = case["target"].as_str().unwrap();
    let revision = &case["expected"]["race"]["revision"];
    db.execute(
        "INSERT INTO products VALUES(?,?,?)",
        params![id, case["race"][0]["name"].as_str(), revision.as_i64()],
    )
    .unwrap();
    for (i, command) in case["race"]
        .as_array()
        .unwrap()
        .iter()
        .chain([&case["unconfirmed"]])
        .enumerate()
    {
        let op = command["operationId"].as_str().unwrap();
        let change = json!({"product_id":id,"action":"Rename","request":command}).to_string();
        if i < 2 {
            let mut receipt = json!({"productId":id,"operationId":op,"accepted":i==0,"revision":revision,
                "product":null,"error":null});
            if i == 0 {
                receipt["product"] = json!({"id":id,"name":command["name"],"revision":revision});
            } else {
                receipt["error"] = case["expected"]["race"]["conflict"].clone();
            }
            db.execute(
                "INSERT INTO registry_operations VALUES(?,?,?,?)",
                params![id, op, change, receipt.to_string()],
            )
            .unwrap();
        }
        db.execute(
            "INSERT INTO desktop_intents VALUES(?,?,?)",
            params![format!("local-owner/registry/v1/{id}"), op, change],
        )
        .unwrap();
    }
}

fn recover(path: &Path, case: &Value) {
    let id = Uuid::parse_str(case["target"].as_str().unwrap()).unwrap();
    let work = Workspace::open(path).unwrap();
    let pending = work.pending().unwrap();
    assert_eq!(pending.len(), 3);
    let checked = |i: usize| work.check(&pending[i]).unwrap().unwrap();
    let yes = checked(0);
    let no = checked(1);
    assert!(yes.accepted && !no.accepted);
    assert_eq!(
        serde_json::to_value(no.error).unwrap(),
        case["expected"]["race"]["conflict"]
    );
    assert_eq!(yes.product.as_ref().unwrap(), &work.product(id).unwrap());
    assert_eq!(yes.revision, no.revision);
    assert_eq!(work.check(&pending[2]).unwrap(), None);
    assert_eq!(work.pending().unwrap(), &pending[2..]);
    let last = work.change(&pending[2]).unwrap();
    assert!(last.accepted);
    assert!(work.pending().unwrap().is_empty());
    assert!(work.plan(id).unwrap().backlog.items.is_empty());
    drop(work);
    let principal = Session::open(path).unwrap().principal().to_owned();
    let work = Workspace::open(path).unwrap();
    assert_eq!(work.change(&pending[0]).unwrap(), yes);
    assert_eq!(work.change(&pending[1]).unwrap(), no);
    assert_eq!(work.change(&pending[2]).unwrap(), last);
    let product = work.product(id).unwrap();
    assert_eq!(product.name, case["expected"]["recovered"]["name"]);
    assert_eq!(
        product.revision,
        case["expected"]["recovered"]["revision"].as_i64().unwrap() as i32
    );
    assert!(work.pending().unwrap().is_empty());
    drop(work);
    let session = Session::open(path).unwrap();
    assert_eq!(session.principal(), principal);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(path).unwrap().permissions().mode() & 0o077, 0);
    }
}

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
