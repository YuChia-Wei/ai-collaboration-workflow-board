use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use std::collections::BTreeMap;
use work_records::portable::{equivalent, package, preflight};
use work_records::record;

fn payload(tx: &Transaction<'_>, access: &Access) -> Result<Value> {
    let key = access.scope();
    let mut blobs = record!({});
    let mut stmt =
        tx.prepare("SELECT hash,content FROM record_blobs WHERE scope=? ORDER BY hash")?;
    for row in stmt.query_map([&key], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?))
    })? {
        let (hash, content) = row?;
        blobs[&hash] = STANDARD.encode(content).into();
    }
    let mut stmt = tx
        .prepare("SELECT principal,role FROM record_roles WHERE scope=? ORDER BY principal,role")?;
    let mut grants = BTreeMap::<String, Vec<String>>::new();
    for row in stmt.query_map([&key], |r| Ok((r.get(0)?, r.get(1)?)))? {
        let (owner, role) = row?;
        grants.entry(owner).or_default().push(role);
    }
    let roles: Vec<_> = grants
        .into_iter()
        .map(|(principal, roles)| record!({"principal":principal,"roles":roles}))
        .collect();
    let mut stmt =
        tx.prepare("SELECT id,receipt FROM record_operations WHERE scope=? ORDER BY id")?;
    let mut operations = vec![];
    for row in stmt.query_map([&key], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    })? {
        let (id, raw) = row?;
        let receipt: Value = decode(&raw)?;
        operations.push(record!({"id":id,"namespace":&access.namespace,"principal":&receipt["principal"],"payload_hash":&receipt["payload_hash"],"result":raw}));
    }
    Ok(
        record!({"workflows":list(tx,&key)?,"events":events(tx,&key,0,None)?,"operations":operations,"blobs":blobs,"role_mapping":roles}),
    )
}
fn restore_decision(access: &Access, operation: &str, hash: &str, cutoff: &Value) -> Value {
    record!({
        "operation_id": operation,
        "principal": &access.principal,
        "accepted": true,
        "payload_hash": hash,
        "namespace": &access.namespace,
        "product_id": access.product.to_string(),
        "cutoff_seq": cutoff
    })
}

fn restored(
    tx: &Transaction<'_>,
    access: &Access,
    operation: &str,
    hash: &str,
    cutoff: &Value,
) -> Result<Option<Value>> {
    let raw: Option<String> = tx
        .query_row(
            "SELECT receipt FROM desktop_restores WHERE scope=? AND operation=?",
            params![access.scope(), operation],
            |r| r.get(0),
        )
        .optional()?;
    let Some(raw) = raw else { return Ok(None) };
    let saved: Value = decode(&raw)?;
    if saved["principal"] != access.principal
        || saved["operation_id"] != operation
        || saved["payload_hash"] != hash
    {
        return Err(Fault::conflict("idempotency_payload_mismatch").into());
    }
    if saved != restore_decision(access, operation, hash, cutoff) {
        return Err(Error::Incomplete);
    }
    Ok(Some(saved))
}

