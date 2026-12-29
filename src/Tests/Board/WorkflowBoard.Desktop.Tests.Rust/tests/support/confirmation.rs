//! Inject the fault between the pending delete and the transaction commit.
//! Verification in a separate transaction would lose the pending request.
use board_desktop::workspace::{Intent, Workspace};
use rusqlite::Connection;
use serde_json::Value;

#[track_caller]
pub fn require_rollback(
    work: &Workspace,
    db: &Connection,
    intent: &Intent,
    expected: &Value,
    table: &str,
    key: &str,
) {
    let product = intent.target().unwrap().0;
    let before = work.intents(product).unwrap();
    assert!(before.contains(intent));
    db.execute_batch(&format!(
        "CREATE TRIGGER lost_decision AFTER DELETE ON desktop_intents
         BEGIN DELETE FROM {table} WHERE {key}=OLD.operation; END;"
    ))
    .unwrap();
    let result = work.acknowledge(intent, expected);
    db.execute_batch("DROP TRIGGER lost_decision;").unwrap();
    assert!(result.is_err(), "missing {table} decision confirmed");
    assert_eq!(work.intents(product).unwrap(), before);
    assert_eq!(work.lookup(intent).unwrap().as_ref(), Some(expected));
}
