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

#[test]
fn a_live_workspace_does_not_follow_a_replacement_of_the_same_schema() {
    let dir = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let owner = Session::open(dir.path()).unwrap();
    let other_owner = Session::open(other.path()).unwrap().principal().to_owned();
    let db = dir.path().join("desktop-rust.sqlite");
    let old = dir.path().join("original.sqlite");
    let snapshot = fs::read(other.path().join("desktop-rust.sqlite")).unwrap();
    assert_ne!(owner.principal(), other_owner);

    fs::rename(&db, &old).unwrap();
    fs::write(&db, &snapshot).unwrap();
    let write = owner.remember("reg", "test", "original owner");
    let read = owner.pending_counts();
    assert!(matches!(write, Err(OpenError::Unsupported)), "{write:?}");
    assert!(matches!(read, Err(OpenError::Unsupported)), "{read:?}");
    assert_eq!(fs::read(&db).unwrap(), snapshot);

    fs::remove_file(&db).unwrap();
    fs::rename(&old, &db).unwrap();
    assert!(owner.pending_counts().unwrap().is_empty());
}

#[test]
fn replacing_a_live_lease_does_not_give_two_sessions_write_access() {
    let dir = tempfile::tempdir().unwrap();
    let owner = Session::open(dir.path()).unwrap();
    let lock = dir.path().join("workflow-rust.lock");
    fs::rename(&lock, dir.path().join("stale.lock")).unwrap();
    fs::write(&lock, [0]).unwrap();
    let next = Session::open(dir.path()).unwrap();
    next.remember("reg", "next", "new owner").unwrap();

    let stale = owner.remember("reg", "old", "old owner");
    assert!(matches!(stale, Err(OpenError::Unsupported)), "{stale:?}");
    assert!(matches!(
        owner.pending_counts(),
        Err(OpenError::Unsupported)
    ));
    assert_eq!(next.pending_counts().unwrap(), vec![("reg".to_owned(), 1)]);
}

#[test]
fn hard_links_to_the_lock_and_database_are_rejected_even_while_open() {
    for file in ["workflow-rust.lock", "desktop-rust.sqlite"] {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let owner = Session::open(dir.path()).unwrap();
        let alias = outside.path().join(file);
        fs::hard_link(dir.path().join(file), &alias).unwrap();
        let write = owner.remember("reg", "id", "payload");
        drop(owner);

        assert!(
            matches!(write, Err(OpenError::Unsupported)),
            "{file}: {write:?}"
        );
        assert!(matches!(
            Session::open(dir.path()),
            Err(OpenError::Unsupported)
        ));
        fs::remove_file(alias).unwrap();
        let reopened = Session::open(dir.path()).unwrap();
        assert!(reopened.pending_counts().unwrap().is_empty());
    }
}

#[cfg(unix)]
#[test]
fn only_an_owned_desktop_store_and_lock_lose_group_and_other_access() {
    use board_composition::Board;
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("desktop-rust.sqlite");
    let lock = dir.path().join("workflow-rust.lock");
    let permissions =
        || [&db, &lock].map(|path| path.metadata().unwrap().permissions().mode() & 0o777);
    let session = Session::open(dir.path()).unwrap();
    let principal = session.principal().to_owned();
    assert!(session.remember("test", "id", "pending").unwrap());
    drop(session);
    // Old installations and restored backups may carry their original umask.
    fs::set_permissions(&db, fs::Permissions::from_mode(0o644)).unwrap();
    fs::set_permissions(&lock, fs::Permissions::from_mode(0o664)).unwrap();
    let session = Session::open(dir.path()).unwrap();
    assert_eq!(permissions(), [0o600, 0o600]);
    assert_eq!(session.principal(), principal);
    assert_eq!(
        session.pending_in("test").unwrap(),
        [("test".into(), "id".into(), "pending".into())]
    );
    assert!(matches!(Session::open(dir.path()), Err(OpenError::Busy)));
    drop(session);

    fs::rename(&db, dir.path().join("backup")).unwrap();
    drop(Board::web(&db).unwrap());
    fs::set_permissions(&db, fs::Permissions::from_mode(0o644)).unwrap();
    fs::set_permissions(&lock, fs::Permissions::from_mode(0o644)).unwrap();
    let bytes = fs::read(&db).unwrap();
    assert!(matches!(
        Session::open(dir.path()),
        Err(OpenError::Unsupported)
    ));
    assert_eq!(permissions(), [0o644, 0o644]);
    assert_eq!(bytes, fs::read(&db).unwrap());
    drop(Board::web(&db).unwrap());
    assert_eq!(permissions(), [0o644, 0o644]);
}
