use product_planning::product_registry::{Change, Error, Page, Product, Receipt, Result, Store};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use sqlite_support::Database;
use uuid::Uuid;

pub fn migrate(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    tx.execute_batch("
        CREATE TABLE products(id TEXT PRIMARY KEY NOT NULL,name TEXT NOT NULL,revision INTEGER NOT NULL CHECK(revision>0));
        CREATE TABLE registry_operations(product_id TEXT NOT NULL,operation_id TEXT NOT NULL,
            request TEXT NOT NULL,receipt TEXT NOT NULL,PRIMARY KEY(product_id,operation_id));
        CREATE TABLE registry_pages(cursor TEXT PRIMARY KEY NOT NULL,page_size INTEGER NOT NULL,
            after_id TEXT NOT NULL,UNIQUE(page_size,after_id));")
}

pub struct SqliteRegistry<'a>(pub &'a Database);

pub(crate) fn storage(error: impl Into<sqlite_support::Error>) -> Error {
    match error.into() {
        sqlite_support::Error::Busy => Error::Busy,
        error if error.is_storage_full() => Error::StorageFull,
        _ => Error::Storage,
    }
}

pub(crate) fn read_product(row: &rusqlite::Row<'_>) -> rusqlite::Result<Product> {
    let id = row
        .get_ref(0)?
        .as_str()
        .map_err(|_| rusqlite::Error::InvalidQuery)?
        .parse()
        .map_err(|_| rusqlite::Error::InvalidQuery)?;
    Ok(Product {
        id,
        name: row.get(1)?,
        revision: row.get(2)?,
    })
}

pub fn find(db: &Connection, id: Uuid) -> Result<Option<Product>> {
    db.query_row(
        "SELECT id,name,revision FROM products WHERE id=?",
        [id.to_string()],
        read_product,
    )
    .optional()
    .map_err(storage)
}

fn previous(
    db: &Connection,
    id: Uuid,
    op: Uuid,
    change: Option<&Change>,
) -> Result<Option<Receipt>> {
    let record: Option<(String, String)> = db
        .query_row(
            "SELECT request,receipt FROM registry_operations WHERE product_id=? AND operation_id=?",
            [id.to_string(), op.to_string()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(storage)?;
    let Some((request, receipt)) = record else {
        return Ok(None);
    };
    if let Some(change) = change
        && *change != serde_json::from_str::<Change>(&request).map_err(|_| Error::Storage)?
    {
        return Err(Error::PayloadConflict);
    }
    let receipt: Receipt = serde_json::from_str(&receipt).map_err(|_| Error::Storage)?;
    if receipt.product_id != id || receipt.operation_id != op {
        return Err(Error::Storage);
    }
    Ok(Some(receipt))
}

pub fn matching_receipt(db: &Connection, change: &Change) -> Result<Option<Receipt>> {
    previous(
        db,
        change.product_id,
        change.request.operation_id,
        Some(change),
    )
}

impl Store for SqliteRegistry<'_> {
    fn get(&self, id: Uuid) -> Result<Option<Product>> {
        self.0
            .transact(TransactionBehavior::Deferred, storage, |tx| find(tx, id))
    }
    fn receipt(&self, id: Uuid, op: Uuid) -> Result<Option<Receipt>> {
        self.0
            .transact(TransactionBehavior::Deferred, storage, |tx| {
                previous(tx, id, op, None)
            })
    }
    fn matching_receipt(&self, change: &Change) -> Result<Option<Receipt>> {
        self.0
            .transact(TransactionBehavior::Deferred, storage, |tx| {
                matching_receipt(tx, change)
            })
    }
    fn transact(
        &self,
        change: &Change,
        decide: impl FnOnce(Option<&Product>) -> Receipt,
    ) -> Result<Receipt> {
        self.0
            .transact(TransactionBehavior::Immediate, storage, |tx| {
                let id = change.product_id;
                let op = change.request.operation_id;
                if let Some(prior) = matching_receipt(tx, change)? {
                    return Ok(prior);
                }
                let current = find(tx, id)?;
                let receipt = decide(current.as_ref());
                if let Some(product) = &receipt.product {
                    save(tx, product)?;
                }
                let request = serde_json::to_string(change).map_err(|_| Error::Storage)?;
                let answer = serde_json::to_string(&receipt).map_err(|_| Error::Storage)?;
                let count = tx
                    .execute(
                        "INSERT INTO registry_operations(product_id,operation_id,request,receipt)
                     VALUES(?,?,?,?)",
                        [id.to_string(), op.to_string(), request, answer],
                    )
                    .map_err(storage)?;
                if count != 1 {
                    return Err(Error::Storage);
                }
                Ok(receipt)
            })
    }

    fn list(&self, limit: u32, cursor: Option<Uuid>) -> Result<Page> {
        // Only persist an opaque cursor when another page exists. Never upgrade
        // a concurrent reader to a writer; the last ID of the page is immutable.
        let mut items = self
            .0
            .transact(TransactionBehavior::Deferred, storage, |tx| {
                read_page(tx, limit, cursor)
            })?;
        let next_cursor = if items.len() > limit as usize {
            items.pop();
            let last = items.last().ok_or(Error::Storage)?.id.to_string();
            Some(
                self.0
                    .transact(TransactionBehavior::Immediate, storage, |tx| {
                        let token: String = tx.query_row(
                    "INSERT INTO registry_pages(cursor,page_size,after_id) VALUES(?,?,?)
                     ON CONFLICT(page_size,after_id) DO UPDATE SET after_id=excluded.after_id
                     RETURNING cursor",
                     params![Uuid::new_v4().to_string(), limit, last], |r| r.get(0)
                ).map_err(storage)?;
                        token.parse().map_err(|_| Error::Storage)
                    })?,
            )
        } else {
            None
        };
        Ok(Page { items, next_cursor })
    }
}
fn read_page(db: &Connection, limit: u32, cursor: Option<Uuid>) -> Result<Vec<Product>> {
    let after: String = match cursor {
        None => String::new(),
        Some(token) => db
            .query_row(
                "SELECT after_id FROM registry_pages WHERE cursor=? AND page_size=?",
                params![token.to_string(), limit],
                |row| row.get(0),
            )
            .optional()
            .map_err(storage)?
            .ok_or(Error::Invalid("分頁位置無效，請重新開啟產品目錄。"))?,
    };
    db.prepare("SELECT id,name,revision FROM products WHERE id>? ORDER BY id LIMIT ?+1")
        .map_err(storage)?
        .query_map(params![after, limit], read_product)
        .map_err(storage)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(storage)
}

pub fn save(tx: &Transaction<'_>, product: &Product) -> Result<()> {
    let id = product.id;
    let count = tx
        .execute(
            "INSERT INTO products(id,name,revision) VALUES(?,?,?)
                ON CONFLICT(id) DO UPDATE SET name=excluded.name,revision=excluded.revision
                WHERE products.revision=excluded.revision-1",
            params![id.to_string(), product.name, product.revision],
        )
        .map_err(storage)?;
    if count != 1 {
        return Err(Error::Storage);
    }

    Ok(())
}
