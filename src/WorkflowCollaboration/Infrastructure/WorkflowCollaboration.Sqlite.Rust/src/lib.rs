mod query;
use board_wire::{Fault, digest};
use collaboration::{Command, summary};
pub use query::read;
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde_json::{Value, json};
use sqlite_support::{
    Error,
    snapshots::{Result, decode, encode},
};
use uuid::Uuid;

pub fn migrate(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    tx.execute_batch("CREATE TABLE collaboration_workflows(product_id TEXT NOT NULL REFERENCES products(id),
        workflow_id TEXT NOT NULL,state TEXT NOT NULL,PRIMARY KEY(product_id,workflow_id));
    CREATE TABLE collaboration_operations(product_id TEXT NOT NULL,operation_id TEXT NOT NULL,
        receipt TEXT NOT NULL,PRIMARY KEY(product_id,operation_id));
    CREATE TABLE collaboration_events(product_id TEXT NOT NULL,workflow_id TEXT NOT NULL,revision INTEGER NOT NULL,
        event TEXT NOT NULL,PRIMARY KEY(product_id,workflow_id,revision));
    CREATE TABLE collaboration_documents(product_id TEXT NOT NULL,workflow_id TEXT NOT NULL,document_id TEXT NOT NULL,
        revision INTEGER NOT NULL,record TEXT NOT NULL,PRIMARY KEY(product_id,workflow_id,document_id,revision));
    CREATE TABLE collaboration_cursors(cursor TEXT PRIMARY KEY,product_id TEXT NOT NULL,descriptor TEXT NOT NULL,UNIQUE(product_id,descriptor));")
}

pub trait Products {
    fn selections(&self, id: Uuid, selections: &[Value]) -> Result<Vec<Value>>;
    fn register(&self, cmd: &Command<'_>) -> Result<(i32, Option<&'static str>)>;
}

fn ensure(db: &Connection, id: Uuid) -> Result<()> {
    if !db
        .prepare("SELECT 1 FROM products WHERE id=?")?
        .exists([id.to_string()])?
    {
        return Err(Fault::missing("project_not_found").into());
    }
    Ok(())
}
fn checked(raw: &str, id: Uuid, workflow: &str) -> Result<Value> {
    let state: Value = decode(raw)?;
    if !collaboration::matches_reference(&state["workflow_ref"], id, workflow) {
        return Err(Error::Incomplete);
    }
    Ok(state)
}
fn current(db: &Connection, id: Uuid, workflow: &str) -> Result<Option<Value>> {
    db.query_row(
        "SELECT state FROM collaboration_workflows WHERE product_id=? AND workflow_id=?",
        params![id.to_string(), workflow],
        |r| r.get::<_, String>(0),
    )
    .optional()?
    .as_deref()
    .map(|row| checked(row, id, workflow))
    .transpose()
}
fn visit_states(
    db: &Connection,
    id: Uuid,
    mut visit: impl FnMut(&str, &str) -> Result<()>,
) -> Result<()> {
    ensure(db, id)?;
    let mut stmt = db.prepare(
        "SELECT workflow_id,state FROM collaboration_workflows WHERE product_id=? ORDER BY workflow_id",
    )?;
    let mut rows = stmt.query([id.to_string()])?;
    while let Some(row) = rows.next()? {
        // The activity projection skips many fields. Validate their UTF-8 too.
        let field = |i| row.get_ref(i)?.as_str().map_err(|_| Error::Incomplete);
        visit(field(0)?, field(1)?)?;
    }
    Ok(())
}

pub fn overview(db: &Connection, id: Uuid) -> Result<Vec<Value>> {
    let mut workflows = Vec::new();
    visit_states(db, id, |workflow, raw| {
        workflows.push(summary(checked(raw, id, workflow)?));
        Ok(())
    })?;
    Ok(workflows)
}

pub fn supporting_work(db: &Connection, id: Uuid) -> Result<collaboration::CardWork> {
    let mut index = collaboration::CardWork::new();
    visit_states(db, id, |workflow, raw| {
        let current: collaboration::CurrentLinks = decode(raw)?;
        current
            .project(id, workflow, &mut index)
            .ok_or(Error::Incomplete)
    })?;
    Ok(index)
}

pub fn activity(db: &Connection, id: Uuid) -> Result<(usize, Vec<collaboration::ActiveWorkflow>)> {
    let mut count = 0;
    let mut active = Vec::new();
    visit_states(db, id, |key, raw| {
        let workflow: collaboration::Activity = decode(raw)?;
        if !collaboration::matches_reference(workflow.reference(), id, key) {
            return Err(Error::Incomplete);
        }
        count += 1;
        active.extend(workflow.active());
        Ok(())
    })?;
    Ok((count, active))
}

pub fn index_event_operations(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    tx.execute_batch(
        "CREATE UNIQUE INDEX collaboration_event_by_operation
        ON collaboration_events(product_id, json_extract(event,'$.operation_id'));",
    )
}

