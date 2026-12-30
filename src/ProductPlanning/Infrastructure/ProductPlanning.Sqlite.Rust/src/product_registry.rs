use crate::decision::storage;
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
    crate::decision::lookup(
        db,
        "SELECT request,receipt FROM registry_operations WHERE product_id=? AND operation_id=?",
        id,
        op,
        change,
        |receipt: &Receipt, original| {
            (receipt.product_id, receipt.operation_id) == (id, op) && receipt.matches(original)
        },
    )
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

    fn directory(&self) -> Result<Vec<Product>> {
        self.0
            .transact(TransactionBehavior::Deferred, storage, |tx| {
                tx.prepare("SELECT id,name,revision FROM products ORDER BY id")
                    .map_err(storage)?
                    .query_map([], read_product)
                    .map_err(storage)?
                    .collect::<rusqlite::Result<Vec<_>>>()
                    .map_err(storage)
            })
    }

    fn list(&self, limit: u32, cursor: Option<Uuid>) -> Result<Page> {
        // Persist a boundary only once. Repeated reads need no write lock.
        // Never upgrade a deferred transaction while another reader is active.
        let (items, boundary) = self
            .0
            .transact(TransactionBehavior::Deferred, storage, |tx| {
                let mut items = read_page(tx, limit, cursor)?;
                let mut boundary = None;
                if items.len() > limit as usize {
                    items.pop();
                    let last = items.last().ok_or(Error::Storage)?.id.to_string();
                    let token = page_token(tx, limit, &last)?;
                    boundary = Some((last, token));
                }
                Ok((items, boundary))
            })?;
        let next_cursor = match boundary {
            None => None,
            Some((_, Some(token))) => Some(token),
            Some((last, None)) => Some(self.0.transact(
                TransactionBehavior::Immediate,
                storage,
                |tx| create_page_token(tx, limit, &last),
            )?),
        };
        Ok(Page { items, next_cursor })
    }
}

fn create_page_token(tx: &Transaction<'_>, limit: u32, after: &str) -> Result<Uuid> {
    // Another first reader may have committed this immutable key.
    let token = Uuid::new_v4();
    let saved = tx
        .execute(
            "INSERT INTO registry_pages(cursor,page_size,after_id) VALUES(?,?,?) \
         ON CONFLICT(page_size,after_id) DO NOTHING",
            params![token.to_string(), limit, after],
        )
        .map_err(storage)?;
    if saved == 1 {
        Ok(token)
    } else {
        page_token(tx, limit, after)?.ok_or(Error::Storage)
    }
}

fn page_token(db: &Connection, limit: u32, after: &str) -> Result<Option<Uuid>> {
    let token: Option<String> = db
        .query_row(
            "SELECT cursor FROM registry_pages WHERE page_size=? AND after_id=?",
            params![limit, after],
            |row| row.get(0),
        )
        .optional()
        .map_err(storage)?;
    token
        .map(|s| s.parse().map_err(|_| Error::Storage))
        .transpose()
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
