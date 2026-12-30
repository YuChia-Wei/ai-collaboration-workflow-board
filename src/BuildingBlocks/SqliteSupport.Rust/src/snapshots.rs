//! Common SQL mechanics only. Each adapter owns its schema and supplies the SQL.
use super::{Error, Transaction};
use board_operations::{Operation, Receipt};
use rusqlite::{Connection, types::ValueRef};
use serde::{Serialize, de::DeserializeOwned};
use uuid::Uuid;

pub type Result<T> = std::result::Result<T, Error>;
pub fn encode<T: Serialize>(value: &T) -> Result<String> {
    Ok(serde_json::to_string(value)?)
}
pub fn decode<T: DeserializeOwned>(text: &str) -> Result<T> {
    Ok(serde_json::from_str(text)?)
}

/// Read a column while its SQLite row is live. A left join on a product
/// without a snapshot yields SQL NULL. JSON null, malformed UTF-8, invalid
/// JSON and non-text SQLite values must still fail.
pub fn snapshot<T: DeserializeOwned + Default>(value: ValueRef<'_>) -> Result<T> {
    match value {
        ValueRef::Null => Ok(T::default()),
        _ => decode(value.as_str().map_err(|_| Error::Incomplete)?),
    }
}

pub struct Statements {
    pub read: &'static str,
    pub write: &'static str,
    pub lookup: &'static str,
    pub record: &'static str,
}
impl Statements {
    pub fn load<S: DeserializeOwned + Default>(&self, db: &Connection, id: Uuid) -> Result<S> {
        let mut statement = db.prepare(self.read)?;
        let mut rows = statement.query([id.to_string()])?;
        let row = rows.next()?.ok_or(Error::Missing("product_not_found"))?;
        snapshot(row.get_ref(0)?)
    }

    pub fn lookup(
        &self,
        db: &Connection,
        id: Uuid,
        operation: Uuid,
        payload: Option<&str>,
    ) -> Result<Option<Receipt>> {
        let mut statement = db.prepare(self.lookup)?;
        let mut rows = statement.query([id.to_string(), operation.to_string()])?;
        let Some(row) = rows.next()? else {
            return Ok(None);
        };
        // Skip the potentially large catalog while checking its operation
        // envelope. For replay the entire serialized payload must also match.
        let original = row.get_ref(0)?.as_str().map_err(|_| Error::Incomplete)?;
        let op: Operation<serde::de::IgnoredAny> = decode(original)?;
        let receipt: Receipt = decode(row.get_ref(1)?.as_str().map_err(|_| Error::Incomplete)?)?;
        if (receipt.product_id, receipt.operation_id) != (id, operation) || !receipt.matches(&op) {
            return Err(Error::Incomplete);
        }
        if payload.is_some_and(|p| p != original) {
            return Err(Error::Conflict("operation_payload_conflict"));
        }
        Ok(Some(receipt))
    }

    pub fn execute<C: Serialize, S: Serialize + DeserializeOwned + Default>(
        &self,
        tx: &Transaction<'_>,
        op: &Operation<C>,
        decide: impl FnOnce(S) -> Result<(Receipt, Option<S>)>,
    ) -> Result<Receipt> {
        let id = op.product_id;
        let payload = encode(op)?;
        if let Some(r) = self.lookup(tx, id, op.operation_id, Some(&payload))? {
            return Ok(r);
        }
        let (receipt, next) = decide(self.load(tx, id)?)?;
        if let Some(snapshot) = next
            && tx.execute(self.write, [id.to_string(), encode(&snapshot)?])? != 1
        {
            return Err(Error::Incomplete);
        }
        if tx.execute(
            self.record,
            [
                id.to_string(),
                op.operation_id.to_string(),
                payload,
                encode(&receipt)?,
            ],
        )? != 1
        {
            return Err(Error::Incomplete);
        }
        Ok(receipt)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_missing_join_uses_the_default_snapshot() {
        assert_eq!(
            snapshot::<Vec<i64>>(ValueRef::Null).unwrap(),
            Vec::<i64>::new()
        );
        assert_eq!(snapshot::<Vec<i64>>(ValueRef::Text(b"[34]")).unwrap(), [34]);
        for value in [
            ValueRef::Text(b"null"),
            ValueRef::Text(b"["),
            ValueRef::Text(&[0xff]),
            ValueRef::Blob(b"[34]"),
            ValueRef::Integer(12),
        ] {
            assert!(snapshot::<Vec<i64>>(value).is_err());
        }
    }
}
