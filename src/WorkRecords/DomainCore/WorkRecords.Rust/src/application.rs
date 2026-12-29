use super::*;
mod directory;
pub use directory::{Listing, Page, Search};

pub fn text(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}
pub fn rows(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}
pub fn values(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_object().into_iter().flat_map(|map| map.values())
}
pub fn present(v: &Value) -> bool {
    !text(v).trim().is_empty()
}
pub fn texts(v: &Value) -> bool {
    v.as_array().is_some_and(|a| a.iter().all(present))
}
pub fn require(v: &Value) -> Result<&str> {
    if !present(v) {
        return Err(Fault::invalid("invalid_fields"));
    }
    Ok(text(v))
}
pub fn push(list: &mut Value, item: Value) -> Result<()> {
    list.as_array_mut()
        .ok_or(Fault::invalid("invalid_fields"))?
        .push(item);
    Ok(())
}
pub fn merge(dst: &mut Value, src: &Value) -> Result<()> {
    dst.as_object_mut()
        .ok_or(Fault::invalid("invalid_fields"))?
        .extend(
            src.as_object()
                .ok_or(Fault::invalid("invalid_fields"))?
                .clone(),
        );
    Ok(())
}
pub fn fields(v: &Value, allowed: &[&str]) -> bool {
    v.as_object()
        .is_some_and(|obj| obj.keys().all(|k| allowed.contains(&k.as_str())))
}
pub fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(v) => *v,
        Value::String(s) => !s.is_empty(),
        Value::Number(_) => v.number() != Some(0.),
        _ => true,
    }
}

pub struct Command<'a> {
    pub input: &'a Value,
    pub access: &'a Access,
    pub kind: &'a str,
    pub operation: &'a str,
    pub workflow: &'a str,
    pub digest: String,
}
pub struct Change {
    pub snapshot: Value,
    pub event: Value,
    pub receipt: Value,
    pub blobs: std::collections::BTreeMap<String, Vec<u8>>,
}
fn receipt(
    op: &str,
    workflow: &str,
    principal: &str,
    digest: &str,
    local_sequence: Option<i64>,
    revision: u64,
) -> Value {
    let mut result = record!({
        "accepted": true,
        "operation_id": op,
        "workflow_id": workflow,
        "revision": revision
    });
    if let Some(seq) = local_sequence {
        result["event_seq"] = seq.into();
    }
    result["payload_hash"] = digest.into();
    result["principal"] = principal.into();
    if local_sequence.is_none() {
        result["service_contract_version"] = HUMAN.into();
    }
    result
}

impl Access {
    /// Check the original decision without applying the command to today's
    /// workflow. Portable readers can inspect decisions by earlier principals.
    pub fn matches_recorded(&self, operation: &str, event: &Value, saved: &Value) -> bool {
        let command = &event["command"];
        let (Some(seq), Some(before), Some(workflow), Some(author)) = (
            event["seq"].as_i64(),
            event["before_revision"].as_u64(),
            event["workflow_id"].as_str(),
            event["principal"].as_str(),
        ) else {
            return false;
        };
        if seq <= 0
            || before > i32::MAX as u64
            || author.trim().is_empty()
            || workflow.trim().is_empty()
            || event["namespace"] != self.namespace
            || event["operation_id"] != operation
            || event["after_revision"] != before + 1
            || command["expected_revision"] != before
            || command["operation_id"] != operation
            || command["workflow_id"] != workflow
        {
            return false;
        }
        if self.human {
            if author != self.principal || command["service_contract_version"] != HUMAN {
                return false;
            }
        } else if command["namespace"] != self.namespace {
            return false;
        }
        *saved
            == receipt(
                operation,
                workflow,
                author,
                &hash(command),
                (!self.human).then_some(seq),
                before + 1,
            )
    }
}

impl<'a> Command<'a> {
    /// The adapter needs the required grant before it can select a scoped binding.
    pub fn authorization(input: &'a Value) -> Result<(&'a str, &'static str)> {
        let kind = require(&input["type"])?;
        Ok((
            kind,
            if kind == "approve" {
                "approve"
            } else {
                "write"
            },
        ))
    }

