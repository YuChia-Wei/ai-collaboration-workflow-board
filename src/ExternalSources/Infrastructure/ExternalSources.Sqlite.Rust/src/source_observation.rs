use board_operations::{Operation, Receipt};
use external_sources::source_observation::{Catalog, ObservationInput};
use rusqlite::Transaction;
use sqlite_support::{
    Error,
    snapshots::{Result, Statements},
};

pub fn migrate(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    tx.execute_batch("CREATE TABLE observations(product_id TEXT PRIMARY KEY REFERENCES products(id),body TEXT NOT NULL);
        CREATE TABLE observation_operations(product_id TEXT NOT NULL,operation_id TEXT NOT NULL,payload TEXT NOT NULL,receipt TEXT NOT NULL,PRIMARY KEY(product_id,operation_id));")
}
pub const CATALOG: Statements = Statements {
    read: "SELECT o.body FROM products p LEFT JOIN observations o ON o.product_id=p.id WHERE p.id=?",
    write: "INSERT INTO observations VALUES(?,?) ON CONFLICT(product_id) DO UPDATE SET body=excluded.body",
    lookup: "SELECT payload,receipt FROM observation_operations WHERE product_id=? AND operation_id=?",
    record: "INSERT INTO observation_operations VALUES (?,?,?,?)",
};
pub fn replace(tx: &Transaction<'_>, op: &Operation<ObservationInput>) -> Result<Receipt> {
    if op.operation_id.is_nil() || op.expected_revision < 0 {
        return Err(Error::Invalid("invalid_operation"));
    }
    CATALOG.execute(tx, op, |current: Catalog| Ok(current.replace(op)))
}