impl Records<'_> {
    /// Keep package hashing outside the write lock. This method is used only
    /// when verifying a restore that was staged in the desktop journal.
    pub fn restore_receipt_in(
        &self,
        tx: &Transaction<'_>,
        operation: &str,
        hash: &str,
        cutoff: &Value,
    ) -> Result<Option<Value>> {
        self.access.require("read")?;
        self.access.require("write")?;
        if !self.desktop || self.access.human {
            return Err(Fault::forbidden("forbidden").into());
        }
        check(tx, self.access)?;
        restored(tx, self.access, operation, hash, cutoff)
    }
    pub fn empty(&self) -> Result<bool> {
        self.read(|tx, s| {
            Ok(!tx
                .prepare("SELECT 1 FROM record_stores WHERE scope=?")?
                .exists([s])?)
        })
    }
    pub fn export(&self, at: &str) -> Result<Value> {
        if self.access.human {
            return Err(Fault::missing("not_found").into());
        }
        self.access.require("export")?;
        self.database.read(|tx| {
            check(tx, self.access)?;
            Ok(package(
                &self.access.namespace,
                payload(tx, self.access)?,
                at,
            )?)
        })
    }
    pub fn restore(&self, archive: &Value, at: &str) -> Result<Value> {
        self.import(archive, at, None)
    }
    pub fn import(&self, archive: &Value, at: &str, operation: Option<&str>) -> Result<Value> {
        if operation.is_some() && !self.desktop {
            return Err(Fault::forbidden("forbidden").into());
        }
        let access = self.access;
        if access.human {
            return Err(Fault::forbidden("explicit_rebinding_required").into());
        }
        access.require("write")?;
        let verified = preflight(archive)?;
        if archive["manifest"]["namespace"] != access.namespace {
            return Err(Fault::invalid("namespace_mismatch").into());
        }
        let p = &archive["payload"];
        if operation.is_some()
            && p["role_mapping"].as_array().is_some_and(|entries| {
                entries
                    .iter()
                    .any(|row| row["principal"] == access.principal)
            })
        {
            return Err(Fault::invalid("explicit_rebinding_required").into());
        }
        let scope = access.scope();
        let product = access.product.to_string();
        let journal = operation.map(|id| (id, work_records::hash(archive)));
        let cutoff = &archive["manifest"]["cutoff_seq"];
        self.database.write(|tx| {
            check(tx, access)?;
            if let Some((id, hash)) = &journal
                && let Some(saved) = restored(tx, access, id, hash, cutoff)?
            {
                return Ok(saved);
            }
            if tx
                .prepare("SELECT 1 FROM record_stores WHERE scope=?")?
                .exists([&scope])?
            {
                return Err(Fault::conflict("restore_requires_new_store").into());
            }
            single(tx.execute(
                "INSERT INTO record_stores VALUES(?,?,0)",
                [&scope, &product],
            )?)?;
            // The manifest, tables, receipt identities and command history were verified before taking the lock.
            for w in p["workflows"].as_array().ok_or(Error::Incomplete)? {
                let id = w["id"].as_str().ok_or(Error::Incomplete)?;
                if tx
                    .prepare(
                        "SELECT 1 FROM record_workflows w JOIN record_stores s ON s.scope=w.scope
                    WHERE s.product_id=? AND s.human=0 AND w.id=?",
                    )?
                    .exists([&product, id])?
                {
                    return Err(Fault::conflict("workflow_exists").into());
                }
                single(tx.execute(
                    "INSERT INTO record_workflows VALUES(?,?,?)",
                    params![scope, id, encode(w)?],
                )?)?;
            }
            for e in p["events"].as_array().ok_or(Error::Incomplete)? {
                single(tx.execute(
                    "INSERT INTO record_events VALUES(?,?,?,?)",
                    params![
                        scope,
                        e["seq"].as_i64(),
                        e["workflow_id"].as_str(),
                        encode(e)?
                    ],
                )?)?;
            }
            for op in p["operations"].as_array().ok_or(Error::Incomplete)? {
                single(tx.execute(
                    "INSERT INTO record_operations VALUES(?,?,?)",
                    params![scope, op["id"].as_str(), op["result"].as_str()],
                )?)?;
            }
            for grant in p["role_mapping"].as_array().ok_or(Error::Incomplete)? {
                for role in grant["roles"].as_array().ok_or(Error::Incomplete)? {
                    single(tx.execute(
                        "INSERT INTO record_roles VALUES(?,?,?)",
                        params![scope, grant["principal"].as_str(), role.as_str()],
                    )?)?;
                }
            }
            for (hash, raw) in p["blobs"].as_object().ok_or(Error::Incomplete)? {
                let bytes = STANDARD
                    .decode(raw.as_str().ok_or(Error::Incomplete)?)
                    .map_err(|_| Error::Incomplete)?;
                single(tx.execute(
                    "INSERT INTO record_blobs VALUES(?,?,?)",
                    params![scope, hash, bytes],
                )?)?;
            }
            let mut copy = package(&access.namespace, payload(tx, access)?, at)?;
            preflight(&copy)?;
            if !equivalent(copy["payload"].take(), p.clone()) {
                return Err(Fault::invalid("restore_verification_failed").into());
            }
            if let Some((id, hash)) = journal {
                let decision = restore_decision(access, id, &hash, cutoff);
                single(tx.execute(
                    "INSERT INTO desktop_restores VALUES(?,?,?)",
                    params![scope, id, encode(&decision)?],
                )?)?;
                return Ok(decision);
            }
            Ok(verified)
        })
    }
}
