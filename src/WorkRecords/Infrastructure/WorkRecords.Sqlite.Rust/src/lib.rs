mod directory;
mod portable;
/// Readers must distinguish a new request from a saved event whose receipt
/// was lost. Keep this lookup bounded even when commands contain attachments.
pub fn index_event_operations(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    tx.execute_batch(
        "CREATE UNIQUE INDEX record_event_by_operation
         ON record_events(scope, json_extract(body, '$.operation_id'));",
    )
}
pub fn migrate_restores(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    tx.execute_batch("CREATE TABLE desktop_restores(scope TEXT NOT NULL REFERENCES record_stores(scope),operation TEXT NOT NULL,receipt TEXT NOT NULL,PRIMARY KEY(scope,operation));")
}
use rusqlite::Transaction;
pub fn migrate(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    tx.execute_batch("CREATE TABLE record_stores(scope TEXT PRIMARY KEY,product_id TEXT NOT NULL REFERENCES products(id),human INTEGER NOT NULL);
      CREATE TABLE record_workflows(scope TEXT NOT NULL REFERENCES record_stores(scope),id TEXT NOT NULL,body TEXT NOT NULL,PRIMARY KEY(scope,id));
      CREATE TABLE record_operations(scope TEXT NOT NULL REFERENCES record_stores(scope),id TEXT NOT NULL,receipt TEXT NOT NULL,PRIMARY KEY(scope,id));
      CREATE TABLE record_events(scope TEXT NOT NULL REFERENCES record_stores(scope),seq INTEGER NOT NULL,workflow TEXT NOT NULL,body TEXT NOT NULL,PRIMARY KEY(scope,seq));
      CREATE INDEX record_workflow_events ON record_events(scope,workflow,seq);
      CREATE TABLE record_documents(scope TEXT NOT NULL,workflow TEXT NOT NULL,document TEXT NOT NULL,revision INTEGER NOT NULL,content TEXT NOT NULL,
          PRIMARY KEY(scope,workflow,document,revision));
      CREATE TABLE record_blobs(scope TEXT NOT NULL,hash TEXT NOT NULL,content BLOB NOT NULL,PRIMARY KEY(scope,hash));
      CREATE TABLE record_roles(scope TEXT NOT NULL,principal TEXT NOT NULL,role TEXT NOT NULL,PRIMARY KEY(scope,principal,role));")
}

use board_wire::Fault;
use rusqlite::{Connection, OptionalExtension, params};
use sqlite_support::{
    Database, Error,
    snapshots::{Result, encode},
};
use work_records::Record as Value;
use work_records::{Access, Command, context};

pub struct Records<'a> {
    pub database: &'a Database,
    pub access: &'a Access,
    pub desktop: bool,
}

fn decode(text: &str) -> Result<Value> {
    Ok(Value::read_saved(text)?)
}

