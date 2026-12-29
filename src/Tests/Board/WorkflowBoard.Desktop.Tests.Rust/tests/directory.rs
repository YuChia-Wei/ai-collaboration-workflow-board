use board_composition::{
    desktop::Session,
    product_registry::{Action, Change, Request},
};
use board_desktop::workspace::Workspace;
use rusqlite::{Connection, TransactionBehavior};
use uuid::Uuid;

#[test]
fn refreshing_the_whole_directory_is_one_read_even_when_someone_else_has_the_write_lock() {
    let dir = tempfile::tempdir().unwrap();
    let session = Session::open(dir.path()).unwrap();
    let mut expected = Vec::new();
    for n in 0..205 {
        let id = Uuid::new_v4();
        let command = Change {
            product_id: id,
            action: Action::Create,
            request: Request {
                operation_id: Uuid::new_v4(),
                name: format!("分院 {n}"),
                expected_revision: 0,
            },
        };
        let registry = session.board().registry();
        assert!(registry.change(&command).unwrap().accepted);
        expected.push(registry.get(id).unwrap());
    }
    expected.sort_by_key(|p| p.id);
    drop(session);
    let work = Workspace::open(dir.path()).unwrap();
    let mut other = Connection::open(dir.path().join("desktop-rust.sqlite")).unwrap();
    let change = other
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .unwrap();
    assert_eq!(
        change
            .execute("UPDATE products SET name='其他視窗未提交的名稱'", [])
            .unwrap(),
        205
    );
    let actual = work.products().unwrap();
    change.rollback().unwrap();
    assert_eq!(actual, expected);
    assert_eq!(work.products().unwrap(), expected);
    let count = |table: &str| {
        other
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| {
                r.get::<_, u32>(0)
            })
            .unwrap()
    };
    assert_eq!(count("registry_pages"), 0);
    assert_eq!(count("registry_operations"), 205);
    drop(other);
    drop(work);
    let session = Session::open(dir.path()).unwrap();
    let registry = session.board().registry();
    let mut cursor = None;
    for chunk in expected.chunks(100) {
        let page = registry.list(100, cursor).unwrap();
        assert_eq!(page.items, chunk);
        cursor = page.next_cursor;
    }
    assert_eq!(cursor, None);
}
