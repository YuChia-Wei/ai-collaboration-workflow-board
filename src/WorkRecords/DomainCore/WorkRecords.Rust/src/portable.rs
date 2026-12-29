//! A transfer is trusted only after independently replaying the command history.
//! Historical roles verify past authority, they never grant live access.
use super::{application::*, *};
use base64::{Engine, engine::general_purpose::STANDARD};
use std::collections::{BTreeMap, HashMap, HashSet};

const TABLES: &[&str] = &["workflows", "events", "operations", "blobs", "role_mapping"];
const ROLES: &[&str] = &["read", "write", "approve", "export"];
fn structure() -> Fault {
    Fault::invalid("invalid_package_structure")
}
fn check(condition: bool, error: &'static str) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(Fault::invalid(error))
    }
}
fn counts(p: &Value) -> Result<Value> {
    let mut result = json!({});
    for key in TABLES {
        let n = if *key == "blobs" {
            p[key].as_object().map(|v| v.len())
        } else {
            p[key].as_array().map(Vec::len)
        };
        result[key] = n.ok_or_else(structure)?.into();
    }
    Ok(result)
}
pub fn package(ns: &str, payload: Value, at: &str) -> Result<Value> {
    let cutoff = rows(&payload["events"])
        .last()
        .map(|e| e["seq"].as_i64().ok_or_else(structure))
        .transpose()?
        .unwrap_or(0);
    let manifest = json!({"format":"workflow-portable","version":1,"schema_version":1,
        "namespace":ns,"cutoff_seq":cutoff,"exported_at":at,"payload_sha256":hash(&payload),"counts":counts(&payload)?,
        "secrets_included":false,"identity_rebinding_required":true,"external_effects_enabled":false});
    Ok(json!({"manifest":manifest,"payload":payload}))
}

