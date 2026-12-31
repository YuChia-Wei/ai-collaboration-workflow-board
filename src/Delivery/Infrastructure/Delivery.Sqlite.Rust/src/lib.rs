use board_operations::{Operation, Receipt};
use delivery::{Change, Delivery, Items};
use rusqlite::Transaction;
use sqlite_support::{
    Error,
    snapshots::{Result, Statements},
};

pub fn migrate(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    tx.execute_batch("CREATE TABLE deliveries(product_id TEXT PRIMARY KEY REFERENCES products(id),body TEXT NOT NULL);
    CREATE TABLE delivery_operations(product_id TEXT NOT NULL REFERENCES products(id),operation_id TEXT NOT NULL,
        payload TEXT NOT NULL,receipt TEXT NOT NULL,PRIMARY KEY(product_id,operation_id));")
}

pub const DELIVERIES: Statements = Statements {
    read: "SELECT d.body FROM products p LEFT JOIN deliveries d ON d.product_id=p.id WHERE p.id=?",
    write: "INSERT INTO deliveries VALUES (?,?) ON CONFLICT(product_id) DO UPDATE SET body=excluded.body",
    lookup: "SELECT payload,receipt FROM delivery_operations WHERE product_id=? AND operation_id=?",
    record: "INSERT INTO delivery_operations VALUES (?,?,?,?)",
};

pub fn execute(
    tx: &Transaction<'_>,
    op: &Operation<Change>,
    read: impl FnOnce() -> Result<Items>,
    now: &str,
) -> Result<Receipt> {
    if op.operation_id.is_nil() || op.expected_revision < 0 {
        return Err(Error::Invalid("invalid_delivery_operation"));
    }
    DELIVERIES.execute(tx, op, |current: Delivery| {
        Ok(delivery::decide(op, current, &read()?, now))
    })
}
