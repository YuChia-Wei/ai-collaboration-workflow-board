//! Schema-checked collaboration commands. JSON snapshots keep protocol extension fields
//! and immutable historical references intact across linked and native workflows.
mod access;
mod activity;
mod application;
mod decision;
mod domain;
mod links;
mod queries;
mod support;
pub use access::*;
pub use activity::{ActiveWorkflow, Activity};
pub use application::*;
use board_wire::{Fault, Result, Schema};
pub use decision::consistent_decision;
pub use domain::{Change, summary};
pub use queries::*;
use serde_json::{Value, json};
use std::sync::LazyLock;
pub use support::{CardWork, CurrentLinks, SupportingWork};
use uuid::Uuid;

pub const PROFILE: &str = "workflow-board/collaboration/2";
pub const SCHEMA: &str = include_str!("../../../../BC-Contracts/Collaboration/schema.json");
static COMMAND: LazyLock<Schema> = LazyLock::new(|| Schema::definition(SCHEMA, "command"));
static QUERY: LazyLock<Schema> = LazyLock::new(|| Schema::definition(SCHEMA, "query"));

pub fn reference(project: Uuid, workflow: &str) -> Value {
    json!({"store_id":"local","namespace":"personal","project_id":project,"record_kind":"collaboration","workflow_id":workflow})
}
/// A row reference must identify exactly the local collaboration record
/// requested by the caller, including the enclosing product.
pub fn matches_reference(stored: &Value, product: Uuid, workflow: &str) -> bool {
    stored.as_object().is_some_and(|fields| fields.len() == 5)
        && stored["store_id"] == "local"
        && stored["namespace"] == "personal"
        && stored["record_kind"] == "collaboration"
        && stored["workflow_id"] == workflow
        && stored["project_id"].as_str()
            == Some(
                product
                    .hyphenated()
                    .encode_lower(&mut Uuid::encode_buffer()),
            )
}

pub fn validate(request: &Value, query: bool) -> Result<()> {
    if request["service_contract_version"] != PROFILE {
        return Err(Fault::new("unsupported_profile", "unsupported"));
    }
    if request["schema_version"] != "2.0" {
        return Err(Fault::new("unsupported_schema", "unsupported"));
    }
    if !(if query { &QUERY } else { &COMMAND }).valid(request) {
        return Err(Fault::invalid("invalid_command"));
    }
    Ok(())
}
pub fn project_id(reference: &Value) -> Result<Uuid> {
    if reference["store_id"] != "local" || reference["namespace"] != "personal" {
        return Err(Fault::forbidden("store_mismatch"));
    }
    let id = string(&reference["project_id"]);
    id.parse::<Uuid>()
        .ok()
        .filter(|p| !p.is_nil() && p.to_string() == id)
        .ok_or(Fault::invalid("invalid_project_id"))
}
fn string(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}
fn rows(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}
fn fields(source: &Value, names: &[&str]) -> Value {
    Value::Object(
        names
            .iter()
            .map(|name| ((*name).into(), source[name].clone()))
            .collect(),
    )
}
