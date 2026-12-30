use product_planning::{Error, Result};
use rusqlite::{Connection, Row};
use serde::de::DeserializeOwned;
use uuid::Uuid;

pub(super) fn storage(error: impl Into<sqlite_support::Error>) -> Error {
    match error.into() {
        sqlite_support::Error::Busy => Error::Busy,
        error if error.is_storage_full() => Error::StorageFull,
        _ => Error::Storage,
    }
}

fn decode<T: DeserializeOwned>(row: &Row<'_>, column: usize) -> Result<T> {
    let text = row
        .get_ref(column)
        .map_err(storage)?
        .as_str()
        .map_err(|_| Error::Storage)?;
    serde_json::from_str(text).map_err(|_| Error::Storage)
}

/// Read both columns from one snapshot. A payload conflict is meaningful
/// only if the stored decision belongs to this key and original request.
pub(super) fn lookup<C: PartialEq + DeserializeOwned, R: DeserializeOwned>(
    db: &Connection,
    sql: &str,
    id: Uuid,
    operation: Uuid,
    input: Option<&C>,
    valid: impl FnOnce(&R, &C) -> bool,
) -> Result<Option<R>> {
    let mut query = db.prepare(sql).map_err(storage)?;
    let mut rows = query
        .query([id.to_string(), operation.to_string()])
        .map_err(storage)?;
    let Some(row) = rows.next().map_err(storage)? else {
        return Ok(None);
    };
    let original: C = decode(row, 0)?;
    let receipt: R = decode(row, 1)?;
    if !valid(&receipt, &original) {
        return Err(Error::Storage);
    }
    if input.is_some_and(|op| op != &original) {
        return Err(Error::PayloadConflict);
    }
    Ok(Some(receipt))
}
