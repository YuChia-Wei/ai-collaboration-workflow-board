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

#[test]
fn closing_windows_during_queued_writes_releases_the_store_without_losing_receipts() {
    use board_desktop::{
        windows::{Editor, Task, Window, Worker},
        workspace::Workspace,
    };
    let dir = tempfile::tempdir().unwrap();
    let worker = Worker::start(Workspace::open(dir.path()).unwrap());
    let (resume, suspended) = std::sync::mpsc::channel();
    let paused = worker.schedule(move |_| suspended.recv().unwrap());
    let mut dispatched = vec![];
    for index in 0..32 {
        let mut window = Window::default();
        let change = Editor {
            name: format!("工作區 {index}"),
            ..Default::default()
        }
        .command();
        window.send(&worker, Task::Submit(change.clone()));
        assert!(window.busy());
        // A second input while disabled must not enqueue a different operation.
        window.send(
            &worker,
            Task::Submit(
                Editor {
                    name: "重複送出".into(),
                    ..Default::default()
                }
                .command(),
            ),
        );
        dispatched.push(change);
        drop(window);
    }
    assert!(matches!(Session::open(dir.path()), Err(OpenError::Busy)));
    resume.send(()).unwrap();
    paused.recv().unwrap();
    drop(worker);
    let work = Workspace::open(dir.path()).unwrap();
    assert_eq!(work.pending().unwrap().len(), dispatched.len());
    assert_eq!(work.products().unwrap().len(), dispatched.len());
    for change in dispatched {
        let saved = work.check(&change).unwrap().unwrap();
        assert_eq!(saved.product_id, change.product_id);
        assert_eq!(saved.operation_id, change.request.operation_id);
        assert!(saved.accepted);
        assert_eq!(saved.revision, 1);
        assert_eq!(work.check(&change).unwrap().unwrap(), saved);
    }
    assert!(work.pending().unwrap().is_empty());
    drop(work);
    assert!(
        Workspace::open(dir.path())
            .unwrap()
            .pending()
            .unwrap()
            .is_empty()
    );
}
