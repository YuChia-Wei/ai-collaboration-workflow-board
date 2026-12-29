//! Common SQL mechanics only. Each adapter owns its schema and supplies the SQL.
use super::{Error, Transaction};
use board_operations::{Operation, Receipt};
use rusqlite::{Connection, OptionalExtension};
use serde::{Serialize, de::DeserializeOwned};
use uuid::Uuid;

pub type Result<T> = std::result::Result<T, Error>;
pub fn encode<T: Serialize>(value: &T) -> Result<String> {
    Ok(serde_json::to_string(value)?)
}
pub fn decode<T: DeserializeOwned>(text: &str) -> Result<T> {
    Ok(serde_json::from_str(text)?)
}

pub struct Statements {
    pub read: &'static str,
    pub write: &'static str,
    pub lookup: &'static str,
    pub record: &'static str,
}
impl Statements {
    pub fn load<S: DeserializeOwned + Default>(&self, db: &Connection, id: Uuid) -> Result<S> {
        let body: Option<String> = db
            .query_row(self.read, [id.to_string()], |r| r.get(0))
            .optional()?
            .ok_or(Error::Missing("product_not_found"))?;
        Ok(body.as_deref().map(decode).transpose()?.unwrap_or_default())
    }

    pub fn lookup(
        &self,
        db: &Connection,
        id: Uuid,
        operation: Uuid,
        payload: Option<&str>,
    ) -> Result<Option<Receipt>> {
        let row: Option<(String, String)> = db
            .query_row(self.lookup, [id.to_string(), operation.to_string()], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?;
        let Some((original, receipt)) = row else {
            return Ok(None);
        };
        if payload.is_some_and(|p| p != original) {
            return Err(Error::Conflict("operation_payload_conflict"));
        }
        let receipt: Receipt = decode(&receipt)?;
        if (receipt.product_id, receipt.operation_id) != (id, operation) {
            return Err(Error::Incomplete);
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