    pub fn prepare(access: &'a Access, input: &'a Value) -> Result<Self> {
        let (kind, role) = Self::authorization(input)?;
        access.require(role)?;
        if !access.human && require(&input["namespace"])? != access.namespace {
            return Err(Fault::forbidden("forbidden"));
        }
        Ok(Self {
            input,
            access,
            kind,
            operation: require(&input["operation_id"])?,
            workflow: require(&input["workflow_id"])?,
            digest: hash(input),
        })
    }
    pub fn replay(&self, receipt: Value) -> Result<Value> {
        if receipt["principal"] != self.access.principal || receipt["payload_hash"] != self.digest {
            return Err(Fault::conflict("idempotency_payload_mismatch"));
        }
        Ok(receipt)
    }
    pub fn apply(
        &self,
        old: Option<Value>,
        at: &str,
        seq: i64,
        desktop: bool,
        authored: bool,
    ) -> Result<Change> {
        let human = self.access.human;
        let cmd = self.input;
        let expected = cmd["expected_revision"]
            .as_u64()
            .filter(|r| *r <= i32::MAX as u64)
            .ok_or(Fault::invalid("invalid_expected_revision"))?;
        if !cmd["payload"].is_object() {
            return Err(Fault::invalid("invalid_payload"));
        }
        if !human
            && !matches!(
                self.kind,
                "create_workflow"
                    | "update_workflow"
                    | "add_step"
                    | "update_step"
                    | "document"
                    | "log"
                    | "handoff"
                    | "evidence"
                    | "approve"
            )
        {
            return Err(Fault::forbidden("unsupported_command"));
        }
        if self.kind == "create_workflow" {
            if old.is_some() {
                return Err(Fault::conflict(if human {
                    "workflow_exists"
                } else {
                    "already_exists"
                }));
            }
        } else if old.is_none() {
            return Err(Fault::missing("workflow_not_found"));
        }
        let revision = old
            .as_ref()
            .and_then(|w| w["revision"].as_u64())
            .unwrap_or_default();
        if expected != revision {
            return Err(Fault::conflict("revision_conflict"));
        }
        let identity = if desktop && !human && self.kind == "approve" {
            "local desktop reviewer binding"
        } else if desktop {
            "local desktop owner"
        } else if human {
            "local gateway owner"
        } else {
            "local synthetic bearer binding; client/session self-declared"
        };
        let principal = &self.access.principal;
        let r = receipt(
            self.operation,
            self.workflow,
            principal,
            &self.digest,
            (!human).then_some(seq),
            revision + 1,
        );
        let mut blobs = Default::default();
        let snapshot = if human {
            if require(&cmd["service_contract_version"])? != HUMAN {
                return Err(Fault::invalid("invalid_profile"));
            }
            if !board_wire::identifier(self.workflow) {
                return Err(Fault::invalid("invalid_workflow_id"));
            }
            if self.operation.encode_utf16().count() > 160 {
                return Err(Fault::invalid("invalid_operation_id"));
            }
            crate::human::apply(self, old, at, revision + 1)?
        } else {
            if ["client", "session"]
                .into_iter()
                .any(|k| cmd.get(k).is_some_and(|v| !present(v)))
            {
                return Err(Fault::invalid("invalid_fields"));
            }
            crate::local::apply(self, old, at, revision + 1, authored, &mut blobs)?
        };
        let optional = |key: &str| {
            if cmd[key].is_null() {
                Ok("unknown")
            } else {
                require(&cmd[key])
            }
        };
        let event = record!({"workflow_id":self.workflow,"namespace":&self.access.namespace,"operation_id":self.operation,"principal":principal,
            "client":optional("client")?,"session":optional("session")?,"identity_source":identity,
            "before_revision":revision,"after_revision":revision+1,"at":at,"command":cmd,"seq":seq});
        Ok(Change {
            snapshot,
            event,
            receipt: r,
            blobs,
        })
    }
}

pub fn summary(w: &Value) -> Value {
    let mut meta = record!({});
    for k in [
        "id",
        "workflow_id",
        "record_mode",
        "workflow_kind",
        "title",
        "status",
        "owner_skill",
        "revision",
    ] {
        meta[k] = w[k].clone()
    }
    meta["steps"] = Value::Array(
        values(&w["steps"])
            .map(|t| record!({"id":&t["id"],"status":&t["status"]}))
            .collect(),
    );
    meta["document_count"] = values(&w["documents"]).count().into();
    meta
}
pub fn context(w: Value, mut events: Vec<Value>, human: bool) -> Value {
    let docs = &w["documents"];
    let index:Vec<_>=values(docs).map(|doc|{
        let revs:Vec<_>=rows(&doc["revisions"]).iter().map(|r|record!({"revision":&r["revision"],"hash":&r["hash"]})).collect();
        record!({"id":&doc["id"],"name":&doc["name"],"deleted":&doc["deleted"],"required":&doc["required"],"revisions":revs})
    }).collect();
    let missing: Vec<_> = rows(&w["required_documents"])
        .iter()
        .filter(|id| docs[text(id)].is_null() || docs[text(id)]["deleted"] == true)
        .cloned()
        .collect();
    if human {
        for e in &mut events {
            if e["command"]["type"] == "document"
                && let Some(payload) = e["command"]["payload"].as_object_mut()
            {
                payload.shift_remove("content");
            }
        }
    }
    record!({"workflow":w,"events":events,"document_index":index,"complete":true,"missing_required_documents":missing,
        "pending_outbox":"client-local: inspect CLI outbox before handoff","source_check_required":true,"external_observations_are_current":false})
}