fn check(tx: &Connection, access: &Access) -> Result<()> {
    if !tx
        .prepare("SELECT 1 FROM products WHERE id=?")?
        .exists([access.product.to_string()])?
    {
        return Err(Fault::missing("product_not_found").into());
    }
    Ok(())
}
fn workflow(tx: &Connection, scope: &str, workflow: &str) -> Result<Option<Value>> {
    tx.query_row(
        "SELECT body FROM record_workflows WHERE scope=? AND id=?",
        [scope, workflow],
        |r| r.get::<_, String>(0),
    )
    .optional()?
    .as_deref()
    .map(decode)
    .transpose()
}
fn receipt(tx: &Connection, access: &Access, scope: &str, op: &str) -> Result<Option<Value>> {
    let raw: Option<String> = tx
        .query_row(
            "SELECT receipt FROM record_operations WHERE scope=? AND id=?",
            [scope, op],
            |r| r.get(0),
        )
        .optional()?;
    let row = tx
        .query_row(
            "SELECT seq, workflow, body FROM record_events
         WHERE scope=? AND json_extract(body, '$.operation_id')=?",
            [scope, op],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            },
        )
        .optional()?;
    match (raw, row) {
        (None, None) => Ok(None),
        (Some(stored), Some((seq, workflow, body))) => {
            let event = decode(&body)?;
            let result = decode(&stored)?;
            if event["seq"] != seq
                || event["workflow_id"] != workflow
                || !access.matches_recorded(op, &event, &result)
            {
                return Err(Error::Incomplete);
            }
            Ok(Some(result))
        }
        _ => Err(Error::Incomplete),
    }
}
fn events(tx: &Connection, scope: &str, after: i64, id: Option<&str>) -> Result<Vec<Value>> {
    let mut stmt=tx.prepare("SELECT body FROM record_events WHERE scope=?1 AND seq>?2 AND (?3 IS NULL OR workflow=?3) ORDER BY seq")?;
    stmt.query_map(params![scope, after, id], |r| r.get::<_, String>(0))?
        .map(|row| decode(&row?))
        .collect()
}
fn list(tx: &Connection, scope: &str) -> Result<Vec<Value>> {
    let mut stmt = tx.prepare("SELECT body FROM record_workflows WHERE scope=? ORDER BY id")?;
    stmt.query_map([scope], |r| r.get::<_, String>(0))?
        .map(|row| decode(&row?))
        .collect()
}
fn single(rows: usize) -> Result<()> {
    if rows != 1 {
        return Err(Error::Incomplete);
    }
    Ok(())
}
fn persist_documents(
    tx: &Transaction<'_>,
    scope: &str,
    id: &str,
    snapshot: &mut Value,
) -> Result<()> {
    for (key, doc) in snapshot["documents"]
        .as_object_mut()
        .ok_or(Error::Incomplete)?
    {
        for v in doc["revisions"].as_array_mut().ok_or(Error::Incomplete)? {
            if let Some(content) = v
                .as_object_mut()
                .ok_or(Error::Incomplete)?
                .shift_remove("content")
            {
                single(tx.execute(
                    "INSERT INTO record_documents VALUES (?,?,?,?,?)",
                    params![scope, id, key, v["revision"].as_i64(), content.as_str()],
                )?)?;
            }
        }
    }
    Ok(())
}
pub fn matching_receipt(tx: &Connection, command: &Command<'_>) -> Result<Option<Value>> {
    let access = command.access;
    access.require("read")?;
    check(tx, access)?;
    receipt(tx, access, &access.scope(), command.operation)?
        .map(|r| command.replay(r))
        .transpose()
        .map_err(Into::into)
}