/// Look up both sides, including an event whose receipt went missing. Keep
/// this independent of the present revision and of the caller's workflow.
pub fn receipt(db: &Connection, id: Uuid, op: &str) -> Result<Option<Value>> {
    let (raw, workflow, revision, body) = db.query_row(
        "SELECT o.receipt,e.workflow_id,e.revision,e.event
         FROM (SELECT ?1 AS product, ?2 AS operation) AS key
         LEFT JOIN collaboration_operations AS o
           ON o.product_id=key.product AND o.operation_id=key.operation
         LEFT JOIN collaboration_events AS e
           ON e.product_id=key.product AND json_extract(e.event,'$.operation_id')=key.operation",
        params![id.to_string(), op],
        |r| {
            Ok((
                r.get::<_, Option<String>>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, Option<i64>>(2)?,
                r.get::<_, Option<String>>(3)?,
            ))
        },
    )?;
    let Some(raw) = raw else {
        if body.is_some() {
            return Err(Error::Incomplete);
        }
        return Ok(None);
    };
    let saved: Value = decode(&raw)?;
    let event: Option<Value> = body.as_deref().map(decode).transpose()?;
    if event.as_ref().is_some_and(|e| {
        e["workflow_ref"]["workflow_id"].as_str() != workflow.as_deref()
            || e["revision"].as_i64() != revision
    }) || !collaboration::consistent_decision(id, op, &saved, event.as_ref())
    {
        return Err(Error::Incomplete);
    }
    Ok(Some(saved))
}
fn one(count: usize) -> Result<()> {
    if count != 1 {
        return Err(Error::Incomplete);
    }
    Ok(())
}

pub fn execute(
    tx: &Transaction<'_>,
    cmd: &Command<'_>,
    products: &impl Products,
    at: &str,
) -> Result<Value> {
    let id = cmd.id;
    if let Some(previous) = receipt(tx, id, cmd.operation())? {
        if previous["request_digest"] != cmd.digest {
            return Err(Fault::conflict("operation_payload_conflict").into());
        }
        return Ok(previous);
    }
    let receipt = if cmd.project {
        let (revision, error) = products.register(cmd)?;
        json!({"accepted":error.is_none(),"project_ref":cmd.request["project_ref"],"operation_id":cmd.operation(),
            "request_digest":cmd.digest,"expected_revision":cmd.request["expected_revision"],"revision":revision,"error":error})
    } else {
        ensure(tx, id)?;
        let current = current(tx, id, cmd.workflow())?;
        let available = if cmd.planning && cmd.name() != "workflow.unlink" {
            products.selections(
                id,
                cmd.request["payload"]["pbis"]
                    .as_array()
                    .ok_or(Error::Incomplete)?,
            )?
        } else {
            vec![]
        };
        let result = cmd.decide(current, &available, at)?;
        if let Some((change, event)) = result.accepted {
            for doc in change.documents {
                let key = &doc["ref"];
                one(tx.execute(
                    "INSERT INTO collaboration_documents VALUES(?,?,?,?,?)",
                    params![
                        id.to_string(),
                        cmd.workflow(),
                        key["document_id"].as_str(),
                        key["revision"].as_i64(),
                        encode(&doc)?
                    ],
                )?)?;
            }
            one(tx.execute(
                "INSERT INTO collaboration_workflows VALUES(?,?,?)
                ON CONFLICT(product_id,workflow_id) DO UPDATE SET state=excluded.state",
                params![id.to_string(), cmd.workflow(), encode(&change.state)?],
            )?)?;
            one(tx.execute(
                "INSERT INTO collaboration_events VALUES(?,?,?,?)",
                params![
                    id.to_string(),
                    cmd.workflow(),
                    event["revision"].as_i64(),
                    encode(&event)?
                ],
            )?)?;
        }
        result.receipt
    };
    one(tx.execute(
        "INSERT INTO collaboration_operations VALUES(?,?,?)",
        params![id.to_string(), cmd.operation(), encode(&receipt)?],
    )?)?;
    Ok(receipt)
}

pub fn lookup(
    db: &Connection,
    id: Uuid,
    reference: &Value,
    op: &str,
    project: bool,
) -> Result<Value> {
    if !project {
        ensure(db, id)?
    }
    let field = if project {
        "project_ref"
    } else {
        "workflow_ref"
    };
    let Some(r) = receipt(db, id, op)? else {
        return Ok(json!({"outcome":"unknown",field:reference,"operation_id":op}));
    };
    if r[field] != *reference {
        return Err(Fault::forbidden("operation_target_mismatch").into());
    }
    Ok(json!({"outcome":if r["accepted"]==true{"accepted"}else{"rejected"},"receipt":r}))
}

pub fn document(db: &Connection, id: Uuid, workflow: &str, wanted: &Value) -> Result<Value> {
    ensure(db, id)?;
    let raw=db.query_row("SELECT record FROM collaboration_documents WHERE product_id=? AND workflow_id=? AND document_id=? AND revision=?",
        params![id.to_string(),workflow,wanted["document_id"].as_str(),wanted["revision"].as_i64()],|r|r.get::<_,String>(0))
        .optional()?.ok_or(Fault::missing("revision_not_found"))?;
    let doc: Value = decode(&raw)?;
    if doc["ref"] != *wanted {
        return Err(Fault::conflict("document_hash_mismatch").into());
    }
    if wanted["content_hash"] != digest(doc["content"].as_str().ok_or(Error::Incomplete)?) {
        return Err(Fault::new("document_integrity_error", "unavailable").into());
    }
    Ok(doc)
}

/// An overview pins a revision. A direct single-workflow read can request the latest.
pub fn review(
    tx: &Transaction<'_>,
    id: Uuid,
    workflow: &str,
    revision: Option<i64>,
    access: &collaboration::Access,
) -> Result<Value> {
    access.require("read")?;
    let state = current(tx, id, workflow)?.ok_or(Fault::missing("workflow_not_found"))?;
    if revision.is_some_and(|expected| state["revision"] != expected) {
        return Err(Fault::conflict("revision_conflict").into());
    }
    let mut result = collaboration::review(&state, access)?;
    if !state["plan"].is_null() {
        let plan = document(tx, id, workflow, &state["plan"])?;
        result["plan_content"] = plan["content"].clone();
    }
    Ok(result)
}
