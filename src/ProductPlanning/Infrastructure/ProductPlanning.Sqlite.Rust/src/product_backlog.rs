use crate::product_registry::{find, storage};
use product_planning::{
    Error, Result,
    product_backlog::{Operation, Plan, Receipt, Store},
};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior};
use sqlite_support::Database;
use uuid::Uuid;

pub fn migrate(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    tx.execute_batch("
    CREATE TABLE product_backlogs(product_id TEXT PRIMARY KEY REFERENCES products(id),body TEXT NOT NULL);
    CREATE TABLE sprint_calendars(product_id TEXT PRIMARY KEY REFERENCES products(id),body TEXT NOT NULL);
    CREATE TABLE planning_operations(product_id TEXT NOT NULL,operation_id TEXT NOT NULL,
        payload TEXT NOT NULL,receipt TEXT NOT NULL,PRIMARY KEY(product_id,operation_id));")
}

pub struct SqlitePlanning<'a>(pub &'a Database);

fn decode<T: serde::de::DeserializeOwned>(text: &str) -> Result<T> {
    serde_json::from_str(text).map_err(|_| Error::Storage)
}
fn encode<T: serde::Serialize>(value: &T) -> Result<String> {
    serde_json::to_string(value).map_err(|_| Error::Storage)
}

pub fn read(db: &Connection, id: Uuid) -> Result<Plan> {
    find(db, id)?.ok_or(Error::NotFound)?;
    let get = |query: &str| {
        db.query_row(query, [id.to_string()], |r| r.get::<_, String>(0))
            .optional()
            .map_err(storage)
    };
    Ok(Plan {
        backlog: get("SELECT body FROM product_backlogs WHERE product_id=?")?
            .as_deref()
            .map(decode)
            .transpose()?
            .unwrap_or_default(),
        calendar: get("SELECT body FROM sprint_calendars WHERE product_id=?")?
            .as_deref()
            .map(decode)
            .transpose()?
            .unwrap_or_default(),
    })
}

fn previous(
    db: &Connection,
    id: Uuid,
    op: Uuid,
    input: Option<&Operation>,
) -> Result<Option<Receipt>> {
    let saved: Option<(String, String)> = db
        .query_row(
            "SELECT payload,receipt FROM planning_operations WHERE product_id=? AND operation_id=?",
            [id.to_string(), op.to_string()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(storage)?;
    let Some((payload, receipt)) = saved else {
        return Ok(None);
    };
    if let Some(input) = input
        && decode::<Operation>(&payload)? != *input
    {
        return Err(Error::PayloadConflict);
    }
    let receipt: Receipt = decode(&receipt)?;
    if (receipt.product_id, receipt.operation_id) != (id, op) {
        return Err(Error::Storage);
    }
    Ok(Some(receipt))
}

impl Store for SqlitePlanning<'_> {
    fn get(&self, id: Uuid) -> Result<Plan> {
        self.0
            .transact(TransactionBehavior::Deferred, storage, |tx| read(tx, id))
    }
    fn receipt(&self, id: Uuid, op: Uuid) -> Result<Option<Receipt>> {
        self.0
            .transact(TransactionBehavior::Deferred, storage, |tx| {
                previous(tx, id, op, None)
            })
    }
    fn matching_receipt(&self, op: &Operation) -> Result<Option<Receipt>> {
        self.0
            .transact(TransactionBehavior::Deferred, storage, |tx| {
                previous(tx, op.product_id, op.operation_id, Some(op))
            })
    }
    fn execute(
        &self,
        op: &Operation,
        decide: impl FnOnce(Plan) -> (Receipt, Option<Plan>),
    ) -> Result<Receipt> {
        self.0
            .transact(TransactionBehavior::Immediate, storage, |tx| {
                let id = op.product_id;
                if let Some(r) = previous(tx, id, op.operation_id, Some(op))? {
                    return Ok(r);
                }
                let (receipt, result) = decide(read(tx, id)?);
                if let Some(result) = result {
                    let (query, body) = if op.request.change.is_calendar() {
                        (
                            "INSERT INTO sprint_calendars VALUES (?,?)
                     ON CONFLICT(product_id) DO UPDATE SET body=excluded.body",
                            encode(&result.calendar)?,
                        )
                    } else {
                        (
                            "INSERT INTO product_backlogs VALUES (?,?)
                     ON CONFLICT(product_id) DO UPDATE SET body=excluded.body",
                            encode(&result.backlog)?,
                        )
                    };
                    if tx.execute(query, [id.to_string(), body]).map_err(storage)? != 1 {
                        return Err(Error::Storage);
                    }
                }
                if tx
                    .execute(
                        "INSERT INTO planning_operations VALUES(?,?,?,?)",
                        [
                            id.to_string(),
                            op.operation_id.to_string(),
                            encode(op)?,
                            encode(&receipt)?,
                        ],
                    )
                    .map_err(storage)?
                    != 1
                {
                    return Err(Error::Storage);
                }
                Ok(receipt)
            })
    }
}