impl Records<'_> {
    fn read<T>(&self, query: impl FnOnce(&Transaction<'_>, &str) -> Result<T>) -> Result<T> {
        self.access.require("read")?;
        self.database.read(|tx| {
            check(tx, self.access)?;
            query(tx, &self.access.scope())
        })
    }
    pub fn get(&self, id: &str) -> Result<Option<Value>> {
        self.read(|tx, scope| workflow(tx, scope, id))
    }
    pub fn receipt(&self, op: &str) -> Result<Option<Value>> {
        self.read(|tx, scope| receipt(tx, self.access, scope, op))
    }
    pub fn desktop_namespaces(&self) -> Result<Vec<String>> {
        if !self.desktop || !self.access.human {
            return Err(Fault::forbidden("forbidden").into());
        }
        self.read(|tx,_|Ok(tx.prepare("SELECT json_extract(scope,'$[2]') AS name FROM record_stores WHERE human=0 AND product_id=? ORDER BY name")?.query_map([self.access.product.to_string()],|r|r.get(0))?.collect::<rusqlite::Result<_>>()?))
    }
    pub fn list(&self) -> Result<Vec<Value>> {
        self.read(|tx, scope| list(tx, scope))
    }
    pub fn context(&self, id: &str) -> Result<Value> {
        self.read(|tx, scope| {
            let w = workflow(tx, scope, id)?.ok_or(Fault::missing("not_found"))?;
            Ok(context(
                w,
                events(tx, scope, 0, Some(id))?,
                self.access.human,
            ))
        })
    }
    pub fn document_review(&self, id: &str) -> Result<Value> {
        self.access.require("approve")?;
        self.read(|tx, scope| {
            let w = workflow(tx, scope, id)?.ok_or(Fault::missing("workflow_not_found"))?;
            if w["id"] != id {
                return Err(Error::Incomplete);
            }
            Ok(work_records::document_review(
                self.access,
                w,
                &events(tx, scope, 0, Some(id))?,
            )?)
        })
    }
    pub fn events(&self, after: i64) -> Result<Vec<Value>> {
        self.read(|tx, scope| events(tx, scope, after, None))
    }
    pub fn blob(&self, hash: &str) -> Result<Option<Vec<u8>>> {
        self.read(|tx, scope| {
            Ok(tx
                .query_row(
                    "SELECT content FROM record_blobs WHERE scope=? AND hash=?",
                    [scope, hash],
                    |r| r.get(0),
                )
                .optional()?)
        })
    }
    pub fn document(&self, wid: &str, id: &str, revision: i32) -> Result<Value> {
        self.read(|tx,scope|{
            let w=workflow(tx,scope,wid)?.ok_or(Fault::missing("document_not_found"))?;
            let mut selected=w["documents"][id]["revisions"].as_array().ok_or(Fault::missing("document_not_found"))?.get(revision.checked_sub(1).unwrap_or(-1) as usize)
                .cloned().ok_or(Fault::missing("document_not_found"))?;
            if self.access.human{
                let raw=tx.query_row("SELECT content FROM record_documents WHERE scope=? AND workflow=? AND document=? AND revision=?",
                    params![scope,wid,id,revision],|r|r.get::<_,String>(0)).optional()?.ok_or(Fault::new("document_content_missing","internal"))?;
                if selected["hash"]!=work_records::hex(&raw){return Err(Error::Incomplete)}
                selected["content"]=raw.into();
            }else if selected["hash"]!=work_records::hex(selected["content"].as_str().ok_or(Error::Incomplete)?){
                return Err(Error::Incomplete)
            }
            Ok(selected)
        })
    }

    pub fn execute(&self, request: &Value, at: &str) -> Result<Value> {
        let c = Command::prepare(self.access, request)?;
        let access = self.access;
        let scope = access.scope();
        self.database.write(|tx|{
            check(tx,access)?;
            if let Some(saved)=receipt(tx,access,&scope,c.operation)?{return Ok(c.replay(saved)?)}
            if !access.human&&c.kind=="create_workflow"&&tx.prepare("SELECT 1 FROM record_workflows w JOIN record_stores s ON s.scope=w.scope
                WHERE s.product_id=? AND s.human=0 AND w.id=?")?.exists(params![access.product.to_string(),c.workflow])?{
                return Err(Fault::conflict("already_exists").into())
            }
            let prior=workflow(tx,&scope,c.workflow)?;
            let seq=tx.query_row("SELECT COALESCE(MAX(seq),0)+1 FROM record_events WHERE scope=?",[&scope],|r|r.get::<_,i64>(0))?;
            let authored=c.kind=="approve" && tx.prepare("SELECT 1 FROM record_events WHERE scope=? AND workflow=?
            AND json_extract(body,'$.principal')=? AND json_extract(body,'$.command.type')='document'")?
                .exists(params![scope,c.workflow,access.principal])?;
            let mut change=c.apply(prior,at,seq,self.desktop,authored)?;
            tx.execute("INSERT OR IGNORE INTO record_stores VALUES(?,?,?)",params![scope,access.product.to_string(),access.human])?;
            if access.human{persist_documents(tx,&scope,c.workflow,&mut change.snapshot)?}
            single(tx.execute("INSERT INTO record_workflows VALUES(?,?,?) ON CONFLICT(scope,id) DO UPDATE SET body=excluded.body
                WHERE json_extract(body,'$.revision')=json_extract(excluded.body,'$.revision')-1",params![scope,c.workflow,encode(&change.snapshot)?])?)?;
            single(tx.execute("INSERT INTO record_events VALUES(?,?,?,?)",params![scope,seq,c.workflow,encode(&change.event)?])?)?;
            single(tx.execute("INSERT INTO record_operations VALUES(?,?,?)",params![scope,c.operation,encode(&change.receipt)?])?)?;
            for (hash,bytes) in change.blobs{
                tx.execute("INSERT OR IGNORE INTO record_blobs VALUES(?,?,?)",params![scope,hash,bytes])?;
            }
            for role in &access.roles{
                tx.execute("INSERT OR IGNORE INTO record_roles VALUES(?,?,?)",params![scope,access.principal,role])?;
            }
            Ok(change.receipt)
        })
    }
}