pub fn preflight(package: &Value) -> Result<Value> {
    verify(package).map_err(|f| Fault::invalid(f.error))
}
fn verify(package: &Value) -> Result<Value> {
    let m = &package["manifest"];
    let p = &package["payload"];
    check(
        fields(package, &["manifest", "payload"])
            && fields(
                m,
                &[
                    "format",
                    "version",
                    "schema_version",
                    "namespace",
                    "cutoff_seq",
                    "exported_at",
                    "counts",
                    "payload_sha256",
                    "secrets_included",
                    "identity_rebinding_required",
                    "external_effects_enabled",
                ],
            )
            && fields(p, TABLES),
        "invalid_fields",
    )?;
    check(
        m["format"] == "workflow-portable" && m["version"] == 1 && m["schema_version"] == 1,
        "unsupported_schema",
    )?;
    check(
        m["identity_rebinding_required"] == true
            && m["external_effects_enabled"] == false
            && m["secrets_included"] == false,
        "unsafe_manifest",
    )?;
    check(hash(p) == m["payload_sha256"], "package_hash_mismatch")?;
    check(counts(p)? == m["counts"], "count_mismatch")?;
    let ns = require(&m["namespace"])?;
    let mut grants = HashMap::new();
    for grant in rows(&p["role_mapping"]) {
        let principal = require(&grant["principal"])?;
        let roles = &grant["roles"];
        let mut unique = HashSet::new();
        check(
            fields(grant, &["principal", "roles"])
                && texts(roles)
                && rows(roles)
                    .iter()
                    .all(|role| ROLES.contains(&text(role)) && unique.insert(text(role)))
                && grants.insert(principal, unique).is_none(),
            "invalid_role_mapping",
        )?;
    }
    let mut operations = HashMap::new();
    for op in rows(&p["operations"]) {
        check(
            operations.insert(require(&op["id"])?, op).is_none(),
            "invalid_operation_relationship",
        )?;
    }
    let mut history = HashMap::<&str, Value>::new();
    let mut authors = HashSet::new();
    let mut blobs = BTreeMap::new();
    let mut last = 0i64;
    for event in rows(&p["events"]) {
        let body = &event["command"];
        let wid = require(&event["workflow_id"])?;
        let oid = require(&event["operation_id"])?;
        let who = require(&event["principal"])?;
        let seq = event["seq"].as_i64().ok_or_else(structure)?;
        check(seq > last, "event_order")?;
        last = seq;
        check(
            event["namespace"] == ns
                && body["namespace"] == ns
                && body["workflow_id"] == wid
                && body["operation_id"] == oid,
            "invalid_command_relationship",
        )?;
        check(
            ["client", "session"]
                .iter()
                .all(|k| event[k] == body[k].as_str().unwrap_or("unknown")),
            "invalid_event_client_metadata",
        )?;
        let prior = history.remove(wid);
        let before = prior
            .as_ref()
            .and_then(|w| w["revision"].as_u64())
            .unwrap_or_default();
        check(
            event["before_revision"] == before
                && event["after_revision"] == before + 1
                && body["expected_revision"] == before,
            "event_revision_gap",
        )?;
        let role = if body["type"] == "approve" {
            "approve"
        } else {
            "write"
        };
        check(
            grants.get(who).is_some_and(|roles| roles.contains(role)),
            "missing_historical_role",
        )?;
        let access = Access {
            product: Uuid::nil(),
            human: false,
            namespace: ns.into(),
            principal: who.into(),
            roles: vec![role.into()],
        };
        let command = Command::prepare(&access, body)?;
        let op = operations
            .remove(oid)
            .ok_or(Fault::invalid("invalid_operation_relationship"))?;
        check(
            op["namespace"] == ns && op["principal"] == who && op["payload_hash"] == command.digest,
            "invalid_operation_relationship",
        )?;
        let change = command.apply(
            prior,
            require(&event["at"])?,
            seq,
            false,
            authors.contains(&(wid, who)),
        )?;
        let receipt = board_wire::parse_record(require(&op["result"])?.as_bytes())?;
        check(receipt == change.receipt, "invalid_operation_result")?;
        history.insert(wid, change.snapshot);
        blobs.extend(change.blobs);
        if command.kind == "document" {
            authors.insert((wid, who));
        }
    }
    check(
        operations.is_empty() && m["cutoff_seq"] == last,
        "operation_event_count_mismatch",
    )?;
    for workflow in rows(&p["workflows"]) {
        let replay = history
            .remove(require(&workflow["id"])?)
            .ok_or(Fault::invalid("history_snapshot_mismatch"))?;
        check(
            workflow["namespace"] == ns && workflow["revision"] == replay["revision"],
            "invalid_workflow_revision",
        )?;
        check(
            semantics(workflow.clone()) == semantics(replay),
            "history_snapshot_mismatch",
        )?;
    }
    check(history.is_empty(), "history_snapshot_mismatch")?;
    for (hash, value) in p["blobs"].as_object().ok_or_else(structure)? {
        let bytes = STANDARD
            .decode(value.as_str().ok_or_else(structure)?)
            .map_err(|_| structure())?;
        check(
            hex(&bytes) == *hash && STANDARD.encode(&bytes) == *value,
            "blob_hash_mismatch",
        )?;
        check(
            blobs.remove(hash).as_ref() == Some(&bytes),
            "history_blob_mismatch",
        )?;
    }
    check(blobs.is_empty(), "history_blob_mismatch")?;
    Ok(
        json!({"valid":true,"counts":m["counts"],"payload_sha256":m["payload_sha256"],
        "identity_rebinding_required":true,"external_effects_enabled":false}),
    )
}
fn semantics(mut w: Value) -> Value {
    for table in ["logs", "handoffs", "approvals"] {
        if let Some(items) = w.get_mut(table).and_then(Value::as_array_mut) {
            for item in items.iter_mut().filter_map(Value::as_object_mut) {
                item.shift_remove("at");
            }
        }
    }
    if let Some(docs) = w.get_mut("documents").and_then(Value::as_object_mut) {
        for doc in docs.values_mut().filter_map(Value::as_object_mut) {
            doc.shift_remove("deleted_at");
            if let Some(revs) = doc.get_mut("revisions").and_then(Value::as_array_mut) {
                for rev in revs.iter_mut().filter_map(Value::as_object_mut) {
                    rev.shift_remove("created_at");
                }
            }
        }
    }
    if let Some(map) = w.get_mut("evidence").and_then(Value::as_object_mut) {
        for ev in map.values_mut().filter_map(Value::as_object_mut) {
            ev.shift_remove("observed_at");
        }
    }
    w
}

/// SQLite returns canonical key order. Only lists explicitly unordered by this profile may change.
pub fn equivalent(mut a: Value, mut b: Value) -> bool {
    for v in [&mut a, &mut b] {
        for (table, key) in [
            ("workflows", "id"),
            ("operations", "id"),
            ("role_mapping", "principal"),
        ] {
            let Some(rows) = v.get_mut(table).and_then(Value::as_array_mut) else {
                return false;
            };
            rows.sort_by(|x, y| text(&x[key]).cmp(text(&y[key])));
            if table == "role_mapping" {
                for row in rows {
                    let Some(roles) = row.get_mut("roles").and_then(Value::as_array_mut) else {
                        return false;
                    };
                    roles.sort_by(|a, b| text(a).cmp(text(b)));
                }
            }
        }
    }
    a == b
}
