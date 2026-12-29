use board_composition::{OpenError, desktop::Session};
use std::fs;

#[test]
fn a_background_copy_retains_the_lease_until_the_last_user_finishes() {
    let dir = tempfile::tempdir().unwrap();
    let job = Session::open(dir.path()).unwrap().board().clone();
    assert!(matches!(Session::open(dir.path()), Err(OpenError::Busy)));
    drop(job);
    assert!(Session::open(dir.path()).is_ok());
}

#[test]
fn a_lost_or_truncated_store_is_never_silently_reinitialized() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("desktop-rust.sqlite");
    drop(Session::open(dir.path()).unwrap());
    fs::rename(&db, dir.path().join("original")).unwrap();
    assert!(matches!(
        Session::open(dir.path()),
        Err(OpenError::Unsupported)
    ));
    assert!(!db.exists());
    fs::write(&db, []).unwrap();
    assert!(matches!(
        Session::open(dir.path()),
        Err(OpenError::Unsupported)
    ));
    assert_eq!(db.metadata().unwrap().len(), 0);
}

#[test]
fn unsupported_store_and_foreign_folder_remain_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("desktop-rust.sqlite");
    let lock = dir.path().join("workflow-rust.lock");
    let conn = rusqlite::Connection::open(&db).unwrap();
    conn.execute_batch(
        "CREATE TABLE products(id TEXT PRIMARY KEY); INSERT INTO products VALUES ('foreign')",
    )
    .unwrap();
    drop(conn);
    let bytes = fs::read(&db).unwrap();
    assert!(matches!(
        Session::open(dir.path()),
        Err(OpenError::Unsupported)
    ));
    assert!(!lock.exists());
    fs::write(&lock, [0]).unwrap();
    assert!(matches!(
        Session::open(dir.path()),
        Err(OpenError::Unsupported)
    ));
    assert_eq!(fs::read(&db).unwrap(), bytes);
}

#[cfg(unix)]
#[test]
fn private_folder_rejects_links_to_other_stores() {
    let owner = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    drop(Session::open(owner.path()).unwrap());
    let db = owner.path().join("desktop-rust.sqlite");
    fs::write(other.path().join("workflow-rust.lock"), [0]).unwrap();
    std::os::unix::fs::symlink(&db, other.path().join("desktop-rust.sqlite")).unwrap();
    assert!(matches!(
        Session::open(other.path()),
        Err(OpenError::Unsupported)
    ));
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(
        owner.path().metadata().unwrap().permissions().mode() & 0o077,
        0
    );
}
